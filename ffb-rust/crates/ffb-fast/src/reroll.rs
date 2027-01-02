//! Re-roll offers and re-roll uses of the acting player: `ffb-engine/src/step/util_server_re_roll.rs`
//! (`ask_for_reroll_if_available` → `ask_core` → `re_roll_offer`, `ask_for_re_roll_modifier_choice`,
//! `use_reroll_with_events`), `step/abstract_step_with_re_roll.rs` (`ReRollState`, the skill
//! source look-ups) and `mechanic/roll_mechanic.rs` / `mechanic/bb2025/roll_mechanic.rs`, on the
//! newest server revision (EXPLICIT_TEAM_RE_ROLL_SOURCES, RE_ROLL_SKILL_ALWAYS_RESOLVED,
//! PASS_BLOCK_TEAM_RE_ROLL, TEAM_CAPTAIN_NO_RE_ROLL_SAVE on).
//!
//! # The offer ([`offer`]): no die, no state change
//!
//! After a failed roll the engine asks whether a re-roll can be offered. In this order:
//!
//! 1. an unused skill of the acting player that re-rolls the action (Dodge for a dodge, Sure
//!    Feet for a rush, Sure Hands for a pick-up; unused in the activation's set and in the
//!    player's own), else an unused skill (the player's own set only) that re-rolls a single die
//!    once per period: the prompt comes, whatever the team has;
//! 2. the team re-roll: the player is on the re-roll team, the team has a re-roll left, none was
//!    marked used this turn, the turn mode allows one (not KICKOFF, DUMP_OFF, QUICK_SNAP,
//!    BETWEEN_TURNS), and in a bomb turn mode the player is on the bomb's team;
//! 3. the Team Mascot (an inducement with usage CONDITIONAL_REROLL and a use left), under the
//!    conditions of 2 without "a re-roll left";
//! 4. Pro (`canRerollOncePerTurn`, not used this activation, `eligible_for_pro`).
//!
//! During PASS_BLOCK the re-roll team is the thrower's: a player of the playing (pass-blocking)
//! team has no team re-roll and no mascot (2 and 3 fail); a player of the thrower's team has his
//! team's (its turn data).
//!
//! Every offer is decided (m37): DUMP_OFF_PASS_BLOCK is no prohibiting mode and keeps the
//! playing team as the re-roll team (`mechanic/bb2025/roll_mechanic.rs` `re_roll_home_team`,
//! the test `no_pro_but_team_re_rolls_in_a_dump_off_pass_block`), and `eligible_for_pro` reads
//! the negative-trait table ([`NEGATIVE_TRAITS`]). [`Offer::Unknown`] is no longer produced; the
//! callers' arms for it are removable.
//!
//! # The use
//!
//! The team re-roll ([`use_team`], source "Team ReRoll" = TRR alone, `use_team_re_rolls`):
//!
//! 1. not available (the terms of 2 above, and a source to spend: the Leader re-roll, a regular
//!    re-roll, or a drive bonus re-roll): `false`, nothing changes, no die;
//! 2. the turn data: `rerolls - 1`; the spent source is the Leader when available (the leader
//!    state becomes USED), else a regular re-roll when the bank holds one beyond the drive
//!    bonus re-rolls, else the first drive bonus source with re-rolls left (Brilliant Coaching,
//!    Pump up the Crowd, Star of the Show; its counter - 1). No Team Captain roll (the switch);
//! 3. the Loner roll, only for a player who has to roll to use a team re-roll: one d6, success
//!    on the skill's value or more (a 1 always fails, a 6 always succeeds). The re-roll is spent
//!    either way.
//!
//! A skill re-roll ([`use_skill`], `use_pro_or_skill_re_roll`, the skill branch): no die. A
//! skill whose usage is tracked outside the activation is marked used in the activation's set
//! and in the player's own; it succeeds when the player's own set did not hold it yet. A skill
//! of regular usage is not marked and always succeeds.
//!
//! A named source (`UseNamedReRoll`, `UseSkillReRoll`: [`named`]) wins over the step's: the
//! first use of the command spends it, whichever of the uses the step calls. The mascot and the
//! compositions with Pro are used only that way.
//!
//! # The payload convention (`AbstractStepWithReRoll`)
//!
//! A re-rolling step keeps `reRolledAction` and `reRollSource` in eight bits of one payload
//! word: the action in the low five ([`action`], 0 = none), the source in the next three
//! ([`source`], 0 = none). The step's `FIELDS` name them with [`action_field`] and
//! [`source_field`]; every other field of that word is a packed field too.
//! `playerIdSingleUseReRoll` is never set by a bb2025 step (Lord of Chaos's single-use re-roll
//! is a bb2016 / bb2020 branch of `use_reroll`) and stays in the step's `UNSET`.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{LeaderState, SkillId, TurnMode};
use crate::props::{prop, skill_props, Prop, SKILLS_USAGE_REGULAR};
use crate::state::{ind, td, Position, SkillSet, TurnData};
use crate::steps::{Field, FieldKind};

/// Bits of a payload word the two fields take together.
pub const BITS: u8 = 8;
/// The action takes the low five bits, the source the three above them.
const ACTION_BITS: u8 = 5;
const SOURCE_BITS: u8 = 3;
const MASK: i16 = 0x1f;
const SOURCE_MASK: i16 = 0x7;

/// `reRolledAction` values: the index in [`ACTION_NAMES`] + 1.
pub mod action {
    pub const NONE: i16 = 0;
    pub const DODGE: i16 = 1;
    /// The engine's "GFI".
    pub const RUSH: i16 = 2;
    pub const BONE_HEAD: i16 = 3;
    pub const REALLY_STUPID: i16 = 4;
    pub const TAKE_ROOT: i16 = 5;
    pub const UNCHANNELLED_FURY: i16 = 6;
    pub const ANIMAL_SAVAGERY: i16 = 7;
    pub const PICK_UP: i16 = 8;
    pub const STAND_UP: i16 = 9;
    pub const JUMP_UP: i16 = 10;
    pub const BLOCK: i16 = 11;
    /// The engine's "THROW_TEAM_MATE". The Ballista registers a source for it, which
    /// [`skill_for`] does not name: the step that re-rolls it turns such a thrower away.
    pub const THROW_TEAM_MATE: i16 = 12;
    /// The engine's "RIGHT_STUFF": the landing roll of a thrown player, who is not the acting
    /// player. Swoop registers a source for it, which [`skill_for`] does not name: the step
    /// turns such a player away.
    pub const RIGHT_STUFF: i16 = 13;
    /// The engine's "CATCH": the catch roll of the player under the ball, who need not be the
    /// acting player. Catch registers a source for it, which [`skill_for`] does not name: the
    /// step that re-rolls it turns such a catcher away.
    pub const CATCH: i16 = 14;
    /// The engine's "PASS": the pass roll of the thrower. Pass and The Ballista register a
    /// source for it, which [`skill_for`] does not name: the pass step asks
    /// [`unused_pass_skill`](super::unused_pass_skill) and [`offer_with`](super::offer_with).
    pub const PASS: i16 = 15;
    /// The engine's "ALWAYS_HUNGRY": the thrower's roll not to eat the team-mate. No skill
    /// registers a source for it.
    pub const ALWAYS_HUNGRY: i16 = 16;
    /// The engine's "ESCAPE": the roll of the team-mate to get away, who is not the acting
    /// player. No skill registers a source for it.
    pub const ESCAPE: i16 = 17;
    /// The engine's "BLOOD_LUST". No skill registers a source for it.
    pub const BLOOD_LUST: i16 = 18;
    /// The engine's "FOUL_APPEARANCE". No skill registers a source for it.
    pub const FOUL_APPEARANCE: i16 = 19;
    /// The engine's "Getting Even" (`StepGettingEven` spells the action with Java's name): the
    /// roll of a seriously injured player, who is not the acting player. No skill registers a
    /// source for it.
    pub const GETTING_EVEN: i16 = 20;
    /// The engine's "ANIMOSITY": the roll of the thrower (the acting player, or the defender
    /// of a Dump-Off). No skill registers a source for it.
    pub const ANIMOSITY: i16 = 21;
    /// The engine's "PROJECTILE_VOMIT": the vomit roll of the acting player. No skill registers
    /// a source for it.
    pub const PROJECTILE_VOMIT: i16 = 22;
    /// The engine's "HYPNOTIC_GAZE": the gaze roll of the acting player. Mesmerising Dance
    /// registers a source for it ([`skill_for`](super::skill_for)).
    pub const HYPNOTIC_GAZE: i16 = 23;
    /// The engine's "BREATHE_FIRE": the fire roll of the acting player. No skill registers a
    /// source for it.
    pub const BREATHE_FIRE: i16 = 24;
    /// The engine's "JUMP": the jump roll of the acting player. Bounding Leap registers a
    /// source for it, which [`skill_for`](super::skill_for) does not name: the jump step
    /// ignores it in the offer (`re_roll_skills_to_ignore`) and turns a declared one away.
    pub const JUMP: i16 = 25;
    /// The engine's "KICK_TEAM_MATE": the kick of a team-mate (`StepThrowTeamMate` with
    /// `kicked`). No skill [`skill_for`](super::skill_for) names registers a source for it; the
    /// step turns a thrower with The Ballista away.
    pub const KICK_TEAM_MATE: i16 = 26;
    /// The engine's "CHAINSAW": the chainsaw roll of the acting player (`StepBlockChainsaw`,
    /// `StepFoulChainsaw`). No skill registers a source for it.
    pub const CHAINSAW: i16 = 27;
    /// The engine's "PUNT_DIRECTION": the direction roll of the punter (`StepPuntDirection`).
    /// Kick registers a source for it ([`skill_for`](super::skill_for)).
    pub const PUNT_DIRECTION: i16 = 28;
    /// The engine's "PUNT_DISTANCE": the distance roll of the punter (`StepPuntDistance`).
    /// Kick registers a source for it ([`skill_for`](super::skill_for)).
    pub const PUNT_DISTANCE: i16 = 29;
    /// The engine's "INTERCEPTION": the interception roll (`StepIntercept`), whose player is
    /// never the acting player. No skill registers a source for it.
    pub const INTERCEPTION: i16 = 30;
    /// The engine's "CHOMP": the chomp roll of the acting player (`StepChomp`). No skill
    /// registers a source for it. (The last code of the five bits.)
    pub const CHOMP: i16 = 31;
}

/// The JSON names (`re_rolled_actions::java_name`) of the [`action`] values, in their order.
pub const ACTION_NAMES: &[&str] = &[
    "Dodge",
    "Rush",
    "Bone Head",
    "Really Stupid",
    "Take Root",
    "com.fumbbl.ffb.skill.mixed.UnchannelledFury",
    "com.fumbbl.ffb.skill.mixed.AnimalSavagery",
    "Pick Up",
    "standUp",
    "com.fumbbl.ffb.skill.common.JumpUp",
    "Block",
    "Throw Team-Mate",
    "Right Stuff",
    "Catch",
    "com.fumbbl.ffb.skill.common.Pass",
    "Always Hungry",
    "Escape",
    "Bloodlust",
    "com.fumbbl.ffb.skill.common.FoulAppearance",
    "Getting Even",
    "Animosity",
    "Projectile Vomit",
    "Hypnotic Gaze",
    "Breathe Fire",
    "Jump",
    "Kick Team-Mate",
    "Chainsaw",
    "Punt Direction",
    "Punt Distance",
    "Interception",
    "Chomp",
];

/// `reRollSource` values: the index in [`SOURCE_NAMES`] + 1.
pub mod source {
    pub const NONE: i16 = 0;
    /// The engine's "TRR".
    pub const TEAM: i16 = 1;
    pub const DODGE: i16 = 2;
    pub const SURE_FEET: i16 = 3;
    pub const SURE_HANDS: i16 = 4;
    /// The Pass skill, as the StepPass command hook of the skill records it.
    pub const PASS: i16 = 5;
    /// The Ballista, as its StepPass command hook records it.
    pub const THE_BALLISTA: i16 = 6;
    /// Mesmerising Dance, as the StepHypnoticGaze command hook records it (the last code of
    /// the three bits).
    pub const MESMERISING_DANCE: i16 = 7;
}

