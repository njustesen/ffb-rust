//! `StepResetToMove`: `ffb-engine/src/step/step_reset_to_move.rs`.
//!
//! Ported: the step without an action (the next step), and RESET_PLAYER_ACTION (stored and
//! consumed). Not ported: the reset itself (the stack is cleared, the Move sequence pushed, the
//! acting player's action changed), which only an Animal Savagery lash-out at the team-mate to
//! throw asks for; no fast step publishes it (m37: a debug assertion).
//!
//! The engine step writes no JSON: its action has no key. It is kept in `Entry::phase`
//! (discriminant + 1, 0 = none), and the bridge does not enter a position with this step on
//! the stack.

use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start`.
///
/// (m37, class a) No fast step publishes RESET_PLAYER_ACTION (the Animal Savagery lash-out at
/// the team-mate to throw, its only publisher in the engine, is refused in animal_savagery.rs),
/// so the step never holds an action: a debug assertion, and the next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    debug_assert!(e.phase == 0, "ResetToMove with an action to reset");
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`. (m37, class a: no fast publisher; a value out
/// of range is a debug assertion and holds none.)
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key != ParamKey::ResetPlayerAction {
        return Recv::Pass;
    }
    let ok = p.v >= 0 && (p.v as usize) < PlayerAction::COUNT;
    // (Off in the unit tests: `interest.rs` probes every key with any value.)
    #[cfg(not(test))]
    debug_assert!(ok, "RESET_PLAYER_ACTION {}", p.v);
    e.phase = if ok { p.v as u8 + 1 } else { 0 };
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    /// `start_without_action_returns_next`, `set_parameter_unknown_returns_false`, and the
    /// consumed RESET_PLAYER_ACTION.
    #[test]
    fn without_an_action_the_step_does_nothing() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = Entry::new(StepId::ResetToMove);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ResetPlayerAction, v: PlayerAction::Move as i32 }), Recv::Consumed);
        assert_eq!(e.phase, PlayerAction::Move as u8 + 1);
    }

    /// (m37, class a) An action to reset is never published: a debug assertion at the start.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "an action to reset")]
    fn a_held_action_is_a_debug_assertion() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = Entry::new(StepId::ResetToMove);
        e.phase = 1;
        start(&mut c, &mut e, &mut Fx::new());
    }
}
