//! bb2025 `StepInitActivation`: `ffb-engine/src/step/bb2025/shared/step_init_activation.rs`.
//!
//! Ported whole: the acting player's state gets its tackle zones back (hypnotized and confused
//! cleared) and loses the eye gouge; next step. With a target selection state the state the
//! player had before is noted on it.
//!
//! No payload: the engine step has no fields and takes no parameter.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot != NO_SLOT {
        if let Some(state) = pos.board.state(slot) {
            // `targetSelectionState.setOldActingPlayerState(playerState)`
            if let Some(t) = pos.target.as_mut() {
                t.old_state = Some(state);
            }
            // `recover_tacklezones().clear_eye_gouge()`
            pos.board.set_state(slot, state.recover_tacklezones().change_eye_gouged(false));
        }
    }
    Flow::Next
}

/// `set_parameter`: the step accepts nothing and consumes nothing.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{ParamKey, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BIT_EYE_GOUGED, BIT_HYPNOTIZED, BIT_ROOTED, STANDING};
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> (Flow, Entry) {
        let mut e = Entry::new(StepId::InitActivation);
        let mut fx = Fx::new();
        let flow = start(c, &mut e, &mut fx);
        (flow, e)
    }

    /// step_init_activation.rs `start_returns_next`: nobody acting, nothing changes, no die.
    #[test]
    fn without_an_acting_player_the_step_only_goes_on() {
        let mut c = ctx();
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_CONFUSED));
        let (flow, e) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e, Entry::new(StepId::InitActivation));
        assert_eq!(c.pos.board.state(3), Some(PState(STANDING | BIT_CONFUSED)));
        assert_eq!(c.dice.calls, 0);
    }

    /// The engine tests `recovers_tacklezones_on_acting_player` and `clears_eye_gouge`: hypnotized,
    /// confused and eye gouged go; every other bit and the base stay.
    #[test]
    fn the_acting_player_recovers_tackle_zones_and_loses_the_eye_gouge() {
        let mut c = ctx();
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(
            3,
            PState(STANDING | BIT_ACTIVE | BIT_ROOTED | BIT_CONFUSED | BIT_HYPNOTIZED | BIT_EYE_GOUGED),
        );
        c.pos.acting.slot = 3;
        let (flow, _) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(3), Some(PState(STANDING | BIT_ACTIVE | BIT_ROOTED)));
        assert_eq!(c.dice.calls, 0);
    }

    /// `records_old_state_in_target_selection_state`: the state before the recovery is noted.
    #[test]
    fn the_old_state_is_noted_on_the_target_selection() {
        let mut c = ctx();
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE | BIT_CONFUSED));
        c.pos.acting.slot = 3;
        c.pos.target = Some(crate::state::TargetSel::NEW);
        let (flow, _) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.target.unwrap().old_state, Some(PState(STANDING | BIT_ACTIVE | BIT_CONFUSED)));
        assert_eq!(c.pos.board.state(3), Some(PState(STANDING | BIT_ACTIVE)));
    }

    /// An acting player without a state (not on the board) is left alone.
    #[test]
    fn an_acting_player_without_a_state_is_left_alone() {
        let mut c = ctx();
        c.pos.acting.slot = 3;
        let (flow, _) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(3), None);
    }

    /// `set_parameter` returns false for every parameter.
    #[test]
    fn no_parameter_is_stored_or_consumed() {
        let mut e = Entry::new(StepId::InitActivation);
        for key in [ParamKey::GotoLabelOnFailure, ParamKey::EndTurn, ParamKey::BlockDefenderId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, Entry::new(StepId::InitActivation));
    }
}
