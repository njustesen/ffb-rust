//! `StepPlaceBall`: `ffb-engine/src/step/bb2025/shared/step_place_ball.rs`.
//!
//! Ported:
//! - no dropped ball carrier, or a mode that is not SCATTER_BALL: DROPPED_BALL_CARRIER none,
//!   the next step (published on every such execution, as the engine does);
//! - a carrier who cannot place the ball (no `canPlaceBallWhenKnockedDownOrPlacedProne`, or
//!   hypnotized, confused or without a state): the same;
//! - a carrier who could, with no free square next to the ball: the next step, nothing
//!   published;
//! - the offer (`setup`): the free squares next to the ball are kept, a carrier of the team
//!   that does not play answers on his own side (`homePlaying` is turned for the dialog), and
//!   the step waits for the Safe Pair of Hands question;
//! - the answer declined (CLIENT_USE_SKILL with the skill's property): DONE, `leave` (the move
//!   squares are cleared, `homePlaying` turned back, DROPPED_BALL_CARRIER none);
//! - the answer used: SELECT (the free squares become the move squares, the turn mode
//!   SAFE_PAIR_OF_HANDS, the step waits for the square); the square (CLIENT_FIELD_COORDINATE,
//!   `act::PLACE_BALL_SQUARE`): PLACE (the ball moving on it, the turn mode before the dialog,
//!   CATCH_SCATTER_THROW_IN_MODE cleared, END_TURN false when `prevent`, then `leave`).
//!
//! - any other command (an answer that names a skill without the property among them): the
//!   step runs again in its phase; in ASK that is `setup` again, which works
//!   `ballCarrierTeamTurn` out anew (true once the offer turned `homePlaying`); a square that is
//!   not one of the free ones changes nothing; a free square is PLACE in any phase.
//!
//! Unported: an entry loaded from the engine past `setup` (whether `homePlaying` was turned,
//! `ballCarrierTeamTurn`, has no JSON key; the step holds it only for an offer it made or set up
//! again, [`PH_TURNED`] / [`PH_OWN`]), except for a command that runs `setup` again, and except
//! with an acting player while the carrier's side plays: then `ballCarrierTeamTurn` is whether
//! the carrier is of the acting player's team (`adopt`). (The
//! engine's `waitingForOpponent` mark of PLACE is not held: no rule reads it.)
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the carrier's
//! slot + 1 (0 = none; 12-25 tenth run, was the bare slot, which could not tell slot 0 from
//! none), the mode (discriminant + 1, 0 = none), the phase, `prevent` (the engine's
//! `revertEndTurn`), and the free squares next to the ball in two words ([`square_words`]).

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::catch_scatter_throw_in::{mode, MODE_NAMES};
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// The carrier's slot + 1; 0 = none.
pub const PLAYER: usize = 0;
/// `CatchScatterThrowInMode as i16 + 1`; 0 = none.
pub const MODE: usize = 1;
/// Index into [`PHASE_NAMES`].
pub const PHASE: usize = 2;
pub const PREVENT: usize = 3;
/// `adjacentSquares` ([`square_words`]): the corner word, then the mask word.
pub const SQUARES: usize = 4;

pub const PHASE_NAMES: &[&str] = &["ASK", "SELECT", "PLACE", "DONE"];
pub(crate) const ASK: i16 = 0;
pub(crate) const SELECT: i16 = 1;
const PLACE: i16 = 2;
const DONE: i16 = 3;

/// `Entry::phase`: this machine made the offer, so [`PH_TURNED`] is known.
pub const PH_OWN: u8 = 1 << 0;
/// `Entry::phase`: `ballCarrierTeamTurn` is false (`homePlaying` was turned for the dialog).
pub const PH_TURNED: u8 = 1 << 1;

pub const FIELDS: &[Field] = &[
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("catchScatterThrowInMode", MODE, FieldKind::Names(MODE_NAMES), 0),
    Field::new("stepPhase", PHASE, FieldKind::Names(PHASE_NAMES), 0),
    Field::flag("prevent", PREVENT),
    Field::new("fieldCoordinates", SQUARES, FieldKind::SquareSet, 0),
];
/// The chosen square.
pub const UNSET: &[&str] = &["fieldCoordinate"];

