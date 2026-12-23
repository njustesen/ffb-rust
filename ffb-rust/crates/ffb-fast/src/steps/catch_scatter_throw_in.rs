//! `StepCatchScatterThrowIn`:
//! `ffb-engine/src/step/bb2025/shared/step_catch_scatter_throw_in.rs`.
//!
//! Ported:
//! - no mode: the next step, nothing changes;
//! - SCATTER_BALL: the bounce (one D8), or nothing when the ball is not in play;
//! - THREE_SQUARE_SCATTER: up to three D8 (the roll that leaves the bounds is drawn and ends
//!   the scatter), or nothing when the ball is not in play;
//! - the end of the step once the mode is gone: CATCHER_ID, and TOUCHBACK on a kick-off whose
//!   ball is outside the receiving half.
//!
//! A bounce or scatter that ends in another mode (CATCH_SCATTER, FAILED_CATCH, THROW_IN) keeps
//! that mode and repeats, as the engine does; the repeat then meets the unported mode.
//!
//! Unported: every other mode (catches, bombs, deflections, the throw-in, a failed catch or
//! pick-up); a ball in play without a coordinate; and, at the end of the step, a player under
//! the ball with an opposing player next to it who stands with tackle zones and has the Quick
//! Bite property (`canAttackOpponentForBallAfterCatch`, used or not: the engine asks for an
//! unused one and pushes the Quick Bite sequence).
//!
//! State the engine step writes that `Position` does not hold: `passState.usingBlastIt = false`
//! on a bounce, and `deactivate_cards` (cards held "while holding the ball") at the end.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the mode
//! (discriminant + 1, 0 = none), the kept catch roll, the diving-catch phase, and
//! `usingModifyingSkill` (1 = true; "false" cannot be told from "not given" in one zero-default
//! word, so the value false is `Recv::Unknown`). Not held: the catcher and the throw-in
//! coordinate, which only unported modes read (the ported ones write them and then repeat into
//! an unported mode), so THROW_IN_COORDINATE is `Recv::Unknown`; the scatter bounds, which the
//! engine sets anew on every execution with a mode.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, TurnMode};
use crate::geom::{Coord, Dir, FIELD_HEIGHT, FIELD_WIDTH};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// `CatchScatterThrowInMode as i16 + 1` ([`mode`]); 0 = none.
pub const MODE: usize = 0;
pub const ROLL: usize = 1;
/// Index into [`PHASE_NAMES`].
pub const PHASE: usize = 2;
/// 1 = `Some(true)`, 0 = `None`.
pub const USING_MODIFYING_SKILL: usize = 3;

/// The payload values of the modes this module names: the engine enum's discriminant + 1.
pub mod mode {
    pub const NONE: i16 = 0;
    pub const CATCH_KICKOFF: i16 = 7;
    pub const CATCH_SCATTER: i16 = 11;
    pub const FAILED_CATCH: i16 = 15;
    pub const SCATTER_BALL: i16 = 18;
    pub const THREE_SQUARE_SCATTER: i16 = 19;
    pub const THROW_IN: i16 = 20;
}

/// `CatchScatterThrowInMode::get_name` by discriminant + 1; the first entry stands for "none".
pub const MODE_NAMES: &[&str] = &[
    "",
    "catchAccurateBomb",
    "catchAccurateBombEmptySquare",
    "catchAccuratePass",
    "catchAccuratePassEmptySquare",
    "catchBomb",
    "catchHandOff",
    "catchKickoff",
    "catchMissedBomb",
    "catchMissedPass",
    "catchPunt",
    "catchScatter",
    "catchThrowIn",
    "deflected",
    "deflectedBomb",
    "failedCatch",
    "failedPickUp",
    "failedDeflectionConversion",
    "scatterBall",
    "threeSquareScatter",
    "throwIn",
];

/// `DivingCatchPhase`.
pub const PHASE_NAMES: &[&str] = &["ASK_HOME", "ASK_AWAY", "PROCESS", "ASK_ACTIVE", "ASK_PASSIVE"];

