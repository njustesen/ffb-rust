//! `StepResetFumblerooskie`: `ffb-engine/src/step/mixed/move_/step_reset_fumblerooskie.rs`
//! (BB2020 + BB2025, the step `make_step_for` builds for every edition).
//!
//! Ported whole: a pending Fumblerooskie whose ball still lies under the acting player is
//! settled (the ball stops moving) when the action ends, the carrier no longer stands, or no
//! further move is possible; the pending mark goes once the ball does not move. Not carried:
//! the report, the sound and the event.
//!
//! Payload: reset for a failed block, end player action, in select (the three fields of the
//! engine step's JSON). `inSelect` is stored and never read, as in the engine.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::is_next_move_possible;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::Field;

pub const RESET_FOR_FAILED_BLOCK: usize = 0;
pub const END_PLAYER_ACTION: usize = 1;
pub const IN_SELECT: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::flag("resetForFailedBlock", RESET_FOR_FAILED_BLOCK),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::flag("inSelect", IN_SELECT),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let jumping = pos.acting.flag(ap::JUMPING);
    if jumping {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let ball = pos.g.ball;
    let at = pos.board.coord(slot);
    let ball_on_player = ball.is_some() && at.is_some() && ball == at;
    if pos.acting.flag(ap::FUMBLEROOSKIE_PENDING) && pos.g.ball_moving && ball_on_player {
        let ball_carrier_standing = pos.board.state(slot).is_some_and(|s| s.can_be_blocked());
        if e.p[RESET_FOR_FAILED_BLOCK] != 0 && !ball_carrier_standing {
            fx.publish(ParamKey::DroppedBallCarrier, slot as i32);
        }
        let next_move_possible = is_next_move_possible(pos, jumping);
        if e.p[END_PLAYER_ACTION] != 0 || !ball_carrier_standing || !next_move_possible {
            pos.g.ball_moving = false;
        }
        // `ReportFumblerooskie(acting, false)`: the ball held in place.
        if D::RECORDS && (e.p[END_PLAYER_ACTION] != 0 || (ball_carrier_standing && !next_move_possible)) {
            ctx.dice.report(crate::report::Rep::Fumblerooskie { slot, used: false });
        }
        if !pos.g.ball_moving {
            pos.acting.set_flag(ap::FUMBLEROOSKIE_PENDING, false);
        }
        return Flow::Next;
    }
    if !pos.g.ball_moving {
        pos.acting.set_flag(ap::FUMBLEROOSKIE_PENDING, false);
    }
    Flow::Next
}

