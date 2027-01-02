//! `StepSteadyFooting`: `ffb-engine/src/step/bb2025/shared/step_steady_footing.rs`.
//!
//! Ported: the step without a steady-footing context, which goes on and changes nothing;
//! every parameter it stores while it waits on the stack; and the failure (`fail`) with a
//! context the fast core made (`injury::Sfc`), for a player who cannot avoid falling: a
//! deferred drop is made first (`injury::drop_player`), then DROP_PLAYER_CONTEXT or
//! INJURY_TYPE is published, ATTACKER_ALREADY_DOWN for the mode ATTACKER, and the step goes
//! to its failure label (or on).
//!
//! The Steady Footing roll of the acting player in his own activation (standing, not
//! confused or hypnotized, the step not skipped): the skill-use question (`act::USE_SKILL`),
//! one d6 that succeeds on a 6, the one re-roll offer of a failed roll (`reroll::offer`, the
//! team re-roll as its source) and its answer. Success takes END_TURN and END_PLAYER_ACTION
//! back for a player of the playing team, clears the catch mode for a ball carrier (unless a
//! push onto the ball or a ball knocked loose said to keep it), restores the old defender
//! state, turns a FALLING attacker MOVING, and goes to the success label (or on).
//!
//! A player without the skill Steady Footing (the one bb2025 skill that registers
//! `canAvoidFallingDown`; Ball and Chain only names it as a conflict) has no skill to use and
//! falls; so does a step with no player (m37, 12-27).
//!
//! The success of a Special Effect step loaded from the engine (`revertEndTurn` is not in its
//! JSON) reads the value off the label END_SPECIAL_EFFECT, which only that sequence gives.
//!
//! Unported: a re-roll use that `reroll` does not decide, a command other than the three
//! answers, and a context of another kind (`Recv::Unknown`).
//!
//! The context is taken (consumed) when the step has no mode or the context's mode, and rests
//! in word 5 and above the `skip` bit of word 4 until the step's `start`. That is mostly the
//! same run; the ATTACKER step of a block in which both players fall waits with its context
//! below the defender's apothecary prompt, so the bridge loads `steadyFootingContext`
//! (`FieldKind::SteadyFooting`).
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the old defender
//! state (the `PlayerState` id, 0 = none), the apothecary mode (discriminant + 1, 0 = none),
//! the two labels, `skip`. Two fields whose engine default is not zero are kept in
//! `Entry::phase`, as "differs from the default" bits: `removeCatchMode` (default true) and
//! `revertEndTurn` (default true, not in the engine's JSON).
//!
//! Not held: `playerId`. The engine overwrites it when a context arrives, and reads it only
//! with a context, so without one it is dead state.