/// `reportList`, `scatterBounds`, `catcherId` and `throwInCoordinate` are known keys whose
/// value no payload word takes: they are listed first on the word the mode then overwrites
/// (`FieldKind::NonEmpty` loads 0 or 1 for them).
pub const FIELDS: &[Field] = &[
    Field::new("reportList", MODE, FieldKind::NonEmpty, 0),
    Field::new("scatterBounds", MODE, FieldKind::NonEmpty, 0),
    Field::new("catcherId", MODE, FieldKind::NonEmpty, 0),
    Field::new("throwInCoordinate", MODE, FieldKind::NonEmpty, 0),
    Field::new("catchScatterThrowInMode", MODE, FieldKind::Names(MODE_NAMES), 0),
    Field::new("roll", ROLL, FieldKind::Int, 0),
    Field::new("stepPhase", PHASE, FieldKind::Names(PHASE_NAMES), 0),
    Field::flag("usingModifyingSkill", USING_MODIFYING_SKILL),
];
/// `AbstractStepWithReRoll`'s keys, the bomb flag, the diving-catch lists and the 1121 rescue
/// state.
pub const UNSET: &[&str] = &[
    "reRolledAction",
    "reRollSource",
    "playerIdSingleUseReRoll",
    "bombMode",
    "teamId",
    "playerIds",
    "reRollUsed",
    "awaitingRescue",
    "selectedAgilityModifierSkills",
    "evaluate",
];

/// `Direction::for_roll`: 1..=8, north then clockwise.
pub(crate) const DIRECTIONS: [Dir; 8] = [
    Dir::North,
    Dir::Northeast,
    Dir::East,
    Dir::Southeast,
    Dir::South,
    Dir::Southwest,
    Dir::West,
    Dir::Northwest,
];

/// The scatter bounds as a column range (every bound spans all rows): on a kick-off the
/// receiving half (`HALF_AWAY` while home plays, else `HALF_HOME`), otherwise `FIELD`.
fn scatter_columns(pos: &Position) -> (i8, i8) {
    if pos.g.turn_mode == TurnMode::Kickoff {
        if pos.g.home_playing {
            (13, FIELD_WIDTH - 1)
        } else {
            (0, 12)
        }
    } else {
        (0, FIELD_WIDTH - 1)
    }
}

/// `FieldCoordinateBounds::is_in_bounds`.
fn in_bounds(columns: (i8, i8), c: Coord) -> bool {
    c.x >= columns.0 && c.x <= columns.1 && c.y >= 0 && c.y < FIELD_HEIGHT
}

/// The mode for a ball that came down on `c`, a square in bounds: a player with tackle zones
/// tries to catch it, one without fails, an empty square gives `empty`.
fn landing_mode(pos: &Position, c: Coord, empty: i16) -> i16 {
    let under = pos.board.player_at(c);
    if under == NO_SLOT {
        empty
    } else if pos.board.state(under).is_some_and(|s| s.has_tacklezones()) {
        mode::CATCH_SCATTER
    } else {
        mode::FAILED_CATCH
    }
}

/// `bounce_ball`: the new mode.
fn bounce_ball<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, columns: (i8, i8)) -> i16 {
    // `reset_catch_attempt` (the re-roll state and the catcher are not held).
    e.p[ROLL] = 0;
    let roll = ctx.dice.scatter_direction();
    let pos = &mut ctx.pos;
    let end = pos.g.ball.step(DIRECTIONS[(roll - 1) as usize], 1);
    pos.g.ball = end;
    pos.g.ball_moving = true;
    if in_bounds(columns, end) {
        landing_mode(pos, end, mode::NONE)
    } else {
        pos.g.out_of_bounds = true;
        if columns == (0, FIELD_WIDTH - 1) {
            fx.publish(ParamKey::BallOutOfBounds, 1);
            mode::THROW_IN
        } else {
            fx.publish(ParamKey::Touchback, 1);
            mode::NONE
        }
    }
}

/// `scatter_ball`: the new mode.
fn scatter_ball<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, columns: (i8, i8)) -> i16 {
    e.p[ROLL] = 0;
    let mut last_valid = ctx.pos.g.ball;
    let mut rolls = 0;
    let mut inside = true;
    while inside && rolls < 3 {
        let roll = ctx.dice.scatter_direction();
        let next = last_valid.step(DIRECTIONS[(roll - 1) as usize], 1);
        if in_bounds(columns, next) {
            last_valid = next;
            rolls += 1;
        } else {
            inside = false;
        }
    }
    let pos = &mut ctx.pos;
    pos.g.ball = last_valid;
    pos.g.ball_moving = true;
    if inside {
        landing_mode(pos, last_valid, mode::SCATTER_BALL)
    } else {
        mode::THROW_IN
    }
}