/// The JSON names (`re_roll_sources::java_name`) of the [`source`] values, in their order.
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Dodge", "Sure Feet", "Sure Hands", "Pass", "The Ballista", "Mesmerising Dance"];

/// The `reRolledAction` field of a step that keeps its re-roll state at `shift` of word `at`.
pub const fn action_field(at: usize, shift: u8) -> Field {
    Field::new("reRolledAction", at, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(shift, ACTION_BITS)
}

/// The `reRollSource` field of a step that keeps its re-roll state at `shift` of word `at`.
pub const fn source_field(at: usize, shift: u8) -> Field {
    Field::new("reRollSource", at, FieldKind::Names(SOURCE_NAMES), 0).plus_one().packed(shift + ACTION_BITS, SOURCE_BITS)
}

/// The `reRollSource` field of a step whose sources are its own list `names` (index + 1, the
/// first of them "Team ReRoll" so that [`source::TEAM`] stays 1), in the same three bits: for a
/// step whose skill sources [`SOURCE_NAMES`] does not name (`StepBlockRoll`: Brawler, Pro).
pub const fn source_field_named(at: usize, shift: u8, names: &'static [&'static str]) -> Field {
    Field::new("reRollSource", at, FieldKind::Names(names), 0).plus_one().packed(shift + ACTION_BITS, SOURCE_BITS)
}

/// The re-rolled action of a payload word ([`action`]).
#[inline]
pub const fn action_of(w: i16, shift: u8) -> i16 {
    (w >> shift) & MASK
}

/// The re-roll source of a payload word ([`source`]).
#[inline]
pub const fn source_of(w: i16, shift: u8) -> i16 {
    (w >> (shift + ACTION_BITS)) & SOURCE_MASK
}

#[inline]
pub fn set_action(w: &mut i16, shift: u8, v: i16) {
    *w = (*w & !(MASK << shift)) | ((v & MASK) << shift);
}

#[inline]
pub fn set_source(w: &mut i16, shift: u8, v: i16) {
    let at = shift + ACTION_BITS;
    *w = (*w & !(SOURCE_MASK << at)) | ((v & SOURCE_MASK) << at);
}

/// `SkillId::reroll_sources_for(Rules::Bb2025)` for the actions above: the one skill that
/// registers a re-roll source for the action.
pub const fn skill_for(a: i16) -> Option<SkillId> {
    match a {
        action::DODGE => Some(SkillId::Dodge),
        action::RUSH => Some(SkillId::SureFeet),
        action::PICK_UP => Some(SkillId::SureHands),
        // (The bb2020 Mesmerizing Dance registers HYPNOTIC_GAZE too; the gaze step turns a
        // player with it away.)
        action::HYPNOTIC_GAZE => Some(SkillId::MesmerisingDance),
        // Kick (skill_id.rs: `PUNT_DIRECTION`, `PUNT_DISTANCE`).
        action::PUNT_DIRECTION | action::PUNT_DISTANCE => Some(SkillId::Kick),
        _ => None,
    }
}

/// The [`source`] value of a skill re-roll.
pub const fn source_of_skill(s: SkillId) -> i16 {
    match s {
        SkillId::Dodge => source::DODGE,
        SkillId::SureFeet => source::SURE_FEET,
        SkillId::SureHands => source::SURE_HANDS,
        SkillId::Pass => source::PASS,
        SkillId::TheBallista => source::THE_BALLISTA,
        SkillId::MesmerisingDance => source::MESMERISING_DANCE,
        _ => source::NONE,
    }
}

/// The skill of a [`source`] value; `None` for the team re-roll and for no source.
pub const fn skill_of_source(s: i16) -> Option<SkillId> {
    match s {
        source::DODGE => Some(SkillId::Dodge),
        source::SURE_FEET => Some(SkillId::SureFeet),
        source::SURE_HANDS => Some(SkillId::SureHands),
        source::PASS => Some(SkillId::Pass),
        source::THE_BALLISTA => Some(SkillId::TheBallista),
        source::MESMERISING_DANCE => Some(SkillId::MesmerisingDance),
        _ => None,
    }
}

/// `DiceInterpreter::is_skill_roll_successful`.
#[inline]
pub const fn skill_roll_successful(roll: i32, minimum: i32) -> bool {
    roll == 6 || (roll != 1 && roll >= minimum)
}

/// `UtilCards.getUnusedRerollSource(actingPlayer, action)` (`get_unused_reroll_source_ignoring`
/// with no skill ignored, no turn-mode guard): the acting player's skill that re-rolls the
/// action, unused in the activation's set and in the player's own.
pub fn unused_action_skill(pos: &Position, a: i16) -> Option<SkillId> {
    let slot = pos.acting.slot;
    let skill = skill_for(a)?;
    if slot == NO_SLOT {
        return None;
    }
    let p = &pos.players[slot as usize];
    (p.has_skill(skill) && !pos.used[slot as usize].has(skill) && !pos.acting.used_skills.has(skill)).then_some(skill)
}

/// `player.all_skill_ids().filter(unused by the player's own set).find(has the property)`: is
/// there one.
pub fn has_unused_skill_with(pos: &Position, slot: Slot, property: Prop) -> bool {
    let (p, used) = (&pos.players[slot as usize], &pos.used[slot as usize]);
    // The player's properties hold those of every skill he has (`PlayerData::refresh`): without
    // the property among them no skill has it.
    if !p.has_prop(property) {
        return false;
    }
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        if p.has_skill(s) && !used.has(s) && skill_props(s).has(property) {
            return true;
        }
        i += 1;
    }
    false
}

/// The dialog skill `find_re_roll_options` adds for `slot` (`ask_for_re_roll_modifier_choice_for`
/// with no other skill): his first skill with `canRerollSingleDieOncePerPeriod` not in his own
/// used set. Never `Err` (m37): the two skills with the property, Halfling Luck and Thinking
/// Man's Troll, belong to different star players, so no player holds both (debug-asserted; a
/// release build takes the first in skill order). The `Result` is kept for the callers.
pub fn unused_single_die_skill(pos: &Position, slot: Slot) -> Result<Option<SkillId>, ()> {
    let (p, used) = (&pos.players[slot as usize], &pos.used[slot as usize]);
    if !p.has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
        return Ok(None);
    }
    let mut found = None;
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        i += 1;
        if p.has_skill(s) && !used.has(s) && skill_props(s).has(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
            debug_assert!(found.is_none(), "two unused single-die re-roll skills on one player");
            if found.is_none() {
                found = Some(s);
            }
        }
    }
    Ok(found)
}

/// `Skill::isNegativeTrait` of the bb2025 skills (`skill_id.rs` `is_negative_trait_in`): the
/// used skills `has_acted_ignoring_negative_traits` does not count.
pub const NEGATIVE_TRAITS: SkillSet = {
    let mut s = SkillSet::EMPTY;
    let list = [
        SkillId::BoneHead,
        SkillId::ReallyStupid,
        SkillId::AnimalSavagery,
        SkillId::BloodLust,
        SkillId::TakeRoot,
        SkillId::UnchannelledFury,
        SkillId::SquigRage,
    ];
    let mut i = 0;
    while i < list.len() {
        let id = list[i] as usize;
        s.0[id >> 6] |= 1 << (id & 63);
        i += 1;
    }
    s
};

/// `ActingPlayer::has_acted_ignoring_negative_traits` (FORGONE_COUNTS_AS_ACTED on): moved,
/// fouled, blocked, passed, forgone, or a used skill of the activation that is no negative trait.
pub fn has_acted_ignoring_negative_traits(pos: &Position) -> bool {
    use crate::state::ap;
    const ACTED: u32 = ap::HAS_MOVED | ap::HAS_FOULED | ap::HAS_BLOCKED | ap::HAS_PASSED | ap::FORGONE;
    if pos.acting.flags & ACTED != 0 {
        return true;
    }
    let u = &pos.acting.used_skills.0;
    let n = &NEGATIVE_TRAITS.0;
    (u[0] & !n[0]) | (u[1] & !n[1]) | (u[2] & !n[2]) | (u[3] & !n[3]) != 0
}

/// What `re_roll_offer` answers for a failed roll of the acting player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Offer {
    /// No prompt: the roll stands.
    None,
    /// The re-roll prompt is raised.
    Asked,
    /// Never produced since m37 (every offer is decided); kept until the callers drop their
    /// arms for it.
    Unknown,
}

/// `modesProhibitingReRolls` of the bb2025 `RollMechanic` with PASS_BLOCK allowed (the switch).
/// DUMP_OFF_PASS_BLOCK is not among them (`no_pro_but_team_re_rolls_in_a_dump_off_pass_block`).
const fn mode_allows_team_re_roll(m: TurnMode) -> bool {
    !matches!(m, TurnMode::Kickoff | TurnMode::DumpOff | TurnMode::QuickSnap | TurnMode::BetweenTurns)
}

/// bb2025 `RollMechanic.isHomeTeamActive` (PASS_BLOCK_TEAM_RE_ROLL): the re-roll team is the
/// home team. During PASS_BLOCK it is the thrower's team, the one that does not play. During
/// DUMP_OFF_PASS_BLOCK it is the playing team: the pass blockers, of the team whose turn it is
/// (`step_pass_block.rs` does not switch `home_playing` for it).
const fn re_roll_home(pos: &Position) -> bool {
    pos.g.home_playing != matches!(pos.g.turn_mode, TurnMode::PassBlock)
}

/// `re_roll_team(game).has_player`: `slot` is on the re-roll team.
const fn on_re_roll_team(pos: &Position, slot: Slot) -> bool {
    is_home_slot(slot) == re_roll_home(pos)
}

/// The index into `Position::turn` of `findReRollTurnData`, the re-roll team's turn data.
const fn re_roll_turn_at(pos: &Position) -> usize {
    !re_roll_home(pos) as usize
}

/// bb2025 `RollMechanic.findReRollTeam` (PASS_BLOCK_TEAM_RE_ROLL): during PASS_BLOCK the playing
/// team is the pass-blocking one but the re-roll team is the thrower's, so a player of the
/// playing team is not on the re-roll team: no team re-roll and no mascot for him.
fn pass_blocker(pos: &Position, slot: Slot) -> bool {
    pos.g.turn_mode == TurnMode::PassBlock && pos.is_active_team(slot)
}

/// The four bomb-mode terms of `RollMechanic::is_team_re_roll_available_amount`: during a bomb
/// only a player of the bomb's team (the home team in BOMB_HOME and BOMB_HOME_BLITZ) has the
/// team re-roll, even when an opponent caught the bomb and throws it on.
fn bomb_side_ok(pos: &Position, slot: Slot) -> bool {
    match pos.g.turn_mode {
        TurnMode::BombHome | TurnMode::BombHomeBlitz => is_home_slot(slot),
        TurnMode::BombAway | TurnMode::BombAwayBlitz => !is_home_slot(slot),
        _ => true,
    }
}

/// `RollMechanic::is_team_re_roll_available_amount` for `slot`, a player of the playing team
/// (or, during PASS_BLOCK, of the thrower's team), with `amount` and the re-roll team's turn
/// data.
fn team_re_roll_open(pos: &Position, slot: Slot, turn: &TurnData, amount: i32) -> bool {
    !turn.flag(td::REROLL_USED) && amount > 0 && mode_allows_team_re_roll(pos.g.turn_mode) && bomb_side_ok(pos, slot) && !pass_blocker(pos, slot)
}