use crate::board::{Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, Label, ParamKey, SkillId, TurnMode};
use crate::injury::{drop_player, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PState, FALLING, HIT_ON_GROUND, MOVING};
use crate::reroll::{self, Offer};
use crate::rules::{act, Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// `ApothecaryMode as i16 + 1`; 0 = none.
pub const APOTHECARY_MODE: usize = 1;
pub const GOTO_ON_FAILURE: usize = 2;
pub const GOTO_ON_SUCCESS: usize = 3;
/// Bit 0: `skip`. Bits 1 to 15: bits 16 to 30 of the context taken (0 at every decision).
pub const SKIP: usize = 4;
/// The low 16 bits of the context taken (`Sfc::pack`); 0 at every decision the fast core
/// plays (see `crate::injury`).
pub const CONTEXT: usize = 5;

/// `Entry::phase`: `removeCatchMode` is false.
pub const PH_KEEP_CATCH_MODE: u8 = 1 << 0;
/// `Entry::phase`: `revertEndTurn` is false.
pub const PH_KEEP_END_TURN: u8 = 1 << 1;

/// `ApothecaryMode::get_name` by discriminant + 1; the first entry stands for "none".
pub const APOTHECARY_MODE_NAMES: &[&str] = &[
    "",
    "attacker",
    "away",
    "crowdPush",
    "defender",
    "feeding",
    "home",
    "specialEffect",
    "thrownPlayer",
    "kickedPlayer",
    "hitPlayer",
    "catcher",
    "trapDoor",
    "animalSavagery",
    "droppedByOwnPlayer",
    "quickBite",
    "squigRage",
];

/// `playerId` and `removeCatchMode` are known keys whose value no payload word takes: they are
/// listed first on a word the next field overwrites (`FieldKind::NonEmpty` loads 0 for them).
pub const FIELDS: &[Field] = &[
    Field::new("playerId", OLD_DEFENDER_STATE, FieldKind::NonEmpty, 0),
    Field::new("removeCatchMode", OLD_DEFENDER_STATE, FieldKind::PhaseWhenFalse, 0).written(PH_KEEP_CATCH_MODE),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::new("apothecaryMode", APOTHECARY_MODE, FieldKind::Names(APOTHECARY_MODE_NAMES), 0),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS).packed(0, 8),
    Field::flag("skillUsed", ANSWER).plus_one().packed(SKILL_SHIFT, 2),
    Field::new("reRolledAction", ANSWER, FieldKind::Names(&["Steady Footing"]), 0).plus_one().packed(10, 1),
    Field::new("reRollSource", ANSWER, FieldKind::Names(&["Team ReRoll"]), 0).plus_one().packed(11, 1),
    Field::bit("skip", SKIP, 0),
    Field::new("steadyFootingContext", CONTEXT, FieldKind::SteadyFooting, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// The word of the success label (its low eight bits) holds the answers above it: `skillUsed`
/// (unset 0, false 1, true 2) at [`SKILL_SHIFT`], then "the re-rolled action is STEADY_FOOTING"
/// ([`RR_ACTION`]) and "the re-roll source is the team re-roll" ([`RR_SOURCE`]).
pub const ANSWER: usize = GOTO_ON_SUCCESS;
const LABEL_MASK: i16 = 0xff;
pub const SKILL_SHIFT: u8 = 8;
pub const RR_ACTION: i16 = 1 << 10;
pub const RR_SOURCE: i16 = 1 << 11;

fn mode_is(e: &Entry, mode: ApothecaryMode) -> bool {
    e.p[APOTHECARY_MODE] == mode as i16 + 1
}

/// The context taken and not yet handled (`Sfc::pack`, 31 bits): 16 in its word, 15 above
/// the `skip` bit.
fn context(e: &Entry) -> Option<Sfc> {
    Sfc::unpack(e.p[CONTEXT] as u16 as i32 | ((e.p[SKIP] as u16 >> 1) as i32) << 16)
}

/// Stores a packed context (`Sfc::pack`; 0 = none) in the entry.
pub fn set_context(e: &mut Entry, v: i32) {
    e.p[CONTEXT] = v as u16 as i16;
    e.p[SKIP] = (e.p[SKIP] as u16 & 1 | ((v >> 16 & 0x7fff) as u16) << 1) as i16;
}

fn skip(e: &Entry) -> bool {
    e.p[SKIP] & 1 != 0
}

/// `start` (`execute_step`): no context, the next step; with one, the fall (`fail`) of a
/// player who cannot avoid it.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Some(c) = context(e) else { return Flow::Next };
    // `player_id = context.get_player_id()`, else the acting player.
    let slot = match c.drop_context() {
        None => ctx.pos.acting.slot,
        Some(d) => d.injury.defender,
    };
    // No player (a context without one and no acting player): the engine's step falls.
    if slot == NO_SLOT {
        return fail(ctx, e, fx, c);
    }
    let pos = &mut ctx.pos;
    let p = &pos.players[slot as usize];
    // The engine looks for a skill that registers `canAvoidFallingDown`: Steady Footing is the
    // only bb2025 one (Ball and Chain lists it as a conflicting property only), so anyone
    // else has no skill and falls.
    let skilled = p.has_prop(prop::CAN_AVOID_FALLING_DOWN) && p.has_skill(SkillId::SteadyFooting);
    if !skip(e) && skilled {
        // `is_during_activation`; in a bomb turn only the original bombardier's. Head
        // StepSteadyFooting.java:186 (engine 0764211c5) has no condition on the context's kind:
        // a context that reaches the step in the own activation is asked. The rocks bypass the
        // step by never publishing STEADY_FOOTING_CONTEXT (`stalling_player::handle_staller`,
        // `throw_a_rock`: DROP_PLAYER_CONTEXT; seed 9904092).
        let mode = pos.g.turn_mode;
        let own_activation = pos.acting.slot == slot
            && !matches!(mode, TurnMode::PassBlock | TurnMode::DumpOffPassBlock | TurnMode::KickoffReturn)
            && (!crate::injury::is_bomb_turn(mode) || pos.g.original_bombardier == slot);
        // No state on the pitch counts as HIT_ON_GROUND.
        let stands = pos.board.state(slot).is_some_and(|s| {
            !s.is_hypnotized() && !s.is_confused() && s.base() != HIT_ON_GROUND && !s.is_prone_or_stunned()
        });
        if own_activation && stands {
            let answer = (e.p[ANSWER] >> SKILL_SHIFT) & 3;
            // `ReportSkillUse(player, Steady Footing, useSkill, AVOID_FALLING)` once answered,
            // unless re-rolled (the re-rolled action with a source).
            if D::RECORDS && answer != 0 && e.p[ANSWER] & (RR_ACTION | RR_SOURCE) != (RR_ACTION | RR_SOURCE) {
                use crate::report::{su, Rep};
                ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::SteadyFooting, used: answer == 2, use_: su::AVOID_FALLING, null_skill: false });
            }
            match answer {
                // The skill-use question.
                0 => {
                    // `DialogSkillUseParameter`, the timer stopped for a player off the acting team.
                    if D::RECORDS {
                        let stop = crate::board::is_home_slot(slot) != ctx.pos.g.home_playing;
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
                    }
                    return Flow::Continue;
                }
                // Declined: the fall.
                1 => {}
                _ => match roll(ctx, e, fx, slot) {
                    Some(flow) => return flow,
                    None => {}
                },
            }
        }
    }
    fail(ctx, e, fx, c)
}

