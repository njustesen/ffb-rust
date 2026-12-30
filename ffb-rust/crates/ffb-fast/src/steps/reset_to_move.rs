//! `StepResetToMove`: `ffb-engine/src/step/step_reset_to_move.rs`.
//!
//! Ported: the step without an action (the next step), RESET_PLAYER_ACTION (stored and
//! consumed), and (m37 round 10) the reset itself (the stack cleared, the Move sequence pushed,
//! the acting player's action changed, the defender cleared), which the Animal Savagery lash out
//! at the team-mate to throw or to hand to asks for with the option
//! `animalSavageryLashOutEndsActivation` off.
//!
//! The engine step writes no JSON: its action has no key. It is kept in `Entry::phase`
//! (discriminant + 1, 0 = none); the bridge works it out when it enters a position with this
//! step on the stack (m37 round 11, `runner::lash_out_reset_action`).

use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start`: with an action (m37 round 10: the Animal Savagery lash out at the team-mate to
/// throw or to hand to, with `animalSavageryLashOutEndsActivation` off, publishes it) the stack
/// is cleared, the acting player's action changed (`change_player_action` with his jumping
/// flag), the defender cleared and the Move sequence (default parameters) pushed; then the next
/// step.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.phase == 0 {
        return Flow::Next;
    }
    let action = PlayerAction::ALL[e.phase as usize - 1];
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot != crate::board::NO_SLOT {
        let jumping = pos.acting.flag(crate::state::ap::JUMPING);
        crate::select::change_player_action_held(pos, &mut ctx.dice, slot, action, jumping);
    }
    pos.g.defender = crate::board::NO_SLOT;
    fx.clear_stack();
    crate::seqs::move_(
        fx,
        &crate::seqs::MoveParams { move_stack_len: 0, gaze_victim: crate::board::NO_SLOT, move_start: crate::geom::Coord::NONE, bloodlust_action: None },
    );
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

    /// `reset_player_action_clears_stack_and_pushes_move` (m37 round 10): the stack cleared, the
    /// Move sequence pushed, the acting player's action changed, the defender cleared.
    #[test]
    fn a_held_action_resets_to_the_move_sequence() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::HandOver);
        c.pos.g.defender = 5;
        let mut e = Entry::new(StepId::ResetToMove);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ResetPlayerAction, v: PlayerAction::HandOverMove as i32 }), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.clears_stack());
        assert!(!fx.pushed().is_empty());
        assert_eq!(c.pos.acting.action, Some(PlayerAction::HandOverMove));
        assert_eq!(c.pos.g.defender, crate::board::NO_SLOT);
    }
}
