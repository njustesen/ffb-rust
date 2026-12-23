//! `StepSteadyFooting`: `ffb-engine/src/step/bb2025/shared/step_steady_footing.rs`.
//!
//! Ported: the step without a steady-footing context, which goes on and changes nothing; and
//! every parameter it stores while it waits on the stack.
//!
//! Unported: everything with a context (the Steady Footing roll, the fall, the drop-player
//! context it publishes). The fast core holds no context, so STEADY_FOOTING_CONTEXT is
//! `Recv::Unknown` and `start` never sees one.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the old defender
//! state (the `PlayerState` id, 0 = none), the apothecary mode (discriminant + 1, 0 = none),
//! the two labels, `skip`. Two fields whose engine default is not zero are kept in
//! `Entry::phase`, as "differs from the default" bits: `removeCatchMode` (default true) and
//! `revertEndTurn` (default true, not in the engine's JSON).
//!
//! Not held: `playerId`. The engine overwrites it when a context arrives, and reads it only
//! with a context, so without one it is dead state.

use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// `ApothecaryMode as i16 + 1`; 0 = none.
pub const APOTHECARY_MODE: usize = 1;
pub const GOTO_ON_FAILURE: usize = 2;
pub const GOTO_ON_SUCCESS: usize = 3;
pub const SKIP: usize = 4;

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
    Field::new("removeCatchMode", OLD_DEFENDER_STATE, FieldKind::NonEmpty, 0),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::new("apothecaryMode", APOTHECARY_MODE, FieldKind::Names(APOTHECARY_MODE_NAMES), 0),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::flag("skip", SKIP),
];
/// `AbstractStepWithReRoll`'s keys, the context and the skill-use answer.
pub const UNSET: &[&str] =
    &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "steadyFootingContext", "skillUsed"];

fn mode_is(e: &Entry, mode: ApothecaryMode) -> bool {
    e.p[APOTHECARY_MODE] == mode as i16 + 1
}

/// `start` (`execute_step`): no context, the next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // A context is not held (the engine takes and consumes it when the modes agree).
        ParamKey::SteadyFootingContext => return Recv::Unknown,
        ParamKey::OldDefenderState => {
            if mode_is(e, ApothecaryMode::Defender) {
                // 0 is "none" in the payload, and a state with high flag bits does not fit.
                if p.v <= 0 || p.v > i16::MAX as i32 {
                    return Recv::Unknown;
                }
                e.p[OLD_DEFENDER_STATE] = p.v as i16;
            }
        }
        ParamKey::AttackerAlreadyDown => {
            if mode_is(e, ApothecaryMode::Attacker) {
                e.p[SKIP] = (p.v != 0) as i16;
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
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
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

    /// A context cannot be held.
    #[test]
    fn a_context_stops_native_play() {
        assert_eq!(give(&mut Entry::new(StepId::SteadyFooting), ParamKey::SteadyFootingContext, 0), Recv::Unknown);
        assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::SteadyFootingContext, 0), Recv::Unknown);
    }

    /// `set_parameter_old_defender_state_requires_defender_mode`, `..._rejected_without_mode`.
    #[test]
    fn the_old_defender_state_needs_the_defender_mode() {
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x101), Recv::Pass);
        assert_eq!(e.p[OLD_DEFENDER_STATE], 0x101);
        for mut e in [Entry::new(StepId::SteadyFooting), with_mode(ApothecaryMode::Attacker)] {
            let before = e;
            assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x101), Recv::Pass);
            assert_eq!(e, before);
        }
        // A state the word cannot hold.
        for v in [0, 0x40001] {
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
