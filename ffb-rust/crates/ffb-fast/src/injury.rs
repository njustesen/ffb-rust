//! Falls and injuries: what the engine's `step/util_server_injury.rs` (`handle_injury`,
//! `drop_player_rng`), `injury.rs` (`do_armor_roll`, `do_injury_roll_for_player`,
//! `InjuryResult::apply_to`) and the drop injury types (`InjuryTypeDropGFI`,
//! `InjuryTypeDropDodge`) do, for the outcomes the fast core holds.
//!
//! # A player without skills falls on the pitch (failed rush or dodge, no re-roll)
//!
//! Dice and state changes in the engine's order:
//!
//! 1. `StepGoForIt::fail_gfi` publishes END_TURN true and the steady-footing context "fall of
//!    type DropGFI"; `StepMoveDodge::fail_dodge` publishes the context "fall of type DropDodge
//!    without arm bar" (no END_TURN). Both go to their failure label. No state changes (the
//!    Ball and Chain rush sets `fell_from_rush`).
//! 2. `StepSteadyFooting` (the labelled one that takes the context): the player has no skill
//!    that avoids falling, so `fail()`: INJURY_TYPE is published, go to FALL_DOWN.
//! 3. `StepFallDown` → `handle_injury` (attacker none, defender the acting player, apothecary
//!    mode ATTACKER):
//!    - armour roll: **D6, D6**; broken when the sum is at least the armour value with
//!      modifiers (no armour modifier applies to a plain fall);
//!    - not broken: the injury is PRONE;
//!    - broken, injury roll: **D6, D6**; total up to 7 STUNNED, 8 or 9 KNOCKED OUT, 10 and more
//!      a casualty (Stunty: 7 KNOCKED OUT, 9 BADLY HURT; Thick Skull: 8, or a Stunty 7, STUNNED);
//!    - a casualty, casualty roll: **D16, D6** (BADLY HURT 1-8, SERIOUS INJURY 9-12 with the
//!      D6 for its kind, RIP 13-16);
//!    - KNOCKED OUT or a casualty: the apothecary status is DO_REQUEST when the team has an
//!      apothecary type for the player, else NO_APOTHECARY; the send-to-box turn, half and
//!      reason are noted.
//!    Nothing of the game changes yet. DROP_PLAYER_CONTEXT is published: the result, the
//!    player, mode ATTACKER, eligible for Safe Pair of Hands, `end_turn` (a fall of these types
//!    is a turnover outside a pass block).
//! 4. `StepHandleDropPlayerContext` → `drop_player_rng`:
//!    - the player's state: not rooted, base PRONE, inactive (he is the acting player);
//!    - he carried the ball: DROPPED_BALL_CARRIER;
//!    - the ball is on his square (and the turn mode is not BLITZ): the ball moves,
//!      CATCH_SCATTER_THROW_IN_MODE SCATTER_BALL, and END_TURN when he carried it and is on the
//!      team whose turn it is;
//!    - the move squares are redone (the acting player is down: none);
//!    then END_TURN (the context's `end_turn`) and INJURY_RESULT are published.
//! 5. `StepPlaceBall`: without Safe Pair of Hands DROPPED_BALL_CARRIER none.
//! 6. `StepApothecary` of mode ATTACKER (the DEFENDER one before it has no result): no
//!    regeneration, no apothecary; `InjuryResult::apply_to`: the state becomes the injury when
//!    it is worse than the current one (PRONE over PRONE is not): STUNNED also inactive while
//!    his team plays; KNOCKED OUT and casualties go to their box column (first free row), and
//!    the Leader re-roll, partner and single-use re-roll properties are redone.
//! 7. `StepCatchScatterThrowIn` with SCATTER_BALL: the bounce, **D8** (and whatever the landing
//!    square brings).
//! 8. `StepEndMoving` holds END_TURN: the EndPlayerAction sequence with the end of the turn.
//!
//! # What is held
//!
//! An injury result is four values: the defender, the apothecary mode, the injury (PRONE,
//! STUNNED or KNOCKED OUT) and whether the armour broke. They pack into 14 bits ([`Injury`]),
//! so a result travels as a parameter value and rests in one payload word; no side store is
//! needed. A drop-player context is the result plus its five flags ([`DropCtx`], 19 bits; no
//! label and no victim state key are held). A steady-footing context is an injury type
//! ([`fall`]) or a drop-player context ([`Sfc`], 21 bits).
//!
//! The contexts rest in the step that took them only from the publish to that step's own
//! `start`, inside one run between two decisions: in words (and `Entry::phase` bits) the
//! engine step's JSON has no field for, cleared before the step goes on. The engine's JSON
//! keys for them (`steadyFootingContext`, `dropPlayerContext`, `injuryResult`, `injuryType`)
//! stay "must be unset" for the bridge: a decision taken while one is set is a prompt of the
//! fall itself (Steady Footing, an injury modification, the apothecary), and those are
//! unported.
//!
//! A knock-down in a block (`StepDropFallingPlayers`, [`handle_block`]) is the same with
//! `InjuryTypeBlock`: the other player of the block is the injury's attacker, and when he is
//! an opponent his Claws (armour above 8 breaks on 8) or his Mighty Blow (its value on the
//! armour roll the dice did not break, else on the injury roll) count. The defender's context
//! goes to the Steady Footing step of mode DEFENDER, the attacker's (with the drop deferred to
//! that step) to the one of mode ATTACKER.
//!
//! Not held, so `None` / `Err` here and `Flow::Unported` at the caller: a casualty (and a
//! Stunty BADLY HURT), a knock-out the apothecary could be asked about, an injury with an
//! attacker's or the defender's injury modification skill (Old Pro, Dwarfen Grit, ...), a
//! defender whose properties change the rolls or the fall (Ball and Chain, Lucky Charm, Iron
//! Hard Skin, chainsaw, stun-to-KO, the armour and injury modification blockers), and a
//! knock-out while a Leader re-roll or a partner property could change with it.

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, LeaderState, ParamKey, SkillId, TurnMode};
use crate::geom::{Coord, KO_AWAY_X, KO_HOME_X};
use crate::machine::Fx;
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::pstate::{BANNED, HIT_ON_GROUND, KNOCKED_OUT, PRONE, RESERVE, STUNNED};
use crate::rules::Ctx;
use crate::select::has_ball;
use crate::state::{ind, stat, td, PlayerData, Position};
use crate::steps::catch_scatter_throw_in::mode as catch_mode;