/// `set_parameter`: END_TURN is stored as end player action too. Nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndPlayerAction | ParamKey::EndTurn => e.p[END_PLAYER_ACTION] = p.v as i16,
        ParamKey::ResetForFailedBlock => e.p[RESET_FOR_FAILED_BLOCK] = p.v as i16,
        ParamKey::InSelect => e.p[IN_SELECT] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{stat, Position};

    const P1: u8 = 3;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// The engine tests' fixture: the acting player on (5,5) with the moving ball under him and
    /// the Fumblerooskie pending.
    fn pending(state: u32) -> Ctx<SeededDice> {
        let mut c = ctx();
        let at = Coord::new(5, 5);
        c.pos.board.set_coord(P1, at);
        c.pos.board.set_state(P1, PState(state));
        c.pos.acting.slot = P1;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::HAS_MOVED | ap::FUMBLEROOSKIE_PENDING, true);
        c.pos.g.ball = at;
        c.pos.g.ball_moving = true;
        c
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        (flow, fx)
    }

    fn step() -> Entry {
        Entry::new(StepId::ResetFumblerooskie)
    }

    /// `start_returns_next_no_acting_player`, `jumping_player_returns_next`: nothing changes,
    /// not even the pending mark of a jumping player whose ball does not move.
    #[test]
    fn no_acting_player_and_a_jumping_player_go_on() {
        let mut c = ctx();
        let before = c.pos.acting;
        assert_eq!(run(&mut c, &mut step()).0, Flow::Next);
        assert_eq!(c.pos.acting, before);
        let mut c = ctx();
        c.pos.acting.slot = P1;
        c.pos.acting.set_flag(ap::JUMPING | ap::FUMBLEROOSKIE_PENDING, true);
        assert_eq!(run(&mut c, &mut step()).0, Flow::Next);
        assert!(c.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING));
    }

    /// `set_parameter_end_player_action`, `set_parameter_end_turn_maps_to_end_player_action`,
    /// and the two init parameters; nothing is consumed, other keys change nothing.
    #[test]
    fn the_parameters_are_stored_and_passed_on() {
        for (key, at) in [
            (ParamKey::EndPlayerAction, END_PLAYER_ACTION),
            (ParamKey::EndTurn, END_PLAYER_ACTION),
            (ParamKey::ResetForFailedBlock, RESET_FOR_FAILED_BLOCK),
            (ParamKey::InSelect, IN_SELECT),
        ] {
            let mut e = step();
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(e.p[at], 1, "{key:?}");
            assert_eq!(e.p.iter().filter(|w| **w != 0).count(), 1);
        }
        let mut e = step();
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CheckForgo, v: 1 }), Recv::Pass);
        assert_eq!(e.p, step().p);
        // END_TURN false after END_PLAYER_ACTION true takes it back, as the engine's field does.
        let mut e = step();
        set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 0 });
        assert_eq!(e.p[END_PLAYER_ACTION], 0);
    }

    /// `fumblerooskie_report_added_when_end_player_action_and_ball_on_player`: the ball stops
    /// moving and the pending mark goes.
    #[test]
    fn the_end_of_the_action_settles_the_ball() {
        let mut c = pending(STANDING);
        let mut e = step().with(END_PLAYER_ACTION, 1);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert!(!c.pos.g.ball_moving);
        assert!(!c.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING));
    }

    /// `fumblerooskie_report_added_when_standing_but_next_move_impossible`: held in place.
    #[test]
    fn a_standing_carrier_that_cannot_move_on_settles_the_ball() {
        let mut c = pending(STANDING | BIT_ACTIVE);
        c.pos.players[P1 as usize].stats[stat::MA] = 6;
        c.pos.acting.set_flag(ap::HELD_IN_PLACE, true);
        assert_eq!(run(&mut c, &mut step()).0, Flow::Next);
        assert!(!c.pos.g.ball_moving);
        assert!(!c.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING));
    }

    /// `no_fumblerooskie_report_when_standing_and_next_move_possible`: the ball stays moving and
    /// the Fumblerooskie pending.
    #[test]
    fn a_standing_carrier_with_move_left_keeps_the_ball_moving() {
        let mut c = pending(STANDING | BIT_ACTIVE);
        c.pos.players[P1 as usize].stats[stat::MA] = 6;
        let (flow, fx) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert!(c.pos.g.ball_moving);
        assert!(c.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING));
        assert!(fx.pushed().is_empty());
    }

    /// `no_fumblerooskie_report_when_pending_flag_not_set`: the ball is left alone.
    #[test]
    fn without_the_pending_mark_the_ball_is_untouched() {
        let mut c = pending(STANDING);
        c.pos.acting.set_flag(ap::FUMBLEROOSKIE_PENDING, false);
        let mut e = step().with(END_PLAYER_ACTION, 1);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert!(c.pos.g.ball_moving);
    }

    /// `fumblerooskie_pending_cleared_once_ball_stops_moving`.
    #[test]
    fn the_pending_mark_goes_once_the_ball_does_not_move() {
        let mut c = ctx();
        c.pos.acting.slot = P1;
        c.pos.acting.set_flag(ap::FUMBLEROOSKIE_PENDING, true);
        assert_eq!(run(&mut c, &mut step()).0, Flow::Next);
        assert!(!c.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING));
        // A moving ball elsewhere keeps it.
        let mut c = pending(STANDING);
        c.pos.g.ball = Coord::new(9, 9);
        assert_eq!(run(&mut c, &mut step()).0, Flow::Next);
        assert!(c.pos.g.ball_moving && c.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING));
    }

    /// The engine's `resetForFailedBlock && !ballCarrierStanding` arm: a carrier that went down
    /// publishes DROPPED_BALL_CARRIER (it reaches the step itself first, which ignores it) and
    /// the ball stops moving; a standing one publishes nothing.
    #[test]
    fn a_fallen_carrier_after_a_failed_block_is_published() {
        use crate::machine::{Halt, Machine, Steps};
        struct One;
        impl Steps for One {
            type Ctx = (Ctx<SeededDice>, [Option<Param>; 2]);
            type Action = u8;
            fn ported(_: StepId) -> bool {
                true
            }
            fn start(c: &mut Self::Ctx, e: &mut Entry, fx: &mut Fx) -> Flow {
                if e.step == StepId::ResetFumblerooskie {
                    super::start(&mut c.0, e, fx)
                } else {
                    Flow::Continue
                }
            }
            fn command(_: &mut Self::Ctx, _: &mut Entry, _: &u8, _: &mut Fx) -> Flow {
                Flow::Next
            }
            fn set_param(c: &mut Self::Ctx, e: &mut Entry, p: &Param) -> Recv {
                if e.step == StepId::ResetFumblerooskie {
                    c.1[0] = Some(*p);
                    super::set_param(e, p)
                } else {
                    c.1[1] = Some(*p);
                    Recv::Pass
                }
            }
            fn on_push(_: &mut Self::Ctx, _: &[Entry]) {}
            fn finished(_: &Self::Ctx) -> bool {
                false
            }
        }
        for (state, published) in [(PRONE, true), (STANDING, false)] {
            let mut m: Machine<u8> = Machine::new();
            assert!(m.stack.push_sequence(&[step().with(RESET_FOR_FAILED_BLOCK, 1), Entry::new(StepId::NoOp)]));
            let mut c = (pending(state), [None; 2]);
            c.0.pos.players[P1 as usize].stats[stat::MA] = 6;
            c.0.pos.board.set_state(P1, PState(state | BIT_ACTIVE));
            let mut fx = Box::new(Fx::new());
            assert_eq!(m.run::<One>(&mut c, &mut fx), Halt::Decision);
            let want = published.then_some(Param { key: ParamKey::DroppedBallCarrier, v: P1 as i32 });
            assert_eq!(c.1, [want, want], "state {state}");
            assert_eq!(c.0.pos.g.ball_moving, !published);
        }
    }
}
