//! Whole-command fast paths: a command in a *plain* position is answered in straight-line code,
//! without the step machine. The machine (`Machine::apply_generic`) stays the reference and the
//! fallback: a fast path either leaves machine and context exactly as the machine would have, or
//! changes nothing and answers `None`.
//!
//! The paths (all free of dice):
//!
//! - **a plain square** ([`plain_square`]): `Action::Move` with a path of one square, given to
//!   InitSelecting (the parked mover of a MOVE declaration) or to InitMoving (a mover between
//!   two squares). The machine runs the rest of the Select sequence, the Move sequence (46
//!   steps, of which InitMoving, InitActivation, Move, DivingTackle and EndMoving change the
//!   position) and then the next Move sequence up to its waiting InitMoving (after a step
//!   without a rush a further move is always possible).
//! - **the end of a plain mover's action** ([`plain_end`]): `Action::EndPlayerAction` given to
//!   InitMoving. The machine runs EndMoving, the EndPlayerAction sequence (15 steps) and the
//!   Select sequence up to its waiting InitSelecting.
//!
//! What makes a position plain is one conservative predicate per path; whatever it does not
//! name is left to the machine. The stack must be exactly the sequence the waiting step heads
//! (nothing below it, every payload as the generator built it), so no parameter a step
//! publishes on the way can reach an entry that outlives the command.
//!
//! Proof of equality: a build with debug assertions runs the machine on the kept state after
//! every fast path and holds the two to each other ([`shortcut`]); the test below does it on
//! random positions; `fast-bench --speed --verify-fastpath` does it in a release build over real
//! games (`ffb-fast-bridge` `speed.rs`).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{GameStatus, PlayerAction, SkillId, StepId, TurnMode};
use crate::geom::{Coord, FIELD_WIDTH, SQUARES};
use crate::machine::{Fx, Halt, Machine};
use crate::moves::{find_tacklezones, is_next_move_going_for_it, is_next_move_possible, update_move_squares};
use crate::props::prop;
use crate::pstate::PRONE;
use crate::rules::{act, Action, Ctx};
use crate::seqs;
use crate::stack::{Entry, Stack};
use crate::state::{ap, opt, td, Position};
use crate::steps::end_feeding::{change_player_action_to_none, check_touchdown};
use std::sync::OnceLock;

/// The two decisions a fast path starts from and ends at, as the machine leaves them: the
/// waiting step and the stack under it (with the stack's runs, as a push of the sequence and a
/// pop of its first step leave them).
struct Waits {
    /// InitSelecting of a Select sequence (no persistence update, no blitz move) and the 18
    /// steps under it.
    select_cur: Entry,
    select_rest: Stack,
    /// InitMoving of a Move sequence without a path, gaze victim, start or Blood Lust action,
    /// and the 45 steps under it.
    move_cur: Entry,
    move_rest: Stack,
}

static WAITS: OnceLock<Waits> = OnceLock::new();

/// The waiting first step of the sequence `generate` pushes, and the stack under it. A
/// generator that pushed nothing gives a NoOp, which no waiting step equals.
fn waiting(generate: impl Fn(&mut Fx)) -> (Entry, Stack) {
    let mut fx = Fx::new();
    generate(&mut fx);
    let mut stack = Stack::new();
    let mut current = Entry::new(StepId::NoOp);
    if let Some((seq, masks)) = fx.last_push() {
        let pushed = match masks {
            Some(masks) => stack.push_masked(seq, masks),
            None => stack.push_sequence(seq),
        };
        if pushed {
            if let Some(first) = stack.pop() {
                current = first;
            }
        }
    }
    (current, stack)
}

fn waits() -> &'static Waits {
    WAITS.get_or_init(|| {
        let (select_cur, select_rest) =
            waiting(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false }));
        let (move_cur, move_rest) = waiting(|fx| {
            seqs::move_(
                fx,
                &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None },
            )
        });
        Waits { select_cur, select_rest, move_cur, move_rest }
    })
}

/// The acting-player flags a plain mover may have. Every other flag (standing up, jumping, held
/// in place, Blood Lust, a pending Fumblerooskie, a foul, a block, ...) leaves the command to
/// the machine.
const PLAIN_FLAGS: u32 = ap::GOES_FOR_IT | ap::TOOK_SQUARE | ap::HAS_MOVED | ap::DODGING;