/// CATCH_KICKOFF on the newest revision (`ask_for_diving_catch`, then `handle_regular_catch`):
/// the mode the step goes on in, `None` for what is not ported. Nobody under the ball: the ball
/// bounces (SCATTER_BALL). A player without tackle zones under a ball in play and moving:
/// FAILED_CATCH. Not ported: a player next to the ball (inside the scatter bounds) who may dive
/// for it (`canAttemptCatchInAdjacentSquares`, standing and not distracted: the catch choice);
/// a player with tackle zones under the ball (the catch roll); a player under a ball that is
/// not in play or not moving (the step would hold a catcher over a bounce).
fn catch_kickoff(pos: &Position, columns: (i8, i8)) -> Option<i16> {
    let ball = pos.g.ball;
    if ball.is_some() {
        for n in ball.neighbours() {
            if !in_bounds(columns, n) {
                continue;
            }
            let o = pos.board.player_at(n);
            if o != NO_SLOT
                && pos.players[o as usize].has_prop(prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES)
                && pos.board.state(o).is_some_and(|s| s.is_standing() && !s.is_distracted())
            {
                return None;
            }
        }
    }
    let under = if ball.is_some() { pos.board.player_at(ball) } else { NO_SLOT };
    if under == NO_SLOT {
        return Some(mode::SCATTER_BALL);
    }
    if pos.g.ball_in_play && pos.g.ball_moving && !pos.board.state(under).is_some_and(|s| s.has_tacklezones()) {
        return Some(mode::FAILED_CATCH);
    }
    None
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[MODE] == mode::NONE {
        return Flow::Next;
    }
    let columns = scatter_columns(&ctx.pos);
    if e.p[MODE] == mode::CATCH_KICKOFF {
        return match catch_kickoff(&ctx.pos, columns) {
            Some(m) => {
                e.p[MODE] = m;
                Flow::Repeat
            }
            None => Flow::Unported,
        };
    }
    let scatter = match e.p[MODE] {
        mode::SCATTER_BALL => false,
        mode::THREE_SQUARE_SCATTER => true,
        _ => return Flow::Unported,
    };
    e.p[MODE] = if !ctx.pos.g.ball_in_play {
        mode::NONE
    } else if ctx.pos.g.ball.is_none() {
        // The engine scatters from (0,0) then; nothing sets such a ball.
        return Flow::Unported;
    } else if scatter {
        scatter_ball(ctx, e, columns)
    } else {
        bounce_ball(ctx, e, fx, columns)
    };
    if e.p[MODE] != mode::NONE {
        // `pushCurrentStepOnStack()`: the step runs again in the new mode.
        return Flow::Repeat;
    }

    // The mode is gone: the step ends.
    let pos = &ctx.pos;
    let ball = pos.g.ball;
    let catcher = pos.board.player_at(ball);
    if catcher != NO_SLOT {
        for n in ball.neighbours() {
            if !n.is_on_pitch() {
                continue;
            }
            let o = pos.board.player_at(n);
            if o != NO_SLOT
                && is_home_slot(o) != is_home_slot(catcher)
                && pos.board.state(o).is_some_and(|s| s.has_tacklezones())
                && pos.players[o as usize].has_prop(prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH)
            {
                // The Quick Bite sequence.
                return Flow::Unported;
            }
        }
    }
    fx.publish(ParamKey::CatcherId, if catcher == NO_SLOT { NO_PLAYER as i32 } else { catcher as i32 });
    if pos.g.turn_mode == TurnMode::Kickoff && ball.is_some() && !in_bounds(columns, ball) {
        fx.publish(ParamKey::Touchback, 1);
    }
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // Stored in the scatter bounds, which every execution with a mode sets anew.
        ParamKey::KickoffBounds => Recv::Pass,
        ParamKey::CatchScatterThrowInModeCleared => {
            e.p[MODE] = mode::NONE;
            Recv::Pass
        }
        ParamKey::CatchScatterThrowInMode => {
            e.p[MODE] = p.v as i16 + 1;
            Recv::Consumed
        }
        // Not held (the engine stores and consumes it).
        ParamKey::ThrowInCoordinate => Recv::Unknown,
        ParamKey::UsingModifyingSkill => {
            if p.v == 0 {
                return Recv::Unknown;
            }
            e.p[USING_MODIFYING_SKILL] = 1;
            Recv::Pass
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::props::{Prop, PropSet};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, PRONE, STANDING};

    /// One step over a waiting `NoOp`, run by the machine; what reaches the `NoOp` is what the
    /// step published.
    pub(crate) struct Rig {
        pub c: Ctx<SeededDice>,
        pub seen: [Option<Param>; 4],
        pub n: usize,
        pub start: fn(&mut Ctx<SeededDice>, &mut Entry, &mut Fx) -> Flow,
        pub set: fn(&mut Entry, &Param) -> Recv,
    }

    pub(crate) struct One;
    impl Steps for One {
        type Ctx = Rig;
        type Action = u8;
        fn ported(_: StepId) -> bool {
            true
        }
        fn start(r: &mut Rig, e: &mut Entry, fx: &mut Fx) -> Flow {
            if e.step == StepId::NoOp {
                Flow::Continue
            } else {
                (r.start)(&mut r.c, e, fx)
            }
        }
        fn command(_: &mut Rig, _: &mut Entry, _: &u8, _: &mut Fx) -> Flow {
            Flow::Next
        }
        fn set_param(r: &mut Rig, e: &mut Entry, p: &Param) -> Recv {
            if e.step == StepId::NoOp {
                r.seen[r.n] = Some(*p);
                r.n += 1;
                Recv::Pass
            } else {
                (r.set)(e, p)
            }
        }
        fn on_push(_: &mut Rig, _: &[Entry]) {}
        fn finished(_: &Rig) -> bool {
            false
        }
    }

    /// Runs `e` to the next halt: the halt, the entry the machine stopped on, the rig.
    pub(crate) fn drive(r: &mut Rig, e: Entry) -> (Halt, Entry) {
        let mut m: Machine<u8> = Machine::new();
        assert!(m.stack.push_sequence(&[e, Entry::new(StepId::NoOp)]));
        let mut fx = Box::new(Fx::new());
        let halt = m.run::<One>(r, &mut fx);
        (halt, *m.current().unwrap())
    }

    pub(crate) fn grant(pos: &mut Position, slot: u8, p: Prop) {
        let mut set = PropSet::EMPTY;
        set.0[(p.0 >> 6) as usize] |= 1u64 << (p.0 & 63);
        pos.players[slot as usize].set_temp_props(set);
    }

    const HOME: u8 = 3;
    const AWAY: u8 = 40;

    fn rig(seed: u64) -> Rig {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
        c.pos.g.ball_in_play = true;
        Rig { c, seen: [None; 4], n: 0, start: start::<SeededDice>, set: set_param }
    }

    fn step(m: i16) -> Entry {
        Entry::new(StepId::CatchScatterThrowIn).with(MODE, m)
    }

    /// The first scatter roll of a seed, and where it takes a ball from `from`.
    fn first(seed: u64, from: Coord) -> (i32, Coord) {
        let roll = SeededDice::new(seed).scatter_direction();
        (roll, from.step(DIRECTIONS[(roll - 1) as usize], 1))
    }

    fn param(key: ParamKey, v: i32) -> Option<Param> {
        Some(Param { key, v })
    }

    fn place(pos: &mut Position, slot: u8, c: Coord, state: u32) {
        pos.board.set_coord(slot, c);
        pos.board.set_state(slot, PState(state));
    }

    #[test]
    fn the_names_follow_the_engine_order() {
        assert_eq!(MODE_NAMES.len(), 21);
        assert_eq!(MODE_NAMES[mode::CATCH_SCATTER as usize], "catchScatter");
        assert_eq!(MODE_NAMES[mode::FAILED_CATCH as usize], "failedCatch");
        assert_eq!(MODE_NAMES[mode::SCATTER_BALL as usize], "scatterBall");
        assert_eq!(MODE_NAMES[mode::THREE_SQUARE_SCATTER as usize], "threeSquareScatter");
        assert_eq!(MODE_NAMES[mode::THROW_IN as usize], "throwIn");
        for (i, d) in DIRECTIONS.iter().enumerate() {
            assert_eq!(*d as usize, i);
        }
    }

    /// `start_without_mode_returns_next`: nothing changes, nothing is published.
    #[test]
    fn without_a_mode_the_step_goes_on() {
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        let (halt, at) = drive(&mut r, step(mode::NONE).with(ROLL, 4).with(PHASE, 2));
        assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
        assert_eq!((r.n, r.c.dice.calls), (0, 0));
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(5, 5), false));
    }

    /// `scatter_ball_no_ball_returns_next`: the mode goes, the step ends with CATCHER_ID none.
    #[test]
    fn a_ball_out_of_play_is_not_scattered() {
        for m in [mode::SCATTER_BALL, mode::THREE_SQUARE_SCATTER] {
            let mut r = rig(0);
            r.c.pos.g.ball_in_play = false;
            let (halt, at) = drive(&mut r, step(m));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            assert_eq!(r.c.dice.calls, 0);
            assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
            assert!(!r.c.pos.g.ball_moving);
        }
    }

    /// `scatter_ball_in_play_loops_until_terminal`: one D8, the ball one square on and moving,
    /// CATCHER_ID none on an empty square.
    #[test]
    fn a_bounce_onto_an_empty_square_ends_the_step() {
        for seed in 0..12 {
            let from = Coord::new(10, 7);
            let (_, to) = first(seed, from);
            let mut r = rig(seed);
            r.c.pos.g.ball = from;
            let (halt, at) = drive(&mut r, step(mode::SCATTER_BALL).with(ROLL, 3));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            assert_eq!(r.c.dice.calls, 1);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.pos.g.out_of_bounds), (to, true, false));
            assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
        }
    }

    /// A bounce onto a player: with tackle zones CATCH_SCATTER, without FAILED_CATCH; the step
    /// repeats into that mode, which is not ported. The kept roll is reset.
    #[test]
    fn a_bounce_onto_a_player_repeats_into_the_catch() {
        for (state, want) in [
            (STANDING | BIT_ACTIVE, mode::CATCH_SCATTER),
            (PRONE, mode::FAILED_CATCH),
            (STANDING | BIT_CONFUSED, mode::FAILED_CATCH),
        ] {
            let from = Coord::new(10, 7);
            let (_, to) = first(5, from);
            let mut r = rig(5);
            r.c.pos.g.ball = from;
            place(&mut r.c.pos, HOME, to, state);
            let (halt, at) = drive(&mut r, step(mode::SCATTER_BALL).with(ROLL, 3));
            assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn));
            assert_eq!((at.p[MODE], at.p[ROLL]), (want, 0));
            assert_eq!((r.c.dice.calls, r.n), (1, 0));
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (to, true));
        }
    }

    /// `a_bounce_out_of_the_field_publishes_ball_out_of_bounds_from_the_switch_on`: out of
    /// bounds, BALL_OUT_OF_BOUNDS, and the THROW_IN mode (not ported).
    #[test]
    fn a_bounce_off_the_pitch_is_a_throw_in() {
        // A corner: five of the eight directions leave the pitch.
        let from = Coord::new(0, 0);
        let seed = (0..64).find(|s| !first(*s, from).1.is_on_pitch()).unwrap();
        let (_, to) = first(seed, from);
        let mut r = rig(seed);
        r.c.pos.g.ball = from;
        let (halt, at) = drive(&mut r, step(mode::SCATTER_BALL));
        assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!(at.p[MODE], mode::THROW_IN);
        assert_eq!(r.seen, [param(ParamKey::BallOutOfBounds, 1), None, None, None]);
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.pos.g.out_of_bounds), (to, true, true));
    }

    /// A kick-off bounce over the half-way line: TOUCHBACK from the bounce, CATCHER_ID (the
    /// player the ball came down on, if any), and TOUCHBACK again from the end of the step.
    #[test]
    fn a_kick_off_bounce_out_of_the_half_is_a_touchback() {
        // Home kicks: the receiving half is columns 13..=25.
        let from = Coord::new(13, 7);
        let seed = (0..64).find(|s| first(*s, from).1.x == 12).unwrap();
        let (_, to) = first(seed, from);
        for with_player in [false, true] {
            let mut r = rig(seed);
            r.c.pos.g.turn_mode = TurnMode::Kickoff;
            r.c.pos.g.ball = from;
            if with_player {
                place(&mut r.c.pos, HOME, to, STANDING | BIT_ACTIVE);
            }
            let (halt, at) = drive(&mut r, step(mode::SCATTER_BALL));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            let catcher = if with_player { HOME as i32 } else { NO_PLAYER as i32 };
            assert_eq!(
                r.seen,
                [param(ParamKey::Touchback, 1), param(ParamKey::CatcherId, catcher), param(ParamKey::Touchback, 1), None]
            );
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.out_of_bounds), (to, true));
        }
        // Away kicks: the receiving half is columns 0..=12, and a bounce inside it is plain.
        let from = Coord::new(5, 7);
        let mut r = rig(seed);
        r.c.pos.g.turn_mode = TurnMode::Kickoff;
        r.c.pos.g.home_playing = false;
        r.c.pos.g.ball = from;
        let (halt, _) = drive(&mut r, step(mode::SCATTER_BALL));
        assert_eq!(halt, Halt::Decision);
        assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
        assert!(!r.c.pos.g.out_of_bounds);
    }

    /// `failed_deflection_conversion_transitions_to_three_square_scatter`'s scatter: three D8
    /// from mid-pitch, then SCATTER_BALL, whose bounce is the fourth.
    #[test]
    fn a_three_square_scatter_is_three_rolls_and_a_bounce() {
        for seed in 0..12 {
            let mut d = SeededDice::new(seed);
            let mut to = Coord::new(12, 7);
            for _ in 0..4 {
                to = to.step(DIRECTIONS[(d.scatter_direction() - 1) as usize], 1);
            }
            let mut r = rig(seed);
            r.c.pos.g.ball = Coord::new(12, 7);
            let (halt, at) = drive(&mut r, step(mode::THREE_SQUARE_SCATTER));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            assert_eq!(r.c.dice.calls, 4);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (to, true));
            assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
        }
    }

    /// A three-square scatter that leaves the pitch: the roll that leaves is drawn, the ball
    /// stays on the last square inside, THROW_IN; nothing is published and the ball is not
    /// marked out of bounds.
    #[test]
    fn a_three_square_scatter_off_the_pitch_is_a_throw_in() {
        let from = Coord::new(0, 0);
        let seed = (0..64).find(|s| !first(*s, from).1.is_on_pitch()).unwrap();
        let mut r = rig(seed);
        r.c.pos.g.ball = from;
        let (halt, at) = drive(&mut r, step(mode::THREE_SQUARE_SCATTER));
        assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!(at.p[MODE], mode::THROW_IN);
        assert_eq!((r.c.dice.calls, r.n), (1, 0));
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.pos.g.out_of_bounds), (from, true, false));
    }

    /// A three-square scatter that ends on a player.
    #[test]
    fn a_three_square_scatter_onto_a_player_repeats_into_the_catch() {
        let mut d = SeededDice::new(7);
        let mut to = Coord::new(12, 7);
        for _ in 0..3 {
            to = to.step(DIRECTIONS[(d.scatter_direction() - 1) as usize], 1);
        }
        let mut r = rig(7);
        r.c.pos.g.ball = Coord::new(12, 7);
        place(&mut r.c.pos, AWAY, to, STANDING);
        let (halt, at) = drive(&mut r, step(mode::THREE_SQUARE_SCATTER));
        assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!(at.p[MODE], mode::CATCH_SCATTER);
        assert_eq!(r.c.dice.calls, 3);
    }

    /// The end of the step with a player under the ball: CATCHER_ID names him; an opposing
    /// Quick Bite player with tackle zones next to him is the unported sequence.
    #[test]
    fn the_end_names_the_player_under_the_ball() {
        let quick_bite = prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH;
        // (biter slot, biter state, with the property) → unported
        for (biter, state, has, unported) in [
            (AWAY, STANDING | BIT_ACTIVE, true, true),
            (AWAY, STANDING | BIT_ACTIVE, false, false),
            (AWAY, PRONE, true, false),
            (AWAY, STANDING | BIT_CONFUSED, true, false),
            (HOME + 1, STANDING | BIT_ACTIVE, true, false),
        ] {
            let mut r = rig(0);
            r.c.pos.g.ball_in_play = false;
            r.c.pos.g.ball = Coord::new(8, 8);
            place(&mut r.c.pos, HOME, Coord::new(8, 8), PRONE);
            place(&mut r.c.pos, biter, Coord::new(9, 9), state);
            if has {
                grant(&mut r.c.pos, biter, quick_bite);
            }
            let (halt, _) = drive(&mut r, step(mode::SCATTER_BALL));
            if unported {
                assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn));
                assert_eq!(r.n, 0);
            } else {
                assert_eq!(halt, Halt::Decision);
                assert_eq!(r.seen, [param(ParamKey::CatcherId, HOME as i32), None, None, None]);
            }
        }
    }

    /// `handle_regular_catch` for CATCH_KICKOFF on the newest revision: nobody under the ball,
    /// it bounces (one D8); a player with tackle zones under it catches (unported), as does a
    /// Diving Catch player next to it (the catch choice).
    #[test]
    fn a_kick_off_on_an_empty_square_bounces() {
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        r.c.pos.g.ball_in_play = true;
        r.c.pos.g.ball_moving = true;
        let (halt, _) = drive(&mut r, step(mode::CATCH_KICKOFF));
        assert_eq!(halt, Halt::Decision);
        assert_eq!(r.c.dice.calls, 1);
        assert!(r.c.pos.g.ball.is_adjacent(Coord::new(5, 5)));
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        r.c.pos.g.ball_in_play = true;
        r.c.pos.g.ball_moving = true;
        r.c.pos.board.set_coord(3, Coord::new(5, 5));
        r.c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        assert_eq!(drive(&mut r, step(mode::CATCH_KICKOFF)).0, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!(r.c.dice.calls, 0);
        // a prone player under the ball: FAILED_CATCH, which is unported
        r.c.pos.board.set_state(3, PState(PRONE));
        let (halt, at) = drive(&mut r, step(mode::CATCH_KICKOFF));
        assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!((at.p[MODE], r.c.dice.calls), (mode::FAILED_CATCH, 0));
    }

    /// Every mode but the two scatters and the kick-off catch is unported, before anything
    /// changes.
    #[test]
    fn the_other_modes_are_unported() {
        for m in 1..MODE_NAMES.len() as i16 {
            if m == mode::SCATTER_BALL || m == mode::THREE_SQUARE_SCATTER || m == mode::CATCH_KICKOFF {
                continue;
            }
            let mut r = rig(0);
            r.c.pos.g.ball = Coord::new(5, 5);
            let (halt, at) = drive(&mut r, step(m));
            assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn), "{m}");
            assert_eq!(at, step(m));
            assert_eq!((r.c.dice.calls, r.n, r.c.pos.g.ball_moving), (0, 0, false));
        }
        // A ball in play that is nowhere.
        let mut r = rig(0);
        assert_eq!(drive(&mut r, step(mode::SCATTER_BALL)).0, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!(r.c.dice.calls, 0);
    }

    /// `mode_parameter_accepted`, `throw_in_coordinate_parameter_accepted` and the rest of
    /// `set_parameter` / `consumes_parameter`.
    #[test]
    fn the_parameters_are_stored_and_consumed_as_in_the_engine() {
        let give = |e: &mut Entry, key, v| set_param(e, &Param { key, v });
        let mut e = Entry::new(StepId::CatchScatterThrowIn);
        // The parameter carries the engine discriminant (SCATTER_BALL = 17).
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInMode, 17), Recv::Consumed);
        assert_eq!(e.p[MODE], mode::SCATTER_BALL);
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInModeCleared, 0), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::CatchScatterThrowIn));
        assert_eq!(give(&mut e, ParamKey::KickoffBounds, 1), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CatcherId, 3), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::Touchback, 1), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::CatchScatterThrowIn));
        assert_eq!(give(&mut e, ParamKey::UsingModifyingSkill, 1), Recv::Pass);
        assert_eq!(e.p[USING_MODIFYING_SKILL], 1);
        assert_eq!(give(&mut e, ParamKey::UsingModifyingSkill, 0), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::ThrowInCoordinate, Coord::new(0, 5).pack() as i32), Recv::Unknown);
    }
}