/// The Steady Footing roll (6+) of `slot`, the acting player, with its one re-roll. `None`:
/// the roll stays failed, the player falls.
fn roll<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, slot: Slot) -> Option<Flow> {
    let re_rolling = e.p[ANSWER] & RR_ACTION != 0;
    if re_rolling {
        // A declined offer, or a source that does not work.
        if e.p[ANSWER] & RR_SOURCE == 0 {
            return None;
        }
        // (m37) `use_team` is total.
        if !reroll::use_team_held(&mut ctx.pos, &mut ctx.dice, slot) {
            return None;
        }
    }
    let die = ctx.dice.d6(RollKind::Other);
    // `ReportSteadyFootingRoll(player, successful, roll, 6, reRolled)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::SteadyFootingRoll { slot, ok: reroll::skill_roll_successful(die, 6), roll: die as i8, re_rolled: re_rolling });
    }
    if reroll::skill_roll_successful(die, 6) {
        return Some(succeed(&mut ctx.pos, e, fx, slot));
    }
    if re_rolling {
        return None;
    }
    // `ask_for_reroll_if_available_for` for the acting player: no skill re-rolls the action.
    match reroll::offer(&ctx.pos, reroll::action::NONE, false) {
        Offer::Asked => {
            e.p[ANSWER] |= RR_ACTION | RR_SOURCE;
            if D::RECORDS {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
            }
            Some(Flow::Continue)
        }
        // (Not produced since m37.)
        Offer::Unknown => {
            debug_assert!(false, "reroll offer: Unknown");
            None
        }
        Offer::None => None,
    }
}

/// `succeed`: the player keeps his feet.
fn succeed(pos: &mut Position, e: &mut Entry, fx: &mut Fx, slot: Slot) -> Flow {
    // The context, and the alternate result of an injury modification with it
    // (`Scalars::modified`), is dropped.
    if let Some(i) = context(e).and_then(|c| c.drop_context()).and_then(|d| crate::injury::modified_index(d.injury.mode)) {
        pos.g.modified[i] = 0;
    }
    let success = Label::from_u8((e.p[GOTO_ON_SUCCESS] & LABEL_MASK) as u8);
    // `revertEndTurn` is not in the engine's JSON. The Special Effect sequence, the only bb2025
    // generator with the success label END_SPECIAL_EFFECT, builds the step with `false` on the
    // newest revision (BOMB_TURNOVER_WHEN_DOWN): a step with that label loaded from the engine
    // keeps the turnover too.
    let keep_end_turn = e.phase & PH_KEEP_END_TURN != 0 || success == Label::END_SPECIAL_EFFECT;
    if !keep_end_turn && pos.is_active_team(slot) {
        fx.publish(ParamKey::EndTurn, 0);
        fx.publish(ParamKey::EndPlayerAction, 0);
    }
    if e.phase & PH_KEEP_CATCH_MODE == 0 && has_ball(pos, slot) {
        fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
    }
    let Some(mut state) = pos.board.state(slot) else { return Flow::Unported };
    if e.p[OLD_DEFENDER_STATE] != 0 {
        state = PState::from_word(e.p[OLD_DEFENDER_STATE]);
        pos.board.set_state(slot, state);
    }
    if mode_is(e, ApothecaryMode::Attacker) && state.base() == FALLING {
        pos.board.set_state(slot, state.change_base(MOVING));
    }
    if success != Label::None {
        Flow::Goto(success)
    } else {
        Flow::Next
    }
}

/// `fail`: the player falls.
fn fail<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, c: Sfc) -> Flow {
    // The deferred drop first, its parameters before the context's.
    set_context(e, 0);
    match c {
        Sfc::DropDeferred(d) => {
            if drop_player(ctx, fx, d.injury.defender, true, d.injury.mode).is_err() {
                return Flow::Unported;
            }
            fx.publish(ParamKey::DropPlayerContext, d.pack());
        }
        // `HitPlayerTurnOverCommand`: END_TURN true, before the context.
        Sfc::DropTurnOver(d) => {
            fx.publish(ParamKey::EndTurn, 1);
            fx.publish(ParamKey::DropPlayerContext, d.pack());
        }
        // `DropPlayerFromBombCommand`: the drop; a bomb victim who is not the original
        // bombardier and lies prone or stunned keeps his active flag from before the blast;
        // END_TURN when the command causes the turnover or the drop lost the ball (the
        // suppression is off with the default options), then the context.
        Sfc::DropFromBomb { injury, was_active, causes_turnover } => {
            let slot = injury.defender;
            let before = fx.ops_len();
            if drop_player(ctx, fx, slot, true, injury.mode).is_err() {
                return Flow::Unported;
            }
            // `drop_player` publishes END_TURN last when the ball carrier of the bomb's side
            // dropped it.
            let dropped_ball = fx.ops_len() > before && fx.last_published().is_some_and(|p| p.key == ParamKey::EndTurn);
            let pos = &mut ctx.pos;
            if slot != pos.g.original_bombardier {
                if let Some(s) = pos.board.state(slot) {
                    if s.is_prone_or_stunned() {
                        pos.board.set_state(slot, s.change_active(was_active));
                    }
                }
            }
            if causes_turnover && !dropped_ball {
                fx.publish(ParamKey::EndTurn, 1);
            }
            if let Some(d) = c.drop_context() {
                fx.publish(ParamKey::DropPlayerContext, d.pack());
            }
        }
        // `StandingUpCommand` (no longer standing up), `AnimalSavageryCancelActionCommand`
        // (the turn's flag of the action, no pass coordinate), `AnimalSavageryControlCommand`
        // (USE_ALTERNATE_LABEL, no thrown player coordinate), then the context.
        Sfc::DropSavageryControl(d) => {
            let pos = &mut ctx.pos;
            pos.acting.set_flag(crate::state::ap::STANDING_UP, false);
            crate::steps::animal_savagery::cancel_action(pos);
            fx.publish(ParamKey::UseAlternateLabel, 1);
            fx.publish(ParamKey::ThrownPlayerCoordinate, crate::geom::Coord::NONE.pack() as i32);
            fx.publish(ParamKey::DropPlayerContext, d.pack());
        }
        Sfc::Drop(d) => fx.publish(ParamKey::DropPlayerContext, d.pack()),
        Sfc::Type(t) => fx.publish(ParamKey::InjuryTypeName, t),
    }
    if mode_is(e, ApothecaryMode::Attacker) {
        fx.publish(ParamKey::AttackerAlreadyDown, 1);
    }
    if e.p[GOTO_ON_FAILURE] != 0 {
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
    } else {
        Flow::Next
    }
}

