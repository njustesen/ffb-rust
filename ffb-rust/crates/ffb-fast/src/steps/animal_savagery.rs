//! `StepAnimalSavagery`: `ffb-engine/src/step/mixed/shared/step_animal_savagery.rs` with the
//! hook `skill_behaviour/bb2025/animal_savagery_behaviour.rs`.
//!
//! Ported: the catcher from a pending TARGET_COORDINATE, every path without a roll (turn mode
//! without negative traits, nobody acting, no Animal Savagery, already rolled), and the roll
//! (one d6; 2+ on a blitz or block action, else 4+) when it passes.
//!
//! The re-roll (`reroll.rs`): a failed first roll with an offer waits with the re-rolled action
//! ANIMAL_SAVAGERY and the team re-roll as source; an accept uses the source (the team re-roll,
//! with the Loner roll) and, when that works, rolls again.
//!
//! A roll that stays failed (no offer, a declined offer, a source that does not work, a failed
//! second roll): a player with an unused skill to lash out at opponents (Primal Savagery) and
//! an opponent next to him is asked first (`act::USE_SKILL`; used, the skill is marked on the
//! player and the opponents are the targets); without the question the lash-out answer is
//! `false`. The targets are the blockable players of the team next to him, the game's
//! defender when he is such a neighbour, and the thrown player.
//! - Nobody: the action is cancelled (`AnimalSavageryCancelActionCommand`: the turn's flag of
//!   the action, no pass coordinate), the player stands (or lies, when he was standing up)
//!   confused and inactive, the target selection failed, END_PLAYER_ACTION, to the failure label.
//! - One: he is lashed out at. Several: the step waits for the choice
//!   (`act::SAVAGERY_TARGET`) with their number in its word.
//! - The lash-out: the old defender goes out as GAZE_VICTIM_ID, the target becomes the game's
//!   defender, the injury (`injury::handle_savagery`). At a team-mate who holds the ball the
//!   drop-player context ends the turn and carries the three deferred commands
//!   (`injury::Sfc::DropSavageryControl`). Otherwise, with the option
//!   `animalSavageryLashOutEndsActivation` on (the default), the action is cancelled,
//!   END_PLAYER_ACTION and USE_ALTERNATE_LABEL, the player stands (or lies) inactive, the
//!   target selection failed. The drop-player context goes out in a steady-footing context.
//! - (m37 round 10) With the option off, the action goes on (`fallback_action`): a kick, a
//!   hand-over, a pass or a throw at the thrown player or the catcher is reset
//!   (RESET_PLAYER_ACTION, USE_ALTERNATE_LABEL, no thrown player coordinate); the thrown player
//!   hit otherwise gives the context the victim state keys THROWN_PLAYER_STATE and
//!   OLD_DEFENDER_STATE (`DropCtx::savagery_thrown_keys`); an opponent hit outside a block
//!   empties the move stack (USE_ALTERNATE_LABEL); a blitz target loses its selection, a
//!   multiple block target goes (PLAYER_ID_TO_REMOVE). The context's label (a block going on at
//!   a team-mate) is class a: a block's defender is an opponent.
//!
//! Unported: an injury
//! `handle_savagery` does not hold, an offer `reroll::offer` does not decide, several skills to
//! lash out at opponents, a USE_SKILL answer for another skill, any other command, and any
//! command but the choice while the step holds a target list. The chosen target is not held
//! (`UNSET`; the step is gone once it has one).
//!
//! Payload: the failure label, the block defender, the thrown player and the catcher (each as
//! slot + 1, 0 = none), end turn (bit 0 of its word, the re-roll state above it, [`RR_SHIFT`],
//! the number of listed targets above that, [`IDS_SHIFT`], the lash-out answer above that,
//! [`ATTACK_SHIFT`]), and the pending target coordinate
//! (`Coord::pack` xor the packed `Coord::NONE`, so 0 = none; the engine step does not write it
//! to its JSON). The block defender, the catcher and end turn are read only on unported paths.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::injury::{handle_savagery, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, SKILLS_USAGE_REGULAR};
use crate::pstate::{PRONE, STANDING};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::{ap, opt, td, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_FAILURE: usize = 0;
/// Slot + 1; 0 = none.
pub const BLOCK_DEFENDER: usize = 1;
/// Slot + 1; 0 = none.
pub const THROWN_PLAYER: usize = 2;
/// Bit 0: end turn. From [`RR_SHIFT`]: the re-roll state (`reroll` payload convention).
pub const END_TURN: usize = 3;
pub const RR_SHIFT: u8 = 1;
/// Slot + 1; 0 = none.
pub const CATCHER: usize = 4;
/// `pending_target_coordinate`: `Coord::pack() ^ NO_TARGET`; 0 = none.
pub const TARGET: usize = 5;
const NO_TARGET: i16 = Coord::NONE.pack();

/// The three players are held as slot + 1, so the loader must add 1 (0 when absent).
pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("blockDefenderId", BLOCK_DEFENDER, FieldKind::Player, 0).plus_one(),
    Field::new("thrownPlayerId", THROWN_PLAYER, FieldKind::Player, 0).plus_one(),
    Field::bit("endTurn", END_TURN, 0),
    reroll::action_field(END_TURN, RR_SHIFT),
    reroll::source_field(END_TURN, RR_SHIFT),
    Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    Field::new("playerIds", END_TURN, FieldKind::Count, 0).packed(IDS_SHIFT, 4),
    Field::flag("attackOpponent", END_TURN).plus_one().packed(ATTACK_SHIFT, 2),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets, and the chosen target (the step is
/// gone once it has one).
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "playerId"];
/// `playerIds`: the number of listed targets, four bits of the END_TURN word above the re-roll
/// state. (The engine keeps the set only for its JSON; the prompt carries the list.)
pub const IDS_SHIFT: u8 = RR_SHIFT + reroll::BITS;
const IDS_MASK: i16 = 0xf;
/// `attackOpponent`: unset 0, false 1, true 2; two bits of the END_TURN word above the target
/// count.
pub const ATTACK_SHIFT: u8 = IDS_SHIFT + 4;
const ATTACK_MASK: i16 = 3;
const ATTACK_UNSET: i16 = 0;
const ATTACK_TEAM_MATES: i16 = 1;
const ATTACK_OPPONENTS: i16 = 2;

fn attack(e: &Entry) -> i16 {
    (e.p[END_TURN] >> ATTACK_SHIFT) & ATTACK_MASK
}

fn set_attack(e: &mut Entry, v: i16) {
    e.p[END_TURN] = (e.p[END_TURN] & !(ATTACK_MASK << ATTACK_SHIFT)) | v << ATTACK_SHIFT;
}

/// `TurnMode::check_negatraits`.
fn check_negatraits(m: TurnMode) -> bool {
    !matches!(
        m,
        TurnMode::KickoffReturn
            | TurnMode::PassBlock
            | TurnMode::DumpOffPassBlock
            | TurnMode::BombHome
            | TurnMode::BombHomeBlitz
            | TurnMode::BombAway
            | TurnMode::BombAwayBlitz
    )
}

/// `good_conditions_for_savagery`: BLITZ_MOVE, kicking a downed player, BLITZ, a block action,
/// MULTIPLE_BLOCK, STAND_UP_BLITZ.
fn good_conditions(a: Option<PlayerAction>) -> bool {
    matches!(
        a,
        Some(
            PlayerAction::BlitzMove
                | PlayerAction::KickEmBlitz
                | PlayerAction::KickEmBlock
                | PlayerAction::Blitz
                | PlayerAction::Block
                | PlayerAction::ViciousVines
                | PlayerAction::BreatheFire
                | PlayerAction::Chainsaw
                | PlayerAction::Stab
                | PlayerAction::ProjectileVomit
                | PlayerAction::Chomp
                | PlayerAction::MultipleBlock
                | PlayerAction::StandUpBlitz
        )
    )
}

/// `util_server_steps::mark_skill_used` for the acting player: the activation's set, and the
/// player's own set when the skill's usage is tracked outside the activation.
fn mark_skill_used(pos: &mut Position, skill: SkillId) {
    pos.acting.used_skills.insert(skill);
    let regular = SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 1;
    if !regular {
        let slot = pos.acting.slot;
        pos.used[slot as usize].insert(skill);
    }
}

/// A player parameter (a slot, `NO_PLAYER` = none) as a payload word.
fn player_word(v: i32) -> i16 {
    if v == NO_PLAYER as i32 {
        0
    } else {
        v as i16 + 1
    }
}

/// `start`: the catcher, then `execute_step` (the hook of `AnimalSavageryBehaviour`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // `pending_target_coordinate.take()` -> `catcher_id = player_at(coord)`.
    if e.p[TARGET] != 0 {
        let at = Coord::unpack(e.p[TARGET] ^ NO_TARGET);
        e.p[TARGET] = 0;
        let catcher = pos.board.player_at(at);
        e.p[CATCHER] = if catcher == NO_SLOT { 0 } else { catcher as i16 + 1 };
    }
    // The chosen target (`playerId`) comes first in the engine; a step with one is not entered.
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !pos.players[slot as usize].has_skill(SkillId::AnimalSavagery) {
        return Flow::Next;
    }
    // A lash-out answer: the failure branch (`else if state.attack_opponent.is_some()`).
    if attack(e) != ATTACK_UNSET {
        return failure(ctx, e, fx);
    }
    let answered = reroll::answered(pos, &mut ctx.dice, e.p[END_TURN], RR_SHIFT, action::ANIMAL_SAVAGERY);
    match answered {
        // The failure branch (also after a source that did not work, which was spent).
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            return failure(ctx, e, fx);
        }
        Answered::ReRoll => {}
        // `acting_skill_used`: the activation's set or the player's own.
        Answered::First => {
            if pos.acting.used_skills.has(SkillId::AnimalSavagery) || pos.used[slot as usize].has(SkillId::AnimalSavagery) {
                return Flow::Next;
            }
        }
    }
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    // `minimum_roll_confusion`
    let minimum = if good_conditions(pos.acting.action) { 2 } else { 4 };
    let successful = reroll::skill_roll_successful(roll, minimum);
    mark_skill_used(pos, SkillId::AnimalSavagery);
    if D::RECORDS {
        let re_rolled = answered == Answered::ReRoll;
        ctx.dice.report(crate::report::Rep::ConfusionRoll { slot, ok: successful, roll: roll as i8, minimum: minimum as i8, re_rolled, skill: SkillId::AnimalSavagery });
    }
    if successful {
        return Flow::Next;
    }
    match reroll::ask_shown(pos, &mut ctx.dice, &mut e.p[END_TURN], RR_SHIFT, action::ANIMAL_SAVAGERY) {
        Offer::Asked => Flow::Continue,
        // (a): Unknown is never produced since m37 (every offer is decided).
        o @ (Offer::None | Offer::Unknown) => {
            debug_assert!(o != Offer::Unknown, "an undecided offer");
            failure(ctx, e, fx)
        }
    }
}