/// The acting player of a plain MOVE in a regular turn, or `None`. Excluded here:
///
/// - no acting player, any action but MOVE, any flag outside [`PLAIN_FLAGS`];
/// - a target selection (blitz, gaze), a defender or a last defender (Foul Appearance,
///   Trickster, Dump-Off and Tentacles read them);
/// - every turn mode but REGULAR, a finished game, an enforced timeout;
/// - a mover with a negatrait the activation rolls for (Animal Savagery, Bone Head, Really
///   Stupid, Take Root, Unchannelled Fury, Blood Lust), one that moves randomly or rushes after
///   a block (Ball and Chain), one with a once-only extra rush, one with the Wisdom
///   enhancement;
/// - the stalling mark with the stalling check on (StallingPlayer may roll).
#[inline]
fn plain_mover(pos: &Position) -> Option<Slot> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT
        || pos.acting.action != Some(PlayerAction::Move)
        || pos.acting.flags & !PLAIN_FLAGS != 0
        || pos.target.is_some()
        || pos.g.defender != NO_SLOT
        || pos.g.last_defender != NO_SLOT
        || pos.g.turn_mode != TurnMode::Regular
        || pos.g.status == GameStatus::Finished
        || pos.g.timeout_enforced
        || (pos.g.stalling && pos.g.options & opt::ENABLE_STALLING_CHECK != 0)
    {
        return None;
    }
    let p = &pos.players[slot as usize];
    if p.wisdom_granted
        || p.has_prop(prop::MOVES_RANDOMLY)
        || p.has_prop(prop::GO_FOR_IT_AFTER_BLOCK)
        || p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI_ONCE)
        || p.has_skill(SkillId::AnimalSavagery)
        || p.has_skill(SkillId::BoneHead)
        || p.has_skill(SkillId::ReallyStupid)
        || p.has_skill(SkillId::TakeRoot)
        || p.has_skill(SkillId::UnchannelledFury)
        || p.has_skill(SkillId::BloodLust)
    {
        return None;
    }
    Some(slot)
}

/// What EndMoving (its end-of-action branch), the EndPlayerAction sequence and EndFeeding leave
/// of a plain mover without a touchdown: no defender, the stalling mark reset, no pass
/// coordinate, the acting player retired and cleared.
#[inline]
fn end_action(pos: &mut Position) {
    pos.g.defender = NO_SLOT;
    pos.g.stalling = false;
    pos.g.pass_coordinate = Coord::NONE;
    // Unported only for a Squig Rage player standing up and for the Wisdom enhancement, which
    // `plain_mover` left to the machine.
    let retired = change_player_action_to_none(pos);
    debug_assert!(retired.is_ok());
}

/// `Action::Move` with one square, for a plain mover (see [`plain_mover`]) whose step neither
/// dodges nor rushes. Besides `plain_mover`, left to the machine:
///
/// - a path that is not exactly one square; a square that is off the pitch, not next to the
///   mover or not free; square (0, 0) as either end (its packed word is the steps' "none");
/// - a mover without a state, pinned (rooted, chomped), without a move left, whose step is a
///   rush, or who stands in an opposing tackle zone (a dodge; with it go Tentacles, Shadowing
///   and Diving Tackle, which need an opponent with tackle zones next to the square left);
/// - trap doors on the pitch; a moving ball on the target square (a pick-up); a held ball that
///   is, or would be carried, in an end-zone column (the touchdown check).
#[inline]
fn plain_square<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits) -> Option<Halt> {
    let pos = &ctx.pos;
    let slot = plain_mover(pos)?;
    if a.path.len() != 1 {
        return None;
    }
    let to = a.path.as_slice()[0];
    let from = pos.board.coord(slot);
    if !from.is_on_pitch() || !to.is_on_pitch() || from.pack() == 0 || to.pack() == 0 || from.distance_in_steps(to) != 1 {
        return None;
    }
    let state = pos.board.state(slot)?;
    // InitActivation's state: with it, and one square more on the counter without a rush, a
    // further move is always possible (the rushes are left), so the command ends at the next
    // InitMoving.
    let activated = state.recover_tacklezones().change_eye_gouged(false);
    if state.is_pinned() || !activated.is_able_to_move() || pos.board.player_at(to) != NO_SLOT || pos.g.trap_doors {
        return None;
    }
    if !is_next_move_possible(pos, false) || is_next_move_going_for_it(pos) || find_tacklezones(pos, slot) != 0 {
        return None;
    }
    // `StepMove`: a ball that is not moving on the mover's square goes along.
    let rides = !pos.g.ball_moving && from == pos.g.ball;
    if pos.g.ball_in_play {
        if pos.g.ball_moving {
            if pos.g.ball == to {
                return None;
            }
        } else {
            let ball = if rides { to } else { pos.g.ball };
            if ball.is_on_pitch() && (ball.x == 0 || ball.x == FIELD_WIDTH - 1) {
                return None;
            }
        }
    }

    // From here on nothing is left to the machine.
    let pos = &mut ctx.pos;
    // InitMoving: the square is a move square without a dodge or a rush.
    pos.acting.set_flag(ap::DODGING, false);
    pos.acting.set_flag(ap::HAS_MOVED, true);
    pos.acting.set_flag(ap::TOOK_SQUARE, true);
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    pos.g.concession_possible = false;
    let mut rest = a.path;
    rest.pop_front();
    ctx.path = rest;
    // InitActivation.
    pos.board.set_state(slot, activated);
    // Move.
    pos.acting.current_move += 1;
    if rides {
        pos.g.ball = to;
    }
    pos.board.set_coord(slot, to);
    let rush = is_next_move_going_for_it(pos);
    pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    // EndMoving. (The defender is none already.) A next move is possible, see above: the next
    // Move sequence. The move squares of InitMoving are overwritten by Move's, and EndMoving's
    // are Move's again: one update, on the state all three end with.
    debug_assert!(is_next_move_possible(pos, false));
    let updated = update_move_squares(pos, false);
    debug_assert!(updated.is_ok());
    m.stack.copy_from(&w.move_rest);
    m.wait_at(w.move_cur);
    Some(Halt::Decision)
}