/// A set of squares inside one 3 × 3 box as two words: the box's corner (the smallest x and
/// the smallest y of the squares) as its pitch index + 1, and a bit a square (`dx * 3 + dy`
/// from the corner). The empty set is `(0, 0)`. `None`: squares off the pitch or wider apart.
pub fn square_words(squares: &[Coord]) -> Option<(i16, i16)> {
    if squares.is_empty() {
        return Some((0, 0));
    }
    let (mut x, mut y) = (i8::MAX, i8::MAX);
    for c in squares {
        if !c.is_on_pitch() {
            return None;
        }
        x = x.min(c.x);
        y = y.min(c.y);
    }
    let corner = Coord::new(x, y);
    let mut mask = 0i16;
    for c in squares {
        let (dx, dy) = (c.x - x, c.y - y);
        if dx > 2 || dy > 2 {
            return None;
        }
        mask |= 1 << (dx * 3 + dy);
    }
    Some((corner.index() as i16 + 1, mask))
}

/// Whether square `c` is in the set of [`square_words`] `(corner, mask)`.
fn holds(corner: i16, mask: i16, c: Coord) -> bool {
    if corner <= 0 || !c.is_on_pitch() {
        return false;
    }
    let base = Coord::from_index(corner as usize - 1);
    let (dx, dy) = (c.x - base.x, c.y - base.y);
    (0..=2).contains(&dx) && (0..=2).contains(&dy) && mask >> (dx * 3 + dy) & 1 != 0
}

/// `setup`'s free squares next to the ball (`find_adjacent_coordinates(ball, FIELD, 1)` with no
/// player on them), as [`square_words`].
fn free_squares(pos: &crate::state::Position) -> (i16, i16) {
    let ball = pos.g.ball;
    if !ball.is_some() {
        return (0, 0);
    }
    let mut list = [Coord::NONE; 8];
    let mut n = 0;
    for c in ball.neighbours() {
        if c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
            list[n] = c;
            n += 1;
        }
    }
    // Every square lies next to the ball: one 3 × 3 box.
    square_words(&list[..n]).unwrap_or((0, 0))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    if e.p[MODE] != mode::SCATTER_BALL {
        fx.publish(ParamKey::DroppedBallCarrier, NO_PLAYER as i32);
        return Flow::Next;
    }
    if e.p[PHASE] != ASK {
        // A later phase is entered only with a carrier, and is held only for an offer this
        // machine made.
        if e.phase & PH_OWN == 0 || e.p[PLAYER] == 0 {
            return Flow::Unported;
        }
        return match e.p[PHASE] {
            SELECT => {
                // The free squares as move squares, the turn mode SAFE_PAIR_OF_HANDS, and the
                // wait for the coach's square.
                let pos = &mut ctx.pos;
                pos.move_squares.clear();
                let base = Coord::from_index(e.p[SQUARES].max(1) as usize - 1);
                let mut bit: i8 = 0;
                while bit < 9 {
                    if e.p[SQUARES + 1] >> bit & 1 != 0 {
                        let c = base.add(bit / 3, bit % 3);
                        pos.move_squares.push(crate::state::MoveSq { c, dodge: 0, gfi: 0 });
                    }
                    bit += 1;
                }
                crate::steps::end_turn::set_turn_mode(pos, TurnMode::SafePairOfHands);
                Flow::Continue
            }
            DONE => leave(ctx, e, fx),
            // PLACE runs from the command, which holds the chosen square.
            _ => Flow::Unported,
        };
    }
    let pos = &mut ctx.pos;
    // The carrier (slot + 1, 0 = none).
    let can_use = e.p[PLAYER] != 0 && {
        let slot = (e.p[PLAYER] - 1) as u8;
        pos.players[slot as usize].has_prop(prop::CAN_PLACE_BALL_WHEN_KNOCKED_DOWN_OR_PLACED_PRONE)
            && pos.board.state(slot).is_some_and(|s| !s.is_hypnotized() && !s.is_confused())
    };
    if !can_use {
        // What the step does without a carrier, too.
        fx.publish(ParamKey::DroppedBallCarrier, NO_PLAYER as i32);
        return Flow::Next;
    }
    let slot = (e.p[PLAYER] - 1) as u8;
    let (corner, mask) = free_squares(pos);
    e.p[SQUARES] = corner;
    e.p[SQUARES + 1] = mask;
    if mask == 0 {
        return Flow::Next;
    }
    // The offer: a carrier of the team that does not play answers on his own side.
    let team_turn = pos.g.home_playing == is_home_slot(slot);
    e.phase = e.phase & !PH_TURNED | PH_OWN | if team_turn { 0 } else { PH_TURNED };
    if !team_turn {
        pos.g.home_playing = !pos.g.home_playing;
    }
    // `showDialog(DialogSkillUseParameter(carrier, skill, 0), !homePlaying)`.
    if D::RECORDS {
        let stop = !ctx.pos.g.home_playing;
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
    }
    Flow::Continue
}