/// The injury types of a fall, as the value of INJURY_TYPE and inside a steady-footing
/// context. 0 = none.
pub mod fall {
    /// `InjuryTypeDropGFI`.
    pub const GFI: i32 = 1;
    /// `InjuryTypeDropDodge#noArmBar`.
    pub const DODGE: i32 = 2;
}

/// An injury result the fast core can hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Injury {
    pub defender: Slot,
    pub mode: ApothecaryMode,
    /// `injury_context.injury`: PRONE, STUNNED or KNOCKED_OUT.
    pub base: u32,
    pub armor_broken: bool,
}

impl Injury {
    /// 14 bits: bit 0 set, the injury (2 bits: 0 PRONE, 1 STUNNED, 2 KNOCKED_OUT), armour
    /// broken, the mode (4 bits), the defender (6 bits). Never 0.
    pub const fn pack(self) -> i32 {
        let o = match self.base {
            STUNNED => 1,
            KNOCKED_OUT => 2,
            _ => 0,
        };
        1 | o << 1 | (self.armor_broken as i32) << 3 | (self.mode as i32) << 4 | (self.defender as i32) << 8
    }

    /// The result of a packed value; `None` for 0 ("no result") and for a value [`Injury::pack`]
    /// does not make.
    pub const fn unpack(v: i32) -> Option<Injury> {
        if v & 1 == 0 || v >> 14 != 0 {
            return None;
        }
        let base = match v >> 1 & 3 {
            0 => PRONE,
            1 => STUNNED,
            2 => KNOCKED_OUT,
            _ => return None,
        };
        let defender = (v >> 8 & 0x3f) as Slot;
        Some(Injury { defender, mode: ApothecaryMode::from_u8((v >> 4 & 15) as u8), base, armor_broken: v >> 3 & 1 == 1 })
    }

    /// The packed value as a payload word.
    pub const fn word(self) -> i16 {
        self.pack() as u16 as i16
    }

    /// The result of a payload word.
    pub const fn of_word(w: i16) -> Option<Injury> {
        Injury::unpack(w as u16 as i32)
    }
}

/// A drop-player context: the injury result (its defender is the context's player, its mode
/// the context's mode) and the flags of the engine's `DropPlayerContext`. No label and no
/// victim state key are held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DropCtx {
    pub injury: Injury,
    pub end_turn: bool,
    pub eligible_for_safe_pair_of_hands: bool,
    pub requires_armour_break: bool,
    pub already_dropped: bool,
    pub end_turn_without_knockdown: bool,
}

impl DropCtx {
    const END_TURN: i32 = 1 << 14;
    const ELIGIBLE: i32 = 1 << 15;
    const ARMOUR_BREAK: i32 = 1 << 16;
    const DROPPED: i32 = 1 << 17;
    const WITHOUT_KNOCKDOWN: i32 = 1 << 18;

    /// The injury in the low 14 bits, a flag per bit above: 19 bits. Never 0.
    pub const fn pack(self) -> i32 {
        let mut v = self.injury.pack();
        if self.end_turn {
            v |= DropCtx::END_TURN;
        }
        if self.eligible_for_safe_pair_of_hands {
            v |= DropCtx::ELIGIBLE;
        }
        if self.requires_armour_break {
            v |= DropCtx::ARMOUR_BREAK;
        }
        if self.already_dropped {
            v |= DropCtx::DROPPED;
        }
        if self.end_turn_without_knockdown {
            v |= DropCtx::WITHOUT_KNOCKDOWN;
        }
        v
    }

