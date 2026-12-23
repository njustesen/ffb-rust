//! `StepPlaceBall`: `ffb-engine/src/step/bb2025/shared/step_place_ball.rs`.
//!
//! Ported:
//! - no dropped ball carrier, or a mode that is not SCATTER_BALL: DROPPED_BALL_CARRIER none,
//!   the next step (published on every such execution, as the engine does);
//! - a carrier who cannot place the ball (no `canPlaceBallWhenKnockedDownOrPlacedProne`, or
//!   hypnotized, confused or without a state): the same;
//! - a carrier who could, with no free square next to the ball: the next step, nothing
//!   published.
//!
//! Unported: the offer to place the ball (a free square next to the ball) and the phases after
//! it (SELECT, PLACE, DONE).
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the carrier's
//! slot, the mode (discriminant + 1, 0 = none), the phase, `prevent` (the engine's
//! `revertEndTurn`). The carrier word cannot tell "none" from slot 0. That is exact wherever
//! both give the same result (slot 0 cannot place the ball), and unported where they differ.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::catch_scatter_throw_in::{mode, MODE_NAMES};
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// The carrier's slot; 0 is also "none".
pub const PLAYER: usize = 0;
/// `CatchScatterThrowInMode as i16 + 1`; 0 = none.
pub const MODE: usize = 1;
/// Index into [`PHASE_NAMES`].
pub const PHASE: usize = 2;
pub const PREVENT: usize = 3;

pub const PHASE_NAMES: &[&str] = &["ASK", "SELECT", "PLACE", "DONE"];
const ASK: i16 = 0;