/// `handle_command`: the skill-use answer is stored, a declined re-roll clears the source;
/// then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::USE_SKILL => e.p[ANSWER] = (e.p[ANSWER] & !(3 << SKILL_SHIFT)) | ((a.a != 0) as i16 + 1) << SKILL_SHIFT,
        act::DECLINE_RE_ROLL => e.p[ANSWER] &= !RR_SOURCE,
        act::USE_RE_ROLL => {}
        // The engine runs the step again on any command; the others are not held.
        _ => return Flow::Unported,
    }
    start(ctx, e, fx)
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // Taken and consumed when the step has no mode or the context's
        // (`SteadyFootingContext::get_apothecary_mode`).
        ParamKey::SteadyFootingContext => {
            let Some(c) = Sfc::unpack(p.v) else { return Recv::Unknown };
            if e.p[APOTHECARY_MODE] == 0 || mode_is(e, c.mode()) {
                set_context(e, p.v);
                return Recv::Consumed;
            }
        }
        ParamKey::OldDefenderState => {
            if mode_is(e, ApothecaryMode::Defender) {
                // 0 is "none" in the payload.
                match crate::pstate::PState::to_word(p.v) {
                    Some(w) if w != 0 => e.p[OLD_DEFENDER_STATE] = w,
                    _ => return Recv::Unknown,
                }
            }
        }
        ParamKey::AttackerAlreadyDown => {
            if mode_is(e, ApothecaryMode::Attacker) {
                e.p[SKIP] = e.p[SKIP] & !1 | (p.v != 0) as i16;
            }
        }
        ParamKey::PushedOnBall | ParamKey::BallKnockedLoose => {
            // `remove_catch_mode = !v`
            if p.v != 0 {
                e.phase |= PH_KEEP_CATCH_MODE;
            } else {
                e.phase &= !PH_KEEP_CATCH_MODE;
            }
            return Recv::Consumed;
        }
        // Stored by the engine, dead without a context (see the module text).
        ParamKey::PlayerId => {}
        ParamKey::ApothecaryMode => e.p[APOTHECARY_MODE] = p.v as i16 + 1,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = (e.p[GOTO_ON_SUCCESS] & !LABEL_MASK) | (p.v as i16 & LABEL_MASK),
        ParamKey::RevertEndTurn => {
            if p.v != 0 {
                e.phase &= !PH_KEEP_END_TURN;
            } else {
                e.phase |= PH_KEEP_END_TURN;
            }
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::injury::{fall, DropCtx, Injury};
    use crate::state::Position;

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn with_mode(mode: ApothecaryMode) -> Entry {
        let mut e = Entry::new(StepId::SteadyFooting);
        assert_eq!(give(&mut e, ParamKey::ApothecaryMode, mode as i32), Recv::Pass);
        e
    }

    /// `start_with_no_context_returns_next`: nothing changes, no die.
    #[test]
    fn without_a_context_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        for mut e in [Entry::new(StepId::SteadyFooting), with_mode(ApothecaryMode::HitPlayer)] {
            let before = e;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e, before);
            assert!(fx.pushed().is_empty());
        }
        assert_eq!(c.dice.calls, 0);
    }

    /// The names follow the enum's order.
    #[test]
    fn the_mode_names_follow_the_discriminants() {
        assert_eq!(APOTHECARY_MODE_NAMES.len(), ApothecaryMode::COUNT + 1);
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::Attacker as usize + 1], "attacker");
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::Defender as usize + 1], "defender");
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::HitPlayer as usize + 1], "hitPlayer");
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::SquigRage as usize + 1], "squigRage");
    }

    /// A context the fast core did not make cannot be held.
    #[test]
    fn an_unknown_context_stops_native_play() {
        assert_eq!(give(&mut Entry::new(StepId::SteadyFooting), ParamKey::SteadyFootingContext, 0), Recv::Unknown);
        assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::SteadyFootingContext, 0), Recv::Unknown);
    }

    fn drop_ctx(mode: ApothecaryMode) -> DropCtx {
        DropCtx {
            injury: Injury { defender: 40, mode, base: crate::pstate::STUNNED, armor_broken: true, ..Injury::FALL },
            end_turn: true,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: true,
            already_dropped: true,
            end_turn_without_knockdown: true,
        }
    }

    /// `set_parameter_steady_footing_context_*`: taken and consumed without a mode or with the
    /// context's mode (ATTACKER for an injury type), passed on otherwise.
    #[test]
    fn a_context_is_taken_by_the_step_of_its_mode() {
        let t = Sfc::Type(fall::DODGE).pack();
        let d = Sfc::Drop(drop_ctx(ApothecaryMode::Defender)).pack();
        for (mut e, v, want) in [
            (Entry::new(StepId::SteadyFooting), t, Recv::Consumed),
            (Entry::new(StepId::SteadyFooting), d, Recv::Consumed),
            (with_mode(ApothecaryMode::Attacker), t, Recv::Consumed),
            (with_mode(ApothecaryMode::Defender), t, Recv::Pass),
            (with_mode(ApothecaryMode::Defender), d, Recv::Consumed),
            (with_mode(ApothecaryMode::Attacker), d, Recv::Pass),
        ] {
            let before = e;
            assert_eq!(give(&mut e, ParamKey::SteadyFootingContext, v), want);
            if want == Recv::Consumed {
                assert_eq!(context(&e), Sfc::unpack(v));
                assert_eq!(e.phase & (PH_KEEP_CATCH_MODE | PH_KEEP_END_TURN), 0);
            } else {
                assert_eq!(e, before);
            }
        }
    }

    /// `fail`: the failure label or the next step; the type or the drop-player context goes
    /// out, and ATTACKER_ALREADY_DOWN from the attacker's step. The entry is clean again.
    #[test]
    fn a_player_who_cannot_stay_up_falls() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 3;
        let mut e = Entry::new(StepId::SteadyFooting);
        give(&mut e, ParamKey::GotoLabelOnFailure, Label::FALL_DOWN as i32);
        give(&mut e, ParamKey::PushedOnBall, 1);
        let clean = e;
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::InjuryTypeName, v: fall::GFI }));
        assert!(fx.published(1).is_none());
        assert_eq!(e, clean);

        let d = drop_ctx(ApothecaryMode::Attacker);
        let mut e = with_mode(ApothecaryMode::Attacker);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Drop(d).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DropPlayerContext, v: d.pack() }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::AttackerAlreadyDown, v: 1 }));
        assert_eq!(e, with_mode(ApothecaryMode::Attacker));
        assert_eq!(c.dice.calls, 0);
    }

    /// The dice of a test: the listed rolls, in order.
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

    /// The acting home player 3 with Steady Footing, moving, in a regular home turn, and the
    /// step of a failed rush.
    fn steady(rolls: &'static [i32]) -> (Ctx<Fixed>, Entry) {
        let mut c = Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, crate::geom::Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | crate::pstate::BIT_ACTIVE));
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::SteadyFooting);
        c.pos.players[3].set_skills(skills);
        let mut e = Entry::new(StepId::SteadyFooting);
        give(&mut e, ParamKey::GotoLabelOnFailure, Label::FALL_DOWN as i32);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        (c, e)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// drop_player_from_bomb_command.rs `from_the_switch_a_downed_acting_team_player_raises_the_turnover`,
    /// `restores_active_flag_for_non_bombardier_prone_or_stunned_player`,
    /// `does_not_restore_active_flag_for_original_bombardier`: the bomb's context drops the
    /// player (prone), gives a victim who is not the bombardier his active flag back, raises
    /// END_TURN when the drop causes the turnover (once, also when he lost the ball), and hands
    /// on the already dropped context.
    #[test]
    fn the_bomb_drops_its_victim() {
        use crate::injury::kind;
        let bomb = |base, defender| Injury { defender, mode: ApothecaryMode::SpecialEffect, base, kind: kind::BOMB, ..Injury::FALL };
        for (victim, was_active, causes_turnover, carries) in
            [(5, true, true, false), (5, false, false, false), (3, true, false, false), (5, true, true, true)]
        {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
            c.pos.g.home_playing = true;
            c.pos.g.turn_mode = TurnMode::BombHome;
            c.pos.g.original_bombardier = 3;
            c.pos.acting.slot = 3;
            for s in [3, 5] {
                c.pos.board.set_coord(s, crate::geom::Coord::new(s as i8, 5));
                c.pos.board.set_state(s, PState(crate::pstate::STANDING | crate::pstate::BIT_ACTIVE));
            }
            if carries {
                c.pos.g.ball = crate::geom::Coord::new(victim as i8, 5);
                c.pos.g.ball_in_play = true;
            }
            let ctx = Sfc::DropFromBomb { injury: bomb(crate::pstate::PRONE, victim), was_active, causes_turnover };
            assert_eq!(Sfc::unpack(ctx.pack()), Some(ctx));
            let mut e = Entry::new(StepId::SteadyFooting);
            give(&mut e, ParamKey::GotoLabelOnSuccess, Label::END_SPECIAL_EFFECT as i32);
            assert_eq!(give(&mut e, ParamKey::SteadyFootingContext, ctx.pack()), Recv::Consumed);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            let s = c.pos.board.state(victim).unwrap();
            assert_eq!(s.base(), crate::pstate::PRONE);
            // The bombardier (the acting player) stays inactive.
            assert_eq!(s.is_active(), was_active && victim != 3);
            let out = published(&fx);
            assert_eq!(out.iter().filter(|p| p.0 == ParamKey::EndTurn).count(), (causes_turnover || carries) as usize);
            let d = ctx.drop_context().unwrap();
            assert!(d.already_dropped && !d.end_turn && !d.eligible_for_safe_pair_of_hands);
            assert_eq!(out.last(), Some(&(ParamKey::DropPlayerContext, d.pack())));
        }
    }

    /// `undecided_use_skill_raises_a_skill_use_prompt_and_rolls_nothing`,
    /// `declined_offer_answer_fails_the_step`, `success_on_roll_six_returns_next_step`,
    /// `success_publishes_end_turn_false_for_active_player`,
    /// `failure_on_low_roll_goes_to_failure_label`.
    /// engine: step_steady_footing.rs::seed48_injury_type_name_context_resolves_acting_player_and_rolls
    /// (the GFI type context names no player: the acting player rolls one d6).
    #[test]
    fn the_roll_is_asked_for_and_made() {
        let (mut c, mut e) = steady(&[6]);
        let before = e;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e, c.dice.1), (before, 0));
        // Used, a six: END_TURN and END_PLAYER_ACTION are taken back, the next step.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::EndTurn, 0), (ParamKey::EndPlayerAction, 0)]);
        assert_eq!((c.dice.1, (e.p[ANSWER] >> SKILL_SHIFT) & 3), (1, 2));
        // Declined: the fall, no die.
        let (mut c, mut e) = steady(&[]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, 0), &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!(published(&fx), vec![(ParamKey::InjuryTypeName, fall::GFI)]);
        // A failed roll without a re-roll: the fall.
        let (mut c, mut e) = steady(&[5]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!(c.dice.1, 1);
        // Another command is not held.
        let (mut c, mut e) = steady(&[]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
    }

    /// engine: step_steady_footing.rs::from_the_switch_revert_end_turn_false_keeps_the_turnover
    /// (the 0909-on side): with REVERT_END_TURN false a success takes nothing back.
    #[test]
    fn revert_end_turn_false_keeps_the_turnover() {
        let (mut c, mut e) = steady(&[6]);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 0), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert!(!published(&fx).iter().any(|p| p.0 == ParamKey::EndTurn));
        assert_eq!(c.dice.1, 1);
    }

    /// The re-roll of a failed roll: offered once with the team re-roll; accepted it is spent
    /// and the die rolled again, declined the player falls.
    #[test]
    fn a_failed_roll_is_re_rolled_once() {
        let asked = |rolls: &'static [i32]| {
            let (mut c, mut e) = steady(rolls);
            c.pos.turn[0].rerolls = 2;
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Continue);
            assert_eq!(e.p[ANSWER] & (RR_ACTION | RR_SOURCE), RR_ACTION | RR_SOURCE);
            assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 2));
            (c, e)
        };
        let (mut c, mut e) = asked(&[3, 6]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e) = asked(&[3, 5]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e) = asked(&[3]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 2));
    }

    /// `success_with_goto_label_returns_goto_label`,
    /// `attacker_mode_corrects_falling_to_moving_on_success`,
    /// `success_clears_the_catch_mode_for_a_ball_carrier_unless_the_ball_was_knocked_loose`,
    /// `steady_footing_only_in_the_players_own_activation_from_the_switch_on`,
    /// `a_player_already_down_gets_no_steady_footing_from_the_switch_on`.
    #[test]
    fn success_and_the_reasons_not_to_ask() {
        let (mut c, mut e) = steady(&[6]);
        give(&mut e, ParamKey::GotoLabelOnSuccess, Label::END_MOVING as i32);
        give(&mut e, ParamKey::ApothecaryMode, ApothecaryMode::Attacker as i32);
        c.pos.board.set_state(3, PState(FALLING | crate::pstate::BIT_ACTIVE));
        c.pos.g.ball = crate::geom::Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::EndTurn, 0), (ParamKey::EndPlayerAction, 0), (ParamKey::CatchScatterThrowInModeCleared, 0)]
        );
        assert_eq!(c.pos.board.state(3), Some(PState(MOVING | crate::pstate::BIT_ACTIVE)));
        // A ball knocked loose keeps the catch mode.
        let (mut c, mut e) = steady(&[6]);
        c.pos.g.ball = crate::geom::Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        give(&mut e, ParamKey::BallKnockedLoose, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx).len(), 2);
        // Not the acting player, a kick-off return, a prone, confused or hypnotized player:
        // the fall, no question.
        for case in 0..5 {
            let (mut c, mut e) = steady(&[]);
            match case {
                0 => c.pos.acting.slot = 4,
                1 => c.pos.g.turn_mode = TurnMode::KickoffReturn,
                2 => c.pos.board.set_state(3, PState(crate::pstate::PRONE)),
                3 => c.pos.board.set_state(3, PState(MOVING | crate::pstate::BIT_CONFUSED)),
                _ => c.pos.board.set_state(3, PState(MOVING | crate::pstate::BIT_HYPNOTIZED)),
            }
            if case == 0 {
                // The context names the acting player; give the step the other one's drop.
                let d = DropCtx { injury: Injury { defender: 3, ..drop_ctx(ApothecaryMode::Defender).injury }, ..drop_ctx(ApothecaryMode::Defender) };
                e = Entry::new(StepId::SteadyFooting);
                give(&mut e, ParamKey::SteadyFootingContext, Sfc::Drop(d).pack());
            }
            let mut fx = Box::new(Fx::new());
            assert_ne!(start(&mut c, &mut e, &mut fx), Flow::Continue, "case {case}");
            assert_eq!(c.dice.1, 0);
        }
        // step_steady_footing.rs `is_during_activation`: in a bomb turn only the original
        // bombardier is asked.
        let (mut c, mut e) = steady(&[]);
        c.pos.g.turn_mode = TurnMode::BombHome;
        let mut fx = Box::new(Fx::new());
        assert_ne!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let (mut c, mut e) = steady(&[]);
        c.pos.g.turn_mode = TurnMode::BombAwayBlitz;
        c.pos.g.original_bombardier = 3;
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // A Special Effect step loaded from the engine (no REVERT_END_TURN bit): the label says
        // `revertEndTurn` is false, nothing is taken back.
        let (mut c, mut e) = steady(&[6]);
        give(&mut e, ParamKey::GotoLabelOnSuccess, Label::END_SPECIAL_EFFECT as i32);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Goto(Label::END_SPECIAL_EFFECT));
        assert!(!published(&fx).iter().any(|p| p.0 == ParamKey::EndTurn));
    }

    /// `succeed` drops the context, and with it the alternate result of an injury modification
    /// it carries (`Scalars::modified` of its mode); a fall passes the context on and leaves
    /// the alternate to StepHandleDropPlayerContext. (No engine test; read off `succeed`, which
    /// publishes no drop-player context.)
    #[test]
    fn a_kept_footing_drops_the_modified_injury_context() {
        let six: &'static [i32] = &[6];
        let five: &'static [i32] = &[5];
        for (roll, kept) in [(six, true), (five, false)] {
            let (mut c, _) = steady(roll);
            let d = DropCtx { injury: Injury { defender: 3, ..drop_ctx(ApothecaryMode::Defender).injury }, ..drop_ctx(ApothecaryMode::Defender) };
            let mut e = Entry::new(StepId::SteadyFooting);
            give(&mut e, ParamKey::SteadyFootingContext, Sfc::Drop(d).pack());
            c.pos.g.modified = [Injury { base: crate::pstate::STUNNED, ..d.injury }.pack(), 7];
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
            command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx);
            assert_eq!(c.pos.g.modified[0] == 0, kept, "roll {roll:?}");
            assert_eq!(c.pos.g.modified[1], 7);
        }
    }

    /// A HIT_PLAYER drop-player context of a rock-shaped injury (`from_drop_player(DropPlayerContext(
    /// THROW_A_ROCK injury, false, true, null, player, HIT_PLAYER, false))`): the shape the
    /// stalling rock had up to 1121. At head the rock never reaches the step (it publishes
    /// DROP_PLAYER_CONTEXT, `stalling_player.rs`), but such a context still decides by
    /// `is_during_activation` alone.
    fn rock_ctx(defender: Slot) -> DropCtx {
        use crate::injury::kind;
        let base = drop_ctx(ApothecaryMode::HitPlayer);
        DropCtx {
            injury: Injury { defender, attacker: NO_SLOT, kind: kind::THROW_A_ROCK, ..base.injury },
            end_turn: false,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        }
    }

    /// step_steady_footing.rs `a_hit_player_drop_context_in_the_own_activation_is_asked_at_head`
    /// (head StepSteadyFooting.java:186, no condition on the context's kind; engine 0764211c5): a
    /// HIT_PLAYER drop context of the acting player in his own activation is asked. The answer
    /// decides as for every context: declined, the drop goes on; used, a six keeps him up and
    /// takes the end of the action back.
    #[test]
    fn a_hit_player_drop_context_in_the_own_activation_is_asked_at_head() {
        let d = rock_ctx(3);
        let rock_step = || {
            let mut e = Entry::new(StepId::SteadyFooting);
            give(&mut e, ParamKey::ApothecaryMode, ApothecaryMode::HitPlayer as i32);
            assert_eq!(give(&mut e, ParamKey::SteadyFootingContext, Sfc::Drop(d).pack()), Recv::Consumed);
            e
        };
        // Asked, no die.
        let (mut c, _) = steady(&[]);
        let mut e = rock_step();
        let before = e;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e, c.dice.1), (before, 0));
        assert!(published(&fx).is_empty());
        // Declined: the drop-player context of the rock goes on, no die.
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::DropPlayerContext, d.pack())]);
        assert_eq!(c.dice.1, 0);
        // Used, a six: he stays up, END_TURN and END_PLAYER_ACTION are taken back.
        let (mut c, _) = steady(&[6]);
        let mut e = rock_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::EndTurn, 0), (ParamKey::EndPlayerAction, 0)]);
        assert_eq!(c.pos.board.state(3), Some(PState(MOVING | crate::pstate::BIT_ACTIVE)));
        // Used, a five: the drop.
        let (mut c, _) = steady(&[5]);
        let mut e = rock_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::DropPlayerContext, d.pack())]);
    }

    /// `is_during_activation` decides for such a context as for any drop: a player who is not the
    /// acting player, a player without Steady Footing, and a kick-off return or a pass block: the
    /// drop at once, no question, no die.
    #[test]
    fn a_hit_player_drop_context_outside_the_own_activation_is_not_asked() {
        for case in 0..4 {
            let (mut c, _) = steady(&[]);
            match case {
                0 => c.pos.acting.slot = 4,
                1 => c.pos.players[3].set_skills(crate::state::SkillSet::EMPTY),
                2 => c.pos.g.turn_mode = TurnMode::KickoffReturn,
                _ => c.pos.g.turn_mode = TurnMode::PassBlock,
            }
            let d = rock_ctx(3);
            let mut e = Entry::new(StepId::SteadyFooting);
            give(&mut e, ParamKey::ApothecaryMode, ApothecaryMode::HitPlayer as i32);
            give(&mut e, ParamKey::SteadyFootingContext, Sfc::Drop(d).pack());
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next, "case {case}");
            assert_eq!(published(&fx), vec![(ParamKey::DropPlayerContext, d.pack())], "case {case}");
            assert_eq!(c.dice.1, 0);
        }
    }

    /// `skip` falls without the roll; so does a step with no player (`player_id` None:
    /// `fail`), and a Ball and Chain player without Steady Footing (no skill registers
    /// `canAvoidFallingDown` for him).
    #[test]
    fn skip_falls_without_the_roll() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, crate::geom::Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING));
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::SteadyFooting);
        c.pos.players[3].set_skills(skills);
        assert!(c.pos.players[3].has_prop(prop::CAN_AVOID_FALLING_DOWN));
        let mut e = with_mode(ApothecaryMode::Attacker);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        give(&mut e, ParamKey::AttackerAlreadyDown, 1);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        // A Ball and Chain player: the fall, no question.
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        let mut e = Entry::new(StepId::SteadyFooting);
        give(&mut e, ParamKey::GotoLabelOnFailure, Label::FALL_DOWN as i32);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!(published(&fx), vec![(ParamKey::InjuryTypeName, fall::GFI)]);
        // No acting player: the fall.
        c.pos.acting.slot = NO_SLOT;
        let mut e = Entry::new(StepId::SteadyFooting);
        give(&mut e, ParamKey::GotoLabelOnFailure, Label::FALL_DOWN as i32);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!(published(&fx), vec![(ParamKey::InjuryTypeName, fall::GFI)]);
    }

    /// `set_parameter_old_defender_state_requires_defender_mode`, `..._rejected_without_mode`.
    #[test]
    fn the_old_defender_state_needs_the_defender_mode() {
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x101), Recv::Pass);
        assert_eq!(e.p[OLD_DEFENDER_STATE], PState::to_word(0x101).unwrap());
        for mut e in [Entry::new(StepId::SteadyFooting), with_mode(ApothecaryMode::Attacker)] {
            let before = e;
            assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x101), Recv::Pass);
            assert_eq!(e, before);
        }
        // A chomped defender's state fits the word.
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x40101), Recv::Pass);
        assert_eq!(PState::from_word(e.p[OLD_DEFENDER_STATE]).0, 0x40101);
        // No state, and a number that is none.
        for v in [0, 0x80001] {
            assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::OldDefenderState, v), Recv::Unknown);
        }
    }

    /// ATTACKER_ALREADY_DOWN sets `skip` only in the attacker mode, and is not consumed.
    #[test]
    fn attacker_already_down_needs_the_attacker_mode() {
        let mut e = with_mode(ApothecaryMode::Attacker);
        assert_eq!(give(&mut e, ParamKey::AttackerAlreadyDown, 1), Recv::Pass);
        assert_eq!(e.p[SKIP], 1);
        assert_eq!(give(&mut e, ParamKey::AttackerAlreadyDown, 0), Recv::Pass);
        assert_eq!(e.p[SKIP], 0);
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::AttackerAlreadyDown, 1), Recv::Pass);
        assert_eq!(e.p[SKIP], 0);
    }

    /// PUSHED_ON_BALL and BALL_KNOCKED_LOSE: `remove_catch_mode = !v`, consumed.
    #[test]
    fn a_loose_ball_keeps_the_catch_mode_and_is_consumed() {
        for key in [ParamKey::PushedOnBall, ParamKey::BallKnockedLoose] {
            let mut e = Entry::new(StepId::SteadyFooting);
            assert_eq!(give(&mut e, key, 1), Recv::Consumed);
            assert_eq!(e.phase, PH_KEEP_CATCH_MODE);
            assert_eq!(e.p, Entry::new(StepId::SteadyFooting).p);
            assert_eq!(give(&mut e, key, 0), Recv::Consumed);
            assert_eq!(e.phase, 0);
        }
    }

    /// The labels, the mode and REVERT_END_TURN are stored; PLAYER_ID and foreign keys leave the
    /// entry alone. None is consumed.
    #[test]
    fn the_rest_is_stored_and_passed_on() {
        let mut e = Entry::new(StepId::SteadyFooting);
        assert_eq!(give(&mut e, ParamKey::GotoLabelOnFailure, Label::END_SELECTING as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::GotoLabelOnSuccess, Label::END_SELECTING as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::ApothecaryMode, ApothecaryMode::HitPlayer as i32), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::END_SELECTING as i16);
        assert_eq!(e.p[GOTO_ON_SUCCESS], Label::END_SELECTING as i16);
        assert_eq!(e.p[APOTHECARY_MODE], ApothecaryMode::HitPlayer as i16 + 1);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 0), Recv::Pass);
        assert_eq!(e.phase, PH_KEEP_END_TURN);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 1), Recv::Pass);
        assert_eq!(e.phase, 0);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::PlayerId, 3), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e, before);
    }
}