/// `Action::EndPlayerAction` given to InitMoving by a plain mover (see [`plain_mover`]).
/// Besides `plain_mover`, left to the machine: a touchdown (the turn ends).
#[inline]
fn plain_end<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, w: &Waits) -> Option<Halt> {
    let pos = &mut ctx.pos;
    plain_mover(pos)?;
    if check_touchdown(pos) {
        return None;
    }
    // InitMoving: a player that took no square and was prone has not moved.
    if !pos.acting.flag(ap::TOOK_SQUARE) && pos.acting.old_state.is_some_and(|s| s.base() == PRONE) {
        pos.acting.set_flag(ap::HAS_MOVED, false);
    }
    end_action(pos);
    m.stack.copy_from(&w.select_rest);
    m.wait_at(w.select_cur);
    Some(Halt::Decision)
}

/// The fast paths alone: `Some(halt)` with machine and context as the machine would leave
/// them, or `None` with nothing changed.
#[inline]
pub fn fast<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<Halt> {
    if a.kind != act::MOVE && a.kind != act::END_PLAYER_ACTION {
        return None;
    }
    if !m.is_waiting() || m.forwarded().is_some() {
        return None;
    }
    let cur = *m.current()?;
    let w = waits();
    if cur == w.move_cur {
        if m.stack.entries() != w.move_rest.entries() {
            return None;
        }
        if a.kind == act::MOVE {
            plain_square(m, ctx, a, w)
        } else {
            plain_end(m, ctx, w)
        }
    } else if cur == w.select_cur && a.kind == act::MOVE {
        if m.stack.entries() != w.select_rest.entries() {
            return None;
        }
        plain_square(m, ctx, a, w)
    } else {
        None
    }
}

/// `Steps::shortcut` of the BB2025 rule set: [`fast`]. A build with debug assertions holds
/// every answer to the machine: after a fast path the machine runs the command on the state
/// kept from before, and halt, position, path, stack (every live entry), waiting step,
/// forwarded command and the dice's draw count must be the same; after a `None` nothing may
/// have changed. (The machine's result is the one that stays.)
#[inline]
pub fn shortcut<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<Halt> {
    #[cfg(debug_assertions)]
    {
        let (m0, pos0, path0, calls0) = (*m, ctx.pos, ctx.path, ctx.dice.main_calls());
        let answer = fast(m, ctx, a);
        match answer {
            None => {
                assert!(same_machine(m, &m0) && same_position(&ctx.pos, &pos0) && ctx.path == path0, "a fast path gave up after a change");
            }
            Some(h) => {
                let (m1, pos1, path1) = (*m, ctx.pos, ctx.path);
                *m = m0;
                ctx.pos = pos0;
                ctx.path = path0;
                let mut fx = Fx::new();
                let want = m.apply_generic::<crate::rules::Bb25<D>>(ctx, *a, &mut fx);
                assert!(want == h, "fast path halt {h:?}, machine {want:?}");
                assert!(same_machine(m, &m1), "fast path and machine differ in the stack");
                assert!(same_position(&ctx.pos, &pos1), "fast path and machine differ in the position");
                assert!(ctx.path == path1, "fast path and machine differ in the path");
                assert!(ctx.dice.main_calls() == calls0, "the machine drew dice where the fast path drew none");
            }
        }
        answer
    }
    #[cfg(not(debug_assertions))]
    {
        fast(m, ctx, a)
    }
}