/// `re_roll_offer` (through `ask_for_reroll_if_available` or `ask_for_re_roll_modifier_choice`
/// with no modifier option) for a failed roll of the acting player on action `a`. `canceled`:
/// the action's skill is skipped (the dodge re-roll cancelled by an opponent's Tackle).
pub fn offer(pos: &Position, a: i16, canceled: bool) -> Offer {
    offer_with(pos, !canceled && unused_action_skill(pos, a).is_some())
}

/// The acting player's unused skill that re-rolls a pass (`get_unused_reroll_source_ignoring`
/// for "PASS"): Pass or The Ballista, unused in the activation's set and in the player's own.
pub fn unused_pass_skill(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return false;
    }
    let p = &pos.players[slot as usize];
    let unused = |s: SkillId| p.has_skill(s) && !pos.used[slot as usize].has(s) && !pos.acting.used_skills.has(s);
    unused(SkillId::Pass) || unused(SkillId::TheBallista)
}

/// [`offer`] with the answer to its first term given: `action_skill`, whether the acting
/// player has an unused skill that re-rolls the action.
pub fn offer_with(pos: &Position, action_skill: bool) -> Offer {
    offer_core(pos, action_skill, true)
}

/// [`offer`] for a passive re-roll action (`is_passive_re_roll_action`: SWOOP_DISTANCE,
/// SWOOP_DIRECTION), for which `pro_offer` lists no Pro.
pub fn offer_passive(pos: &Position) -> Offer {
    offer_core(pos, unused_action_skill(pos, action::NONE).is_some(), false)
}

fn offer_core(pos: &Position, action_skill: bool, pro: bool) -> Offer {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        // `re_roll_offer(player_id = None)`: no skill, no mascot, no Pro; the membership and
        // bomb terms hold for no player, so the team re-roll alone decides.
        let turn = &pos.turn[re_roll_turn_at(pos)];
        let open = !turn.flag(td::REROLL_USED) && turn.rerolls > 0 && mode_allows_team_re_roll(pos.g.turn_mode);
        return if open { Offer::Asked } else { Offer::None };
    }
    if action_skill {
        return Offer::Asked;
    }
    if has_unused_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
        return Offer::Asked;
    }
    // A player who is not on the playing team (the thrower a pass block window handed the
    // action to, once the window has closed) is on neither the acting nor, outside the
    // undecided modes and PASS_BLOCK, the re-roll team: no team re-roll, mascot or Pro
    // (`re_roll_offer`).
    if !pos.is_active_team(slot) && !on_re_roll_team(pos, slot) {
        return Offer::None;
    }
    let turn = &pos.turn[re_roll_turn_at(pos)];
    if team_re_roll_open(pos, slot, turn, turn.rerolls as i32) {
        return Offer::Asked;
    }
    if turn.inducements & ind::MASCOT != 0 && team_re_roll_open(pos, slot, turn, 1) {
        return Offer::Asked;
    }
    if !pro {
        return Offer::None;
    }
    // `pro_offer`: Pro alone raises the offer (recorded as the team re-roll).
    if pro_available(pos, slot) == Some(true) {
        Offer::Asked
    } else {
        Offer::None
    }
}

/// `RollMechanic::is_pro_re_roll_available` (bb2025) for `slot`: Pro (the property), unused
/// this turn, not during DUMP_OFF_PASS_BLOCK, and `eligible_for_pro`: the acting player, not
/// prone or stunned, in REGULAR, BLITZ, BOMB_HOME or BOMB_AWAY (in a bomb turn only the original
/// bombardier), and either not standing up or acted
/// ([`has_acted_ignoring_negative_traits`]). Always `Some` since m37 (the `Option` is kept for
/// the callers; their `None` arms are removable). A player off the pitch reads the default state
/// (`unwrap_or_default`), as the engine does.
pub fn pro_available(pos: &Position, slot: Slot) -> Option<bool> {
    if slot == NO_SLOT || !pos.players[slot as usize].has_prop(prop::CAN_REROLL_ONCE_PER_TURN) {
        return Some(false);
    }
    let state = pos.board.state(slot).unwrap_or(crate::pstate::PState(0));
    let mode = pos.g.turn_mode;
    if state.has_used_pro()
        || mode == TurnMode::DumpOffPassBlock
        || pos.acting.slot != slot
        || state.is_prone_or_stunned()
        || !matches!(mode, TurnMode::Regular | TurnMode::Blitz | TurnMode::BombHome | TurnMode::BombAway)
        || (crate::injury::is_bomb_turn(mode) && pos.g.original_bombardier != slot)
    {
        return Some(false);
    }
    use crate::state::ap;
    Some(!pos.acting.flag(ap::STANDING_UP) || has_acted_ignoring_negative_traits(pos))
}

/// The team re-roll of `re_roll_offer` / `is_team_re_roll_available` for no player
/// (`player_id = None`): the membership and bomb terms hold, the rest is the re-roll team's turn
/// data and the turn mode. The fast steps always name a player; this is the natural answer
/// should one not.
fn no_player_open(pos: &Position, amount: fn(&TurnData) -> i32) -> bool {
    let turn = &pos.turn[re_roll_turn_at(pos)];
    !turn.flag(td::REROLL_USED) && amount(turn) > 0 && mode_allows_team_re_roll(pos.g.turn_mode)
}

/// The team half of `ask_for_re_roll_modifier_choice_for` (`find_team_re_roll_properties`) for
/// a failed roll of `slot`, who need not be the acting player: is a team re-roll or the Team
/// Mascot listed. The caller rules out what the player's own skills add (a skill that re-rolls
/// the action, a single-die skill, Pro). A player who is not on the re-roll team has neither
/// (`is_team_re_roll_available_amount`: `re_roll_team(game).has_player`). Never
/// [`Offer::Unknown`] since m37.
pub fn team_offer(pos: &Position, slot: Slot) -> Offer {
    if slot == NO_SLOT {
        return if no_player_open(pos, |t| t.rerolls as i32) { Offer::Asked } else { Offer::None };
    }
    if !pos.is_active_team(slot) && !on_re_roll_team(pos, slot) {
        return Offer::None;
    }
    let turn = &pos.turn[re_roll_turn_at(pos)];
    if team_re_roll_open(pos, slot, turn, turn.rerolls as i32) || (turn.inducements & ind::MASCOT != 0 && team_re_roll_open(pos, slot, turn, 1)) {
        Offer::Asked
    } else {
        Offer::None
    }
}

/// bb2025 `RollMechanic::is_mascot_available` for `slot`: the re-roll team's Team Mascot with a
/// use left and the team re-roll terms with an amount of 1 (for a player of the re-roll team).
pub fn mascot_available(pos: &Position, slot: Slot) -> bool {
    if slot == NO_SLOT || (!pos.is_active_team(slot) && !on_re_roll_team(pos, slot)) {
        return false;
    }
    let turn = &pos.turn[re_roll_turn_at(pos)];
    turn.inducements & ind::MASCOT != 0 && team_re_roll_open(pos, slot, turn, 1)
}

/// `UtilServerReRoll::is_team_re_roll_available` for `slot` (the team re-rolls, no mascot).
/// Always `Some` since m37 (the `Option` is kept for the callers; their `None` arms are
/// removable).
pub fn team_available(pos: &Position, slot: Slot) -> Option<bool> {
    if slot == NO_SLOT {
        return Some(no_player_open(pos, |t| t.rerolls as i32));
    }
    // `re_roll_team(game).has_player` (during PASS_BLOCK the thrower's team; a pass blocker is
    // turned away by `team_re_roll_open`).
    if !pos.is_active_team(slot) && !on_re_roll_team(pos, slot) {
        return Some(false);
    }
    let turn = &pos.turn[re_roll_turn_at(pos)];
    Some(team_re_roll_open(pos, slot, turn, turn.rerolls as i32))
}

/// `UtilServerReRoll::is_single_use_re_roll_available` for `slot` (the single-use re-rolls of
/// the turn data, by the same rules as the team re-roll). Always `Some`, as [`team_available`].
pub fn single_use_available(pos: &Position, slot: Slot) -> Option<bool> {
    if slot == NO_SLOT {
        return Some(no_player_open(pos, |t| t.single_use_rerolls as i32));
    }
    if !pos.is_active_team(slot) && !on_re_roll_team(pos, slot) {
        return Some(false);
    }
    let turn = &pos.turn[re_roll_turn_at(pos)];
    Some(team_re_roll_open(pos, slot, turn, turn.single_use_rerolls as i32))
}

/// [`team_offer`] for a player of either team (the same answer since m37: [`team_offer`] turns a
/// player who is not on the re-roll team away itself).
pub fn team_offer_any(pos: &Position, slot: Slot) -> Offer {
    team_offer(pos, slot)
}

/// `ask_for_re_roll_modifier_choice_for(game, slot, .., re_roll_skill = None, options = [],
/// re_roll_allowed = true)` for a failed roll of `slot`, who is not the acting player and has no
/// skill that re-rolls the action (`find_player_reroll_source` none; the caller rules that out,
/// and Pro is the acting player's only): the dialog's skill is his unused single-die skill
/// (`find_re_roll_options`); one usable every turn leaves none of the team properties; else the
/// team re-roll and the mascot of [`team_offer_any`]. A bare accept uses the team re-roll when
/// one is listed, else the skill.
pub fn other_choice(pos: &Position, slot: Slot) -> Choice {
    let single = match unused_single_die_skill(pos, slot) {
        Ok(s) => s,
        Err(()) => None,
    };
    if let Some(s) = single {
        if crate::state::SkillSet(crate::props::SKILLS_USABLE_EVERY_TURN).has(s) {
            return Choice::Asked(Bare::Skill(s));
        }
    }
    match team_offer_any(pos, slot) {
        Offer::None => match single {
            Some(s) => Choice::Asked(Bare::Skill(s)),
            None => Choice::None,
        },
        _ => Choice::Asked(Bare::Team),
    }
}

/// `ask_for_reroll_if_available_for(slot, action)` for a failed roll of `slot`, who need not be
/// the acting player, for an action no skill re-rolls (Trap Door, Tentacles): the step records
/// the source "TRR" when this is [`Offer::Asked`].
///
/// This is the engine's `re_roll_offer` path, not the modifier-choice dialog of
/// [`other_choice`]: a usable-every-turn single-die skill does not drop the team properties here,
/// so it stays a separate function.
///
/// 1. an unused single-die skill of `slot` (his own used set, as `re_roll_offer` reads it):
///    [`Offer::Asked`]. bb2025 raises `ReRollOffer { source: "TRR", re_roll_skill: the skill,
///    team_re_roll_option: true }` whatever the team re-roll and the turn mode (the skill branch
///    comes before both). The step records "TRR"; the answers need no more: an accept that
///    names the skill (`UseSkillReRoll`) spends it in [`use_team`] (the command's source first),
///    a bare accept is the team re-roll as with any "TRR" (m33, forced3 seed 48138: Puggy
///    Baconbreath's Halfling Luck on a trap door);
/// 2. the team re-roll or the Team Mascot, listed for a player of the re-roll team only
///    ([`team_offer_any`]). The mascot raises the offer as the team re-roll does, recorded
///    "TRR": an accept that names the mascot spends it in [`use_team`] (the command's source
///    first); a bare accept with no team re-roll left finds none and the roll stands;
/// 3. Pro, listed for the acting player only ([`pro_available`]).
pub fn other_offer(pos: &Position, slot: Slot) -> Offer {
    if slot == NO_SLOT {
        return team_offer(pos, slot);
    }
    if has_unused_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
        return Offer::Asked;
    }
    let pro = pos.is_active_team(slot) && pos.acting.slot == slot && pro_available(pos, slot) == Some(true);
    match team_offer_any(pos, slot) {
        Offer::None if !pro => Offer::None,
        _ => Offer::Asked,
    }
}