    pub const fn unpack(v: i32) -> Option<DropCtx> {
        if v >> 19 != 0 {
            return None;
        }
        let Some(injury) = Injury::unpack(v & 0x3fff) else { return None };
        Some(DropCtx {
            injury,
            end_turn: v & DropCtx::END_TURN != 0,
            eligible_for_safe_pair_of_hands: v & DropCtx::ELIGIBLE != 0,
            requires_armour_break: v & DropCtx::ARMOUR_BREAK != 0,
            already_dropped: v & DropCtx::DROPPED != 0,
            end_turn_without_knockdown: v & DropCtx::WITHOUT_KNOCKDOWN != 0,
        })
    }
}

/// A steady-footing context without deferred commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfc {
    /// `from_injury_type_name`: one of [`fall`].
    Type(i32),
    /// `from_drop_player`.
    Drop(DropCtx),
    /// `from_drop_player_with_commands` with one deferred `DropPlayerCommand` for the context's
    /// player in the context's mode, eligible for Safe Pair of Hands (the attacker's fall in a
    /// block).
    DropDeferred(DropCtx),
}

impl Sfc {
    /// Two bits of kind (1 the type, 2 the drop-player context, 3 the same with the deferred
    /// drop) and the value above them: 21 bits. Never 0.
    pub const fn pack(self) -> i32 {
        match self {
            Sfc::Type(t) => 1 | t << 2,
            Sfc::Drop(d) => 2 | d.pack() << 2,
            Sfc::DropDeferred(d) => 3 | d.pack() << 2,
        }
    }

    pub const fn unpack(v: i32) -> Option<Sfc> {
        match v & 3 {
            1 if v >> 2 == fall::GFI || v >> 2 == fall::DODGE => Some(Sfc::Type(v >> 2)),
            2 | 3 => match DropCtx::unpack(v >> 2) {
                Some(d) => Some(if v & 3 == 2 { Sfc::Drop(d) } else { Sfc::DropDeferred(d) }),
                None => None,
            },
            _ => None,
        }
    }

    /// `SteadyFootingContext::get_apothecary_mode`: the mode of the drop-player context;
    /// ATTACKER for an injury type.
    pub const fn mode(self) -> ApothecaryMode {
        match self {
            Sfc::Type(_) => ApothecaryMode::Attacker,
            Sfc::Drop(d) | Sfc::DropDeferred(d) => d.injury.mode,
        }
    }
}

/// Whether a failed roll of the acting player is certain to get no re-roll offer from
/// `ask_for_reroll_if_available` / `ask_for_re_roll_modifier_choice` (the rule of
/// `steps::bone_head`): he is on the team that plays, has no single-die re-roll skill and no
/// Pro, and the team re-roll is closed (one was used this turn, or the turn mode prohibits
/// them), which closes the mascot too. `false` is "not certain". Skill re-rolls of the roll
/// itself (Sure Feet, Dodge) are the caller's.
pub fn no_re_roll_offer(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT || !pos.is_active_team(slot) {
        return false;
    }
    let player = &pos.players[slot as usize];
    if player.has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) || player.has_prop(prop::CAN_REROLL_ONCE_PER_TURN) {
        return false;
    }
    pos.turn[!pos.g.home_playing as usize].flag(td::REROLL_USED)
        || matches!(pos.g.turn_mode, TurnMode::Kickoff | TurnMode::DumpOff | TurnMode::QuickSnap | TurnMode::BetweenTurns)
}

/// The skills with an `InjuryContextModification` (`injury/modification/mod.rs`
/// `modification_for_skill`).
const MODIFICATION_SKILLS: [SkillId; 14] = [
    SkillId::OldPro,
    SkillId::CrushingBlow,
    SkillId::SavageMauling,
    SkillId::Ram,
    SkillId::DwarfenScourge,
    SkillId::DwarvenScourge,
    SkillId::BrutalBlock,
    SkillId::GhostlyFlames,
    SkillId::MasterAssassin,
    SkillId::Slayer,
    SkillId::ToxinConnoisseur,
    SkillId::KrumpAndSmash,
    SkillId::LoneFouler,
    SkillId::DwarfenGrit,
];