/// `AnimalSavageryCancelActionCommand::execute`: the turn's flag of the cancelled action, and
/// no pass coordinate.
pub(crate) fn cancel_action(pos: &mut Position) {
    use PlayerAction as A;
    let flag = match pos.acting.action {
        Some(A::Blitz | A::BlitzMove | A::KickEmBlitz) => {
            pos.set_blitz_used(true);
            0
        }
        Some(A::KickTeamMate | A::KickTeamMateMove) => td::KTM_USED,
        Some(A::Pass | A::PassMove) => td::PASS_USED,
        Some(A::ThrowTeamMate | A::ThrowTeamMateMove) => td::TTM_USED,
        Some(A::HandOver | A::HandOverMove) => td::HAND_OVER_USED,
        Some(A::Foul | A::FoulMove) => {
            let slot = pos.acting.slot;
            if slot != NO_SLOT && pos.players[slot as usize].has_skill(SkillId::SneakiestOfTheLot) {
                0
            } else {
                td::FOUL_USED
            }
        }
        Some(A::SecureTheBall) => td::SECURE_THE_BALL_USED,
        Some(A::Punt | A::PuntMove) => td::PUNT_USED,
        _ => 0,
    };
    if flag != 0 {
        pos.active_turn().set_flag(flag, true);
    }
    pos.g.pass_coordinate = Coord::NONE;
}

/// `adjacent_targets` of the home team (`home`) or the away team: the blockable players next to
/// `at`, and the game's defender when he is on the team and next to it. A set of slots.
fn adjacent_targets(pos: &Position, at: Coord, home: bool) -> u64 {
    let mut targets = 0u64;
    for c in at.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT && is_home_slot(s) == home && pos.board.state(s).is_some_and(|st| st.can_be_blocked()) {
            targets |= 1 << s;
        }
    }
    let defender = pos.g.defender;
    if defender != NO_SLOT && is_home_slot(defender) == home {
        let dc = pos.board.coord(defender);
        if dc != Coord::NONE && at.is_adjacent(dc) {
            targets |= 1 << defender;
        }
    }
    targets
}