/// What a bare accept (`UseReRoll { true }` with no named source) of a [`choice`] prompt uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bare {
    /// The prompt lists a team re-roll, the mascot or Pro: the team re-roll.
    Team,
    /// It lists none of them: the offered re-roll skill. From [`choice`] a skill
    /// [`source_of_skill`] holds; from [`other_choice`] the player's single-die skill (the steps
    /// name it through [`named::skill`]).
    Skill(SkillId),
    /// From [`choice`]: it lists none of them and the offered skill is one [`source_of_skill`]
    /// does not hold, the single-die skills (Halfling Luck, Thinking Man's Troll): the engine
    /// spends that skill (`ReRollSource::new(skill)`); a step names it through [`named::skill`].
    SingleDie(SkillId),
    /// Never produced since m37; kept until the callers drop their arms for it.
    Unknown,
}

/// What `ask_for_re_roll_modifier_choice` answers with no modifier option and the re-roll
/// allowed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    /// No prompt.
    None,
    /// The prompt is raised.
    Asked(Bare),
    /// Since m37 only for an acting player off the playing team, which play never makes
    /// ([`choice`]).
    Unknown,
}

/// `SkillUsageType::is_usable_every_turn` (REGULAR or ONCE_PER_TURN) of a skill
/// (`SKILLS_USABLE_EVERY_TURN`): Dodge and Sure Feet are ONCE_PER_TURN, Sure Hands is REGULAR.
fn usable_every_turn(s: SkillId) -> bool {
    SkillSet(crate::props::SKILLS_USABLE_EVERY_TURN).has(s)
}

/// `ask_for_re_roll_modifier_choice(game, action, .., re_roll_skill = None, ignore = the
/// action's skill when canceled, options = [], re_roll_allowed = true)` for a failed roll of
/// the acting player (the dialog of the bb2025 dodge and pick-up;
/// `util_server_re_roll.rs` `ask_for_re_roll_modifier_choice_for` and `re_roll_properties`):
///
/// 1. the dialog's skill: the acting player's unused skill for the action (no turn-mode guard;
///    skipped when `canceled`), else his unused single-die skill (his own used set);
/// 2. the re-roll properties: the team ones of [`team_offer`] (the mascot, the team re-roll; the
///    drive bonus, Leader and Loner properties are no actual re-roll) and Pro
///    ([`pro_available`]); a dialog skill that is usable every turn leaves Pro alone of them;
/// 3. the prompt is raised with a dialog skill or an actual re-roll (TRR, mascot, Pro);
/// 4. a bare accept (`step_move_dodge.rs` `handle_command`): the team re-roll when an actual
///    re-roll is listed (`team_re_roll_option`), else the dialog's skill.
///
/// Every case of play is decided since m37 (DUMP_OFF_PASS_BLOCK, Pro after a stand-up, the
/// single-die skill as the bare accept): [`Bare::Unknown`] is not produced, and
/// [`Choice::Unknown`] only for an acting player off the playing team, which play never makes
/// (class a, see the body).
pub fn choice(pos: &Position, a: i16, canceled: bool) -> Choice {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        // `ask_for_re_roll_modifier_choice` needs the acting player (`player_id.clone()?`).
        return Choice::None;
    }
    if !pos.is_active_team(slot) {
        // Impossible in play: the dodger, the picker and the player standing up act for the
        // playing team (in PASS_BLOCK `home_playing` is the pass blockers', in
        // DUMP_OFF_PASS_BLOCK they are of the team whose turn it is). Not debug-asserted: the
        // fast path's random positions make such a mover, and the fast path leaves an
        // `Unknown` dialog to the machine (`fastpath.rs` `failed_dodge_asks`).
        return Choice::Unknown;
    }
    let action_skill = if canceled { None } else { unused_action_skill(pos, a) };
    let dialog = match action_skill {
        Some(s) => Some(s),
        None => match unused_single_die_skill(pos, slot) {
            Ok(s) => s,
            Err(()) => None,
        },
    };
    let pro = pro_available(pos, slot) == Some(true);
    let team = match dialog {
        Some(s) if usable_every_turn(s) => false,
        _ => team_offer(pos, slot) == Offer::Asked,
    };
    if team || pro {
        return Choice::Asked(Bare::Team);
    }
    match dialog {
        Some(s) if source_of_skill(s) != source::NONE => Choice::Asked(Bare::Skill(s)),
        Some(s) => Choice::Asked(Bare::SingleDie(s)),
        None => Choice::None,
    }
}

/// `is_special_re_roll_source_available` for the first drive bonus source with re-rolls left
/// (`find_drive_bonus_re_roll_source`): 1 Brilliant Coaching, 2 Pump up the Crowd, 3 Star of
/// the Show, 0 none.
fn drive_bonus_source(t: &TurnData) -> u8 {
    if t.rerolls_brilliant_coaching_one_drive > 0 {
        1
    } else if t.rerolls_pump_up_the_crowd_one_drive > 0 {
        2
    } else if t.reroll_show_star_one_drive > 0 {
        3
    } else {
        0
    }
}

/// The source an accept names (`UseNamedReRoll`, `UseSkillReRoll`; the engine's
/// `Game::command_re_roll_source`), held in `Scalars::named_re_roll` while the command runs.
/// The value rides in `a` of `act::USE_RE_ROLL` (0 = a bare accept). The engine's `use_reroll`
/// takes the command's source first, whatever source the step passes it (`chosen.take()`):
/// every use here ([`use_team`], [`use_skill`], [`use_pro`], [`use_source`]) does the same
/// (`take_named`), so the first use of the command spends the named source and every later one
/// the step's own. A name no use took is dropped with the command, as the engine drops it.
///
/// The values (`Action::a` is an `i16`, so they stay below `0x8000`):
///
/// - [`COMPOSED`] `|` [`PRO`] `|` [`MASCOT`] `|` the team part ([`PART_TEAM`],
///   [`PART_DRIVE_BONUS`], 0 none): a source `ReRollSourceComposer.decompose` takes apart
///   ([`COMPOSED_NAMES`]: "Team ReRoll", "Drive Bonus ReRoll", "Team Mascot", "Pro", "Pro TRR",
///   ...). Without Pro it is `use_team_re_rolls`, with Pro `use_pro_re_roll`;
/// - [`SKILL`] `|` the skill id: any other name that is a skill's (the Debug, class or display
///   name, as the skill branch of `use_pro_or_skill_re_roll` matches it; `UseSkillReRoll` names
///   the skill by its Debug name);
/// - [`NO_SOURCE`]: a name that is neither (the skill branch finds no skill: no re-roll, no die).
pub mod named {
    pub const NONE: u16 = 0;
    /// A composed source: the bits below say what it holds.
    pub const COMPOSED: u16 = 0x100;
    /// The team part of a composed source (`team_re_roll_source`).
    pub const PART_MASK: u16 = 0x3;
    /// TEAM_RE_ROLL ("Team ReRoll", Rust's "TRR").
    pub const PART_TEAM: u16 = 1;
    /// DRIVE_BONUS_RE_ROLL ("Drive Bonus ReRoll").
    pub const PART_DRIVE_BONUS: u16 = 2;
    /// The Team Mascot.
    pub const MASCOT: u16 = 1 << 2;
    /// Pro.
    pub const PRO: u16 = 1 << 3;
    /// "Team ReRoll".
    pub const TEAM_RE_ROLL: u16 = COMPOSED | PART_TEAM;
    /// "Drive Bonus ReRoll".
    pub const DRIVE_BONUS: u16 = COMPOSED | PART_DRIVE_BONUS;
    /// "Team Mascot".
    pub const TEAM_MASCOT: u16 = COMPOSED | MASCOT;
    /// "Pro".
    pub const PRO_ALONE: u16 = COMPOSED | PRO;
    /// A skill's name: this bit and the skill id in the low byte.
    pub const SKILL: u16 = 0x200;
    /// A name that is neither composed nor a skill's.
    pub const NO_SOURCE: u16 = 0x400;

    /// The value of a skill source.
    pub const fn skill(s: crate::enums::SkillId) -> u16 {
        SKILL | s as u16
    }

    /// Whether `v` is a value of this list (and not NONE).
    pub const fn valid(v: u16) -> bool {
        match v {
            NO_SOURCE => true,
            _ if v & !0xff == SKILL => (v & 0xff) < crate::enums::SkillId::COUNT as u16,
            // A composed source with something in it (not the team part 3).
            _ if v & !0xf == COMPOSED => v & PART_MASK != 3 && v & 0xf != 0,
            _ => false,
        }
    }
}

/// `ReRollSourceComposer.decompose`'s COMPOSITIONS by name (Rust spells TEAM_RE_ROLL "TRR"
/// too), as [`named`] values.
pub const COMPOSED_NAMES: [(&str, u16); 12] = [
    ("TRR", named::TEAM_RE_ROLL),
    ("Team ReRoll", named::TEAM_RE_ROLL),
    ("Drive Bonus ReRoll", named::DRIVE_BONUS),
    ("Team Mascot", named::TEAM_MASCOT),
    ("Mascot TRR", named::TEAM_MASCOT | named::PART_TEAM),
    ("Mascot Drive Bonus", named::TEAM_MASCOT | named::PART_DRIVE_BONUS),
    ("Pro", named::PRO_ALONE),
    ("Pro TRR", named::PRO_ALONE | named::PART_TEAM),
    ("Pro Drive Bonus", named::PRO_ALONE | named::PART_DRIVE_BONUS),
    ("Pro Mascot", named::PRO_ALONE | named::MASCOT),
    ("Pro Mascot TRR", named::PRO_ALONE | named::MASCOT | named::PART_TEAM),
    ("Pro Mascot Drive Bonus", named::PRO_ALONE | named::MASCOT | named::PART_DRIVE_BONUS),
];

/// `decompose(name)` as a [`named`] value; `None` for a name that is not composed.
pub fn composed_of(name: &str) -> Option<u16> {
    COMPOSED_NAMES.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// The source the command named, taken by the use that asks (`chosen.take()`).
#[inline]
fn take_named(pos: &mut Position) -> u16 {
    std::mem::replace(&mut pos.g.named_re_roll, named::NONE)
}

/// `use_reroll` with the source "TRR" for a roll of `slot` (see the module comment): the
/// composition TEAM_RE_ROLL, or the source the command named. Always `Some` since m37 (the
/// `Option` is kept for the callers; their `None` arms are removable).
pub fn use_team<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot) -> Option<bool> {
    match take_named(pos) {
        named::NONE => team_re_rolls(pos, dice, slot, named::TEAM_RE_ROLL),
        n => use_named(pos, dice, slot, n),
    }
}

/// [`use_team`] for the callers that hold its totality (m37, class a): `true` when the re-roll
/// is spent and works.
#[inline]
pub fn use_team_held<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot) -> bool {
    let used = use_team(pos, dice, slot);
    debug_assert!(used.is_some(), "reroll::use_team is total since m37");
    used == Some(true)
}

/// [`pro_available`] for the callers that hold its totality (m37, class a).
#[inline]
pub fn pro_held(pos: &Position, slot: Slot) -> bool {
    let pro = pro_available(pos, slot);
    debug_assert!(pro.is_some(), "reroll::pro_available is total since m37");
    pro == Some(true)
}

/// `use_reroll` with the source the command named (a [`named`] value, not NONE). A use always
/// names its player (`use_reroll(game, source, player_id)`), and the bridge lets only valid
/// names through (`named::valid`): the other answers are debug-asserted, no re-roll.
fn use_named<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, n: u16) -> Option<bool> {
    debug_assert!(slot != NO_SLOT && named::valid(n), "a re-roll use without a player or with an invalid source");
    if slot == NO_SLOT || !named::valid(n) {
        return Some(false);
    }
    if n & !0xf == named::COMPOSED {
        if n & named::PRO != 0 {
            pro_re_roll(pos, dice, slot, n)
        } else {
            team_re_rolls(pos, dice, slot, n)
        }
    } else if n & !0xff == named::SKILL {
        Some(skill_re_roll(pos, dice, slot, SkillId::from_u8((n & 0xff) as u8)))
    } else {
        Some(false)
    }
}