/// The player has a skill with an injury modification, used or not, valid for the injury type
/// or not.
pub fn has_modification_skill(p: &PlayerData) -> bool {
    let mut i = 0;
    while i < MODIFICATION_SKILLS.len() {
        if p.has_skill(MODIFICATION_SKILLS[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// A defender whose own skills and properties leave the armour roll, the injury roll and the
/// fall as the rules give them for a player without skills (Stunty and Thick Skull are
/// applied by [`injury_roll`], so they are plain here).
pub fn plain_defender(p: &PlayerData) -> bool {
    // Of the modifications only Dwarfen Grit applies to the defender.
    !(p.has_skill(SkillId::DwarfenGrit)
        || p.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL)
        || p.has_prop(prop::IGNORE_FIRST_ARMOUR_BREAK)
        || p.has_prop(prop::CONVERT_STUN_TO_K_O)
        || p.has_prop(prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS)
        || p.has_prop(prop::BLOCKS_LIKE_CHAINSAW)
        || p.has_prop(prop::PREVENT_ARMOUR_MODIFICATIONS)
        || p.has_prop(prop::PREVENT_DAMAGING_INJURY_MODIFICATIONS))
}

/// `ApothecaryMechanic::apothecary_types` (bb2025) is not empty for a player of the team: a
/// team or wandering apothecary, or a plague doctor. (A zapped player has none either way; a
/// team with none is the case that is told apart here.)
pub fn team_has_apothecary(pos: &Position, slot: Slot) -> bool {
    let t = &pos.turn[!is_home_slot(slot) as usize];
    t.apothecaries > t.wandering_apothecaries || t.wandering_apothecaries > 0 || t.plague_doctors > 0
}

/// `do_armor_roll` without armour modifiers: two D6 against the armour value.
pub fn armour_roll<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, modifier: i32) -> bool {
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    d1 + d2 + modifier >= ctx.pos.players[defender as usize].stats[stat::AV] as i32
}

/// `do_injury_roll_for_player` with the summed injury modifiers: two D6 and
/// `interpret_injury_total_bb2020`. `None` for a BADLY HURT or a casualty, which are not held
/// (the casualty dice are not drawn).
pub fn injury_roll<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, modifier: i32) -> Option<u32> {
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    let total = d1 + d2 + modifier;
    let p = &ctx.pos.players[defender as usize];
    let stunty = p.has_skill(SkillId::Stunty);
    let thick_skull = p.has_skill(SkillId::ThickSkull);
    if total == 7 && stunty {
        return Some(if thick_skull { STUNNED } else { KNOCKED_OUT });
    }
    if total == 8 && thick_skull && !stunty {
        return Some(STUNNED);
    }
    if total > 9 || (total == 9 && stunty) {
        return None;
    }
    Some(if total > 7 { KNOCKED_OUT } else { STUNNED })
}

/// The part of `handle_injury` after the injury type: a knock-out is held only when the
/// apothecary status is NO_APOTHECARY.
fn evaluated(pos: &Position, injury: Injury) -> Option<Injury> {
    if injury.base == KNOCKED_OUT && team_has_apothecary(pos, injury.defender) {
        return None;
    }
    Some(injury)
}

/// `handle_injury` for a fall without an attacker (`InjuryTypeDropGFI`, and
/// `InjuryTypeDropDodge` built without arm bar modifiers; the two differ in the send-to-box
/// reason only). `None`: an outcome or a defender that is not held.
pub fn handle_fall<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    if defender as usize >= SLOTS || !plain_defender(&ctx.pos.players[defender as usize]) {
        return None;
    }
    if !armour_roll(ctx, defender, 0) {
        return Some(Injury { defender, mode, base: PRONE, armor_broken: false });
    }
    let base = injury_roll(ctx, defender, 0)?;
    evaluated(&ctx.pos, Injury { defender, mode, base, armor_broken: true })
}

/// `handle_injury` for `InjuryTypeBlock` (REGULAR, the attacker's chainsaw not allowed): a
/// player knocked down in a block. `attacker` is the injury's attacker, the other player of
/// the block.
///
/// The armour roll takes the attacker's armour modifiers when the two are on different teams
/// and the dice alone did not break it; the injury roll takes his injury modifiers. Held:
/// none; Claws alone (armour above 8 breaks on 8); Mighty Blow alone (an attacker who is not
/// distracted adds its value to the armour roll the dice did not break, else to the injury
/// roll). `None`: an outcome or a pair that is not held: Claws with Mighty Blow (the option
/// `clawDoesNotStack` is not held), a chainsaw, an injury modification skill of the attacker,
/// a defender that is not plain.
pub fn handle_block<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS {
        return None;
    }
    let a = &ctx.pos.players[attacker as usize];
    if !plain_defender(&ctx.pos.players[defender as usize]) || has_modification_skill(a) || a.has_prop(prop::BLOCKS_LIKE_CHAINSAW) {
        return None;
    }
    let av = ctx.pos.players[defender as usize].stats[stat::AV] as i32;
    // `InjuryTypeBlock` REGULAR: the modifiers of a player of the other team only.
    let opponents = is_home_slot(attacker) != is_home_slot(defender);
    let claws = opponents && a.has_skill(SkillId::Claw) && av > 8;
    let distracted = ctx.pos.board.state(attacker).is_some_and(|s| s.is_distracted());
    let mighty_blow = if opponents && a.has_skill(SkillId::MightyBlow) && !distracted { Some(a.mighty_blow as i32) } else { None };
    if claws && mighty_blow.is_some() {
        return None;
    }
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    let sum = d1 + d2;
    // Mighty Blow goes on the armour roll whenever the dice alone did not break it, and then
    // not on the injury roll.
    let (broken, injury_modifier) = if sum >= av {
        (true, mighty_blow.unwrap_or(0))
    } else if claws {
        (sum >= 8, 0)
    } else if let Some(value) = mighty_blow {
        (sum + value >= av, 0)
    } else {
        (false, 0)
    };
    if !broken {
        return Some(Injury { defender, mode, base: PRONE, armor_broken: false });
    }
    let base = injury_roll(ctx, defender, injury_modifier)?;
    evaluated(&ctx.pos, Injury { defender, mode, base, armor_broken: true })
}