/// `leave`: the move squares are cleared, `homePlaying` is turned back when the dialog turned
/// it, and DROPPED_BALL_CARRIER none is published.
fn leave<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    ctx.pos.move_squares.clear();
    if e.phase & PH_TURNED != 0 {
        ctx.pos.g.home_playing = !ctx.pos.g.home_playing;
    }
    fx.publish(ParamKey::DroppedBallCarrier, NO_PLAYER as i32);
    Flow::Next
}

/// An entry loaded from the engine at or past the offer: `ballCarrierTeamTurn` is whether the carrier
/// is of the acting player's team (the acting player's team is the one whose turn it was before
/// the dialog turned `homePlaying`). Without an acting player it stays unknown.
fn adopt<D: Dice>(ctx: &Ctx<D>, e: &mut Entry) {
    let acting = ctx.pos.acting.slot;
    if e.phase & PH_OWN != 0 || e.p[PLAYER] == 0 || acting == NO_SLOT {
        return;
    }
    // Past the offer the carrier's side plays (the dialog turned `homePlaying` if it had to).
    let carrier = (e.p[PLAYER] - 1) as u8;
    if ctx.pos.g.home_playing != is_home_slot(carrier) {
        return;
    }
    let team_turn = is_home_slot(acting) == is_home_slot(carrier);
    e.phase = e.phase & !PH_TURNED | PH_OWN | if team_turn { 0 } else { PH_TURNED };
}

/// `handle_command`: CLIENT_USE_SKILL for the Safe Pair of Hands question (used: SELECT,
/// declined: DONE, and the step runs again), and CLIENT_FIELD_COORDINATE for one of the free
/// squares (PLACE). Held only for an offer this machine made.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    adopt(ctx, e);
    let skill_ok = a.b >= 0
        && (a.b as usize) < SkillId::COUNT
        && crate::props::skill_props(SkillId::from_u8(a.b as u8)).has(prop::CAN_PLACE_BALL_WHEN_KNOCKED_DOWN_OR_PLACED_PRONE);
    if a.kind != act::PLACE_BALL_SQUARE && !(a.kind == act::USE_SKILL && skill_ok) {
        // The engine's last arm: `execute_step` in the phase the step is in. In ASK that is
        // `setup` again, which works `ballCarrierTeamTurn` out anew from `homePlaying` (true
        // once the offer turned it), so an entry loaded from the engine is held from here on.
        let before = *e;
        let flow = if e.p[PHASE] == ASK { e.phase &= !(PH_OWN | PH_TURNED); start(ctx, e, fx) } else if e.phase & PH_OWN == 0 { Flow::Unported } else { start(ctx, e, fx) };
        if flow == Flow::Unported {
            *e = before;
        }
        return flow;
    }
    if e.phase & PH_OWN == 0 || e.p[PLAYER] == 0 || e.p[MODE] != mode::SCATTER_BALL {
        return Flow::Unported;
    }
    if a.kind == act::PLACE_BALL_SQUARE {
        let c = Coord::unpack(a.a);
        // Another square: the engine waits again, nothing changes.
        if !holds(e.p[SQUARES], e.p[SQUARES + 1], c) {
            return Flow::Continue;
        }
        e.p[PHASE] = PLACE;
        // `execute_step`: the dialog hidden, and the opponent waited for when the dialog turned
        // `homePlaying`.
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
            if e.phase & PH_TURNED != 0 {
                crate::report::dialog_op(&mut ctx.dice, crate::report::dlg_op::WAITING, true);
            }
        }
        // The ball on the chosen square, moving; the turn mode before the dialog.
        // `ReportPlaceBallDirection(player, ball.direction_to(chosen))`.
        if D::RECORDS {
            let b = ctx.pos.g.ball;
            let dir = if b.is_some() && b != c { crate::report::dir_code((c.x - b.x) as i32, (c.y - b.y) as i32) } else { 0 };
            ctx.dice.report(crate::report::Rep::PlaceBallDirection { slot: (e.p[PLAYER] - 1) as crate::board::Slot, dir });
        }
        let pos = &mut ctx.pos;
        pos.g.ball = c;
        pos.g.ball_moving = true;
        if let Some(last) = pos.g.last_turn_mode {
            crate::steps::end_turn::set_turn_mode(pos, last);
        }
        fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
        if e.p[PREVENT] != 0 {
            fx.publish(ParamKey::EndTurn, 0);
        }
        return leave(ctx, e, fx);
    }
    // The answer to the question (in any phase, as the engine's arm).
    // `ReportSkillUse(carrier, skill, used, PLACE_BALL)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::SkillUse {
            slot: (e.p[PLAYER] - 1) as u8,
            skill: SkillId::from_u8(a.b as u8),
            used: a.a != 0,
            use_: crate::report::su::PLACE_BALL,
            null_skill: false,
        });
    }
    e.p[PHASE] = if a.a != 0 { SELECT } else { DONE };
    start(ctx, e, fx)
}