/// The team re-roll source `find_used_team_re_roll_source_by_selection` picks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spent {
    Leader,
    Regular,
    /// The drive bonus source (1 Brilliant Coaching, 2 Pump up the Crowd, 3 Star of the Show).
    Bonus(u8),
}

/// `find_used_team_re_roll_source_by_selection(td, part)`: DRIVE_BONUS_RE_ROLL → the first
/// drive bonus source; TEAM_RE_ROLL → the Leader, else a regular re-roll (`regular_re_rolls`),
/// else a drive bonus source; no part → none.
fn spent_by_selection(t: &TurnData, part: u16) -> Option<Spent> {
    let bonus = drive_bonus_source(t);
    match part {
        named::PART_DRIVE_BONUS => (bonus != 0).then_some(Spent::Bonus(bonus)),
        named::PART_TEAM => {
            let leader = t.leader_state == LeaderState::Available;
            let regular = t.rerolls as i32
                - t.rerolls_brilliant_coaching_one_drive as i32
                - t.rerolls_pump_up_the_crowd_one_drive as i32
                - t.reroll_show_star_one_drive as i32
                - leader as i32;
            if leader {
                Some(Spent::Leader)
            } else if regular > 0 {
                Some(Spent::Regular)
            } else {
                (bonus != 0).then_some(Spent::Bonus(bonus))
            }
        }
        _ => None,
    }
}

/// `loner_roll` for `slot`: only a player who has to roll to use a team re-roll rolls.
fn loner_roll<D: Dice>(pos: &Position, dice: &mut D, slot: Slot) -> bool {
    let p = &pos.players[slot as usize];
    if !p.has_prop(prop::HAS_TO_ROLL_TO_USE_TEAM_REROLL) {
        return true;
    }
    let roll = dice.d6(RollKind::Other);
    let ok = skill_roll_successful(roll, p.loner as i32);
    // `ReportReRoll(player, "Loner", success, roll)`.
    if D::RECORDS {
        dice.report(crate::report::Rep::ReRoll { slot, source: crate::report::rr_src::LONER, ok, roll: roll as i8 });
    }
    ok
}

/// bb2025 `RollMechanic.MASCOT_MINIMUM_ROLL`.
pub const MASCOT_MINIMUM_ROLL: i32 = 4;

/// `use_team_re_rolls(composition n)` for a roll of `slot` (no Team Captain: the switch):
///
/// 1. what is available, decided first: the team part (the re-roll team has the player, the
///    terms of [`offer`]'s team re-roll, and `find_used_team_re_roll_source_by_selection` finds
///    a source), the mascot (a use left, and the team re-roll terms with an amount of 1);
/// 2. a composition with the mascot, the mascot available: the mascot roll (one d6, 4 or more),
///    and the use is spent either way (`use_mascot`; the held bit is "a use left", and a team
///    holds one mascot use at most: the bridge refuses more); a successful roll → the Loner
///    roll is the answer;
/// 3. no team part available → `false`;
/// 4. the team part: the bank loses one and the spent source its re-roll (or the Leader
///    becomes USED), then the Loner roll.
///
/// Always `Some` since m37 (a use always names its player: debug-asserted, no re-roll).
fn team_re_rolls<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, n: u16) -> Option<bool> {
    debug_assert!(slot != NO_SLOT, "a team re-roll use without a player");
    if slot == NO_SLOT {
        return Some(false);
    }
    let turn_at = re_roll_turn_at(pos);
    let t = pos.turn[turn_at];
    // `is_team_re_roll_available`: the re-roll team (the playing team, or during PASS_BLOCK the
    // thrower's) has the player.
    let active = on_re_roll_team(pos, slot);
    let spent = if active && team_re_roll_open(pos, slot, &t, t.rerolls as i32) {
        spent_by_selection(&t, n & named::PART_MASK)
    } else {
        None
    };
    let mascot_available = active && t.inducements & ind::MASCOT != 0 && team_re_roll_open(pos, slot, &t, 1);
    if n & named::MASCOT != 0 && mascot_available {
        let roll = dice.d6(RollKind::Other);
        pos.turn[turn_at].inducements &= !ind::MASCOT;
        // `use_mascot`: `ReportMascotUsed(team, 4, roll, successful, !successful && team part)`.
        if D::RECORDS {
            let ok = roll >= MASCOT_MINIMUM_ROLL;
            dice.report(crate::report::Rep::MascotUsed { team: turn_at as u8, roll: roll as i8, ok, fallback: !ok && spent.is_some() });
            // (F17.2 W2) The mascot's use in the set.
            crate::report::inducement(dice, turn_at == 0, crate::state::ity::TEAM_MASCOT, crate::report::ind_op::USE, 1, 0);
        }
        if roll >= MASCOT_MINIMUM_ROLL {
            return Some(loner_roll(pos, dice, slot));
        }
    }
    let spent = match spent {
        Some(s) => s,
        None => return Some(false),
    };
    // `update_turn_data_after_re_roll_usage`
    let t = &mut pos.turn[turn_at];
    t.rerolls -= 1;
    match spent {
        Spent::Bonus(1) => t.rerolls_brilliant_coaching_one_drive -= 1,
        Spent::Bonus(2) => t.rerolls_pump_up_the_crowd_one_drive -= 1,
        Spent::Bonus(_) => t.reroll_show_star_one_drive -= 1,
        Spent::Leader => t.leader_state = LeaderState::Used,
        Spent::Regular => {}
    }
    // `ReportReRoll(player, used source, false, 0)`.
    if D::RECORDS {
        use crate::report::rr_src;
        let source = match spent {
            Spent::Bonus(1) => rr_src::BRILLIANT_COACHING,
            Spent::Bonus(2) => rr_src::PUMP_UP_THE_CROWD,
            Spent::Bonus(_) => rr_src::STAR_OF_THE_SHOW,
            Spent::Leader => rr_src::LEADER,
            Spent::Regular => rr_src::TEAM_RE_ROLL,
        };
        dice.report(crate::report::Rep::ReRoll { slot, source, ok: false, roll: 0 });
    }
    Some(loner_roll(pos, dice, slot))
}

/// `use_reroll` with a skill source for a roll of `slot` (`use_pro_or_skill_re_roll`, the
/// skill branch; never Pro), or with the source the command named.
pub fn use_skill<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, skill: SkillId) -> Option<bool> {
    match take_named(pos) {
        named::NONE => Some(skill_re_roll(pos, dice, slot, skill)),
        n => use_named(pos, dice, slot, n),
    }
}

/// The skill branch of `use_pro_or_skill_re_roll` for a roll of `slot`.
fn skill_re_roll<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, skill: SkillId) -> bool {
    if slot == NO_SLOT || !pos.players[slot as usize].has_skill(skill) {
        return false;
    }
    let tracked = SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 0;
    let successful = !tracked || !pos.used[slot as usize].has(skill);
    if tracked {
        if pos.acting.slot == slot {
            pos.acting.used_skills.insert(skill);
        }
        pos.used[slot as usize].insert(skill);
    }
    // `ReportReRoll(player, the skill, successful, 0)`.
    if D::RECORDS {
        dice.report(crate::report::Rep::ReRoll { slot, source: crate::report::rr_src::skill(skill), ok: successful, roll: 0 });
    }
    successful
}

/// `util_server_steps::mark_skill_used`: the activation's set for the acting player, and the
/// player's own set for a skill tracked outside the activation.
pub fn mark_skill_used(pos: &mut Position, slot: Slot, skill: SkillId) {
    if pos.acting.slot == slot {
        pos.acting.used_skills.insert(skill);
    }
    if SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 0 {
        pos.used[slot as usize].insert(skill);
    }
}

/// Whether the skill is tracked outside the activation (`track_outside_activation`: not of
/// REGULAR usage).
#[inline]
pub const fn tracked(skill: SkillId) -> bool {
    SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 0
}

/// `player.skill_id_with_property(property)` for `slot` (`player.rs`: the first of his skills
/// with the property; a temporary property is no skill): `Some(None)` when no skill of his has
/// it, `Some(Some(skill))` for the skill that has it. Always `Some` since m37 (the `Option` is
/// kept for the callers; their `None` arms are removable).
///
/// Several skills of one player with the property would need the order of his skill list,
/// which the skill set does not keep. The properties two bb2025 skills share are those of an
/// edition pair (Pogo / Pogo Stick, Safe Pass / Safe Throw, Then I Started Blastin' / Blastin'
/// Solves Everything), never both on one player: debug-asserted, and a release build takes the
/// first in skill order.
pub fn only_skill_with(pos: &Position, slot: Slot, property: Prop) -> Option<Option<SkillId>> {
    let p = &pos.players[slot as usize];
    if !p.has_prop(property) {
        return Some(None);
    }
    let mut found = None;
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        i += 1;
        if p.has_skill(s) && skill_props(s).has(property) {
            debug_assert!(found.is_none(), "two skills of one player share a property");
            if found.is_none() {
                found = Some(s);
            }
        }
    }
    Some(found)
}

/// bb2025 `RollMechanic.MINIMUM_PRO_ROLL`.
pub const MINIMUM_PRO_ROLL: i32 = 3;

/// `use_reroll` with the source "Pro" (`decompose` → Pro alone → `use_pro_re_roll`) for a roll
/// of `slot`, or with the source the command named. Always `Some` since m37.
pub fn use_pro<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot) -> Option<bool> {
    match take_named(pos) {
        named::NONE => pro_re_roll(pos, dice, slot, named::PRO_ALONE),
        n => use_named(pos, dice, slot, n),
    }
}

/// `use_pro_re_roll(composition n)`: no Pro skill (`canRerollOncePerTurn`) or Pro used this
/// activation → `false`, nothing changes; else the used-Pro bit of his state is set, a tracked
/// Pro is marked used, and the Pro roll is one d6, successful on 3 or more. A failed Pro roll
/// of a composition with a fallback (the mascot or a team part) tries `use_team_re_rolls` with
/// it; when that grants a re-roll, Pro is rolled again and that roll is the answer.
fn pro_re_roll<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, n: u16) -> Option<bool> {
    debug_assert!(slot != NO_SLOT, "a Pro re-roll use without a player");
    if slot == NO_SLOT {
        return Some(false);
    }
    let fallback = n & (named::MASCOT | named::PART_MASK) != 0;
    let Some(Some(skill)) = only_skill_with(pos, slot, prop::CAN_REROLL_ONCE_PER_TURN) else {
        return Some(false);
    };
    // `player_state(..).unwrap_or_default()`.
    let state = pos.board.state(slot).unwrap_or(crate::pstate::PState(0));
    if state.has_used_pro() {
        return Some(false);
    }
    pos.board.set_state(slot, state.change_used_pro(true));
    if tracked(skill) {
        mark_skill_used(pos, slot, skill);
    }
    let mut successful = pro_roll(dice, slot);
    if !successful && fallback && team_re_rolls(pos, dice, slot, n & !named::PRO)? {
        successful = pro_roll(dice, slot);
    }
    Some(successful)
}

/// `pro_roll`: one d6, 3 or more, reported (`ReportReRoll(player, PRO, successful, roll)`).
fn pro_roll<D: Dice>(dice: &mut D, slot: Slot) -> bool {
    let roll = dice.d6(RollKind::Other);
    let ok = skill_roll_successful(roll, MINIMUM_PRO_ROLL);
    if D::RECORDS {
        dice.report(crate::report::Rep::ReRoll { slot, source: crate::report::rr_src::PRO, ok, roll: roll as i8 });
    }
    ok
}

/// `use_reroll` with the source a step holds ([`source`]) for a roll of the acting player, or
/// with the source the command named. Always `Some` since m37 (the `Option` is kept for the
/// callers; their `None` arms are removable).
pub fn use_source<D: Dice>(pos: &mut Position, dice: &mut D, src: i16) -> Option<bool> {
    let slot = pos.acting.slot;
    use_source_of(pos, dice, slot, src)
}