/// The lash-out targets of the player at `at` with the lash-out answer of `e` set: the
/// blockable players of the attacked team next to him (and the game's defender among them),
/// and the thrown player. A set of slots.
fn targets(pos: &Position, e: &Entry, at: Coord) -> u64 {
    let home = pos.g.home_playing;
    let mut targets = adjacent_targets(pos, at, if attack(e) == ATTACK_OPPONENTS { !home } else { home });
    if e.p[THROWN_PLAYER] != 0 {
        targets |= 1 << (e.p[THROWN_PLAYER] - 1);
    }
    targets
}

/// The players the target choice offers (the engine's PlayerChoice of mode ANIMAL_SAVAGERY):
/// `Some(set of slots)` while the step waits for that choice, `None` at its other waits (the
/// re-roll offer, the Primal Savagery question). Read by the legal list.
pub(crate) fn choice_targets(pos: &Position, e: &Entry) -> Option<u64> {
    if (e.p[END_TURN] >> IDS_SHIFT) & IDS_MASK == 0 {
        return None;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return None;
    }
    Some(targets(pos, e, pos.board.coord(slot)))
}

/// Whether the step waits at the Primal Savagery question (the skill-use dialog of the
/// lash-out skill) rather than at its re-roll offer: no target list and no lash-out answer,
/// the re-roll declined or no longer offered, and the question's conditions hold. Read by the
/// legal list (the dialog rule).
pub(crate) fn primal_question(_pos: &Position, e: &Entry) -> bool {
    // (m37 r10) The step's own mark ([`PH_PRIMAL`]): after an accepted re-roll that failed
    // again the re-roll state still reads ANIMAL_SAVAGERY with the team re-roll, so with an
    // offer still open the state alone took the question for the re-roll offer (star oracle:
    // five agent misses, Primal Savagery's answer not listed).
    e.phase & PH_PRIMAL != 0 && (e.p[END_TURN] >> IDS_SHIFT) & IDS_MASK == 0 && attack(e) == ATTACK_UNSET
}

/// (m37 r10) `Entry::phase`: the step waits at the Primal Savagery question (set when it asks;
/// the bridge loads it from the engine's prompt, a skill-use prompt, and compares it).
pub const PH_PRIMAL: u8 = 1 << 0;

/// The failure branch of the hook: the targets among the team's
/// players, then nobody (the action is cancelled), the one (he is lashed out at), or the
/// choice.
fn failure<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let at = pos.board.coord(slot);
    if at == Coord::NONE {
        // (a) The roll is made for the acting player on the pitch.
        debug_assert!(false, "Animal Savagery of a player off the pitch");
        return Flow::Unported;
    }
    let home = pos.g.home_playing;
    if attack(e) == ATTACK_UNSET {
        // `hasUnusedSkillWithProperty(canLashOutAgainstOpponents)` with an opponent next to
        // him: the skill-use question.
        if pos.players[slot as usize].has_prop(prop::CAN_LASH_OUT_AGAINST_OPPONENTS) {
            let Some(skill) = reroll::only_skill_with(pos, slot, prop::CAN_LASH_OUT_AGAINST_OPPONENTS) else {
                // (a) `only_skill_with` is always Some since m37.
                debug_assert!(false, "only_skill_with undecided");
                return Flow::Unported;
            };
            let unused = skill.is_some_and(|s| !pos.acting.used_skills.has(s) && !pos.used[slot as usize].has(s));
            if unused && adjacent_targets(pos, at, !home) != 0 {
                e.phase |= PH_PRIMAL;
                // `DialogSkillUseParameter(acting, the lash-out skill, 0)`, no timer stop.
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                }
                return Flow::Continue;
            }
        }
        set_attack(e, ATTACK_TEAM_MATES);
    }
    let targets = targets(pos, e, at);
    if targets == 0 {
        cancel_action(pos);
        if let Some(state) = pos.board.state(slot) {
            // Standing up: PRONE, confused (STAND_UP_CONFUSION), inactive.
            let base = if pos.acting.flag(ap::STANDING_UP) { PRONE } else { STANDING };
            pos.board.set_state(slot, state.change_base(base).change_active(false).change_confused(true));
        }
        pos.fail_target();
        // `ReportAnimalSavagery(player, null)`.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::AnimalSavagery { slot, target: NO_SLOT });
        }
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
    }
    if targets.count_ones() == 1 {
        return lash_out(ctx, e, fx, targets.trailing_zeros() as Slot);
    }
    // `state.player_ids = players`, the choice prompt.
    e.p[END_TURN] = (e.p[END_TURN] & !(IDS_MASK << IDS_SHIFT)) | (targets.count_ones() as i16) << IDS_SHIFT;
    // `DialogPlayerChoiceParameter(acting team, ANIMAL_SAVAGERY, ..)`, no timer stop.
    if D::RECORDS {
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
    }
    Flow::Continue
}