/// Two machines are the same: the live stack entries (every field), the current step, whether
/// it waits, the forwarded command, the count of bad gotos.
pub fn same_machine(a: &Machine<Action>, b: &Machine<Action>) -> bool {
    a.stack.entries() == b.stack.entries()
        && a.current() == b.current()
        && a.is_waiting() == b.is_waiting()
        && a.forwarded() == b.forwarded()
        && a.bad_gotos == b.bad_gotos
}

/// Two positions are the same, field for field. (The board through its readers: per slot the
/// square, the state and the arrival stamp, the counter, per pitch square its player and
/// count, and the derived square sets. The move squares in their order.)
pub fn same_position(a: &Position, b: &Position) -> bool {
    // Every field is named, so a new one does not go unseen.
    let Position { target, folded_blitz_target, g, acting, turn, board, players, used, move_squares } = a;
    if *target != b.target
        || *folded_blitz_target != b.folded_blitz_target
        || *g != b.g
        || *acting != b.acting
        || *turn != b.turn
        || *used != b.used
        || move_squares.as_slice() != b.move_squares.as_slice()
    {
        return false;
    }
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        if players[s] != b.players[s]
            || board.coord(slot) != b.board.coord(slot)
            || board.state(slot) != b.board.state(slot)
            || board.arrival(slot) != b.board.arrival(slot)
        {
            return false;
        }
        s += 1;
    }
    if board.arrival_counter() != b.board.arrival_counter()
        || board.state_slots() != b.board.state_slots()
        || board.occupied_squares() != b.board.occupied_squares()
        || board.tacklezone_squares(true) != b.board.tacklezone_squares(true)
        || board.tacklezone_squares(false) != b.board.tacklezone_squares(false)
    {
        return false;
    }
    let mut i = 0;
    while i < SQUARES {
        let c = Coord::from_index(i);
        if board.player_at(c) != b.board.player_at(c) || board.count_at(c) != b.board.count_at(c) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::moves::tests::{random_position, Rng};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::rules::Bb25;

    type R = Bb25<SeededDice>;

    /// A random position made plainer in random steps, so that the predicates hold often
    /// while every exclusion still occurs.
    fn position(r: &mut Rng) -> Position {
        let mut pos = random_position(r);
        if r.below(8) != 0 {
            pos.g.turn_mode = TurnMode::Regular;
        }
        if r.below(8) != 0 {
            pos.acting.action = Some(PlayerAction::Move);
        }
        if r.below(8) != 0 {
            pos.g.defender = NO_SLOT;
        }
        if r.below(6) != 0 {
            pos.acting.flags &= PLAIN_FLAGS;
        }
        if r.below(4) == 0 {
            pos.acting.flags |= ap::TOOK_SQUARE;
        }
        if r.below(3) == 0 {
            pos.g.options |= opt::ENABLE_STALLING_CHECK;
            pos.g.stalling = r.below(3) == 0;
        }
        pos.g.trap_doors = r.below(20) == 0;
        pos.g.timeout_enforced = r.below(20) == 0;
        // Thin the crowd: most players leave the pitch.
        let keep = r.below(5);
        for slot in 0..SLOTS as Slot {
            if slot != pos.acting.slot && r.below(8) >= keep {
                pos.board.remove_coord(slot);
            }
        }
        let slot = pos.acting.slot;
        if slot != NO_SLOT {
            if r.below(8) != 0 {
                pos.board.set_state(slot, PState(MOVING | BIT_ACTIVE));
            }
            if r.below(8) != 0 {
                pos.acting.old_state = Some(PState(if r.below(6) == 0 { PRONE } else { STANDING } | BIT_ACTIVE));
            }
            if r.below(8) != 0 && !pos.board.coord(slot).is_on_pitch() {
                pos.board.set_coord(slot, Coord::new(r.below(26) as i8, r.below(15) as i8));
            }
            if r.below(3) != 0 {
                pos.acting.current_move = r.below(1 + pos.players[slot as usize].stats[crate::state::stat::MA].max(0) as u64 + 3) as i16;
            }
            // The ball: nowhere, on the mover, next to him, moving or held.
            let at = pos.board.coord(slot);
            match r.below(5) {
                0 => {}
                1 | 2 => {
                    pos.g.ball = at;
                    pos.g.ball_in_play = true;
                    pos.g.ball_moving = r.below(6) == 0;
                }
                _ => {
                    pos.g.ball = Coord::new(at.x.saturating_add(r.below(3) as i8 - 1), at.y.saturating_add(r.below(3) as i8 - 1));
                    pos.g.ball_in_play = r.below(4) != 0;
                    pos.g.ball_moving = r.below(2) == 0;
                }
            }
        }
        pos
    }

    /// The command: a one-square path to a neighbour (mostly), other paths, the end of the
    /// action, and a command no fast path takes.
    fn command(r: &mut Rng, pos: &Position) -> Action {
        let at = if pos.acting.slot == NO_SLOT { Coord::new(5, 5) } else { pos.board.coord(pos.acting.slot) };
        let step = |r: &mut Rng, c: Coord| Coord::new(c.x.saturating_add(r.below(3) as i8 - 1), c.y.saturating_add(r.below(3) as i8 - 1));
        match r.below(12) {
            0..=6 => Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[step(r, at)]).unwrap() },
            7 => {
                let first = step(r, at);
                Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[first, step(r, first)]).unwrap() }
            }
            8 => Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[Coord::new(r.below(26) as i8, r.below(15) as i8)]).unwrap() },
            9 | 10 => Action::new(act::END_PLAYER_ACTION, 0, 0),
            _ => Action::new(act::END_TURN, 0, 0),
        }
    }

    /// Wherever a fast path answers, the machine leaves the same halt, position, dice, path and
    /// machine (stack, waiting step, forwarded command); wherever it does not, it changed
    /// nothing. Over random positions at both waiting steps, with stacks that are and are not
    /// the bare sequence.
    #[test]
    fn the_fast_paths_equal_the_machine_on_random_positions() {
        let w = waits();
        assert_eq!((w.select_cur.step, w.select_rest.len()), (StepId::InitSelecting, 18));
        assert_eq!((w.move_cur.step, w.move_rest.len()), (StepId::InitMoving, 45));
        let mut r = Rng(0x9E37_79B9_7F4A_7C15);
        let mut fx = Box::new(Fx::new());
        let (mut n, mut hits) = (0u32, [0u32; 4]);
        let mut carried = 0u32;
        for i in 0..60_000u32 {
            let pos = position(&mut r);
            let a = command(&mut r, &pos);
            let at_select = r.below(2) == 0;
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let mut m0: Machine<Action> = Machine::at_decision(rest, cur);
            // Sometimes not the bare sequence: a step below it, or a payload that differs.
            match r.below(12) {
                0 => assert!(m0.stack.insert(0, Entry::new(StepId::EndTurn))),
                1 => {
                    let at = r.below(m0.stack.len() as u64) as usize;
                    m0.stack.entries_mut()[at].p[5] ^= 1;
                }
                2 => {
                    let mut e = cur;
                    e.p[4] ^= 1;
                    m0 = Machine::at_decision(rest, e);
                }
                _ => {}
            }
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            match fast(&mut m, &mut c, &a) {
                None => {
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                }
                Some(h) => {
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(same_machine(&m, &gm), "case {i}: machine\n fast {:?}\n want {:?}", m.current(), gm.current());
                    assert!(same_position(&c.pos, &gc.pos), "case {i}: position\n fast {:?} {:?}\n want {:?} {:?}", c.pos.acting, c.pos.g, gc.pos.acting, gc.pos.g);
                    assert!(c.path == gc.path && c.dice == gc.dice && c.dice == ctx0.dice, "case {i}: path or dice");
                    // The stack behaves as the machine's from here on (its runs included):
                    // the same publish walk.
                    hits[(at_select as usize) << 1 | (a.kind == act::MOVE) as usize] += 1;
                    carried += (c.pos.g.ball != ctx0.pos.g.ball) as u32;
                }
            }
        }
        let all: u32 = hits.iter().sum();
        println!(
            "FASTPATH random positions={n} fast={all} ({:.1}%) | InitMoving<-EndPlayerAction {} InitMoving<-Move {} InitSelecting<-Move {} | \
             moves that carried the ball {carried}",
            100.0 * all as f64 / n as f64,
            hits[0],
            hits[1],
            hits[3]
        );
        assert_eq!(hits[2], 0, "InitSelecting takes no EndPlayerAction fast path");
        assert!(hits[0] > 500 && hits[1] > 500 && hits[3] > 500, "{hits:?}");
        assert!(carried > 50, "{carried}");
    }
}