/// [`use_source`] for a roll of `slot` (the Hail Mary's `use_reroll(.., thrower)`). A step
/// calls it only with a source it recorded (`reRollSource != null`; [`answered_of`] turns
/// [`source::NONE`] away first): no source is debug-asserted and re-rolls nothing.
pub fn use_source_of<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, src: i16) -> Option<bool> {
    match src {
        source::TEAM => use_team(pos, dice, slot),
        _ => match skill_of_source(src) {
            Some(skill) => use_skill(pos, dice, slot, skill),
            None => {
                debug_assert!(src == source::NONE, "a source value the field does not hold");
                Some(false)
            }
        },
    }
}

/// Where a step that re-rolls one action with a recorded source stands when it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answered {
    /// No offer was made yet: the first roll.
    First,
    /// The offer was accepted and the source worked: roll again.
    ReRoll,
    /// The offer was declined (no source) or the source did not work: the roll stands failed.
    Failed,
    /// Never produced since m37 ([`use_source_of`] is total); kept until the callers drop their
    /// arms for it.
    Unknown,
}

/// The head of a step whose hook reads
/// `if reRolledAction == action { if reRollSource == null || !useReRoll(..) { fail } }`
/// (the negative traits, the stand-up and jump-up rolls), for the state at `shift` of `w`.
pub fn answered<D: Dice>(pos: &mut Position, dice: &mut D, w: i16, shift: u8, a: i16) -> Answered {
    let slot = pos.acting.slot;
    answered_of(pos, dice, slot, w, shift, a)
}

/// [`answered`] for a roll of `slot`.
pub fn answered_of<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot, w: i16, shift: u8, a: i16) -> Answered {
    if action_of(w, shift) != a {
        return Answered::First;
    }
    let src = source_of(w, shift);
    if src == source::NONE {
        return Answered::Failed;
    }
    match use_source_of(pos, dice, slot, src) {
        Some(true) => Answered::ReRoll,
        Some(false) => Answered::Failed,
        None => Answered::Unknown,
    }
}

/// The tail of such a step after a failed roll:
/// `if reRolledAction == null && askForReRollIfAvailable(action) { reRolledAction = action;
/// reRollSource = TRR; wait }`. [`Offer::Asked`]: the state was recorded, the step waits.
pub fn ask(pos: &Position, w: &mut i16, shift: u8, a: i16) -> Offer {
    if action_of(*w, shift) != action::NONE {
        return Offer::None;
    }
    let o = offer(pos, a, false);
    if o == Offer::Asked {
        set_action(w, shift, a);
        set_source(w, shift, source::TEAM);
    }
    o
}

/// [`ask`], and with [`Offer::Asked`] the re-roll dialog's record for the acting player
/// (`show_re_roll_properties_dialog_full`, under `D::RECORDS`).
#[inline]
pub fn ask_shown<D: crate::dice::Dice>(pos: &Position, dice: &mut D, w: &mut i16, shift: u8, a: i16) -> Offer {
    let o = ask(pos, w, shift, a);
    if D::RECORDS && o == Offer::Asked {
        crate::report::show_re_roll_dialog(dice, pos, pos.acting.slot);
    }
    o
}

