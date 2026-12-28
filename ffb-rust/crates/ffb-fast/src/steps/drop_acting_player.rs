//! `StepDropActingPlayer` (mixed): `ffb-engine/src/step/mixed/step_drop_acting_player.rs`, the
//! END_FOULING step of the Pile Driver sequence (`seqs::pile_driver`).
//!
//! Ported whole: an acting player on the pitch who is not stunned is dropped
//! (`injury::drop_player`, eligible for Safe Pair of Hands, mode DROPPED_BY_OWN_PLAYER; its
//! parameters go out); then the next step, also without an acting player. A drop that
//! `drop_player` does not hold is unported.
//!
//! No payload, no parameters.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ApothecaryMode;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::STUNNED;
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let on_pitch = ctx.pos.board.coord(slot).is_on_pitch();
    let not_stunned = ctx.pos.board.state(slot).is_some_and(|s| s.base() != STUNNED);
    if on_pitch && not_stunned && crate::injury::drop_player(ctx, fx, slot, true, ApothecaryMode::DroppedByOwnPlayer).is_err() {
        // (a) `drop_player` refuses the mode THROWN_PLAYER only.
        debug_assert!(false, "drop_player refused");
        return Flow::Unported;
    }
    Flow::Next
}

/// `handle_command` = `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter` is `false`.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, PRONE, STANDING};
    use crate::state::Position;

    fn ctx(base: u32) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 1;
        c.pos.board.set_coord(1, Coord::new(5, 5));
        c.pos.board.set_state(1, PState(base));
        c
    }

    /// `standing_acting_player_becomes_prone`, `stunned_acting_player_not_dropped`,
    /// `no_acting_player_is_noop`.
    #[test]
    fn the_acting_player_is_dropped_unless_stunned() {
        let mut c = ctx(STANDING);
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropActingPlayer), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(1).unwrap().base(), PRONE);
        let mut c = ctx(STUNNED);
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropActingPlayer), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(1).unwrap().base(), STUNNED);
        let mut c = ctx(STANDING);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropActingPlayer), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(1).unwrap().base(), STANDING);
    }

    /// `ball_carrier_triggers_scatter_param`: the ball comes loose.
    #[test]
    fn a_ball_carrier_drops_the_ball() {
        let mut c = ctx(STANDING);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropActingPlayer), &mut fx), Flow::Next);
        assert!(c.pos.g.ball_moving);
        assert!(fx.published(0).is_some());
    }
}