/// `drop_player_rng`: the player goes PRONE and the ball he stands on comes loose. The
/// parameters go out through `fx` in the engine's order.
pub fn drop_player(pos: &mut Position, fx: &mut Fx, slot: Slot, eligible_for_safe_pair_of_hands: bool, mode: ApothecaryMode) -> Result<(), Unported> {
    let coord = pos.board.coord(slot);
    let Some(state) = pos.board.state(slot) else { return Ok(()) };
    if coord == Coord::NONE {
        return Ok(());
    }
    if pos.players[slot as usize].has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL) {
        return Err(Unported("ball and chain placed prone"));
    }
    let base = state.base();
    if base != PRONE && base != STUNNED {
        let mut s = state;
        if base != HIT_ON_GROUND {
            s = s.change_rooted(false);
        }
        s = s.change_base(PRONE);
        if slot == pos.acting.slot && mode != ApothecaryMode::ThrownPlayer {
            s = s.change_active(false);
        }
        pos.board.set_state(slot, s);
    }
    let carried = has_ball(pos, slot);
    if eligible_for_safe_pair_of_hands && carried {
        fx.publish(ParamKey::DroppedBallCarrier, slot as i32);
    }
    if pos.g.ball == coord && pos.g.turn_mode != TurnMode::Blitz {
        pos.g.ball_moving = true;
        // The parameter value is the mode's discriminant; the payload value is one more.
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
        if carried {
            let end_turn = match pos.g.turn_mode {
                TurnMode::BombHome | TurnMode::BombHomeBlitz => is_home_slot(slot),
                TurnMode::BombAway | TurnMode::BombAwayBlitz => !is_home_slot(slot),
                TurnMode::PassBlock | TurnMode::DumpOffPassBlock => false,
                _ => pos.is_active_team(slot),
            };
            if end_turn {
                fx.publish(ParamKey::EndTurn, 1);
            }
        }
    }
    update_move_squares(pos, false)
}

/// `UtilBox::put_player_into_box` for a knocked-out player: the first free row of his team's
/// KO column.
fn put_into_ko_box(pos: &mut Position, slot: Slot) {
    let x = if is_home_slot(slot) { KO_HOME_X } else { KO_AWAY_X };
    pos.board.remove_coord(slot);
    let mut y = 0;
    while pos.board.player_at(Coord::new(x, y)) != NO_SLOT {
        y += 1;
    }
    pos.board.set_coord(slot, Coord::new(x, y));
}

/// Whether `update_player_state_dependent_properties` can be redone from what `Position`
/// holds when a player leaves the pitch: no Leader re-roll that could come or go (the active
/// leaders are not held), and no partner property on either team.
fn state_dependent_properties_held(pos: &Position) -> bool {
    let mut s = 0;
    while s < SLOTS {
        let p = &pos.players[s];
        let t = &pos.turn[s / TEAM_SLOTS];
        if p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
            return false;
        }
        if t.leader_state != LeaderState::Used && p.has_prop(prop::GRANTS_TEAM_RE_ROLL_WHEN_ON_PITCH) {
            return false;
        }
        s += 1;
    }
    pos.turn[0].leader_state != LeaderState::Available && pos.turn[1].leader_state != LeaderState::Available
}

/// `update_single_use_rerolls_for_game` for both teams: the players with an unused
/// single-use team re-roll property who are neither a casualty nor banned.
fn update_single_use_rerolls(pos: &mut Position) {
    let mut count = [0i8; 2];
    let mut s = 0;
    while s < SLOTS {
        if let Some(state) = pos.board.state(s as Slot) {
            if pos.players[s].has_unused_prop(prop::GRANTS_SINGLE_USE_TEAM_REROLL_WHEN_ON_PITCH) && !state.is_casualty() && state.base() != BANNED {
                count[s / TEAM_SLOTS] += 1;
            }
        }
        s += 1;
    }
    pos.turn[0].single_use_rerolls = count[0];
    pos.turn[1].single_use_rerolls = count[1];
}

/// The base states `InjuryResult::apply_to` ranks, in its order.
const PRECEDENCE: [u32; 7] =
    [PRONE, STUNNED, KNOCKED_OUT, crate::pstate::BADLY_HURT, crate::pstate::SERIOUS_INJURY, crate::pstate::RIP, RESERVE];

