//! `StepFirstMoveFuriousOutburst` (mixed, 12-26):
//! `ffb-engine/src/step/mixed/step_first_move_furious_outburst.rs`.
//!
//! `execute_step`: with END_PLAYER_ACTION the target selection is cancelled and the end label.
//! No square chosen yet: the selected player becomes the defender and the selected stab target,
//! the empty squares next to him are the eligible squares and are added to the move squares,
//! the ball on the acting player's square is noted; the step waits for the square. A square
//! chosen: every chomp of the acting player ends, he (and the ball he holds) stands on it, the
//! selected player is the stab target and no longer the blitz target, the target selection is
//! committed, USING_STAB is published (and the scatter of a moving ball he landed on), the next
//! step.
//!
//! Commands: the square (`act::FURIOUS_OUTBURST_SQUARE`) taken when it is eligible;
//! END_PLAYER_ACTION; then `execute_step`.
//!
//! Unported (nothing changed): a selected player without a state, more move squares than
//! `MoveSquares::CAP`.
//!
//! Payload: END_PLAYER_ACTION, the end label, whether the eligible squares are not empty (the
//! set is worked out again from the board), the chosen square (`sq_word`), WITH_BALL.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ts, Position};
use crate::steps::furious_outburst::{bounce, insert_squares, selected, teleport, with_ball};
use crate::steps::{sq_word, word_sq, Field, FieldKind};

pub const END_PLAYER_ACTION: usize = 0;
pub const GOTO_ON_END: usize = 1;
/// The eligible squares are not empty.
pub const SQUARES: usize = 2;
/// `coordinate` ([`sq_word`]).
pub const COORD: usize = 3;
pub const WITH_BALL: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("fieldCoordinates", SQUARES, FieldKind::NonEmpty, 0),
    Field::square("coordinate", COORD),
    Field::flag("withBall", WITH_BALL),
];
pub const UNSET: &[&str] = &[];

/// The empty squares on the pitch next to the selected player, in the order of
/// `Coord::neighbours`, and their number; `None` without a selected player on a square.
fn eligible(pos: &Position, out: &mut [Coord; 8]) -> Option<usize> {
    let t = selected(pos);
    if t == NO_SLOT {
        return None;
    }
    let at = pos.board.coord(t);
    if !at.is_some() {
        return None;
    }
    let mut n = 0;
    for c in at.neighbours() {
        if c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
            out[n] = c;
            n += 1;
        }
    }
    Some(n)
}

/// `start` (`execute_step`); nothing changed when unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let before = (ctx.pos, *e);
    let flow = execute(&mut ctx.pos, &mut ctx.dice, e, fx);
    if flow == Flow::Unported {
        (ctx.pos, *e) = before;
    }
    flow
}

fn execute<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[END_PLAYER_ACTION] != 0 {
        if let Some(t) = pos.target.as_mut() {
            t.status = ts::CANCELED;
        }
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
    }
    let t = selected(pos);
    if e.p[COORD] == 0 {
        if t != NO_SLOT {
            pos.g.defender = t;
            let Some(state) = pos.board.state(t) else {
                // (a) The selected target is a fielded player: he has a state.
                debug_assert!(false, "a selected target without a state");
                return Flow::Unported;
            };
            pos.board.set_state(t, state.change_selected_stab_target(true));
            let mut squares = [Coord::NONE; 8];
            if let Some(n) = eligible(pos, &mut squares) {
                e.p[SQUARES] = (n > 0) as i16;
                if !insert_squares(pos, &squares[..n]) {
                    return Flow::Unported;
                }
            }
            e.p[WITH_BALL] = with_ball(pos) as i16;
        }
        return Flow::Continue;
    }
    let to = word_sq(e.p[COORD]);
    let ball = e.p[WITH_BALL] != 0;
    let slot = pos.acting.slot;
    if slot != NO_SLOT {
        // TRICKSTER_RELEASES_CHOMPS: every chomp the player is in ends before the teleport (a
        // ReportChompRemoved per chompee let go).
        let freed = if D::RECORDS { crate::report::chomp_rec::before_release(&pos.board, slot) } else { ([NO_SLOT; crate::board::CHOMPS], 0) };
        pos.board.release_all_chomps(slot);
        if D::RECORDS {
            if let Some(r) = crate::report::chomp_rec::released(&pos.board, slot, &freed.0[..freed.1]) {
                dice.report(r);
            }
        }
    }
    teleport(pos, to, ball);
    if t != NO_SLOT {
        let Some(state) = pos.board.state(t) else {
            // (a) The selected target is a fielded player: he has a state.
            debug_assert!(false, "a selected target without a state");
            return Flow::Unported;
        };
        pos.board.set_state(t, state.change_selected_stab_target(true).change_selected_blitz_target(false));
    }
    pos.commit_target();
    fx.publish(ParamKey::UsingStab, 1);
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
                let mut squares = [Coord::NONE; 8];
                let Some(n) = eligible(&ctx.pos, &mut squares) else { return Flow::Unported };
                if squares[..n].contains(&c) {
                    e.p[COORD] = sq_word(c);
                }
            }
        }
        act::END_PLAYER_ACTION => e.p[END_PLAYER_ACTION] = 1,
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: END_PLAYER_ACTION and GOTO_LABEL_ON_END; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}