/// `set_parameter`; the step consumes nothing.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::DroppedBallCarrier => e.p[PLAYER] = if p.v == NO_PLAYER as i32 { 0 } else { p.v as i16 + 1 },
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
        assert_eq!((e.p[PLAYER], e.p[MODE]), (slot as i16 + 1, mode::SCATTER_BALL));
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

    /// `opponent_carrier_dialog_flips_home_playing_and_decline_restores`: the free squares next
    /// to the ball are kept and the step waits; a carrier of the team that does not play answers
    /// on his own side. Declined, `leave` turns the side back and publishes
    /// DROPPED_BALL_CARRIER none. With every square next to the ball taken there is no offer,
    /// and nothing is published.
    #[test]
    fn a_carrier_who_can_place_the_ball() {
        for home_playing in [true, false] {
            let (mut r, mut e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            r.c.pos.g.home_playing = home_playing;
            r.c.pos.board.set_coord(12, Coord::new(4, 4));
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
            // Seven free squares: all but (4,4) around (5,5); the corner is (4,4).
            assert_eq!((e.p[SQUARES], e.p[SQUARES + 1]), (Coord::new(4, 4).index() as i16 + 1, 0b111_101_110));
            // P1 (slot 3) is of the home team.
            assert!(r.c.pos.g.home_playing);
            assert_eq!(e.phase & PH_TURNED != 0, !home_playing);
            let declined = Action::new(act::USE_SKILL, 0, SkillId::SafePairOfHands as i16);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut r.c, &mut e, &declined, &mut fx), Flow::Next);
            assert_eq!(r.c.pos.g.home_playing, home_playing);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::DroppedBallCarrier, v: NO_PLAYER as i32 }));
            assert_eq!(fx.published(1), None);
            assert_eq!(e.p[PHASE], DONE);
        }
        // An entry loaded past the offer: whether the side was turned is not known.
        let (mut r, mut e) = rig(P1);
        grant(&mut r.c.pos, P1, PLACE_BALL);
        e.p[SQUARES + 1] = 1;
        let declined = Action::new(act::USE_SKILL, 0, SkillId::SafePairOfHands as i16);
        assert_eq!(command(&mut r.c, &mut e, &declined, &mut Box::new(Fx::new())), Flow::Unported);
        // Another command at the question (the engine's last arm, `execute_step`): `setup`
        // again, which finds the carrier's side playing (the offer turned it) and so does not
        // turn it back at the end; the loaded entry is held from there.
        for own in [true, false] {
            let (mut r, mut e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            r.c.pos.g.home_playing = false;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
            assert!(r.c.pos.g.home_playing && e.phase & PH_TURNED != 0);
            if !own {
                e.phase = 0;
            }
            let other = Action::new(act::USE_SKILL, 0, SkillId::Block as i16);
            assert_eq!(command(&mut r.c, &mut e, &other, &mut fx), Flow::Continue);
            assert_eq!(e.phase, PH_OWN);
            assert_eq!(command(&mut r.c, &mut e, &declined, &mut Box::new(Fx::new())), Flow::Next);
            assert!(r.c.pos.g.home_playing);
        }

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

    /// `accepted_safe_pair_of_hands_places_the_ball_on_the_chosen_square`,
    /// `safe_pair_of_hands_restores_the_mode_it_replaced_even_with_no_last_mode` (SELECT, then
    /// CLIENT_FIELD_COORDINATE): the free
    /// squares become the move squares and the turn mode SAFE_PAIR_OF_HANDS; the chosen square
    /// takes the moving ball, the turn mode before the dialog comes back, and `leave` follows
    /// with CATCH_SCATTER_THROW_IN_MODE cleared (and END_TURN false for `prevent`) first. A
    /// square that is not free is not held.
    #[test]
    fn the_skill_used_places_the_ball() {
        for prevent in [false, true] {
            let (mut r, mut e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            r.c.pos.g.home_playing = false;
            r.c.pos.g.turn_mode = TurnMode::Regular;
            e.p[PREVENT] = prevent as i16;
            r.c.pos.board.set_coord(12, Coord::new(4, 4));
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
            let used = Action::new(act::USE_SKILL, 1, SkillId::SafePairOfHands as i16);
            assert_eq!(command(&mut r.c, &mut e, &used, &mut fx), Flow::Continue);
            assert_eq!(e.p[PHASE], SELECT);
            assert_eq!(r.c.pos.g.turn_mode, TurnMode::SafePairOfHands);
            assert_eq!(r.c.pos.g.last_turn_mode, Some(TurnMode::Regular));
            assert_eq!(r.c.pos.move_squares.as_slice().len(), 7);
            assert!(r.c.pos.move_squares.get(Coord::new(4, 4)).is_none());
            assert!(r.c.pos.move_squares.get(Coord::new(6, 6)).is_some());
            let taken = Action::new(act::PLACE_BALL_SQUARE, Coord::new(4, 4).pack(), 0);
            let before = (e, r.c.pos.g);
            assert_eq!(command(&mut r.c, &mut e, &taken, &mut fx), Flow::Continue);
            assert!((e, r.c.pos.g) == before);
            let mut fx = Box::new(Fx::new());
            let square = Action::new(act::PLACE_BALL_SQUARE, Coord::new(6, 6).pack(), 0);
            assert_eq!(command(&mut r.c, &mut e, &square, &mut fx), Flow::Next);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(6, 6), true));
            assert_eq!(r.c.pos.g.turn_mode, TurnMode::Regular);
            assert!(!r.c.pos.g.home_playing);
            assert_eq!(r.c.pos.move_squares.as_slice().len(), 0);
            let mut want = vec![Param { key: ParamKey::CatchScatterThrowInModeCleared, v: 0 }];
            if prevent {
                want.push(Param { key: ParamKey::EndTurn, v: 0 });
            }
            want.push(Param { key: ParamKey::DroppedBallCarrier, v: NO_PLAYER as i32 });
            let got: Vec<Param> = (0..4).filter_map(|i| fx.published(i)).collect();
            assert_eq!(got, want);
        }
    }

    /// The square set: the corner and a bit a square; squares wider apart than one box, or off
    /// the pitch, are refused.
    #[test]
    fn square_words_pack_one_box() {
        assert_eq!(square_words(&[]), Some((0, 0)));
        assert_eq!(square_words(&[Coord::new(6, 6)]), Some((Coord::new(6, 6).index() as i16 + 1, 1)));
        assert_eq!(square_words(&[Coord::new(6, 4), Coord::new(4, 6)]), Some((Coord::new(4, 4).index() as i16 + 1, 1 << 6 | 1 << 2)));
        assert_eq!(square_words(&[Coord::new(4, 4), Coord::new(7, 4)]), None);
        assert_eq!(square_words(&[Coord::new(-1, 4)]), None);
    }

    /// The later phases of an entry this machine did not make are not ported.
    #[test]
    fn the_phases_after_the_offer_are_unported() {
        for phase in 1..PHASE_NAMES.len() as i16 {
            let (mut r, e) = rig(P1);
            assert_eq!(drive(&mut r, e.with(PHASE, phase)).0, Halt::Unported(StepId::PlaceBall));
            assert_eq!(r.n, 0);
        }
    }

    /// An entry loaded in SELECT with an acting player while the carrier's side plays: the
    /// acting player's team is the one whose turn it was, so a carrier of the other team had his
    /// side turned for the dialog, and `leave` turns it back. Another command runs SELECT again
    /// (the engine's last arm); the square is placed. Without an acting player, or with the
    /// other side playing, it stays unported.
    #[test]
    fn a_loaded_selection_takes_the_turn_from_the_acting_player() {
        for (acting, turned_back) in [(4u8, false), (40u8, true)] {
            let (mut r, mut e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            r.c.pos.g.home_playing = true;
            r.c.pos.acting.slot = acting;
            r.c.pos.g.turn_mode = TurnMode::SafePairOfHands;
            r.c.pos.g.last_turn_mode = Some(TurnMode::Regular);
            e.p[PHASE] = SELECT;
            e.p[SQUARES] = Coord::new(4, 4).index() as i16 + 1;
            e.p[SQUARES + 1] = 1 << 8;
            let mut fx = Box::new(Fx::new());
            let other = Action::new(act::FOLLOWUP, 0, 0);
            assert_eq!(command(&mut r.c, &mut e, &other, &mut fx), Flow::Continue);
            assert_eq!(e.phase, PH_OWN | if turned_back { PH_TURNED } else { 0 });
            assert!(r.c.pos.move_squares.get(Coord::new(6, 6)).is_some());
            let square = Action::new(act::PLACE_BALL_SQUARE, Coord::new(6, 6).pack(), 0);
            assert_eq!(command(&mut r.c, &mut e, &square, &mut Box::new(Fx::new())), Flow::Next);
            assert_eq!(r.c.pos.g.ball, Coord::new(6, 6));
            assert_eq!(r.c.pos.g.home_playing, !turned_back);
        }
        for (acting, home_playing) in [(NO_SLOT, true), (4, false)] {
            let (mut r, mut e) = rig(P1);
            grant(&mut r.c.pos, P1, PLACE_BALL);
            r.c.pos.g.home_playing = home_playing;
            r.c.pos.acting.slot = acting;
            e.p[PHASE] = SELECT;
            let other = Action::new(act::FOLLOWUP, 0, 0);
            assert_eq!(command(&mut r.c, &mut e, &other, &mut Box::new(Fx::new())), Flow::Unported);
            assert_eq!(e.phase, 0);
        }
    }

    /// Slot 0 is a carrier of its own (the word is slot + 1): with the skill he is offered the
    /// placement; without a carrier slot 0's skill does not count.
    #[test]
    fn slot_zero_is_a_carrier_like_any_other() {
        let (mut r, e) = rig(0);
        assert_eq!(e.p[PLAYER], 1);
        goes_on(&mut r, e, true);
        let (mut r, mut e) = rig(0);
        grant(&mut r.c.pos, 0, PLACE_BALL);
        r.c.pos.g.home_playing = true;
        assert_eq!(start(&mut r.c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(e.phase, PH_OWN);
        let (mut r, _) = rig(0);
        grant(&mut r.c.pos, 0, PLACE_BALL);
        goes_on(&mut r, Entry::new(StepId::PlaceBall).with(MODE, mode::SCATTER_BALL), true);
    }

    /// `set_parameter`: the carrier (or none), the mode, REVERT_END_TURN; nothing is consumed.
    #[test]
    fn the_parameters_are_stored_and_passed_on() {
        let give = |e: &mut Entry, key, v| set_param(e, &Param { key, v });
        let mut e = Entry::new(StepId::PlaceBall);
        assert_eq!(give(&mut e, ParamKey::DroppedBallCarrier, P1 as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInMode, 17), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 1), Recv::Pass);
        assert_eq!(e.p, Entry::new(StepId::PlaceBall).with(PLAYER, 4).with(MODE, 18).with(PREVENT, 1).p);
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