/// `handle_command` of such a step: `UseReRoll { false }` clears the source, `UseReRoll
/// { true }` keeps the recorded one. `false`: another command, not handled.
pub fn answer(w: &mut i16, shift: u8, kind: u8) -> bool {
    match kind {
        crate::rules::act::DECLINE_RE_ROLL => set_source(w, shift, source::NONE),
        crate::rules::act::USE_RE_ROLL => {}
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Coord;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_USED_PRO, STANDING};
    use crate::state::SkillSet;

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    const P: Slot = 3;

    fn pos(skills: &[SkillId]) -> Position {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        pos.players[P as usize].set_skills(set);
        pos.acting.slot = P;
        pos
    }

    fn prop_set(p: Prop) -> PropSet {
        let mut s = PropSet::EMPTY;
        s.0[p.0 as usize >> 6] |= 1 << (p.0 as usize & 63);
        s
    }

    /// util_server_re_roll.rs `no_reroll_available_when_no_trr_and_no_skill`,
    /// `trr_available_returns_prompt`, `trr_not_offered_during_kickoff`,
    /// `trr_already_used_returns_none`.
    #[test]
    fn the_team_re_roll_is_offered_while_it_is_open() {
        let mut p = pos(&[]);
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::None);
        p.turn[0].rerolls = 2;
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::Asked);
        for mode in [TurnMode::Kickoff, TurnMode::DumpOff, TurnMode::QuickSnap, TurnMode::BetweenTurns] {
            p.g.turn_mode = mode;
            assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::None, "{mode:?}");
        }
        p.g.turn_mode = TurnMode::Blitz;
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::Asked);
        p.turn[0].set_flag(td::REROLL_USED, true);
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::None);
        // The other team's bank does not count.
        let mut p = pos(&[]);
        p.turn[1].rerolls = 2;
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::None);
    }

    /// `a_mascot_alone_raises_the_re_roll_offer`: no team re-roll left, a mascot with a use.
    #[test]
    fn a_mascot_alone_raises_the_offer() {
        let mut p = pos(&[]);
        p.turn[0].inducements |= ind::MASCOT;
        assert_eq!(offer(&p, action::RUSH, false), Offer::Asked);
        p.turn[0].set_flag(td::REROLL_USED, true);
        assert_eq!(offer(&p, action::RUSH, false), Offer::None);
    }

    /// `an_unused_skill_re_roll_raises_the_dialog_with_an_empty_bank`: the action's skill, and a
    /// single-die skill; used ones do not.
    #[test]
    fn an_unused_skill_raises_the_offer_with_an_empty_bank() {
        let mut p = pos(&[SkillId::Dodge]);
        assert_eq!(offer(&p, action::DODGE, false), Offer::Asked);
        assert_eq!(offer(&p, action::DODGE, true), Offer::None);
        assert_eq!(offer(&p, action::RUSH, false), Offer::None);
        p.acting.used_skills.insert(SkillId::Dodge);
        assert_eq!(offer(&p, action::DODGE, false), Offer::None);
        let mut p = pos(&[SkillId::ThinkingMansTroll]);
        assert!(p.players[P as usize].has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD));
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::Asked);
        p.used[P as usize].insert(SkillId::ThinkingMansTroll);
        assert_eq!(offer(&p, action::BONE_HEAD, false), Offer::None);
    }

    /// `pro_offer` with `is_pro_re_roll_available` and skill_mechanic.rs
    /// `eligible_for_pro_counts_a_used_non_negative_skill_of_a_stood_up_player`: Pro alone raises
    /// the offer; a player who stood up and did nothing is not eligible, nor one whose only
    /// used skill is a negative trait; a used Dodge counts; outside the four turn modes no Pro.
    /// roll_mechanic.rs `no_pro_but_team_re_rolls_in_a_dump_off_pass_block`: DUMP_OFF_PASS_BLOCK
    /// allows the playing team's re-rolls and no Pro.
    #[test]
    fn pro_alone_and_the_special_turn_modes() {
        let mut p = pos(&[]);
        p.players[P as usize].set_temp_props(prop_set(prop::CAN_REROLL_ONCE_PER_TURN));
        assert_eq!(offer(&p, action::RUSH, false), Offer::Asked);
        assert_eq!(choice(&p, action::RUSH, false), Choice::Asked(Bare::Team));
        p.acting.set_flag(crate::state::ap::STANDING_UP, true);
        assert_eq!(offer(&p, action::RUSH, false), Offer::None);
        p.acting.used_skills.insert(SkillId::BoneHead);
        assert_eq!((offer(&p, action::RUSH, false), pro_available(&p, P)), (Offer::None, Some(false)), "a negative trait does not count");
        for s in [SkillId::ReallyStupid, SkillId::AnimalSavagery, SkillId::BloodLust, SkillId::TakeRoot, SkillId::UnchannelledFury, SkillId::SquigRage] {
            p.acting.used_skills.insert(s);
        }
        assert_eq!(offer(&p, action::RUSH, false), Offer::None);
        p.acting.used_skills.insert(SkillId::Dodge);
        assert_eq!((offer(&p, action::RUSH, false), pro_available(&p, P)), (Offer::Asked, Some(true)), "a used Dodge does");
        assert_eq!(choice(&p, action::RUSH, false), Choice::Asked(Bare::Team));
        p.acting.used_skills = crate::state::SkillSet::EMPTY;
        p.acting.set_flag(crate::state::ap::FORGONE, true);
        assert_eq!(offer(&p, action::RUSH, false), Offer::Asked, "FORGONE_COUNTS_AS_ACTED");
        p.acting.set_flag(crate::state::ap::FORGONE, false);
        p.acting.set_flag(crate::state::ap::HAS_MOVED, true);
        assert_eq!(offer(&p, action::RUSH, false), Offer::Asked);
        p.g.turn_mode = TurnMode::Kickoff;
        assert_eq!(offer(&p, action::RUSH, false), Offer::None);
        p.g.turn_mode = TurnMode::Regular;
        // A passive action lists no Pro.
        assert_eq!(offer_passive(&p), Offer::None);
        p.acting.flags = 0;
        p.acting.used_skills = crate::state::SkillSet::EMPTY;
        // Pro used this activation: no offer.
        p.board.set_state(P, PState(STANDING | BIT_ACTIVE | BIT_USED_PRO));
        assert_eq!(offer(&p, action::RUSH, false), Offer::None);
        // A team re-roll raises the prompt before Pro is looked at.
        p.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        p.turn[0].rerolls = 1;
        assert_eq!(offer(&p, action::RUSH, false), Offer::Asked);
        let mut p = pos(&[]);
        p.g.turn_mode = TurnMode::DumpOffPassBlock;
        assert_eq!(offer(&p, action::DODGE, false), Offer::None);
        assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(false));
        p.turn[0].rerolls = 1;
        p.players[P as usize].set_temp_props(prop_set(prop::CAN_REROLL_ONCE_PER_TURN));
        assert_eq!(pro_available(&p, P), Some(false), "no Pro in a dump-off pass block");
        assert_eq!((offer(&p, action::DODGE, false), team_available(&p, P)), (Offer::Asked, Some(true)));
        assert_eq!(choice(&p, action::DODGE, false), Choice::Asked(Bare::Team));
        assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[1].rerolls), (0, 0), "spent from the playing team");
        // An away player (the dump-off thrower) is not on the re-roll team.
        p.turn[0].rerolls = 1;
        let away = crate::board::TEAM_SLOTS as Slot + P;
        assert!(!is_home_slot(away));
        assert_eq!((team_available(&p, away), team_offer(&p, away)), (Some(false), Offer::None));
        // util_server_re_roll.rs `on_re_roll_team` / roll_mechanic.rs `re_roll_home_team`
        // (PASS_BLOCK_TEAM_RE_ROLL): during PASS_BLOCK the re-roll team is the thrower's, so a
        // pass blocker (of the playing team) has no team re-roll and no mascot, offered or used.
        let mut p = pos(&[]);
        p.turn[0].rerolls = 1;
        p.turn[0].inducements |= ind::MASCOT;
        assert_eq!(offer(&p, action::DODGE, false), Offer::Asked);
        p.g.turn_mode = TurnMode::PassBlock;
        assert_eq!(offer(&p, action::DODGE, false), Offer::None);
        assert_eq!(choice(&p, action::DODGE, false), Choice::None);
        assert_eq!(team_offer(&p, P), Offer::None);
        assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(false));
        assert_eq!((p.turn[0].rerolls, p.turn[0].inducements & ind::MASCOT != 0), (1, true));
        // A player of the thrower's team (the catcher of a pass after the window, amazon v
        // undead 63017 d156): his team's re-roll and mascot are offered, and the bank his team's.
        p.g.home_playing = false;
        p.turn[1].rerolls = 0;
        assert_eq!(offer(&p, action::DODGE, false), Offer::Asked);
        assert_eq!((team_offer(&p, P), team_offer_any(&p, P)), (Offer::Asked, Offer::Asked));
        assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[1].rerolls), (0, 0));
        assert_eq!(team_offer_any(&p, P), Offer::Asked);
        p.turn[0].inducements &= !ind::MASCOT;
        assert_eq!(team_offer_any(&p, P), Offer::None);
        // `re_roll_offer`: an acting player who is not on the playing team (the pass blocker a
        // closed window left as the thrower, amazon v undead 62010 d60) is offered his unused
        // skill or a single-die skill, never his team's re-roll, mascot or Pro.
        let mut p = pos(&[]);
        p.g.home_playing = false;
        p.turn[0].rerolls = 1;
        p.turn[0].inducements |= ind::MASCOT;
        p.turn[1].rerolls = 1;
        p.players[P as usize].set_temp_props(prop_set(prop::CAN_REROLL_ONCE_PER_TURN));
        assert_eq!(offer(&p, action::DODGE, false), Offer::None);
        assert_eq!(offer_with(&p, true), Offer::Asked);
        let mut p = pos(&[SkillId::ThinkingMansTroll]);
        p.g.home_playing = false;
        assert_eq!(offer(&p, action::DODGE, false), Offer::Asked);
    }

    /// util_server_re_roll.rs (`team_re_roll_available`, the four bomb-mode terms of
    /// `RollMechanic.isTeamReRollAvailable`): in a bomb turn only a player of the bomb's team
    /// has the team re-roll; a home player during BOMB_AWAY has none, offered or used.
    #[test]
    fn in_a_bomb_turn_only_the_bombs_team_re_rolls() {
        for (mode, has) in [
            (TurnMode::BombHome, true),
            (TurnMode::BombHomeBlitz, true),
            (TurnMode::BombAway, false),
            (TurnMode::BombAwayBlitz, false),
        ] {
            let mut p = pos(&[]);
            p.turn[0].rerolls = 1;
            p.g.turn_mode = mode;
            assert!(is_home_slot(P));
            assert_eq!(offer(&p, action::DODGE, false), if has { Offer::Asked } else { Offer::None }, "{mode:?}");
            if !has {
                assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(false));
                assert_eq!(p.turn[0].rerolls, 1);
            }
        }
    }

    /// `use_reroll_trr_decrements_count`, and from the switch on
    /// `a_team_re_roll_from_an_empty_bank_fails_from_the_switch_on`.
    #[test]
    fn a_team_re_roll_takes_one_from_the_bank() {
        let mut p = pos(&[]);
        p.turn[0].rerolls = 2;
        let mut d = Fixed(&[], 0);
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!(p.turn[0].rerolls, 1);
        assert_eq!(use_source(&mut p, &mut d, source::TEAM), Some(true));
        assert_eq!(p.turn[0].rerolls, 0);
        assert_eq!(use_team(&mut p, &mut d, P), Some(false));
        assert_eq!(p.turn[0].rerolls, 0);
        assert!(!p.turn[0].flag(td::REROLL_USED));
        // A turn mode without team re-rolls spends nothing.
        p.turn[0].rerolls = 2;
        p.g.turn_mode = TurnMode::Kickoff;
        assert_eq!(use_team(&mut p, &mut d, P), Some(false));
        assert_eq!(p.turn[0].rerolls, 2);
        assert_eq!(d.1, 0);
    }

    /// `a_team_re_roll_spends_the_leader_before_a_drive_bonus_re_roll_from_the_switch_on` and
    /// `a_drive_bonus_re_roll_spends_the_one_drive_re_roll_from_the_switch_on`: the Leader, then
    /// a regular re-roll, then the drive bonus sources in their order.
    #[test]
    fn the_spent_source_is_the_leader_then_a_regular_then_a_drive_bonus_re_roll() {
        let mut d = Fixed(&[], 0);
        let mut p = pos(&[]);
        p.turn[0].rerolls = 3;
        p.turn[0].leader_state = LeaderState::Available;
        p.turn[0].rerolls_brilliant_coaching_one_drive = 1;
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[0].leader_state), (2, LeaderState::Used));
        assert_eq!(p.turn[0].rerolls_brilliant_coaching_one_drive, 1);
        // 2 in the bank, 1 of them Brilliant Coaching: the regular one goes.
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[0].rerolls_brilliant_coaching_one_drive), (1, 1));
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[0].rerolls_brilliant_coaching_one_drive), (0, 0));
        // Pump up the Crowd before Star of the Show.
        let mut p = pos(&[]);
        p.turn[0].rerolls = 2;
        p.turn[0].rerolls_pump_up_the_crowd_one_drive = 1;
        p.turn[0].reroll_show_star_one_drive = 1;
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls_pump_up_the_crowd_one_drive, p.turn[0].reroll_show_star_one_drive), (0, 1));
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[0].reroll_show_star_one_drive), (0, 0));
    }

    /// util_server_re_roll.rs, "Drive Bonus ReRoll spends the drive bonus source"
    /// (`spent_source(.., "Drive Bonus ReRoll")`) and
    /// `the_command_re_roll_source_wins_over_the_steps_and_is_taken`: the named source spends
    /// the first drive bonus source, not the Leader or a regular re-roll, once; without a drive
    /// bonus re-roll it spends nothing.
    #[test]
    fn the_named_drive_bonus_source_spends_the_drive_bonus_re_roll() {
        let mut d = Fixed(&[], 0);
        let mut p = pos(&[]);
        p.turn[0].rerolls = 3;
        p.turn[0].leader_state = LeaderState::Available;
        p.turn[0].reroll_show_star_one_drive = 1;
        p.g.named_re_roll = named::DRIVE_BONUS;
        assert_eq!(use_source(&mut p, &mut d, source::TEAM), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[0].leader_state), (2, LeaderState::Available));
        assert_eq!((p.turn[0].reroll_show_star_one_drive, p.g.named_re_roll), (0, named::NONE));
        // The next use is the step's own source again.
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls, p.turn[0].leader_state), (1, LeaderState::Used));
        // No drive bonus source: nothing is spent, the name is taken.
        p.g.named_re_roll = named::DRIVE_BONUS;
        assert_eq!(use_team(&mut p, &mut d, P), Some(false));
        assert_eq!((p.turn[0].rerolls, p.g.named_re_roll), (1, named::NONE));
        // A step whose own source is a skill spends the named source in its place.
        let mut p = pos(&[SkillId::SureHands]);
        p.turn[0].rerolls = 1;
        p.turn[0].rerolls_brilliant_coaching_one_drive = 1;
        p.g.named_re_roll = named::DRIVE_BONUS;
        assert_eq!(use_source(&mut p, &mut d, source::SURE_HANDS), Some(true));
        assert_eq!((p.g.named_re_roll, p.turn[0].rerolls, p.turn[0].rerolls_brilliant_coaching_one_drive), (named::NONE, 0, 0));
        assert_eq!(d.1, 0);
    }

    /// `a_brilliant_coaching_source_re_rolls_nothing` (a name the skill branch finds no skill
    /// for: no die, nothing spent) and `display_named_skill_source_is_consumed` (a skill named
    /// as the source is the skill branch, whatever the step holds).
    #[test]
    fn a_name_that_is_no_source_re_rolls_nothing_and_a_named_skill_is_the_skill() {
        let mut d = Fixed(&[], 0);
        let mut p = pos(&[SkillId::Dodge]);
        p.turn[0].rerolls = 2;
        p.g.named_re_roll = named::NO_SOURCE;
        assert_eq!(use_team(&mut p, &mut d, P), Some(false));
        assert_eq!((p.turn[0].rerolls, p.g.named_re_roll, d.1), (2, named::NONE, 0));
        p.g.named_re_roll = named::skill(SkillId::Dodge);
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert!(p.used[P as usize].has(SkillId::Dodge));
        assert_eq!(p.turn[0].rerolls, 2);
        p.g.named_re_roll = named::skill(SkillId::SureFeet);
        assert_eq!(use_team(&mut p, &mut d, P), Some(false), "a skill the player does not have");
        assert_eq!(composed_of("Brilliant Coaching ReRoll"), None);
        assert_eq!(composed_of("Team ReRoll"), Some(named::TEAM_RE_ROLL));
        assert_eq!(composed_of("TRR"), Some(named::TEAM_RE_ROLL));
        for (_, v) in COMPOSED_NAMES {
            assert!(named::valid(v));
        }
        assert!(named::valid(named::NO_SOURCE) && named::valid(named::skill(SkillId::Pro)));
        assert!(!named::valid(named::NONE) && !named::valid(named::COMPOSED) && !named::valid(named::COMPOSED | 3));
    }

    /// `a_successful_mascot_re_rolls_and_spends_the_mascot` and
    /// `a_failed_mascot_trr_falls_back_to_the_team_re_roll`: the mascot roll (4+) is the
    /// re-roll and spends the use, the bank untouched; a failed "Team Mascot" is no re-roll; a
    /// failed "Mascot TRR" falls back to the team re-roll when the bank holds one.
    #[test]
    fn the_mascot_rolls_and_a_failed_mascot_trr_falls_back_to_the_team_re_roll() {
        let mascot = |rerolls: i8| {
            let mut p = pos(&[]);
            p.turn[0].rerolls = rerolls;
            p.turn[0].inducements = ind::MASCOT | ind::CONDITIONAL_REROLL;
            p
        };
        let mut p = mascot(2);
        p.g.named_re_roll = named::TEAM_MASCOT;
        assert_eq!(use_team(&mut p, &mut Fixed(&[4], 0), P), Some(true));
        assert_eq!((p.turn[0].inducements, p.turn[0].rerolls), (ind::CONDITIONAL_REROLL, 2));
        let mut p = mascot(1);
        p.g.named_re_roll = named::TEAM_MASCOT;
        assert_eq!(use_team(&mut p, &mut Fixed(&[3], 0), P), Some(false));
        assert_eq!((p.turn[0].inducements, p.turn[0].rerolls), (ind::CONDITIONAL_REROLL, 1));
        let mut p = mascot(1);
        p.g.named_re_roll = composed_of("Mascot TRR").unwrap();
        assert_eq!(use_team(&mut p, &mut Fixed(&[3], 0), P), Some(true));
        assert_eq!((p.turn[0].inducements, p.turn[0].rerolls), (ind::CONDITIONAL_REROLL, 0));
        let mut p = mascot(0);
        p.g.named_re_roll = composed_of("Mascot TRR").unwrap();
        assert_eq!(use_team(&mut p, &mut Fixed(&[3], 0), P), Some(false), "no bank: no fallback");
        assert_eq!((p.turn[0].inducements, p.turn[0].rerolls), (ind::CONDITIONAL_REROLL, 0));
        // A mascot without a use left is not rolled.
        let mut p = mascot(1);
        p.turn[0].inducements = ind::CONDITIONAL_REROLL;
        p.g.named_re_roll = named::TEAM_MASCOT;
        assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(false));
    }

    /// `pro_trr_spends_the_team_re_roll_after_a_failed_pro_roll`: Pro first; a failed Pro roll
    /// of "Pro TRR" spends the team re-roll and rolls Pro again. A named "Pro" is Pro whatever
    /// the step's own source.
    #[test]
    fn pro_trr_spends_the_team_re_roll_after_a_failed_pro_roll() {
        let mut p = pos(&[SkillId::Pro]);
        p.turn[0].rerolls = 1;
        p.g.named_re_roll = composed_of("Pro TRR").unwrap();
        let mut d = Fixed(&[1, 5], 0);
        assert_eq!(use_team(&mut p, &mut d, P), Some(true));
        assert_eq!((p.turn[0].rerolls, d.1), (0, 2));
        assert!(p.board.state(P).unwrap().has_used_pro());
        // Pro used: nothing, the bank untouched.
        p.turn[0].rerolls = 1;
        p.g.named_re_roll = named::PRO_ALONE;
        assert_eq!(use_team(&mut p, &mut Fixed(&[], 0), P), Some(false));
        assert_eq!(p.turn[0].rerolls, 1);
        let mut p = pos(&[SkillId::Pro]);
        p.g.named_re_roll = named::PRO_ALONE;
        assert_eq!(use_skill(&mut p, &mut Fixed(&[2], 0), P, SkillId::Dodge), Some(false));
        assert!(p.board.state(P).unwrap().has_used_pro());
    }

    /// `a_loner_rolls_for_the_team_reroll_and_spends_it_either_way`.
    #[test]
    fn a_loner_rolls_for_the_team_re_roll_and_spends_it_either_way() {
        for (roll, want) in [(&[3][..], false), (&[4], true), (&[6], true), (&[1], false)] {
            let mut p = pos(&[SkillId::Loner]);
            assert!(p.players[P as usize].has_prop(prop::HAS_TO_ROLL_TO_USE_TEAM_REROLL));
            p.players[P as usize].loner = 4;
            p.turn[0].rerolls = 2;
            let mut d = Fixed(roll, 0);
            assert_eq!(use_team(&mut p, &mut d, P), Some(want));
            assert_eq!(p.turn[0].rerolls, 1);
            assert_eq!(d.1, 1);
        }
        // No bank: no Loner roll.
        let mut p = pos(&[SkillId::Loner]);
        let mut d = Fixed(&[], 0);
        assert_eq!(use_team(&mut p, &mut d, P), Some(false));
    }

    /// `use_reroll_skill_marks_used`: Dodge (once per turn) is marked in both sets and fails
    /// when it was used; Sure Hands (regular usage) is not marked.
    #[test]
    fn a_skill_re_roll_marks_a_tracked_skill() {
        let mut p = pos(&[SkillId::Dodge, SkillId::SureHands]);
        let mut d = Fixed(&[], 0);
        assert_eq!(use_skill(&mut p, &mut d, P, SkillId::Dodge), Some(true));
        assert!(p.acting.used_skills.has(SkillId::Dodge) && p.used[P as usize].has(SkillId::Dodge));
        assert_eq!(use_skill(&mut p, &mut d, P, SkillId::Dodge), Some(false));
        assert_eq!(use_source(&mut p, &mut Fixed(&[], 0), source::SURE_HANDS), Some(true));
        assert!(p.acting.used_skills.has(SkillId::Dodge) && !p.acting.used_skills.has(SkillId::SureHands));
        assert!(!p.used[P as usize].has(SkillId::SureHands));
        assert_eq!(use_skill(&mut p, &mut d, P, SkillId::SureFeet), Some(false), "a skill the player does not have");
        assert_eq!(use_source(&mut p, &mut Fixed(&[], 0), source::NONE), Some(false));
    }

    /// `ask_for_re_roll_modifier_choice`: the action's skill hides the team re-roll (a bare
    /// accept is the skill), a canceled skill leaves the team's, nothing leaves no prompt.
    #[test]
    fn the_choice_dialog_and_its_bare_accept() {
        let mut p = pos(&[SkillId::Dodge]);
        p.turn[0].rerolls = 2;
        assert_eq!(choice(&p, action::DODGE, false), Choice::Asked(Bare::Skill(SkillId::Dodge)));
        assert_eq!(choice(&p, action::DODGE, true), Choice::Asked(Bare::Team));
        p.turn[0].rerolls = 0;
        assert_eq!(choice(&p, action::DODGE, true), Choice::None);
        p.turn[0].inducements = ind::MASCOT;
        assert_eq!(choice(&p, action::DODGE, true), Choice::Asked(Bare::Team));
        // A used skill is no dialog skill.
        p.used[P as usize].insert(SkillId::Dodge);
        p.turn[0].inducements = 0;
        assert_eq!(choice(&p, action::DODGE, false), Choice::None);
        // A single-die skill as the dialog's skill (`find_re_roll_options`): alone it is the
        // bare accept; one not usable every turn keeps the team properties, and a listed team
        // re-roll is then the bare accept (`team_re_roll_option`).
        let mut p = pos(&[SkillId::ThinkingMansTroll]);
        assert_eq!(choice(&p, action::DODGE, false), Choice::Asked(Bare::SingleDie(SkillId::ThinkingMansTroll)));
        p.turn[0].rerolls = 1;
        let every_turn = usable_every_turn(SkillId::ThinkingMansTroll);
        assert_eq!(
            choice(&p, action::DODGE, false),
            Choice::Asked(if every_turn { Bare::SingleDie(SkillId::ThinkingMansTroll) } else { Bare::Team })
        );
        p.used[P as usize].insert(SkillId::ThinkingMansTroll);
        assert_eq!(choice(&p, action::DODGE, false), Choice::Asked(Bare::Team), "a used one is not listed");
        // Pro stays listed beside a usable-every-turn skill, and is an actual re-roll: the bare
        // accept is the team re-roll (step_move_dodge.rs `handle_command`).
        let mut p = pos(&[SkillId::Dodge]);
        p.players[P as usize].set_temp_props(prop_set(prop::CAN_REROLL_ONCE_PER_TURN));
        assert_eq!(choice(&p, action::DODGE, false), Choice::Asked(Bare::Team));
        p.board.set_state(P, PState(STANDING | BIT_ACTIVE | BIT_USED_PRO));
        assert_eq!(choice(&p, action::DODGE, false), Choice::Asked(Bare::Skill(SkillId::Dodge)));
        p.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        // Pro alone (`pro_offer`, recorded as the team re-roll).
        assert_eq!(choice(&p, action::DODGE, true), Choice::Asked(Bare::Team));
        p.turn[0].rerolls = 1;
        assert_eq!(choice(&p, action::DODGE, true), Choice::Asked(Bare::Team));
        // An acting player off the playing team (impossible in play, left to the machine): no
        // team re-roll for him.
        p.g.home_playing = false;
        assert_eq!(team_offer(&p, P), Offer::None);
        assert_eq!(choice(&p, action::DODGE, true), Choice::Unknown);
        // No acting player: no dialog.
        p.acting.slot = NO_SLOT;
        assert_eq!(choice(&p, action::DODGE, true), Choice::None);
    }

    /// player.rs `skill_id_with_property`: the skill with the property; a property held only
    /// as a temporary property is no skill (`Some(None)`), and Pro granted that way is no Pro
    /// to re-roll with (`use_pro_re_roll`: no Pro skill, no die).
    #[test]
    fn only_skill_with_reads_the_skills_not_the_temporary_properties() {
        let mut p = pos(&[SkillId::Pro]);
        assert_eq!(only_skill_with(&p, P, prop::CAN_REROLL_ONCE_PER_TURN), Some(Some(SkillId::Pro)));
        p.players[P as usize].set_temp_props(prop_set(prop::CAN_REROLL_ONCE_PER_TURN));
        assert_eq!(only_skill_with(&p, P, prop::CAN_REROLL_ONCE_PER_TURN), Some(Some(SkillId::Pro)));
        let mut p = pos(&[]);
        assert_eq!(only_skill_with(&p, P, prop::CAN_REROLL_ONCE_PER_TURN), Some(None));
        p.players[P as usize].set_temp_props(prop_set(prop::CAN_REROLL_ONCE_PER_TURN));
        assert_eq!(only_skill_with(&p, P, prop::CAN_REROLL_ONCE_PER_TURN), Some(None));
        let mut d = Fixed(&[], 0);
        assert_eq!(use_pro(&mut p, &mut d, P), Some(false));
        assert_eq!(d.1, 0);
        assert!(!p.board.state(P).unwrap().has_used_pro());
    }

    #[test]
    fn the_two_fields_share_eight_bits() {
        let mut w = 0x201i16;
        set_action(&mut w, 1, action::BLOCK);
        set_source(&mut w, 1, source::SURE_HANDS);
        assert_eq!((action_of(w, 1), source_of(w, 1)), (action::BLOCK, source::SURE_HANDS));
        assert_eq!(w & 0x201, 0x201);
        set_source(&mut w, 1, source::NONE);
        set_action(&mut w, 1, action::NONE);
        assert_eq!(w, 0x201);
        assert_eq!(ACTION_NAMES.len() as i16, action::CHOMP);
        assert_eq!(ACTION_NAMES[action::INTERCEPTION as usize - 1], "Interception");
        assert_eq!(ACTION_NAMES[action::CHOMP as usize - 1], "Chomp");
        // The last action code still fits the five action bits (it is their last value).
        assert_eq!(action::CHOMP, MASK);
        set_action(&mut w, 1, action::CHOMP);
        assert_eq!((action_of(w, 1), source_of(w, 1), w & 0x201), (action::CHOMP, source::NONE, 0x201));
        set_action(&mut w, 1, action::NONE);
        assert_eq!(ACTION_NAMES[action::CHAINSAW as usize - 1], "Chainsaw");
        assert_eq!(ACTION_NAMES[action::PUNT_DIRECTION as usize - 1], "Punt Direction");
        assert_eq!(ACTION_NAMES[action::PUNT_DISTANCE as usize - 1], "Punt Distance");
        assert_eq!(ACTION_NAMES[action::JUMP as usize - 1], "Jump");
        assert_eq!(ACTION_NAMES[action::KICK_TEAM_MATE as usize - 1], "Kick Team-Mate");
        assert_eq!(ACTION_NAMES[action::PROJECTILE_VOMIT as usize - 1], "Projectile Vomit");
        assert_eq!(ACTION_NAMES[action::HYPNOTIC_GAZE as usize - 1], "Hypnotic Gaze");
        assert_eq!(ACTION_NAMES[action::BREATHE_FIRE as usize - 1], "Breathe Fire");
        assert_eq!(ACTION_NAMES[action::ANIMOSITY as usize - 1], "Animosity");
        assert_eq!(ACTION_NAMES[action::GETTING_EVEN as usize - 1], "Getting Even");
        assert_eq!(ACTION_NAMES[action::FOUL_APPEARANCE as usize - 1], "com.fumbbl.ffb.skill.common.FoulAppearance");
        assert_eq!(ACTION_NAMES[action::ALWAYS_HUNGRY as usize - 1], "Always Hungry");
        assert_eq!(ACTION_NAMES[action::ESCAPE as usize - 1], "Escape");
        assert_eq!(ACTION_NAMES[action::BLOOD_LUST as usize - 1], "Bloodlust");
        assert_eq!(ACTION_NAMES[action::PASS as usize - 1], "com.fumbbl.ffb.skill.common.Pass");
        assert_eq!(ACTION_NAMES[action::CATCH as usize - 1], "Catch");
        assert_eq!(ACTION_NAMES[action::RIGHT_STUFF as usize - 1], "Right Stuff");
        assert_eq!(ACTION_NAMES[action::THROW_TEAM_MATE as usize - 1], "Throw Team-Mate");
        assert_eq!(SOURCE_NAMES.len() as i16, source::MESMERISING_DANCE);
        assert_eq!(SOURCE_NAMES[source::PASS as usize - 1], "Pass");
        assert_eq!(SOURCE_NAMES[source::MESMERISING_DANCE as usize - 1], "Mesmerising Dance");
        for s in [SkillId::Pass, SkillId::TheBallista, SkillId::MesmerisingDance] {
            assert_eq!(skill_of_source(source_of_skill(s)), Some(s));
        }
        let f = source_field(2, 3);
        assert_eq!((f.at, f.shift, f.bits, f.bias, f.json), (2, 8, 3, 1, "reRollSource"));
        for a in [action::DODGE, action::RUSH, action::PICK_UP, action::HYPNOTIC_GAZE] {
            let skill = skill_for(a).unwrap();
            assert_eq!(skill_of_source(source_of_skill(skill)), Some(skill));
        }
        assert_eq!(skill_for(action::BONE_HEAD), None);
    }
}
