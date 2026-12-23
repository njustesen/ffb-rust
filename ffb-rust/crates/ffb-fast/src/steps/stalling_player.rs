//! bb2025 `StepStallingPlayer`: `ffb-engine/src/step/bb2025/shared/step_stalling_player.rs`.
//!
//! Ported: every condition that decides whether the staller is handled, and the reset of the
//! stalling flag. The step reads the flag `check_for_staller` set at the activation
//! (`select.rs`); it runs no route search of its own.
//!
//! Unported: `StallingExtension::handle_staller` (a D6 up to turn 6, the team's `stalled`
//! mark in the game result, the injury of a rock that hits), met exactly when the flag is set,
//! the acting player still holds the ball, there is no touchdown, and the player is not prone
//! or stunned.
//!
//! Not carried: the "did not stall after all" report.
//!
//! Payload: nothing.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::opt;
use crate::steps::end_feeding::check_touchdown;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT || pos.g.options & opt::ENABLE_STALLING_CHECK == 0 {
        pos.g.stalling = false;
        return Flow::Next;
    }
    let got_rid = pos.g.stalling && !has_ball(pos, slot);
    let scored = check_touchdown(pos);
    let no_stalling = !pos.g.stalling || got_rid || scored;
    pos.g.stalling = false;
    let down = pos.board.state(slot).is_some_and(|s| s.is_prone_or_stunned());
    if no_stalling || down {
        return Flow::Next;
    }
    // `handle_staller`.
    Flow::Unported
}

/// `handle_command` = `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter` takes nothing.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{ParamKey, PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE};
    use crate::state::Position;

    const H1: Slot = 1;

    /// A home player acting at (5,5), the stalling check on.
    fn game(base: u32) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.options |= opt::ENABLE_STALLING_CHECK;
        pos.board.set_coord(H1, Coord::new(5, 5));
        pos.board.set_state(H1, PState(base | BIT_ACTIVE));
        pos.acting.slot = H1;
        pos.acting.action = Some(PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn give_ball(c: &mut Ctx<SeededDice>, at: Coord) {
        c.pos.g.ball_in_play = true;
        c.pos.g.ball = at;
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::StallingPlayer), &mut fx);
        assert!(fx.pushed().is_empty());
        flow
    }

    /// `null_player_resets_stalling_and_returns_next`.
    #[test]
    fn no_acting_player_resets_the_flag() {
        let mut c = game(MOVING);
        c.pos.acting = crate::state::Acting::NONE;
        c.pos.g.stalling = true;
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `option_disabled_resets_stalling_and_returns_next`: also with the ball in hand.
    #[test]
    fn the_option_off_resets_the_flag() {
        let mut c = game(MOVING);
        c.pos.g.options = 0;
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `no_stalling_flag_returns_next_without_penalty`: a ball carrier that was not flagged.
    #[test]
    fn a_player_that_was_not_flagged_goes_on() {
        let mut c = game(MOVING);
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `got_rid_of_ball_resets_without_penalty`.
    #[test]
    fn a_staller_that_got_rid_of_the_ball_goes_on() {
        let mut c = game(MOVING);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(10, 10));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
        // A ball that is moving is not held either.
        let mut c = game(MOVING);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        c.pos.g.ball_moving = true;
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// `scored`: a staller standing in the away end zone with the ball is not handled.
    #[test]
    fn a_staller_that_scored_goes_on() {
        let mut c = game(MOVING);
        c.pos.board.set_coord(H1, Coord::new(25, 5));
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(25, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `prone_player_skips_penalty_even_when_stalling`.
    #[test]
    fn a_prone_staller_goes_on() {
        let mut c = game(PRONE);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `stalling_detected_with_ball_applies_penalty`: the staller is handled, which is not
    /// ported; the flag is reset before.
    #[test]
    fn a_staller_with_the_ball_is_unported() {
        let mut c = game(MOVING);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Unported);
        assert!(!c.pos.g.stalling);
    }

    /// `set_parameter_returns_false`.
    #[test]
    fn no_parameter_is_taken() {
        let mut e = Entry::new(StepId::StallingPlayer);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 0 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::StallingPlayer));
    }
}