pub const FIELDS: &[Field] = &[
    Field::new("playerId", PLAYER, FieldKind::Player, 0),
    Field::new("catchScatterThrowInMode", MODE, FieldKind::Names(MODE_NAMES), 0),
    Field::new("stepPhase", PHASE, FieldKind::Names(PHASE_NAMES), 0),
    Field::flag("prevent", PREVENT),
];
/// The chosen square and the free squares next to the ball.
pub const UNSET: &[&str] = &["fieldCoordinate", "fieldCoordinates"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    if e.p[MODE] != mode::SCATTER_BALL {
        fx.publish(ParamKey::DroppedBallCarrier, NO_PLAYER as i32);
        return Flow::Next;
    }
    // A later phase is entered only with a carrier.
    if e.p[PHASE] != ASK {
        return Flow::Unported;
    }
    // The carrier, or slot 0 for "none".
    let slot = e.p[PLAYER] as u8;
    let can_use = pos.players[slot as usize].has_prop(prop::CAN_PLACE_BALL_WHEN_KNOCKED_DOWN_OR_PLACED_PRONE)
        && pos.board.state(slot).is_some_and(|s| !s.is_hypnotized() && !s.is_confused());
    if !can_use {
        // What the step does without a carrier, too.
        fx.publish(ParamKey::DroppedBallCarrier, NO_PLAYER as i32);
        return Flow::Next;
    }
    if slot == 0 {
        // Slot 0 could place the ball, and the word does not say whether it is the carrier.
        return Flow::Unported;
    }
    let ball = pos.g.ball;
    if ball.is_some() && ball.neighbours().iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT) {
        // The offer.
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; the step consumes nothing.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::DroppedBallCarrier => e.p[PLAYER] = if p.v == NO_PLAYER as i32 { 0 } else { p.v as i16 },
        ParamKey::CatchScatterThrowInMode => e.p[MODE] = p.v as i16 + 1,
        ParamKey::RevertEndTurn => e.p[PREVENT] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::machine::Halt;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BIT_HYPNOTIZED, PRONE, STANDING};
    use crate::state::Position;
    use crate::steps::catch_scatter_throw_in::tests::{drive, grant, Rig};

    const P1: u8 = 3;
    const PLACE_BALL: crate::props::Prop = prop::CAN_PLACE_BALL_WHEN_KNOCKED_DOWN_OR_PLACED_PRONE;

    /// A prone carrier on (5,5) with the ball, the step told about both.
    fn rig(slot: u8) -> (Rig, Entry) {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.board.set_coord(slot, Coord::new(5, 5));
        c.pos.board.set_state(slot, PState(PRONE));
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let mut e = Entry::new(StepId::PlaceBall);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DroppedBallCarrier, v: slot as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }), Recv::Pass);
        assert_eq!((e.p[PLAYER], e.p[MODE]), (slot as i16, mode::SCATTER_BALL));
        (Rig { c, seen: [None; 4], n: 0, start: start::<SeededDice>, set: set_param }, e)
    }

    const NONE_PUBLISHED: [Option<Param>; 4] =
        [Some(Param { key: ParamKey::DroppedBallCarrier, v: NO_PLAYER as i32 }), None, None, None];

    fn goes_on(r: &mut Rig, e: Entry, published: bool) {
        let before = r.c.pos.g;
        let (halt, at) = drive(r, e);
        assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
        assert_eq!(r.seen, if published { NONE_PUBLISHED } else { [None; 4] });
        assert_eq!(r.c.dice.calls, 0);
        assert!(r.c.pos.g == before);
    }

    /// `start_without_player_id_skips`, `start_with_player_but_not_scatter_ball_mode_skips`:
    /// DROPPED_BALL_CARRIER none is published every time.
    #[test]
    fn without_a_carrier_or_the_scatter_mode_the_step_goes_on() {
        let (mut r, _) = rig(P1);
        goes_on(&mut r, Entry::new(StepId::PlaceBall), true);
        // A mode, no carrier.
        let (mut r, _) = rig(P1);
        goes_on(&mut r, Entry::new(StepId::PlaceBall).with(MODE, mode::SCATTER_BALL), true);
        // A carrier (who could place the ball), another mode or none; any phase.
        for m in [mode::NONE, mode::THROW_IN, mode::FAILED_CATCH] {
            let (mut r, e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            goes_on(&mut r, e.with(MODE, m).with(PHASE, 2), true);
        }
    }

    /// `start_with_scatter_ball_but_player_lacks_skill_skips`, and the states that prevent the
    /// skill.
    #[test]
    fn a_carrier_who_cannot_place_the_ball_goes_on() {
        let (mut r, e) = rig(P1);
        goes_on(&mut r, e, true);
        for state in [PRONE | BIT_HYPNOTIZED, PRONE | BIT_CONFUSED] {
            let (mut r, e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            r.c.pos.board.set_state(P1, PState(state));
            goes_on(&mut r, e, true);
        }
    }

    /// The offer is not ported; with every square next to the ball taken there is none, and
    /// nothing is published.
    #[test]
    fn a_carrier_who_can_place_the_ball() {
        let (mut r, e) = rig(P1);
        grant(&mut r.c.pos, P1, PLACE_BALL);
        let (halt, at) = drive(&mut r, e);
        assert_eq!(halt, Halt::Unported(StepId::PlaceBall));
        assert_eq!((at, r.n), (e, 0));

        let (mut r, e) = rig(P1);
        grant(&mut r.c.pos, P1, PLACE_BALL);
        for (i, c) in Coord::new(5, 5).neighbours().iter().enumerate() {
            r.c.pos.board.set_coord(10 + i as u8, *c);
            r.c.pos.board.set_state(10 + i as u8, PState(STANDING | BIT_ACTIVE));
        }
        goes_on(&mut r, e, false);

        // In a corner the squares off the pitch do not count.
        let (mut r, e) = rig(P1);
        grant(&mut r.c.pos, P1, PLACE_BALL);
        r.c.pos.board.set_coord(P1, Coord::new(0, 0));
        r.c.pos.g.ball = Coord::new(0, 0);
        for (i, c) in [Coord::new(1, 0), Coord::new(1, 1), Coord::new(0, 1)].iter().enumerate() {
            r.c.pos.board.set_coord(10 + i as u8, *c);
            r.c.pos.board.set_state(10 + i as u8, PState(STANDING | BIT_ACTIVE));
        }
        goes_on(&mut r, e, false);
    }

    /// The later phases are not ported.
    #[test]
    fn the_phases_after_the_offer_are_unported() {
        for phase in 1..PHASE_NAMES.len() as i16 {
            let (mut r, e) = rig(P1);
            assert_eq!(drive(&mut r, e.with(PHASE, phase)).0, Halt::Unported(StepId::PlaceBall));
            assert_eq!(r.n, 0);
        }
    }

    /// Slot 0 shares its word with "no carrier": exact while it cannot place the ball,
    /// unported when it could.
    #[test]
    fn slot_zero_is_exact_or_unported() {
        let (mut r, e) = rig(0);
        assert_eq!(e.p[PLAYER], 0);
        goes_on(&mut r, e, true);
        for carrier in [true, false] {
            let (mut r, e) = rig(0);
            grant(&mut r.c.pos, 0, PLACE_BALL);
            let e = if carrier { e } else { Entry::new(StepId::PlaceBall).with(MODE, mode::SCATTER_BALL) };
            assert_eq!(drive(&mut r, e).0, Halt::Unported(StepId::PlaceBall));
        }
    }

    /// `set_parameter`: the carrier (or none), the mode, REVERT_END_TURN; nothing is consumed.
    #[test]
    fn the_parameters_are_stored_and_passed_on() {
        let give = |e: &mut Entry, key, v| set_param(e, &Param { key, v });
        let mut e = Entry::new(StepId::PlaceBall);
        assert_eq!(give(&mut e, ParamKey::DroppedBallCarrier, P1 as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInMode, 17), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 1), Recv::Pass);
        assert_eq!(e.p, Entry::new(StepId::PlaceBall).with(PLAYER, 3).with(MODE, 18).with(PREVENT, 1).p);
        assert_eq!(give(&mut e, ParamKey::DroppedBallCarrier, NO_PLAYER as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 0), Recv::Pass);
        assert_eq!(e.p, Entry::new(StepId::PlaceBall).with(MODE, 18).p);
        // The engine has no arm for the cleared mode: the mode stays.
        let before = e;
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInModeCleared, 0), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e, before);
    }
}