/// `lash_out` at `target`, a team-mate or an opponent: the old defender goes out as
/// GAZE_VICTIM_ID, the target becomes the game's defender, the injury. A team-mate who holds
/// the ball ends the turn: the drop-player context carries it and the three deferred commands
/// (`Sfc::DropSavageryControl`, run by the Steady Footing step). Otherwise, with the option
/// `animalSavageryLashOutEndsActivation` on, the action is cancelled now.
fn lash_out<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, target: Slot) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT || target as usize >= crate::board::SLOTS {
        // (a) The targets are players next to the acting player.
        debug_assert!(false, "a lash out without its players");
        return Flow::Unported;
    }
    let against_opponent = is_home_slot(slot) != is_home_slot(target);
    let end_turn = has_ball(&ctx.pos, target) && !against_opponent;
    let ends_activation = ctx.pos.g.options & opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION != 0;
    if ctx.pos.g.defender != NO_SLOT {
        fx.publish(ParamKey::GazeVictimId, ctx.pos.g.defender as i32);
    }
    ctx.pos.g.defender = target;
    // `ReportAnimalSavagery(player, target)`, before the injury.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::AnimalSavagery { slot, target });
    }
    let Some(injury) = handle_savagery(ctx, slot, target) else {
        // (m37 round 6, class c) `handle_savagery` refuses a block injury modification of the
        // savage player, the bb2016 defender properties and Dwarfen Grit, all refused at entry.
        debug_assert!(false, "a block injury modification with Animal Savagery is refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let pos = &mut ctx.pos;
    // The victim state keys THROWN_PLAYER_STATE and OLD_DEFENDER_STATE of the context (the
    // option off, a thrown player lashed out at whose action does not go on).
    let mut thrown_keys = false;
    if !end_turn && ends_activation {
        cancel_action(pos);
        fx.publish(ParamKey::EndPlayerAction, 1);
        fx.publish(ParamKey::UseAlternateLabel, 1);
        if let Some(state) = pos.board.state(slot) {
            let base = if pos.acting.flag(ap::STANDING_UP) { PRONE } else { STANDING };
            pos.board.set_state(slot, state.change_base(base).change_active(false));
        }
        pos.fail_target();
    } else if !end_turn {
        // (m37 round 10) The option off: the action goes on (`fallback_action`).
        let thrown = e.p[THROWN_PLAYER] == target as i16 + 1;
        let hit_team_mate = thrown || e.p[CATCHER] == target as i16 + 1;
        let removed = injury.is_casualty() || injury.base == crate::pstate::KNOCKED_OUT;
        let action = fallback_action(pos, fx, target, e.p[BLOCK_DEFENDER], hit_team_mate, removed);
        if action.is_some_and(is_block_action) && !against_opponent {
            // (a) The action goes on as a block only at the block's own defender, an opponent.
            // (The engine's branch: the context's label is the failure label.)
            debug_assert!(false, "a lash out at a team-mate who is the block's defender");
            return Flow::Unported;
        } else if let (Some(a), true) = (action, hit_team_mate) {
            fx.publish(ParamKey::ResetPlayerAction, a as i32);
            fx.publish(ParamKey::UseAlternateLabel, 1);
            fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
        } else if action.is_none() && thrown {
            thrown_keys = true;
        } else if against_opponent && !(pos.acting.action.is_some_and(is_block_action) && action.is_none()) {
            let _ = crate::moves::update_move_squares(pos, false);
            fx.publish(ParamKey::MoveStack, 0);
            fx.publish(ParamKey::UseAlternateLabel, 1);
        }
    }
    let context = DropCtx {
        injury,
        end_turn,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: thrown_keys,
    };
    let sfc = if end_turn { Sfc::DropSavageryControl(context) } else { Sfc::Drop(context) };
    fx.publish(ParamKey::SteadyFootingContext, sfc.pack());
    Flow::Next
}

/// `PlayerAction::is_block_action`.
fn is_block_action(a: PlayerAction) -> bool {
    use PlayerAction as A;
    matches!(a, A::Block | A::ViciousVines | A::BreatheFire | A::Chainsaw | A::Stab | A::ProjectileVomit | A::Chomp)
}

/// `AnimalSavageryBehaviour::fallback_action` (bb2025) after a lash out at `defender` (the
/// game's defender now) that does not end the turn, with the option
/// `animalSavageryLashOutEndsActivation` off: the action that goes on, if any. A team-mate hit
/// who is the thrown player or the catcher (`hit_team_mate`) lets a kick, a hand-over, a pass
/// or (when he is out, `removed`) a throw go on; a block goes on at the block's own defender
/// (`block_defender`, slot + 1); a blitz loses its target selection; a multiple block loses
/// this target (PLAYER_ID_TO_REMOVE, his block selection cleared). The range ruler is not held.
fn fallback_action(pos: &mut Position, fx: &mut Fx, defender: Slot, block_defender: i16, hit_team_mate: bool, removed: bool) -> Option<PlayerAction> {
    use PlayerAction as A;
    match pos.acting.action {
        Some(A::KickTeamMate | A::KickTeamMateMove) if hit_team_mate => {
            pos.active_turn().set_flag(td::KTM_USED, true);
            pos.g.pass_coordinate = Coord::NONE;
            Some(A::KickTeamMateMove)
        }
        Some(A::HandOver | A::HandOverMove) if hit_team_mate => Some(A::HandOverMove),
        Some(A::Pass | A::PassMove) if hit_team_mate => {
            pos.g.pass_coordinate = Coord::NONE;
            pos.acting.set_flag(ap::HAS_PASSED, false);
            Some(A::Pass)
        }
        Some(A::ThrowTeamMate | A::ThrowTeamMateMove) if removed && hit_team_mate => {
            pos.active_turn().set_flag(td::TTM_USED, true);
            pos.g.pass_coordinate = Coord::NONE;
            Some(A::ThrowTeamMateMove)
        }
        Some(A::Blitz | A::BlitzMove) => {
            if let Some(state) = pos.board.state(defender) {
                pos.board.set_state(defender, state.remove_all_target_selections());
            }
            None
        }
        Some(a @ (A::Block | A::ViciousVines)) if block_defender == defender as i16 + 1 => Some(a),
        Some(A::MultipleBlock) => {
            fx.publish(ParamKey::PlayerIdToRemove, defender as i32);
            if let Some(state) = pos.board.state(defender) {
                pos.board.set_state(defender, state.change_selected_block_target(false));
            }
            None
        }
        _ => None,
    }
}

/// `handle_command`: the chosen target is lashed out at; the answer to the lash-out question
/// (Primal Savagery: `attack_opponent`, the skill marked used when it is used) and a re-roll
/// answer (a declined offer clears the source) run the step again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == crate::rules::act::SAVAGERY_TARGET {
        // `pending_target_coordinate` is taken only in `start`; `state.player_id` comes first
        // in the hook.
        return lash_out(ctx, e, fx, a.a as Slot);
    }
    if a.kind == crate::rules::act::USE_SKILL {
        // Another skill runs the hook again unchanged, which is not held.
        let slot = ctx.pos.acting.slot;
        if a.b != SkillId::PrimalSavagery as i16 || slot == NO_SLOT {
            return Flow::Unported;
        }
        let used = a.a != 0;
        set_attack(e, if used { ATTACK_OPPONENTS } else { ATTACK_TEAM_MATES });
        // The question is answered: the step waits, if at all, for the target choice.
        e.phase &= !PH_PRIMAL;
        // `markUsed` on the player (not the activation's set).
        if used {
            ctx.pos.used[slot as usize].insert(SkillId::PrimalSavagery);
            // `ReportSkillUse(acting, Primal Savagery, true, LASH_OUT_AGAINST_OPPONENT)`.
            if D::RECORDS {
                use crate::report::{su, Rep};
                ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::PrimalSavagery, used: true, use_: su::LASH_OUT_AGAINST_OPPONENT, null_skill: false });
            }
        }
        return start(ctx, e, fx);
    }
    // With a target list the step waits for the choice; any other answer there re-enters the
    // failure branch with the lash-out answer set, which is not held.
    if (e.p[END_TURN] >> IDS_SHIFT) & IDS_MASK != 0 || !reroll::answer(&mut e.p[END_TURN], RR_SHIFT, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`: GOTO_LABEL_ON_FAILURE, TARGET_COORDINATE, BLOCK_DEFENDER_ID,
/// THROWN_PLAYER_ID and END_TURN are stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::TargetCoordinate => e.p[TARGET] = p.v as i16 ^ NO_TARGET,
        ParamKey::BlockDefenderId => e.p[BLOCK_DEFENDER] = player_word(p.v),
        ParamKey::ThrownPlayerId => e.p[THROWN_PLAYER] = player_word(p.v),
        ParamKey::EndTurn => e.p[END_TURN] = (e.p[END_TURN] & !1) | (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::SkillSet;

    const STEP: StepId = StepId::AnimalSavagery;
    const SKILL: SkillId = SkillId::AnimalSavagery;
    const P: u8 = 3;

    /// The dice of a test: the listed rolls, in order. A roll the test did not list panics.
    struct Fixed {
        rolls: &'static [i32],
        n: usize,
    }

    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            let r = self.rolls[self.n];
            self.n += 1;
            r
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.n as u64
        }
    }

    /// A standing, active player `P` with the skill at (5,5), acting with `action`, in a
    /// regular home turn.
    fn ctx(rolls: &'static [i32], action: PlayerAction) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        pos.players[P as usize].set_skills(skills);
        pos.acting.slot = P;
        pos.acting.action = Some(action);
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn entry(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(STEP);
        for &(key, v) in params {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<Fixed>) -> Flow {
        let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
        let before = e;
        let mut fx = Fx::new();
        let flow = start(c, &mut e, &mut fx);
        assert_eq!(e, before);
        assert!(fx.pushed().is_empty());
        flow
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.acting.used_skills.is_empty());
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c), Flow::Next);
    }

    #[test]
    fn turn_modes_without_negative_traits_skip_the_roll() {
        for mode in [
            TurnMode::KickoffReturn,
            TurnMode::PassBlock,
            TurnMode::DumpOffPassBlock,
            TurnMode::BombHome,
            TurnMode::BombHomeBlitz,
            TurnMode::BombAway,
            TurnMode::BombAwayBlitz,
        ] {
            let mut c = ctx(&[], PlayerAction::Move);
            c.pos.g.turn_mode = mode;
            assert_eq!(run(&mut c), Flow::Next, "{mode:?}");
            assert!(c.pos.acting.used_skills.is_empty());
        }
    }

    /// `acting_skill_used`: used this activation, or marked on the player.
    #[test]
    fn a_used_skill_is_not_rolled_again() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.used_skills.insert(SKILL);
        assert_eq!(run(&mut c), Flow::Next);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.used[P as usize].insert(SKILL);
        assert_eq!(run(&mut c), Flow::Next);
        assert!(c.pos.acting.used_skills.is_empty());
    }

    /// 2+ on a blitz or block action, 4+ on anything else; a passed roll marks the skill on the
    /// acting player and goes on.
    #[test]
    fn a_passed_roll_goes_on() {
        for action in [
            PlayerAction::BlitzMove,
            PlayerAction::KickEmBlitz,
            PlayerAction::KickEmBlock,
            PlayerAction::Blitz,
            PlayerAction::Block,
            PlayerAction::ViciousVines,
            PlayerAction::BreatheFire,
            PlayerAction::Chainsaw,
            PlayerAction::Stab,
            PlayerAction::ProjectileVomit,
            PlayerAction::Chomp,
            PlayerAction::MultipleBlock,
            PlayerAction::StandUpBlitz,
        ] {
            let mut c = ctx(&[2], action);
            assert_eq!(run(&mut c), Flow::Next, "{action:?}");
            assert_eq!(c.dice.n, 1);
            assert!(c.pos.acting.used_skills.has(SKILL));
            assert!(c.pos.used[P as usize].is_empty());
            assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        }
        for action in [PlayerAction::Move, PlayerAction::Pass, PlayerAction::StandUp] {
            for roll in [&[4][..], &[5], &[6]] {
                assert_eq!(run(&mut ctx(roll, action)), Flow::Next, "{action:?}");
            }
        }
    }

    /// `no_adjacent_targets_cancels_action_bb2025`, `blitz_action_sets_blitz_used`,
    /// `pass_action_sets_pass_used`, `clears_pass_coordinate`: a failed roll with nobody to lash
    /// out at cancels the action and goes to the failure label with END_PLAYER_ACTION.
    #[test]
    fn a_failed_roll_with_no_target_cancels_the_action() {
        use crate::pstate::BIT_CONFUSED;
        use crate::state::{td, ts, TargetSel};
        for (roll, action, flag) in [
            (&[1][..], PlayerAction::Blitz, td::BLITZ_USED),
            (&[1], PlayerAction::Move, 0),
            (&[3], PlayerAction::Move, 0),
            (&[3], PlayerAction::PassMove, td::PASS_USED),
            (&[2], PlayerAction::HandOver, td::HAND_OVER_USED),
            (&[2], PlayerAction::Foul, td::FOUL_USED),
            (&[2], PlayerAction::ThrowTeamMate, td::TTM_USED),
        ] {
            let mut c = ctx(roll, action);
            c.pos.g.pass_coordinate = Coord::new(1, 1);
            c.pos.target = Some(TargetSel::NEW);
            // An opponent next to him and a prone team-mate are no targets.
            c.pos.board.set_coord(40, Coord::new(6, 5));
            c.pos.board.set_state(40, PState(STANDING));
            c.pos.board.set_coord(4, Coord::new(4, 5));
            c.pos.board.set_state(4, PState(PRONE));
            let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
            let before = e;
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_SELECTING), "{action:?}");
            // `attack_opponent = Some(false)`.
            assert_eq!(attack(&e), ATTACK_TEAM_MATES);
            set_attack(&mut e, ATTACK_UNSET);
            assert_eq!(e, before);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
            assert!(fx.published(1).is_none());
            assert_eq!(c.dice.n, 1);
            assert!(c.pos.acting.used_skills.has(SKILL));
            assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_CONFUSED)));
            assert_eq!(c.pos.turn[0].flags, flag, "{action:?}");
            assert_eq!(c.pos.turn[0].blitzing, if flag == td::BLITZ_USED { P } else { NO_SLOT });
            assert_eq!(c.pos.g.pass_coordinate, Coord::NONE);
            assert_eq!(c.pos.target.unwrap().status, ts::FAILED);
        }
        // `a_standing_up_savage_with_no_target_is_confused_from_the_switch_on`: PRONE, confused.
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_MOVING as i32)]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::END_MOVING));
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_CONFUSED)));
        // Sneakiest of the Lot keeps the team's foul.
        let mut c = ctx(&[1], PlayerAction::FoulMove);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::SneakiestOfTheLot);
        c.pos.players[P as usize].set_skills(skills);
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Goto(Label::None));
        assert_eq!(c.pos.turn[0].flags, 0);
    }

    const MATE: u8 = 4;

    /// A standing team-mate of armour 9 next to the savage.
    fn with_mate(c: &mut Ctx<Fixed>, slot: u8, at: Coord) {
        c.pos.board.set_coord(slot, at);
        c.pos.board.set_state(slot, PState(STANDING));
        c.pos.players[slot as usize].stats[crate::state::stat::AV] = 9;
    }

    /// `single_adjacent_opponent_auto_lashes_out`, `lash_out_sets_defender_and_reports`,
    /// `lash_out_publishes_steady_footing_context_bb2025`,
    /// `lash_out_publishes_old_defender_as_gaze_victim`: the one team-mate is lashed out at; the
    /// activation ends (the option's default).
    #[test]
    fn the_one_team_mate_is_lashed_out_at() {
        use crate::enums::ApothecaryMode;
        use crate::injury::{kind, Injury};
        use crate::pstate::STUNNED;
        use crate::state::td;
        // The armour holds: 4 + 4 against 9.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Blitz);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        c.pos.g.defender = 40;
        with_mate(&mut c, MATE, Coord::new(6, 5));
        let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_MOVING as i32)]);
        let before = e;
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(attack(&e), ATTACK_TEAM_MATES);
        set_attack(&mut e, ATTACK_UNSET);
        assert_eq!(e, before);
        assert_eq!((c.dice.n, c.pos.g.defender), (3, MATE));
        let injury = Injury { defender: MATE, mode: ApothecaryMode::AnimalSavagery, attacker: P, kind: kind::BLOCK, ..Injury::FALL };
        let context = |injury| DropCtx {
            injury,
            end_turn: false,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::GazeVictimId, v: 40 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::UseAlternateLabel, v: 1 }));
        assert_eq!(fx.published(3), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(context(injury)).pack() }));
        assert!(fx.published(4).is_none());
        // The savage stands inactive, not confused; the blitz is spent; the mate still stands.
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING)));
        assert_eq!(c.pos.board.state(MATE), Some(PState(STANDING)));
        assert_eq!((c.pos.turn[0].flags, c.pos.turn[0].blitzing), (td::BLITZ_USED, P));
        // Mighty Blow breaks the armour the dice did not (4 + 4 + 1 against 9) and stays off the
        // injury roll (3 + 4 = 7: stunned). No old defender: no GAZE_VICTIM_ID.
        let mut c = ctx(&[3, 4, 4, 3, 4], PlayerAction::Move);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::MightyBlow);
        c.pos.players[P as usize].set_skills(skills);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        with_mate(&mut c, MATE, Coord::new(4, 4));
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut entry(&[]), &mut fx), Flow::Next);
        assert_eq!(c.dice.n, 5);
        let broken = Injury { base: STUNNED, armor_broken: true, ..injury };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(context(broken)).pack() }));
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        assert_eq!(c.pos.turn[0].flags, 0);
    }

    /// `multiple_adjacent_opponents_prompts_player_choice`,
    /// `player_choice_response_lashes_out_at_chosen_target`,
    /// `adjacent_targets_includes_defender_on_team_when_adjacent`: several targets wait for the
    /// choice with their number; the choice is lashed out at.
    #[test]
    fn several_team_mates_wait_for_the_choice() {
        use crate::rules::act;
        let mut c = ctx(&[1, 6, 6, 1, 1], PlayerAction::Move);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        with_mate(&mut c, MATE, Coord::new(6, 5));
        with_mate(&mut c, 5, Coord::new(4, 5));
        // A prone team-mate counts as the game's defender; a far one does not.
        with_mate(&mut c, 6, Coord::new(5, 6));
        c.pos.board.set_state(6, PState(PRONE));
        c.pos.g.defender = 6;
        with_mate(&mut c, 7, Coord::new(9, 9));
        let mut e = entry(&[(ParamKey::EndTurn, 1)]);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[END_TURN], 1 | 3 << IDS_SHIFT | ATTACK_TEAM_MATES << ATTACK_SHIFT);
        assert!(fx.published(0).is_none());
        assert_eq!((c.dice.n, c.pos.g.defender), (1, 6));
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        // Another answer is not held.
        let mut other = e;
        assert_eq!(command(&mut c, &mut other, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SAVAGERY_TARGET, 5, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.n, c.pos.g.defender), (5, 5));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::GazeVictimId, v: 6 }));
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING)));
        // The thrown player is a target wherever he is.
        let mut c = ctx(&[1], PlayerAction::ThrowTeamMate);
        with_mate(&mut c, MATE, Coord::new(6, 5));
        with_mate(&mut c, 7, Coord::new(9, 9));
        let mut e = entry(&[(ParamKey::ThrownPlayerId, 7)]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[END_TURN], 2 << IDS_SHIFT | ATTACK_TEAM_MATES << ATTACK_SHIFT);
    }

    /// m37 round 10, step_animal_savagery.rs `fallback_action_blitz_removes_target_selections`,
    /// `fallback_action_block_same_defender_keeps_action`,
    /// `fallback_action_block_different_defender_clears_action`,
    /// `fallback_action_multiple_block_publishes_player_id_to_remove`,
    /// `fallback_action_throw_team_mate_sets_ttm_used_bb2025_and_pass_used_bb2020` (bb2025).
    #[test]
    fn the_fallback_action_of_each_action() {
        use crate::pstate::BIT_SELECTED_BLITZ_TARGET;
        use crate::state::td;
        const DEF: Slot = 40;
        let mut c = ctx(&[], PlayerAction::Blitz);
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        c.pos.board.set_state(DEF, PState(STANDING | BIT_SELECTED_BLITZ_TARGET));
        let mut fx = Fx::new();
        assert_eq!(fallback_action(&mut c.pos, &mut fx, DEF, 0, false, false), None);
        assert!(fx.published(0).is_none());
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING)));
        c.pos.acting.action = Some(PlayerAction::Block);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, DEF, DEF as i16 + 1, false, false), Some(PlayerAction::Block));
        assert_eq!(fallback_action(&mut c.pos, &mut fx, DEF, 5, false, false), None);
        c.pos.acting.action = Some(PlayerAction::MultipleBlock);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, DEF, 0, false, false), None);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::PlayerIdToRemove, v: DEF as i32 }));
        c.pos.acting.action = Some(PlayerAction::ThrowTeamMate);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, MATE, 0, true, false), None);
        assert_eq!(c.pos.turn[0].flags & td::TTM_USED, 0);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, MATE, 0, true, true), Some(PlayerAction::ThrowTeamMateMove));
        assert_eq!(c.pos.turn[0].flags & (td::TTM_USED | td::PASS_USED), td::TTM_USED);
        c.pos.acting.action = Some(PlayerAction::KickTeamMate);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, MATE, 0, true, false), Some(PlayerAction::KickTeamMateMove));
        assert_ne!(c.pos.turn[0].flags & td::KTM_USED, 0);
        c.pos.acting.action = Some(PlayerAction::HandOver);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, MATE, 0, true, false), Some(PlayerAction::HandOverMove));
        assert_eq!(fallback_action(&mut c.pos, &mut fx, MATE, 0, false, false), None);
        c.pos.acting.action = Some(PlayerAction::PassMove);
        c.pos.acting.set_flag(ap::HAS_PASSED, true);
        c.pos.g.pass_coordinate = Coord::new(9, 9);
        assert_eq!(fallback_action(&mut c.pos, &mut fx, MATE, 0, true, false), Some(PlayerAction::Pass));
        assert!(!c.pos.acting.flag(ap::HAS_PASSED));
        assert_eq!(c.pos.g.pass_coordinate, Coord::NONE);
    }

    /// m37 round 10, `AnimalSavageryBehaviour::lash_out` with the option off: the catcher of a
    /// pass lashed out at resets the action (RESET_PLAYER_ACTION PASS, USE_ALTERNATE_LABEL, no
    /// thrown player coordinate) and the savage stays active; the thrown player of a throw who
    /// stays in gives the context the two victim state keys; an opponent hit in a move empties
    /// the move stack.
    #[test]
    fn the_lash_out_with_the_option_off_goes_on() {
        // The catcher (the pending target square), the one team-mate next to him.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Pass);
        with_mate(&mut c, MATE, Coord::new(6, 5));
        let mut e = entry(&[(ParamKey::TargetCoordinate, Coord::new(6, 5).pack() as i32)]);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::ResetPlayerAction, v: PlayerAction::Pass as i32 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::UseAlternateLabel, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::ThrownPlayerCoordinate, v: Coord::NONE.pack() as i32 }));
        let Some(Sfc::Drop(d)) = fx.published(3).and_then(|p| Sfc::unpack(p.v)) else { panic!("no context") };
        assert!(!d.savagery_thrown_keys());
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        // The thrown player, not out: the victim state keys.
        let mut c = ctx(&[1, 4, 4], PlayerAction::ThrowTeamMate);
        with_mate(&mut c, MATE, Coord::new(6, 5));
        let mut e = entry(&[(ParamKey::ThrownPlayerId, MATE as i32)]);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let Some(Sfc::Drop(d)) = fx.published(0).and_then(|p| Sfc::unpack(p.v)) else { panic!("no context") };
        assert!(d.savagery_thrown_keys());
        // An opponent (Primal Savagery used) hit in a move: the move stack is emptied.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Move);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::PrimalSavagery);
        c.pos.players[P as usize].set_skills(skills);
        with_mate(&mut c, 40, Coord::new(6, 5));
        let mut e = entry(&[]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Fx::new();
        assert_eq!(command(&mut c, &mut e, &Action::new(crate::rules::act::USE_SKILL, 1, SkillId::PrimalSavagery as i16), &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::MoveStack, v: 0 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::UseAlternateLabel, v: 1 }));
    }

    /// `AnimalSavageryBehaviour::lash_out` at a team-mate who holds the ball, with
    /// `standing_up_command::clears_standing_up_flag` and
    /// `animal_savagery_control_command::publishes_use_alternate_label_and_thrown_player_coord`:
    /// nothing is cancelled yet, the context ends the turn and carries the three commands; the
    /// Steady Footing step runs them (no longer standing up, the action's flag, the alternate
    /// label, no thrown player coordinate) before the context.
    #[test]
    fn a_team_mate_with_the_ball_ends_the_turn_through_the_commands() {
        use crate::enums::ApothecaryMode;
        use crate::injury::{kind, Injury};
        use crate::state::td;
        let mut c = ctx(&[1, 4, 4], PlayerAction::Blitz);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        with_mate(&mut c, MATE, Coord::new(6, 5));
        c.pos.g.ball = Coord::new(6, 5);
        c.pos.g.ball_in_play = true;
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut entry(&[]), &mut fx), Flow::Next);
        let injury = Injury { defender: MATE, mode: ApothecaryMode::AnimalSavagery, attacker: P, kind: kind::BLOCK, ..Injury::FALL };
        let d = DropCtx {
            injury,
            end_turn: true,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::DropSavageryControl(d).pack() }));
        assert!(fx.published(1).is_none());
        // The savage is still active and standing up; the blitz is not spent yet.
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.acting.flag(ap::STANDING_UP));
        assert_eq!(c.pos.turn[0].flags, 0);
        // The Steady Footing step of the mode ANIMAL_SAVAGERY.
        let mut sf = Entry::new(StepId::SteadyFooting);
        sf.p[crate::steps::steady_footing::APOTHECARY_MODE] = ApothecaryMode::AnimalSavagery as i16 + 1;
        crate::steps::steady_footing::set_context(&mut sf, Sfc::DropSavageryControl(d).pack());
        let mut fx = Fx::new();
        assert_eq!(crate::steps::steady_footing::start(&mut c, &mut sf, &mut fx), Flow::Next);
        assert!(!c.pos.acting.flag(ap::STANDING_UP));
        assert_eq!((c.pos.turn[0].flags, c.pos.turn[0].blitzing), (td::BLITZ_USED, P));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::UseAlternateLabel, v: 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::ThrownPlayerCoordinate, v: Coord::NONE.pack() as i32 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::DropPlayerContext, v: d.pack() }));
        assert!(fx.published(3).is_none());
    }

    /// `use_skill_lash_out_sets_attack_opponent`, `use_skill_lash_out_adds_skill_use_report`,
    /// `use_skill_not_used_does_not_add_report`: a player with Primal Savagery and an opponent
    /// next to him is asked; used, the skill is marked on the player and the one opponent is
    /// lashed out at (a team-mate holding the ball is no target then, and the opponent ends
    /// nothing); declined, the team-mates are the targets.
    #[test]
    fn primal_savagery_asks_and_lashes_out_at_an_opponent() {
        use crate::rules::act;
        let primal = |c: &mut Ctx<Fixed>| {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SKILL);
            skills.insert(SkillId::PrimalSavagery);
            c.pos.players[P as usize].set_skills(skills);
            c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
            with_mate(c, MATE, Coord::new(4, 5));
            with_mate(c, 40, Coord::new(6, 5));
        };
        let mut c = ctx(&[1, 4, 4], PlayerAction::Move);
        primal(&mut c);
        assert!(c.pos.players[P as usize].has_prop(prop::CAN_LASH_OUT_AGAINST_OPPONENTS));
        let mut e = entry(&[]);
        let before = e;
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        // (m37 r10) Nothing but the mark of the question.
        assert_eq!((e.p, e.phase), (before.p, PH_PRIMAL));
        assert!(primal_question(&c.pos, &e));
        assert!(fx.published(0).is_none());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::PrimalSavagery as i16), &mut fx), Flow::Next);
        assert_eq!((c.dice.n, c.pos.g.defender), (3, 40));
        assert!(c.pos.used[P as usize].has(SkillId::PrimalSavagery));
        assert!(!c.pos.acting.used_skills.has(SkillId::PrimalSavagery));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        // Declined: the one team-mate.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Move);
        primal(&mut c);
        let mut e = entry(&[]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, SkillId::PrimalSavagery as i16), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.defender, MATE);
        assert!(c.pos.used[P as usize].is_empty());
        // Another skill is not held.
        let mut c = ctx(&[1], PlayerAction::Move);
        primal(&mut c);
        let mut e = entry(&[]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Dodge as i16), &mut Fx::new()), Flow::Unported);
        // Used before: no question, the team-mate.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Move);
        primal(&mut c);
        c.pos.used[P as usize].insert(SkillId::PrimalSavagery);
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.defender, MATE);
        // No opponent next to him: no question.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Move);
        primal(&mut c);
        c.pos.board.set_coord(40, Coord::new(9, 9));
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.defender, MATE);
    }

    /// A failed roll with a team re-roll waits with the re-roll state beside the end-turn bit.
    /// An accept spends the re-roll and rolls again; a decline and a second failure go to the
    /// (unported) failure branch.
    #[test]
    fn the_re_roll_of_a_failed_roll() {
        use crate::rules::act;
        let waiting = |rolls: &'static [i32]| {
            let mut c = ctx(rolls, PlayerAction::Move);
            c.pos.turn[0].rerolls = 2;
            let mut e = entry(&[(ParamKey::EndTurn, 1)]);
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert_eq!(e.p[END_TURN] & 1, 1);
            assert_eq!(reroll::action_of(e.p[END_TURN], RR_SHIFT), action::ANIMAL_SAVAGERY);
            assert_eq!(reroll::source_of(e.p[END_TURN], RR_SHIFT), reroll::source::TEAM);
            assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (1, 2));
            (c, e, fx)
        };
        let (mut c, mut e, mut fx) = waiting(&[3, 4]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e, mut fx) = waiting(&[3, 3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::None));
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e, mut fx) = waiting(&[3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::None));
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (1, 2));
        assert_eq!(reroll::source_of(e.p[END_TURN], RR_SHIFT), reroll::source::NONE);
        let (mut c, mut e, mut fx) = waiting(&[3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
        // (m37 r10) A Primal Savagery player: the re-roll offer is no question; the re-roll
        // accepted and failed again, the question, although the re-roll state still reads
        // ANIMAL_SAVAGERY with the team re-roll and one is left (star oracle: five agent misses).
        let mut c = ctx(&[3, 3, 4, 4], PlayerAction::Move);
        c.pos.turn[0].rerolls = 2;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::PrimalSavagery);
        c.pos.players[P as usize].set_skills(skills);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        with_mate(&mut c, MATE, Coord::new(4, 5));
        with_mate(&mut c, 40, Coord::new(6, 5));
        let mut e = entry(&[]);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(!primal_question(&c.pos, &e));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        assert_eq!(reroll::source_of(e.p[END_TURN], RR_SHIFT), reroll::source::TEAM);
        assert_eq!(reroll::offer(&c.pos, action::ANIMAL_SAVAGERY, false), Offer::Asked);
        assert!(primal_question(&c.pos, &e));
        // Answered: no question any more (the step goes on to the lash-out).
        let mut d = e;
        let _ = command(&mut c, &mut d, &Action::new(act::USE_SKILL, 0, SkillId::PrimalSavagery as i16), &mut fx);
        assert_eq!(d.phase & PH_PRIMAL, 0);
    }

    /// `start`: a pending target coordinate becomes the catcher, whatever else the step does.
    #[test]
    fn the_target_coordinate_becomes_the_catcher() {
        // The square (0,0) is a coordinate like any other.
        for (at, slot) in [(Coord::new(8, 8), 7u8), (Coord::new(0, 0), 0u8)] {
            let mut c = ctx(&[], PlayerAction::Pass);
            c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
            c.pos.board.set_coord(slot, at);
            c.pos.board.set_state(slot, PState(STANDING));
            let mut e = entry(&[(ParamKey::TargetCoordinate, at.pack() as i32)]);
            assert_ne!(e.p[TARGET], 0);
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!((e.p[TARGET], e.p[CATCHER]), (0, slot as i16 + 1));
        }
        // An empty square: no catcher.
        let mut c = ctx(&[], PlayerAction::Pass);
        c.pos.g.turn_mode = TurnMode::PassBlock;
        let mut e = entry(&[(ParamKey::TargetCoordinate, Coord::new(9, 9).pack() as i32)]);
        e.p[CATCHER] = 5;
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((e.p[TARGET], e.p[CATCHER]), (0, 0));
        // No pending coordinate: the catcher stays.
        let mut c = ctx(&[], PlayerAction::Pass);
        c.pos.acting.slot = NO_SLOT;
        let mut e = Entry::new(STEP).with(CATCHER, 5);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[CATCHER], 5);
    }

    /// `set_parameter`: the five keys; a new entry holds none of the players.
    #[test]
    fn the_parameters_are_stored() {
        let e = Entry::new(STEP);
        assert_eq!(e.p, [0; crate::stack::PAYLOAD]);
        let mut e = entry(&[
            (ParamKey::GotoLabelOnFailure, Label::END_MOVING as i32),
            (ParamKey::BlockDefenderId, 0),
            (ParamKey::ThrownPlayerId, 9),
            (ParamKey::EndTurn, 1),
        ]);
        assert_eq!(e.p, [Label::END_MOVING as i16, 1, 10, 1, 0, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: NO_PLAYER as i32 }), Recv::Pass);
        assert_eq!(e.p[THROWN_PLAYER], 0);
        let before = e;
        for key in [ParamKey::EndPlayerAction, ParamKey::GazeVictimId, ParamKey::GotoLabelOnEnd] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