fn rank(base: u32) -> Option<usize> {
    let mut i = 0;
    while i < PRECEDENCE.len() {
        if PRECEDENCE[i] == base {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `InjuryResult::apply_to`, the part `Position` holds (the player results, the team's
/// suffered counters and the blood spots are not).
pub fn apply(pos: &mut Position, injury: Injury) -> Result<(), Unported> {
    let slot = injury.defender;
    let current = pos.board.state(slot);
    let set = match current.and_then(|c| rank(c.base())) {
        None => true,
        Some(cr) => rank(injury.base).is_some_and(|nr| nr > cr),
    };
    if !set {
        return Ok(());
    }
    if injury.base == KNOCKED_OUT && !state_dependent_properties_held(pos) {
        return Err(Unported("leader or partner at a knock-out"));
    }
    if injury.base == STUNNED && !pos.is_active_team(slot) && is_bomb_turn(pos.g.turn_mode) {
        // The original bombardier's team decides, and he is not held.
        return Err(Unported("stunned in a bomb turn"));
    }
    let state = current.unwrap_or(crate::pstate::PState(injury.base)).change_base(injury.base);
    pos.board.set_state(slot, state);
    if injury.base == STUNNED && pos.is_active_team(slot) {
        pos.board.set_state(slot, state.change_active(false));
    }
    if injury.base == KNOCKED_OUT {
        put_into_ko_box(pos, slot);
        // No Leader and no partner (`state_dependent_properties_held`): the single-use
        // re-rolls are what is left of `update_player_state_dependent_properties`.
        update_single_use_rerolls(pos);
    }
    Ok(())
}

/// `TurnMode::is_bomb_turn`.
pub fn is_bomb_turn(m: TurnMode) -> bool {
    matches!(m, TurnMode::BombHome | TurnMode::BombHomeBlitz | TurnMode::BombAway | TurnMode::BombAwayBlitz)
}

/// The injured team could be offered the Bretonnian Pastries for a knocked-out player
/// (`knockout_reserve_service::inducement_for`).
pub fn knockout_reserve_on_offer(pos: &Position, injury: Injury) -> bool {
    injury.base == KNOCKED_OUT && pos.turn[!is_home_slot(injury.defender) as usize].inducements & ind::KNOCKOUT_RESERVE != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::state::SkillSet;

    pub struct Fixed(pub &'static [i32], pub usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    const P: Slot = 3;

    fn ctx(rolls: &'static [i32], av: i8) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_coord(P, Coord::new(5, 5));
        c.pos.board.set_state(P, PState(MOVING | BIT_ACTIVE));
        c.pos.players[P as usize].stats[stat::AV] = av;
        c.pos.acting.slot = P;
        c
    }

    fn with_skill(c: &mut Ctx<Fixed>, s: SkillId) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(s);
        c.pos.players[P as usize].set_skills(skills);
    }

    #[test]
    fn a_result_packs_into_a_word_and_back() {
        for base in [PRONE, STUNNED, KNOCKED_OUT] {
            for (defender, mode) in [(0, ApothecaryMode::Attacker), (63, ApothecaryMode::SquigRage), (40, ApothecaryMode::Defender)] {
                for armor_broken in [false, true] {
                    let i = Injury { defender, mode, base, armor_broken };
                    assert_eq!(Injury::unpack(i.pack()), Some(i));
                    assert_eq!(Injury::of_word(i.word()), Some(i));
                    assert_ne!(i.word(), 0);
                    let d = DropCtx {
                        injury: i,
                        end_turn: armor_broken,
                        eligible_for_safe_pair_of_hands: true,
                        requires_armour_break: !armor_broken,
                        already_dropped: false,
                        end_turn_without_knockdown: armor_broken,
                    };
                    assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                    assert_eq!(Sfc::unpack(Sfc::Drop(d).pack()), Some(Sfc::Drop(d)));
                    assert_eq!(Sfc::Drop(d).mode(), mode);
                }
            }
        }
        assert_eq!(Injury::unpack(0), None);
        assert_eq!(Injury::of_word(0), None);
        assert_eq!(DropCtx::unpack(0), None);
        assert_eq!(Sfc::unpack(0), None);
        for t in [fall::GFI, fall::DODGE] {
            assert_eq!(Sfc::unpack(Sfc::Type(t).pack()), Some(Sfc::Type(t)));
            assert_eq!(Sfc::Type(t).mode(), ApothecaryMode::Attacker);
        }
        assert_eq!(Sfc::unpack(Sfc::Type(3).pack()), None);
    }

    /// `armor_save_results_in_prone` (injury_type_drop_dodge.rs, injury_type_drop_gfi.rs): two
    /// dice, no injury roll.
    #[test]
    fn armour_that_holds_gives_prone() {
        let mut c = ctx(&[3, 4], 8);
        let i = handle_fall(&mut c, P, ApothecaryMode::Attacker).unwrap();
        assert_eq!((i.base, i.armor_broken, i.defender, i.mode), (PRONE, false, P, ApothecaryMode::Attacker));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `armor_break_results_in_injury_roll`, with the bb2025 table: the armour breaks on its
    /// value; up to 7 stunned, 8 and 9 knocked out, 10 a casualty (not held).
    #[test]
    fn broken_armour_rolls_the_injury() {
        let mut c = ctx(&[4, 4, 3, 4], 8);
        let i = handle_fall(&mut c, P, ApothecaryMode::Attacker).unwrap();
        assert_eq!((i.base, i.armor_broken), (STUNNED, true));
        assert_eq!(c.dice.main_calls(), 4);
        let mut c = ctx(&[6, 6, 4, 4], 8);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker).unwrap().base, KNOCKED_OUT);
        let mut c = ctx(&[6, 6, 4, 5], 8);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker).unwrap().base, KNOCKED_OUT);
        let mut c = ctx(&[6, 6, 5, 5], 8);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker), None);
        assert_eq!(c.dice.main_calls(), 4);
    }

    /// `interpret_injury_total_bb2020` (ffb-mechanics `mechanics/injury.rs`).
    #[test]
    fn stunty_and_thick_skull_move_the_table() {
        let roll = |rolls, skills: &[SkillId]| {
            let mut c = ctx(rolls, 2);
            let mut set = SkillSet::EMPTY;
            for s in skills {
                set.insert(*s);
            }
            c.pos.players[P as usize].set_skills(set);
            handle_fall(&mut c, P, ApothecaryMode::Attacker).map(|i| i.base)
        };
        assert_eq!(roll(&[1, 1, 3, 4], &[SkillId::Stunty]), Some(KNOCKED_OUT));
        assert_eq!(roll(&[1, 1, 3, 4], &[SkillId::Stunty, SkillId::ThickSkull]), Some(STUNNED));
        assert_eq!(roll(&[1, 1, 4, 4], &[SkillId::ThickSkull]), Some(STUNNED));
        assert_eq!(roll(&[1, 1, 4, 4], &[SkillId::Stunty, SkillId::ThickSkull]), Some(KNOCKED_OUT));
        assert_eq!(roll(&[1, 1, 4, 5], &[SkillId::ThickSkull]), Some(KNOCKED_OUT));
        assert_eq!(roll(&[1, 1, 4, 5], &[SkillId::Stunty]), None);
        assert_eq!(roll(&[1, 1, 3, 3], &[SkillId::Stunty]), Some(STUNNED));
    }

    #[test]
    fn a_knock_out_with_an_apothecary_and_a_changed_defender_are_not_held() {
        let mut c = ctx(&[6, 6, 4, 4], 8);
        c.pos.turn[0].apothecaries = 1;
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker), None);
        // The other team's apothecary does not matter, nor does it for a stun.
        let mut c = ctx(&[6, 6, 4, 4], 8);
        c.pos.turn[1].apothecaries = 1;
        assert!(handle_fall(&mut c, P, ApothecaryMode::Attacker).is_some());
        let mut c = ctx(&[6, 6, 1, 1], 8);
        c.pos.turn[0].plague_doctors = 1;
        assert!(handle_fall(&mut c, P, ApothecaryMode::Attacker).is_some());
        for s in [SkillId::DwarfenGrit, SkillId::BallAndChain] {
            let mut c = ctx(&[1, 1], 8);
            with_skill(&mut c, s);
            assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker), None, "{s:?}");
            assert_eq!(c.dice.main_calls(), 0);
        }
    }

    /// `InjuryTypeBlock::armour_roll` / `injury_roll` for an attacker without modifiers, and
    /// with Claws (`claws_break_high_armour_on_8`); Mighty Blow and the modification skills
    /// are not held.
    #[test]
    fn a_block_injury_rolls_like_a_fall_and_claws_cap_the_armour() {
        const A: Slot = 40;
        let block = |rolls, av, skill: Option<SkillId>| {
            let mut c = ctx(rolls, av);
            if let Some(s) = skill {
                let mut skills = SkillSet::EMPTY;
                skills.insert(s);
                c.pos.players[A as usize].set_skills(skills);
            }
            let r = handle_block(&mut c, A, P, ApothecaryMode::Defender);
            (r.map(|i| (i.base, i.armor_broken, i.mode)), c.dice.main_calls())
        };
        assert_eq!(block(&[4, 4], 9, None), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        assert_eq!(block(&[4, 5, 3, 3], 9, None), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[4, 4, 3, 3], 9, Some(SkillId::Claw)), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[3, 4], 9, Some(SkillId::Claw)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        // Claws do nothing against armour 8 or less.
        assert_eq!(block(&[3, 4], 8, Some(SkillId::Claw)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        for s in [SkillId::OldPro, SkillId::Ram, SkillId::Chainsaw] {
            assert_eq!(block(&[4, 4], 9, Some(s)), (None, 0), "{s:?}");
        }
        // Mighty Blow: on the armour roll the dice did not break, and then not on the injury
        // roll (3 + 4 stays a stun); else on the injury roll (3 + 4 + 1 is a knock-out).
        let mb = Some(SkillId::MightyBlow);
        assert_eq!(block(&[3, 4], 9, mb), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        assert_eq!(block(&[4, 4, 3, 4], 9, mb), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[4, 5, 3, 4], 9, mb), (Some((KNOCKED_OUT, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[4, 5, 3, 3], 9, mb), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        // Mighty Blow (2), a distracted attacker, a team-mate, and Claws with it.
        let mut c = ctx(&[3, 4, 1, 1], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::MightyBlow);
        c.pos.players[A as usize].set_skills(skills);
        c.pos.players[A as usize].mighty_blow = 2;
        assert_eq!(handle_block(&mut c, A, P, ApothecaryMode::Defender).map(|i| i.base), Some(STUNNED));
        let mut c = ctx(&[4, 4], 9);
        c.pos.players[A as usize].set_skills(skills);
        c.pos.board.set_state(A, PState(MOVING | crate::pstate::BIT_CONFUSED));
        assert_eq!(handle_block(&mut c, A, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
        let mut c = ctx(&[4, 4], 9);
        c.pos.players[5].set_skills(skills);
        assert_eq!(handle_block(&mut c, 5, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
        let mut c = ctx(&[4, 4], 9);
        skills.insert(SkillId::Claw);
        c.pos.players[A as usize].set_skills(skills);
        assert_eq!((handle_block(&mut c, A, P, ApothecaryMode::Defender), c.dice.main_calls()), (None, 0));
        // A team-mate's claws do not count.
        let mut c = ctx(&[4, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Claw);
        c.pos.players[5].set_skills(skills);
        assert_eq!(handle_block(&mut c, 5, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
    }

    /// `drop_player` tests of util_server_injury.rs: prone, not rooted, the acting player
    /// inactive; nothing for a player without the ball.
    #[test]
    fn a_dropped_player_goes_prone() {
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(MOVING | BIT_ACTIVE | BIT_ROOTED));
        let mut fx = Box::new(Fx::new());
        drop_player(&mut c.pos, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        assert!(fx.published(0).is_none());
        // Another player than the acting one stays active; a thrown acting player too.
        let mut c = ctx(&[], 8);
        c.pos.acting.slot = 4;
        drop_player(&mut c.pos, &mut fx, P, true, ApothecaryMode::Defender).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_ACTIVE)));
        let mut c = ctx(&[], 8);
        drop_player(&mut c.pos, &mut fx, P, true, ApothecaryMode::ThrownPlayer).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_ACTIVE)));
        // A stunned player keeps his state.
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(STUNNED));
        drop_player(&mut c.pos, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        assert!(fx.published(0).is_none());
    }

    /// The ball carrier: DROPPED_BALL_CARRIER, SCATTER_BALL, END_TURN for the team that plays.
    #[test]
    fn a_dropped_carrier_loses_the_ball() {
        let mut c = ctx(&[], 8);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut c.pos, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert!(c.pos.g.ball_moving);
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::DroppedBallCarrier, v: P as i32 }));
        assert_eq!(fx.published(1), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert_eq!(fx.published(2), Some(crate::machine::Param { key: ParamKey::EndTurn, v: 1 }));
        // The other team's carrier: no turnover; not eligible: no carrier parameter.
        let mut c = ctx(&[], 8);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.home_playing = false;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut c.pos, &mut fx, P, false, ApothecaryMode::Defender).unwrap();
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert!(fx.published(1).is_none());
        // A loose ball under the player bounces without a turnover.
        let mut c = ctx(&[], 8);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = true;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut c.pos, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert!(fx.published(1).is_none());
    }

    /// `InjuryResult::apply_to`: the precedence list, the stunned player inactive on his own
    /// turn, the knocked-out player in the first free row of the box.
    #[test]
    fn a_result_is_applied_by_precedence() {
        let inj = |base| Injury { defender: P, mode: ApothecaryMode::Attacker, base, armor_broken: base != PRONE };
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(PRONE));
        apply(&mut c.pos, inj(PRONE)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
        apply(&mut c.pos, inj(STUNNED)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        apply(&mut c.pos, inj(PRONE)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        // Not his team's turn: he stays active.
        let mut c = ctx(&[], 8);
        c.pos.g.home_playing = false;
        c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
        apply(&mut c.pos, inj(STUNNED)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED | BIT_ACTIVE)));
        // A standing player takes any state.
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        apply(&mut c.pos, inj(PRONE)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_ACTIVE)));
        // The box.
        let mut c = ctx(&[], 8);
        c.pos.board.set_coord(7, Coord::new(KO_HOME_X, 0));
        c.pos.board.set_state(7, PState(KNOCKED_OUT));
        c.pos.board.set_state(P, PState(PRONE));
        c.pos.turn[0].single_use_rerolls = 2;
        apply(&mut c.pos, inj(KNOCKED_OUT)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(KNOCKED_OUT)));
        assert_eq!(c.pos.board.coord(P), Coord::new(KO_HOME_X, 1));
        assert_eq!(c.pos.turn[0].single_use_rerolls, 0);
        assert!(c.pos.board.check().is_ok());
    }

    #[test]
    fn a_knock_out_next_to_a_leader_is_not_held() {
        let inj = Injury { defender: P, mode: ApothecaryMode::Attacker, base: KNOCKED_OUT, armor_broken: true };
        let mut c = ctx(&[], 8);
        c.pos.turn[1].leader_state = LeaderState::Available;
        assert!(apply(&mut c.pos, inj).is_err());
        let mut c = ctx(&[], 8);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leader);
        c.pos.players[40].set_skills(skills);
        assert!(c.pos.players[40].has_prop(prop::GRANTS_TEAM_RE_ROLL_WHEN_ON_PITCH));
        assert!(apply(&mut c.pos, inj).is_err());
        c.pos.turn[1].leader_state = LeaderState::Used;
        assert!(apply(&mut c.pos, inj).is_ok());
    }
}
