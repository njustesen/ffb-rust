//! `StepSecondMoveFuriousOutburst` (mixed, 12-26):
//! `ffb-engine/src/step/mixed/step_second_move_furious_outburst.rs`.
//!
//! `execute_step`: with END_TURN or END_PLAYER_ACTION the end label. No square chosen yet: the
//! selected player is no longer the stab target; the eligible squares are the empty squares on
//! the pitch within three squares of the acting player (only the other team's end zone when
//! the ball carrier scores), added to the move squares in derived form (a marker entry,
//! `furious_outburst::insert_derived`, module comment there); the ball on the acting player's square
//! is noted; the step waits for the square. A square chosen: the acting player (and the ball he
//! holds) stands on it, the scatter of a moving ball he landed on is published, the next step.
//!
//! Commands: the square (`act::FURIOUS_OUTBURST_SQUARE`) taken when it is eligible;
//! CLIENT_END_TURN; then `execute_step`.
//!
//! Unported (nothing changed): a selected player without a state, a marker held already or
//! the held move squares and the marker above `MoveSquares::CAP`.
//!
//! Payload: END_TURN, END_PLAYER_ACTION, the end label, whether the eligible squares are not
//! empty (the set is worked out again from the board), the chosen square (`sq_word`),
//! WITH_BALL.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::end_feeding::check_touchdown;
use crate::steps::furious_outburst::{bounce, insert_derived, radius_squares, selected, teleport, with_ball};
use crate::steps::{sq_word, word_sq, Field, FieldKind};

pub const END_TURN: usize = 0;
pub const END_PLAYER_ACTION: usize = 1;
pub const GOTO_ON_END: usize = 2;
/// The eligible squares are not empty.
pub const SQUARES: usize = 3;
/// `coordinate` ([`sq_word`]).
pub const COORD: usize = 4;
pub const WITH_BALL: usize = 5;

pub const FIELDS: &[Field] = &[
    Field::flag("endTurn", END_TURN),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("fieldCoordinates", SQUARES, FieldKind::NonEmpty, 0),
    Field::square("coordinate", COORD),
    Field::flag("withBall", WITH_BALL),
];
pub const UNSET: &[&str] = &[];

/// The acting player's square and whether only the end zone counts (`check_touchdown`);
/// `None` when the acting player has no square.
fn origin(pos: &Position) -> Option<(Coord, bool)> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return None;
    }
    let at = pos.board.coord(slot);
    if !at.is_some() {
        return None;
    }
    Some((at, check_touchdown(pos)))
}

/// The eligible squares (module comment), in the engine's order (dx, then dy, from -3), and
/// their number; `None` when the acting player has no square.
fn eligible(pos: &Position, out: &mut [Coord; 48]) -> Option<usize> {
    let (at, endzone_only) = origin(pos)?;
    Some(radius_squares(pos, at, endzone_only, out))
}

/// `start` (`execute_step`); nothing changed when unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let before = (ctx.pos, *e);
    let flow = execute(&mut ctx.pos, e, fx);
    if flow == Flow::Unported {
        (ctx.pos, *e) = before;
    }
    flow
}

fn execute(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[END_TURN] != 0 || e.p[END_PLAYER_ACTION] != 0 {
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
    }
    if e.p[COORD] == 0 {
        let t = selected(pos);
        if t != NO_SLOT {
            let Some(state) = pos.board.state(t) else {
                // (a) The selected target is a fielded player: he has a state.
                debug_assert!(false, "a selected target without a state");
                return Flow::Unported;
            };
            pos.board.set_state(t, state.change_selected_stab_target(false));
        }
        let mut squares = [Coord::NONE; 48];
        if let Some(n) = eligible(pos, &mut squares) {
            e.p[SQUARES] = (n > 0) as i16;
            let (at, endzone_only) = origin(pos).unwrap_or((Coord::NONE, false));
            if !insert_derived(pos, at, endzone_only) {
                return Flow::Unported;
            }
        }
        e.p[WITH_BALL] = with_ball(pos) as i16;
        return Flow::Continue;
    }
    let to = word_sq(e.p[COORD]);
    let ball = e.p[WITH_BALL] != 0;
    teleport(pos, to, ball);
    bounce(pos, to, ball, fx);
    Flow::Next
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::FURIOUS_OUTBURST_SQUARE => {
            if e.p[SQUARES] != 0 {
                let c = Coord::unpack(a.a);
                let mut squares = [Coord::NONE; 48];
                let Some(n) = eligible(&ctx.pos, &mut squares) else { return Flow::Unported };
                if squares[..n].contains(&c) {
                    e.p[COORD] = sq_word(c);
                }
            }
        }
        act::END_TURN => e.p[END_TURN] = 1,
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: END_PLAYER_ACTION, END_TURN and GOTO_LABEL_ON_END; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = (p.v != 0) as i16,
        ParamKey::EndTurn => e.p[END_TURN] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}
