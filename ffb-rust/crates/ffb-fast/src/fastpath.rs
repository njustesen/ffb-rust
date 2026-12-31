//! Whole-command fast paths: a command in a *plain* position is answered in straight-line code,
//! without the step machine. The machine (`Machine::apply_generic`) stays the reference and the
//! fallback: a fast path either leaves machine and context exactly as the machine would have, or
//! changes nothing and answers `None`.
//!
//! The paths (free of dice but for one roll: a plain square of a mover whose Bone Head or Take
//! Root roll is still open rolls it, with dice that can be taken back, and leaves a failed roll
//! to the machine with the dice put back):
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

use crate::board::{Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::dice::{Dice, RollKind, SeededDice};
use crate::enums::{GameStatus, ParamKey, PlayerAction, SkillId, StepId, TurnMode};
use crate::geom::Path;
use crate::machine::{Param, Recv};
use crate::pstate::{PState, BIT_ACTIVE, BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_STAB_TARGET, BLOCKED, MOVING, STANDING};
use crate::state::{ts, TargetSel};
use crate::steps::block_roll;
use crate::select::{has_ball, is_considered_stalling};
use crate::state::ind;
use crate::steps::end_turn;
use crate::reroll::skill_roll_successful;
use crate::steps::stand_up::MINIMUM_MOVE_TO_STAND_UP;
use crate::geom::{Coord, FIELD_HEIGHT, FIELD_WIDTH};
use crate::machine::{Fx, Halt, Machine, Tail};
use crate::moves::{find_tacklezones, is_next_move_going_for_it, is_next_move_possible};
use crate::props::prop;
use crate::pstate::PRONE;
use crate::rules::{act, Action, Ctx};
use crate::seqs;
use crate::stack::{Entry, Stack};
use crate::state::{ap, opt, stat, td, Position};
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
    /// InitMoving of a BlitzMove sequence (the Move sequence without the activation block, the
    /// foul appearance, the dump-off and the gaze) without a path, gaze victim or start, and the
    /// steps under it: where a BLITZ_MOVE square without a roll ends.
    blitz_move_cur: Entry,
    blitz_move_rest: Stack,
    /// The Select sequence a turn starts with (built with the persistence update) is, entry
    /// for entry, the one above: its InitSelecting and the 18 steps under it. (The parameter
    /// has no payload word.) [`plain_end_turn`] answers only while this holds.
    turn_start_is_select: bool,
    /// The block roll of a declared BLOCK and of the block of a blitz ([`Prompt`]).
    block: Prompt,
    blitz: Prompt,
    /// (m37 r13) The InitBlocking of a BLOCK declared without its defender, waiting for the
    /// block command (the Block sequence without SET_DEFENDER under it), and the block roll that
    /// command reaches ([`plain_declared_block`]).
    init_block_cur: Entry,
    init_block_rest: Stack,
    declared: Prompt,
    /// The re-roll prompt of a failed dodge ([`DodgePrompt`]), for a square given to
    /// InitMoving and for one given to InitSelecting (the step publishes its parameters only
    /// when it takes the command itself, and EndMoving keeps which ones arrived).
    dodge: [DodgePrompt; 2],
    /// The end of a REGULAR turn as EndFeeding leaves it ([`turn_tail`]): PickMeUp about to
    /// start over the two end-of-turn windows, by `[home team plays][CHECK_FORGO]`.
    pick_me_up: Entry,
    turn_tail: [[Stack; 2]; 2],
    /// The EndPlayerAction sequences that end the action ([`action_tail`]): the first step
    /// (the same in all) and the 14 under it, by `feeding allowed | end turn << 1 | CHECK_FORGO
    /// << 2`.
    end_cur: Entry,
    ends: [Stack; END_SHAPES],
}

const END_SHAPES: usize = 8;

/// What EndFeeding pushes at the end of a REGULAR turn, under its PickMeUp: the window at the
/// end of the opponent's turn, then the one at the end of the own turn.
fn turn_tail_stack(home: bool, check_forgo: bool) -> Stack {
    use crate::steps::end_feeding::{inducement, END_OF_OPPONENT_TURN, END_OF_OWN_TURN};
    let mut stack = Stack::new();
    for (phase, team, forgo) in [(END_OF_OPPONENT_TURN, !home, check_forgo), (END_OF_OWN_TURN, home, false)] {
        let mut fx = Fx::new();
        inducement(&mut fx, phase, team, forgo);
        if let Some((seq, masks)) = fx.last_push() {
            match masks {
                Some(masks) => stack.push_masked(seq, masks),
                None => stack.push_sequence(seq),
            };
        }
    }
    stack
}

/// The most entries one parameter of a [`Prompt`] is delivered to.
const DELIVERIES: usize = 24;

/// A prompt of the block chain as the machine leaves it: the waiting step and the stack under
/// it. Unlike the two sequences above, the stack is not one constant: the steps that ran before
/// the prompt published the defender's state and square (OLD_DEFENDER_STATE, DEFENDER_POSITION),
/// which entries that are still on the stack have taken. So the prompt is kept as the machine
/// left it for one canonical pair of players ([`canonical_block`]), together with the entries
/// the publish walk delivers each of the two parameters to; a fast path copies the stack and
/// delivers the two parameters of its own position to those entries with the steps' own
/// `set_param` ([`deliver`]). (Everything else the steps on the way publish or write is the
/// same in every position the fast paths take: the tests hold the result to the machine.)
struct Prompt {
    /// The canonical run ended at the prompt and every delivery was passed on unchanged.
    ok: bool,
    /// The waiting step, its position-dependent words cleared.
    cur: Entry,
    rest: Stack,
    /// Indices into `rest.entries()`, in the order of the publish walk (top down).
    old_state: [u8; DELIVERIES],
    n_old_state: u8,
    position: [u8; DELIVERIES],
    n_position: u8,
    /// The last entry of the list consumes the parameter (the walk ends there).
    old_state_consumed: bool,
    position_consumed: bool,
}

/// The publish walk of `key` over `stack`, as far as the fast paths replay it: every entry
/// whose kind takes the key, top down. `false` (the prompt is not used) when an entry does
/// anything but pass the canonical value on and keep the words the machine left it with.
fn deliveries(stack: &Stack, key: ParamKey, canonical: i32, out: &mut [u8; DELIVERIES], n: &mut u8, consumed: &mut bool) -> bool {
    let entries = stack.entries();
    let mut i = entries.len();
    while i > 0 {
        i -= 1;
        if !crate::interest::takes(entries[i].step, key) {
            continue;
        }
        let mut e = entries[i];
        let got = crate::steps::set_param(&mut e, &Param { key, v: canonical });
        if got == Recv::Unknown || e != entries[i] || *n as usize >= DELIVERIES {
            return false;
        }
        out[*n as usize] = i as u8;
        *n += 1;
        // The walk ends at the entry that consumes the parameter ([`deliver`] holds the last
        // entry of the list to that answer, and every other to passing it on).
        if got == Recv::Consumed {
            *consumed = true;
            break;
        }
    }
    true
}

/// The block roll the machine reaches from the Select wait for a canonical pair (a standing
/// attacker next to a standing defender, nothing else on the pitch): for the declared BLOCK
/// (`act::ACTIVATE_BLOCK`), or for the block of a blitz (`act::BLOCK` on the second pass).
fn canonical_block(select_cur: Entry, select_rest: &Stack, blitz: bool) -> Prompt {
    let (pos, a) = canonical_block_position(blitz);
    let m: Machine<Action> = Machine::at_decision(*select_rest, select_cur);
    canonical_prompt(m, pos, a)
}

const CANONICAL_ATTACKER: Slot = 0;
const CANONICAL_DEFENDER: Slot = TEAM_SLOTS as Slot;

/// (m37 r13) The InitBlocking a BLOCK declared without its defender waits at (the canonical
/// pair's ACTIVATE of BLOCK from the Select wait), and the block roll the block command reaches
/// from there. `None` when the declaration does not wait at InitBlocking.
fn canonical_declared_block(select_cur: Entry, select_rest: &Stack) -> Option<(Entry, Stack, Prompt)> {
    let (mut pos, _) = canonical_block_position(false);
    let mut m: Machine<Action> = Machine::at_decision(*select_rest, select_cur);
    let mut fx = Fx::new();
    let declare = Action::new(act::ACTIVATE_BLOCK, CANONICAL_ATTACKER as i16, crate::steps::NO_PLAYER);
    let mut ctx = Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY };
    let halt = m.apply_generic::<crate::rules::Bb25<SeededDice>>(&mut ctx, declare, &mut fx);
    let cur = *m.current()?;
    if halt != Halt::Decision || !m.is_waiting() || m.forwarded().is_some() || cur.step != StepId::InitBlocking || ctx.dice.main_calls() != 0 {
        return None;
    }
    let mut rest = m.stack;
    rest.set_mark(0);
    pos = ctx.pos;
    let prompt = canonical_prompt(Machine::at_decision(rest, cur), pos, Action::new(act::BLOCK, CANONICAL_DEFENDER as i16, 0));
    Some((cur, rest, prompt))
}

/// The canonical pair (a standing attacker next to a standing defender, nothing else on the
/// pitch) and the command: the declared BLOCK with its defender, or the block of a blitz.
fn canonical_block_position(blitz: bool) -> (Position, Action) {
    const ATTACKER: Slot = CANONICAL_ATTACKER;
    const DEFENDER: Slot = CANONICAL_DEFENDER;
    let mut pos = Position::blank();
    pos.g.home_playing = true;
    let old = PState(STANDING | BIT_ACTIVE);
    let square = Coord::new(6, 5);
    pos.board.set_coord(ATTACKER, Coord::new(5, 5));
    pos.board.set_coord(DEFENDER, square);
    pos.board.set_state(DEFENDER, old);
    // Two plain players (the blank table's have no movement: the block of a blitz would rush).
    static PLAYERS: OnceLock<crate::players::TableX> = OnceLock::new();
    pos.players = crate::players::Players::shared(PLAYERS.get_or_init(|| {
        crate::players::TableX::plain(
            [crate::state::PlayerData::new([6, 3, 3, 4, 9], crate::state::SkillSet::EMPTY, crate::props::PropSet::EMPTY); SLOTS],
        )
    }));
    let a = if blitz {
        pos.board.set_state(ATTACKER, PState(MOVING | BIT_ACTIVE));
        pos.acting.slot = ATTACKER;
        pos.acting.action = Some(PlayerAction::BlitzMove);
        pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEFENDER, ..TargetSel::NEW });
        pos.folded_blitz_target = DEFENDER;
        Action::new(act::BLOCK, DEFENDER as i16, 0)
    } else {
        pos.board.set_state(ATTACKER, old);
        Action::new(act::ACTIVATE_BLOCK, ATTACKER as i16, DEFENDER as i16)
    };
    (pos, a)
}

/// The block roll the machine `m` reaches with the command `a` on the canonical pair's
/// position `pos`, with the entries the defender's state and square are delivered to.
fn canonical_prompt(mut m: Machine<Action>, pos: Position, a: Action) -> Prompt {
    let old = PState(STANDING | BIT_ACTIVE);
    let square = Coord::new(6, 5);
    debug_assert!(pos.board.coord(CANONICAL_DEFENDER) == square && pos.board.state(CANONICAL_DEFENDER) == Some(old));
    let mut ctx = Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY };
    let mut fx = Fx::new();
    let halt = m.apply_generic::<crate::rules::Bb25<SeededDice>>(&mut ctx, a, &mut fx);
    let mut p = Prompt {
        ok: false,
        cur: Entry::new(StepId::NoOp),
        rest: m.stack,
        old_state: [0; DELIVERIES],
        n_old_state: 0,
        position: [0; DELIVERIES],
        n_position: 0,
        old_state_consumed: false,
        position_consumed: false,
    };
    let Some(&cur) = m.current() else { return p };
    if halt != Halt::Decision || !m.is_waiting() || m.forwarded().is_some() || cur.step != StepId::BlockRoll {
        return p;
    }
    p.cur = cur;
    p.cur.p[block_roll::NR_OF_DICE] = 0;
    p.cur.p[block_roll::BLOCK_ROLL] = 0;
    p.cur.phase &= !block_roll::PH_PROMPT;
    p.rest.set_mark(0);
    p.ok = deliveries(&p.rest, ParamKey::OldDefenderState, old.0 as i32, &mut p.old_state, &mut p.n_old_state, &mut p.old_state_consumed)
        && deliveries(&p.rest, ParamKey::DefenderPosition, square.pack() as i32, &mut p.position, &mut p.n_position, &mut p.position_consumed);
    p
}

/// Delivers the defender's state and square to the entries of a copy of `c.rest`, as the
/// publish walk of InitBlocking's two parameters did. `false`: an entry did not pass one on
/// (a value its step does not hold); the stack is then left half written.
#[inline]
fn deliver(stack: &mut Stack, c: &Prompt, old_state: PState, square: Coord) -> bool {
    let entries = stack.entries_mut();
    let mut ok = true;
    let p = Param { key: ParamKey::OldDefenderState, v: old_state.0 as i32 };
    let n = c.n_old_state as usize;
    let mut k = 0;
    while k < n {
        let want = if c.old_state_consumed && k + 1 == n { Recv::Consumed } else { Recv::Pass };
        ok &= crate::steps::set_param(&mut entries[c.old_state[k] as usize], &p) == want;
        k += 1;
    }
    let p = Param { key: ParamKey::DefenderPosition, v: square.pack() as i32 };
    let n = c.n_position as usize;
    let mut k = 0;
    while k < n {
        let want = if c.position_consumed && k + 1 == n { Recv::Consumed } else { Recv::Pass };
        ok &= crate::steps::set_param(&mut entries[c.position[k] as usize], &p) == want;
        k += 1;
    }
    ok
}

/// One parameter of a [`DodgePrompt`]: the entries of its stack the publish walk delivers it to.
#[derive(Clone, Copy)]
struct Delivery {
    key: ParamKey,
    at: [u8; DELIVERIES],
    n: u8,
    consumed: bool,
}

/// The re-roll prompt of a failed dodge (MoveDodge waiting, the rest of the Move sequence under
/// it), kept like [`Prompt`]: the machine's stack for one canonical failed dodge, and the
/// entries that took the four parameters the steps on the way publish from the position:
/// InitMoving's COORDINATE_FROM and COORDINATE_TO, Move's PLAYER_ENTERING_SQUARE, MoveDodge's
/// DODGE_ROLL, in that order. (The others they publish on a plain one-square path are the same
/// every time: no ball and chain setting, an empty rest of the path, no modifier choice.)
struct DodgePrompt {
    ok: bool,
    /// MoveDodge as it waits, its two squares and its roll cleared.
    cur: Entry,
    rest: Stack,
    /// With MOVE_START (the square left, after the two coordinates) where InitMoving took the
    /// command; EndMoving holds it.
    d: [Delivery; 5],
}

/// The prompt the machine reaches from a wait (InitMoving on the rest of its Move sequence, or
/// InitSelecting on the rest of its Select sequence) when a canonical mover (next to one
/// standing opponent, a team re-roll left) fails his dodge.
fn canonical_dodge(move_cur: Entry, move_rest: &Stack, at_select: bool) -> DodgePrompt {
    use crate::steps::move_dodge;
    const MOVER: Slot = 0;
    let keys = [ParamKey::CoordinateFrom, ParamKey::CoordinateTo, ParamKey::MoveStart, ParamKey::PlayerEnteringSquare, ParamKey::DodgeRoll];
    let mut p = DodgePrompt {
        ok: false,
        cur: Entry::new(StepId::NoOp),
        rest: *move_rest,
        d: keys.map(|key| Delivery { key, at: [0; DELIVERIES], n: 0, consumed: false }),
    };
    let (from, to) = (Coord::new(5, 5), Coord::new(4, 4));
    let mut pos = Position::blank();
    pos.g.home_playing = true;
    pos.board.set_coord(MOVER, from);
    pos.board.set_state(MOVER, PState(MOVING | BIT_ACTIVE));
    pos.board.set_coord(TEAM_SLOTS as Slot, Coord::new(6, 6));
    pos.board.set_state(TEAM_SLOTS as Slot, PState(STANDING | BIT_ACTIVE));
    static PLAYERS: OnceLock<crate::players::TableX> = OnceLock::new();
    pos.players = crate::players::Players::shared(PLAYERS.get_or_init(|| {
        crate::players::TableX::plain(
            [crate::state::PlayerData::new([6, 3, 3, 4, 9], crate::state::SkillSet::EMPTY, crate::props::PropSet::EMPTY); SLOTS],
        )
    }));
    pos.acting.slot = MOVER;
    pos.acting.action = Some(PlayerAction::Move);
    pos.turn[0].rerolls = 1;
    let Some(path) = Path::from_slice(&[to]) else { return p };
    let a = Action { kind: act::MOVE, a: 0, b: 0, path };
    // The first dice whose dodge roll fails.
    let mut seed = 0;
    while seed < 64 {
        let mut m: Machine<Action> = Machine::at_decision(*move_rest, move_cur);
        let mut ctx = Ctx { pos, dice: SeededDice::new(seed), path: Path::EMPTY };
        let mut fx = Fx::new();
        let halt = m.apply_generic::<crate::rules::Bb25<SeededDice>>(&mut ctx, a, &mut fx);
        seed += 1;
        let Some(&cur) = m.current() else { continue };
        if halt != Halt::Decision || !m.is_waiting() || m.forwarded().is_some() || cur.step != StepId::MoveDodge {
            continue;
        }
        let roll = cur.p[move_dodge::ROLL] as i32;
        p.cur = cur;
        p.cur.p[move_dodge::FROM] = 0;
        p.cur.p[move_dodge::TO] = 0;
        p.cur.p[move_dodge::ROLL] = 0;
        p.rest = m.stack;
        p.rest.set_mark(0);
        let canonical = [from.pack() as i32, to.pack() as i32, from.pack() as i32, MOVER as i32, roll];
        // The step holds its squares as `sq_word`s and its roll with no arm bar choice above it.
        p.ok = cur.p[move_dodge::FROM] == crate::steps::sq_word(from)
            && cur.p[move_dodge::TO] == crate::steps::sq_word(to)
            && cur.p[move_dodge::ROLL] & !move_dodge::ROLL_MASK == 0;
        let mut k = 0;
        while k < p.d.len() {
            // MOVE_START is published by InitMoving's command only: a square given to
            // InitSelecting reaches InitMoving as the sequence's parameter.
            if !(at_select && p.d[k].key == ParamKey::MoveStart) {
                let mut d = p.d[k];
                p.ok &= deliveries(&p.rest, d.key, canonical[k], &mut d.at, &mut d.n, &mut d.consumed);
                p.d[k] = d;
            }
            k += 1;
        }
        // A TrapDoor keeps the entering players it is given (a set and the last one): the
        // canonical mover's are taken out again, the delivery of the real mover puts his in
        // (the step was fresh: nobody entered a square in this sequence before the move).
        for d in p.d.iter().filter(|d| d.key == ParamKey::PlayerEnteringSquare) {
            for &at in &d.at[..d.n as usize] {
                let e = &mut p.rest.entries_mut()[at as usize];
                if e.step == StepId::TrapDoor {
                    let mut only_mover = Entry::new(StepId::TrapDoor);
                    crate::steps::set_param(&mut only_mover, &Param { key: d.key, v: MOVER as i32 });
                    for (w, m) in crate::steps::trap_door::HIDDEN.iter().enumerate() {
                        p.ok &= e.p[w] & m == only_mover.p[w] & m;
                        e.p[w] &= !m;
                    }
                }
            }
        }
        break;
    }
    p
}

/// Makes `stack` the stack of the prompt for a mover `slot` whose dodge from `from` to `to`
/// rolled `roll`: a copy of `c.rest` with the parameters delivered in the order they were
/// published. `false`: an entry did not answer as in the canonical run (the stack is then left
/// half written).
#[inline]
fn dodge_prompt_stack(stack: &mut Stack, c: &DodgePrompt, from: Coord, to: Coord, slot: Slot, roll: i32) -> bool {
    stack.copy_from(&c.rest);
    let values = [from.pack() as i32, to.pack() as i32, from.pack() as i32, slot as i32, roll];
    let entries = stack.entries_mut();
    let mut ok = true;
    let mut k = 0;
    while k < c.d.len() {
        let d = &c.d[k];
        let p = Param { key: d.key, v: values[k] };
        let n = d.n as usize;
        let mut i = 0;
        while i < n {
            let want = if d.consumed && i + 1 == n { Recv::Consumed } else { Recv::Pass };
            ok &= crate::steps::set_param(&mut entries[d.at[i] as usize], &p) == want;
            i += 1;
        }
        k += 1;
    }
    ok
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

/// The marks of the two constant stacks (`Stack::mark`): a stack that carries one is a copy of
/// that constant with no entry changed since, so the comparison of its entries is known to
/// hold ([`is_constant`]). Only [`waits`] gives a mark; a stack gets one by being copied from
/// a constant (the end of a fast path), and loses it by any change and by every command the
/// machine runs (`Machine::apply_generic`). [`mark_holds`] is the check of that claim.
const MARK_SELECT: u8 = 1;
const MARK_MOVE: u8 = 2;
const MARK_BLITZ_MOVE: u8 = 3;

fn waits() -> &'static Waits {
    WAITS.get_or_init(|| {
        let (select_cur, mut select_rest) =
            waiting(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false }));
        let (move_cur, mut move_rest) = waiting(|fx| {
            seqs::move_(
                fx,
                &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None },
            )
        });
        let (blitz_move_cur, mut blitz_move_rest) =
            waiting(|fx| seqs::blitz_move(fx, &seqs::BlitzMoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE }));
        let (turn_cur, turn_rest) =
            waiting(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let turn_start_is_select = turn_cur == select_cur && turn_rest.entries() == select_rest.entries();
        let block = canonical_block(select_cur, &select_rest, false);
        let blitz = canonical_block(select_cur, &select_rest, true);
        let (init_block_cur, init_block_rest, declared) = canonical_declared_block(select_cur, &select_rest).unwrap_or((
            Entry::new(StepId::NoOp),
            Stack::new(),
            canonical_prompt(Machine::new(), canonical_block_position(false).0, Action::new(act::END_TURN, 0, 0)),
        ));
        let dodge = [canonical_dodge(move_cur, &move_rest, false), canonical_dodge(select_cur, &select_rest, true)];
        select_rest.set_mark(MARK_SELECT);
        move_rest.set_mark(MARK_MOVE);
        blitz_move_rest.set_mark(MARK_BLITZ_MOVE);
        let turn_tail =
            [[turn_tail_stack(false, false), turn_tail_stack(false, true)], [turn_tail_stack(true, false), turn_tail_stack(true, true)]];
        let pick_me_up = crate::steps::pick_me_up::entry();
        let end = |shape: usize| {
            waiting(|fx| {
                seqs::end_player_action(
                    fx,
                    &seqs::EndPlayerActionParams {
                        feeding_allowed: shape & 1 != 0,
                        end_player_action: true,
                        end_turn: shape & 2 != 0,
                        check_forgo: shape & 4 != 0,
                    },
                )
            })
        };
        let end_cur = end(0).0;
        let mut ends = [Stack::new(); END_SHAPES];
        let mut shape = 0;
        while shape < END_SHAPES {
            let (cur, rest) = end(shape);
            // A first step that differs gives a stack no run can hold.
            if cur == end_cur {
                ends[shape] = rest;
            }
            shape += 1;
        }
        Waits {
            select_cur,
            select_rest,
            move_cur,
            move_rest,
            blitz_move_cur,
            blitz_move_rest,
            turn_start_is_select, block, blitz, init_block_cur, init_block_rest, declared, dodge, pick_me_up, turn_tail, end_cur, ends }
    })
}

/// The stack's entries are the constant's: by its mark, or else by comparing them.
#[inline]
fn is_constant(stack: &Stack, constant: &Stack) -> bool {
    stack.mark() == constant.mark() || stack.entries() == constant.entries()
}

/// Makes the stack the constant. A stack that carries the constant's mark is the constant
/// already (every field: it was copied from it and not changed since).
#[inline]
fn set_constant(stack: &mut Stack, constant: &Stack) {
    if stack.mark() != constant.mark() {
        stack.copy_from(constant);
    }
}

/// What a mark claims: a marked stack holds the entries of the constant with that mark. (A
/// mark no constant has claims nothing true.) For the checks: the debug dual-run, the test,
/// `fast-bench --verify-fastpath`.
pub fn mark_holds(m: &Machine<Action>) -> bool {
    let w = waits();
    match m.stack.mark() {
        0 => true,
        MARK_SELECT => m.stack.entries() == w.select_rest.entries(),
        MARK_MOVE => m.stack.entries() == w.move_rest.entries(),
        MARK_BLITZ_MOVE => m.stack.entries() == w.blitz_move_rest.entries(),
        _ => false,
    }
}

/// Why a fast path left a command to the machine: the first test that failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Miss {
    /// A command no fast path takes.
    Command,
    /// The machine does not wait, or holds a forwarded command.
    NotWaiting,
    /// The waiting step is not the InitSelecting / InitMoving of the constants.
    WaitingStep,
    /// The stack under it is not the constant sequence.
    Stack,
    NoActingPlayer,
    /// The acting player's action is not MOVE.
    NotMoveAction,
    /// An acting-player flag outside [`PLAIN_FLAGS`].
    ActingFlags,
    TargetSelection,
    Defender,
    TurnMode,
    GameFinished,
    TimeoutEnforced,
    StallingMark,
    Wisdom,
    /// A mover with a negatrait roll the fast paths do not make.
    Negatrait,
    /// The Bone Head or Take Root roll of a plain square failed (the dice were put back).
    NegatraitFailed,
    /// A mover that stands up with a roll (too little movement).
    StandUpRoll,
    /// Moves randomly, rushes after a block, a once-only extra rush.
    SpecialMover,
    /// A path that is not exactly one square.
    PathLength,
    /// A square off the pitch, not adjacent, or (0, 0).
    Square,
    NoState,
    Pinned,
    NotAbleToMove,
    SquareOccupied,
    TrapDoors,
    NoMoveLeft,
    /// The step is a rush.
    Rush,
    /// The mover stands in an opposing tackle zone.
    Dodge,
    /// A moving ball on the target square.
    PickUp,
    /// A held ball in, or carried into, an end-zone column.
    BallInEndZone,
    Touchdown,
    /// An activation: not a MOVE declaration, or a slot out of range.
    NotMoveDeclaration,
    /// An activation while a player is acting.
    ActingPlayer,
    /// An activation of a player that cannot be selected.
    NotSelectable,
    /// An activation of a player with a property the stalling check does not port.
    UnportedProperty,
    /// The end of a turn that ends the half (both teams played their eight turns).
    NewHalf,
    /// The end of a turn with an inducement to offer in one of its windows.
    Inducement,
    /// The end of a turn with a player the turn change does not port or asks a coach about:
    /// the Wisdom enhancement, a player that misses the turn, one that stands team-mates up.
    TurnEndPlayer,
    /// The end of a turn with a player marked as a multiple-block target.
    BlockTargets,
    /// The end of a turn of a team whose ball carrier stalls (or cannot be judged).
    Staller,
    /// A dodge the fast paths do not make: a mover who ignores tackle zones or may change the
    /// roll afterwards, an opponent next to the square left who can act on the dodge
    /// (Tentacles, Shadowing, Diving Tackle, Prehensile Tail), a shared square.
    DodgeNeighbour,
    /// The dodge roll of a plain square failed (the dice were put back).
    DodgeFailed,
    /// A block of a player, or on a player, with a skill that acts before the block roll
    /// (Dauntless, Foul Appearance, Dump-Off, a move before being blocked, an added block die).
    BlockSkill,
    /// The block roll's stack is not at hand: the canonical run did not end there, or an entry
    /// did not take the defender's state or square.
    BlockPrompt,
    /// A path that rolls, with dice that cannot be taken back.
    Dice,
    /// `act::BLOCK` outside the second pass of a blitz.
    NotBlitzWait,
    /// (m37 r13) `act::BLOCK` given to a waiting InitBlocking whose acting player's action is
    /// not BLOCK.
    NotBlockWait,
}

impl Miss {
    pub const COUNT: usize = Miss::NotBlockWait as usize + 1;
}

/// The dodge of a plain square, when the fast path makes it: what the roll needs (`StepMoveDodge`
/// `dodge_1121` without Diving Tackle: `max(2, AG + modifiers)`). The machine runs, besides
/// the steps of a square without a dodge: Tentacles (nobody next to the square left has it),
/// MoveDodge (the roll; a success publishes parameters that only steps of this Move sequence
/// take), DivingTackle (no eligible tackler: it publishes "not used" and goes on), Shadowing
/// (no candidate). Left to the machine:
///
/// - a mover who ignores tackle zones when moving (no dodge at all), has Break Tackle or may
///   ignore the dodge modifiers after the roll;
/// - a second player on the square left (DivingTackle reads who stands there after the move);
/// - any opponent next to the square left, whatever his state, with Tentacles, Shadowing, a
///   property to tackle a dodging player (Diving Tackle) or one that makes dodging harder
///   (Prehensile Tail);
/// - a roll that fails (the re-roll, the fall): [`plain_step`] puts the dice back.
///
/// The modifiers are read off the position before the move, which gives what the step reads
/// after it: the two differ in the mover's own square only, and the sum counts opponents.
#[inline]
fn plain_dodge(pos: &Position, slot: Slot, from: Coord, to: Coord) -> Result<i32, Miss> {
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING)
        || p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL)
        || p.has_skill(SkillId::BreakTackle)
    {
        return Err(Miss::DodgeNeighbour);
    }
    if pos.board.count_at(from) != 1 {
        return Err(Miss::DodgeNeighbour);
    }
    let home = crate::board::is_home_slot(slot);
    for c in from.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || crate::board::is_home_slot(s) == home {
            continue;
        }
        let o = &pos.players[s as usize];
        if o.has_skill(SkillId::Tentacles)
            || o.has_skill(SkillId::Shadowing)
            || o.has_prop(prop::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER)
            || o.has_prop(prop::MAKES_DODGING_HARDER)
        {
            return Err(Miss::DodgeNeighbour);
        }
    }
    Ok((p.stats[stat::AG] as i32 + crate::steps::move_dodge::modifier_sum(pos, from, to)).max(2))
}

/// Whether MoveDodge raises the re-roll dialog after the first dodge roll of a plain square
/// failed: the acting player has no unused skill that re-rolls a dodge (so none is used without
/// asking, and none is cancelled), and `reroll::choice` raises the prompt (a team re-roll, the
/// mascot, or what it lists besides). `false`: the step does something else (the fall), or the
/// prompt is not held.
#[inline]
fn failed_dodge_asks(pos: &Position, c: &DodgePrompt) -> bool {
    use crate::reroll::{action, choice, unused_action_skill, Choice};
    c.ok && unused_action_skill(pos, action::DODGE).is_none() && matches!(choice(pos, action::DODGE, false), Choice::Asked(_))
}

/// The acting-player flags a plain mover may have. Every other flag (standing up, jumping, held
/// in place, Blood Lust, a pending Fumblerooskie, a foul, a block, ...) leaves the command to
/// the machine.
const PLAIN_FLAGS: u32 = ap::GOES_FOR_IT | ap::TOOK_SQUARE | ap::HAS_MOVED | ap::DODGING;

/// The flags of a plain mover: also a mover that stood up, or stands up (see
/// [`plain_square`] for the one that has not moved yet). The Move sequence reads the two flags
/// only in what the fast paths call themselves (the rush and move-left tests, the retirement)
/// and in InitMoving's end of an action without a square ([`plain_end`]); the Select sequence
/// reads them in JumpUp and StandUp, which pass for a mover that has moved.
const MOVING_FLAGS: u32 = PLAIN_FLAGS | ap::STANDING_UP | ap::WAS_PRONE;

/// The actions with a move part whose plain square [`plain_step`] makes besides MOVE:
/// BLITZ_MOVE (the BlitzMove sequence; InitMoving commits the target selection and uses the
/// blitz of the turn) and the moves of a hand-over, a pass, a foul and a team-mate throw or kick
/// (the Move sequence; InitMoving uses the turn's action of that kind, [`move_part_marks`]).
/// The gaze, the punt, Secure the Ball and the special blitzes are left to the machine.
#[inline]
fn move_part(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::BlitzMove
            | PlayerAction::HandOverMove
            | PlayerAction::PassMove
            | PlayerAction::FoulMove
            | PlayerAction::ThrowTeamMateMove
            | PlayerAction::KickTeamMateMove
    )
}

/// InitMoving's marks of the turn for the action of a square taken (`init_moving::start`).
#[inline]
fn move_part_marks(pos: &mut Position, slot: Slot) {
    pos.commit_target();
    match pos.acting.action {
        Some(PlayerAction::BlitzMove) => pos.set_blitz_used(true),
        Some(PlayerAction::FoulMove) => {
            if !pos.players[slot as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL) {
                pos.active_turn().set_flag(td::FOUL_USED, true);
            }
        }
        Some(PlayerAction::HandOverMove) => pos.active_turn().set_flag(td::HAND_OVER_USED, true),
        Some(PlayerAction::PassMove) => pos.active_turn().set_flag(td::PASS_USED, true),
        Some(PlayerAction::ThrowTeamMateMove) => pos.active_turn().set_flag(td::TTM_USED, true),
        Some(PlayerAction::KickTeamMateMove) => pos.active_turn().set_flag(td::KTM_USED, true),
        _ => {}
    }
}

/// The acting player of a plain MOVE in a regular turn, or `None`. Excluded here:
///
/// - no acting player, any action but MOVE (for a square, `NO_END`: also the [`move_part`]
///   actions), any flag outside [`PLAIN_FLAGS`];
/// - a target selection (blitz, gaze; for a BLITZ_MOVE square: none), a defender or a last
///   defender (Foul Appearance, Trickster, Dump-Off and Tentacles read them);
/// - every turn mode but REGULAR, a finished game, an enforced timeout;
/// - a mover with a negatrait the activation rolls for (Animal Savagery, Bone Head, Really
///   Stupid, Take Root, Unchannelled Fury, Blood Lust), one that moves randomly or rushes after
///   a block (Ball and Chain), one with a once-only extra rush, one with the Wisdom
///   enhancement;
/// - the stalling mark with the stalling check on (StallingPlayer may roll).
const NO_END: u8 = 0;
const END_COMMAND: u8 = 1;
const END_TAIL: u8 = 2;

#[inline]
fn plain_mover(pos: &Position, flags: u32, end: u8) -> Result<(Slot, Option<SkillId>), Miss> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Err(Miss::NoActingPlayer);
    }
    // The end of a blitzer's action after his block (`END_COMMAND`: [`plain_end`]): the action
    // is BLITZ, the block is marked, the target selection is still held (the BlitzBlock
    // sequence retains it) and the defenders are whoever was blocked. The steps of the end read
    // none of these but RemoveTargetSelectionState, which `plain_end` does.
    // The EndPlayerAction sequence alone (`END_TAIL`: [`action_tail`]) reads the action only
    // in the retirement (the step's own function), so a blocker and a blitzer on his way end
    // there as a mover does; the mark of a triggered effect is read only by the retirement.
    let action = pos.acting.action;
    // (A blitzer who goes on after his block is a BLITZ_MOVE over the plain Move sequence:
    // InitMoving's end of an action and EndMoving's first branch ask no action.)
    let blitz_end = (end == END_COMMAND && matches!(action, Some(PlayerAction::Blitz | PlayerAction::BlitzMove)))
        || (end == END_TAIL && matches!(action, Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::Block)));
    // A square of the move part of another action ([`move_part`]): BLITZ_MOVE (with its target
    // selection) over the BlitzMove sequence, the others over the Move sequence.
    let part = end == NO_END && action.is_some_and(move_part);
    if action != Some(PlayerAction::Move) && !blitz_end && !part {
        return Err(Miss::NotMoveAction);
    }
    let blitz_move = part && action == Some(PlayerAction::BlitzMove);
    let blitz_end = blitz_end || end == END_TAIL;
    let flags = match end {
        END_TAIL => flags | ap::HAS_BLOCKED | ap::HAS_TRIGGERED_EFFECT,
        _ if blitz_end => flags | ap::HAS_BLOCKED,
        _ => flags,
    };
    if pos.acting.flags & !flags != 0 {
        return Err(Miss::ActingFlags);
    }
    if pos.target.is_some() != blitz_move && !blitz_end {
        return Err(Miss::TargetSelection);
    }
    if (pos.g.defender != NO_SLOT || pos.g.last_defender != NO_SLOT) && !blitz_end {
        return Err(Miss::Defender);
    }
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    if pos.g.timeout_enforced {
        return Err(Miss::TimeoutEnforced);
    }
    if pos.g.stalling && pos.g.options & opt::ENABLE_STALLING_CHECK != 0 {
        return Err(Miss::StallingMark);
    }
    let p = &pos.players[slot as usize];
    if p.wisdom_granted {
        return Err(Miss::Wisdom);
    }
    if p.has_prop(prop::MOVES_RANDOMLY) || p.has_prop(prop::GO_FOR_IT_AFTER_BLOCK) || p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
        return Err(Miss::SpecialMover);
    }
    // A negatrait whose roll this activation has seen is behind the mover: its step passes
    // (`hasUnusedSkill` on the activation's set; Animal Savagery also reads the player's own
    // set). The constants hold no re-roll state, so the steps take their first-roll branch.
    // Blood Lust stays with the machine.
    let used = &pos.acting.used_skills;
    let open = |s: SkillId| p.has_skill(s) && !used.has(s);
    if (p.has_skill(SkillId::AnimalSavagery)
        && !used.has(SkillId::AnimalSavagery)
        && !pos.used[slot as usize].has(SkillId::AnimalSavagery))
        || p.has_skill(SkillId::BloodLust)
    {
        return Err(Miss::Negatrait);
    }
    // Bone Head, Really Stupid, Take Root and Unchannelled Fury still to roll: one d6, and
    // nothing but the mark of the roll on success ([`plain_step`] rolls it, see
    // [`negatrait_minimum`]; the failure is the machine's). Take Root rolls only for a player
    // that started the activation standing (the constants give the step no old state of its
    // own); rooted players are pinned and left out by the paths. Two rolls are the machine's.
    let bone_head = open(SkillId::BoneHead);
    let take_root = open(SkillId::TakeRoot) && pos.acting.old_state.is_none_or(|s| s.base() == STANDING);
    let stupid = open(SkillId::ReallyStupid);
    let fury = open(SkillId::UnchannelledFury);
    let roll = match bone_head as u8 + take_root as u8 + stupid as u8 + fury as u8 {
        0 => None,
        1 if bone_head => Some(SkillId::BoneHead),
        1 if take_root => Some(SkillId::TakeRoot),
        1 if stupid => Some(SkillId::ReallyStupid),
        1 => Some(SkillId::UnchannelledFury),
        _ => return Err(Miss::Negatrait),
    };
    Ok((slot, roll))
}

/// What the one negatrait roll of a plain mover (action MOVE) needs, by the steps' own tests:
/// Bone Head and Take Root 2+; Really Stupid 2+ with a helping team-mate next to him, else 4+;
/// Unchannelled Fury by its action test (4+ for a MOVE).
#[inline]
fn negatrait_minimum(pos: &Position, slot: Slot, skill: SkillId) -> i32 {
    let good = match skill {
        SkillId::ReallyStupid => crate::steps::really_stupid::has_helping_adjacent_teammate(pos, slot),
        SkillId::UnchannelledFury => crate::steps::unchannelled_fury::good_conditions(pos.acting.action),
        _ => true,
    };
    if good {
        2
    } else {
        4
    }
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

/// `Action::Move` with a path of any length (F15 round 3): [`plain_square`] square by square.
/// The machine, given a path, runs the Move sequence of its first square and, at the next
/// InitMoving, the next square without a decision; after a plain square the fast path leaves
/// exactly that InitMoving with the rest of the path in `ctx.path`, so the next square is
/// judged and made the same way. The command ends at the InitMoving after the last square, or
/// at the re-roll dialog of a failed dodge (with the squares after it still in the path). A
/// square that is not plain leaves the whole command to the machine: machine, position, path
/// and dice are put back as they were.
#[inline]
fn plain_route<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits, at_select: bool) -> Result<Halt, Miss> {
    // InitSelecting dispatches MOVE for a MOVE command whatever the action was (a blitzer's
    // squares there are BLITZ_MOVE commands): the move parts of other actions only at
    // InitMoving.
    if at_select && ctx.pos.acting.action != Some(PlayerAction::Move) && ctx.pos.acting.slot != NO_SLOT {
        return Err(Miss::NotMoveAction);
    }
    if a.path.len() <= 1 {
        return plain_square(m, ctx, a, w, at_select);
    }
    if a.path.len() > MAX_ROUTE {
        return Err(Miss::PathLength);
    }
    // InitMoving takes the path cut where a later square would need a roll (a dodge, a rush, a
    // square not next to the one before: `trim_unsafe_move_stack`), judged on the position it
    // meets. That is this position, but for a mover the Select sequence stands up on the way:
    // left to the machine.
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Err(Miss::NoActingPlayer);
    }
    if at_select && pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP {
        return Err(Miss::PathLength);
    }
    let Ok(taken) = crate::moves::trim_unsafe_move_stack(pos, pos.board.coord(slot), &a.path, pos.acting.flag(ap::JUMPING)) else {
        return Err(Miss::PathLength);
    };
    let mut cur = *a;
    cur.path = taken;
    if taken.len() <= 1 {
        return plain_square(m, ctx, &cur, w, at_select);
    }
    let (m0, pos0, path0, dice0) = (*m, ctx.pos, ctx.path, ctx.dice.snapshot());
    let mut first = true;
    loop {
        let why = match plain_square(m, ctx, &cur, w, first && at_select) {
            // The last square.
            Ok(h) if ctx.path.is_empty() => return Ok(h),
            Ok(_) if m.current() == Some(&w.move_cur) || m.current() == Some(&w.blitz_move_cur) => {
                cur.path = ctx.path;
                first = false;
                continue;
            }
            // The dodge dialog with squares left: the stack under MoveDodge then carries the
            // count of the squares left (EndMoving's move stack), which the fast path's dialog
            // stack does not hold. Left to the machine.
            Ok(_) => Miss::PathLength,
            // Nothing changed by a first square that is not plain.
            Err(why) if first => return Err(why),
            Err(why) => why,
        };
        *m = m0;
        ctx.pos = pos0;
        ctx.path = path0;
        if let Some(d) = dice0 {
            ctx.dice = d;
        }
        return Err(why);
    }
}

/// The longest route [`plain_route`] takes (any route a mover can make: MA 9 and three rushes
/// with Sprint is 12 squares).
const MAX_ROUTE: usize = 16;

/// `Action::Move` with one square, for a plain mover (see [`plain_mover`]) whose step neither
/// dodges nor rushes. Besides `plain_mover`, left to the machine:
///
/// - an empty path (a longer one comes through [`plain_route`], one square at a time); a
///   square that is off the pitch, not next to the
///   mover or not free; square (0, 0) as either end (its packed word is the steps' "none");
/// - a mover without a state, pinned (rooted, chomped), without a move left, whose step is a
///   rush, or who stands in an opposing tackle zone (a dodge; with it go Tentacles, Shadowing
///   and Diving Tackle, which need an opponent with tackle zones next to the square left);
/// - trap doors on the pitch; a moving ball on the target square (a pick-up); a held ball that
///   is, or would be carried, in an end-zone column (the touchdown check).
#[inline]
fn plain_square<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits, at_select: bool) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if !(at_select && slot != NO_SLOT && pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP) {
        return plain_step(m, ctx, a, w);
    }
    // The first square of a mover that stands up, given to InitSelecting: the Select sequence
    // stands him up on the way (StandUp: the MOVING base and the moved mark, without a roll
    // for a player with the movement for it; JumpUp only passes for a MOVE). The stand-up is
    // made first, the square is judged on what it leaves, and a square that is not plain
    // takes it back.
    let p = &pos.players[slot as usize];
    // (A target selection notes the state from before the stand-up: left to the machine.)
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.ma(slot) < MINIMUM_MOVE_TO_STAND_UP && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
        return Err(Miss::StandUpRoll);
    }
    let Some(state) = pos.board.state(slot) else { return Err(Miss::NoState) };
    let flags = pos.acting.flags;
    pos.board.set_state(slot, state.change_base(MOVING));
    pos.acting.set_flag(ap::HAS_MOVED, true);
    let answer = plain_step(m, ctx, a, w);
    if answer.is_err() {
        ctx.pos.board.set_state(slot, state);
        ctx.pos.acting.flags = flags;
    }
    answer
}

/// [`plain_square`] proper.
#[inline]
fn plain_step<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits) -> Result<Halt, Miss> {
    let pos = &ctx.pos;
    let (slot, roll) = plain_mover(pos, MOVING_FLAGS, NO_END)?;
    // A mover that stands up and has not moved yet (the stand-up itself marks him moved): his
    // rush test reads the stand-up cost before the step and the counter after it, so "no rush
    // now" does not give "a move left afterwards".
    if pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP {
        return Err(Miss::ActingFlags);
    }
    // The first square of the path ([`plain_route`] gives the others one by one).
    if a.path.is_empty() {
        return Err(Miss::PathLength);
    }
    let to = a.path.as_slice()[0];
    let from = pos.board.coord(slot);
    if !from.is_on_pitch() || !to.is_on_pitch() || from.pack() == 0 || to.pack() == 0 || from.distance_in_steps(to) != 1 {
        return Err(Miss::Square);
    }
    let Some(state) = pos.board.state(slot) else { return Err(Miss::NoState) };
    // InitActivation's state: with it, and one square more on the counter without a rush, a
    // further move is always possible (the rushes are left), so the command ends at the next
    // InitMoving.
    let activated = state.recover_tacklezones().change_eye_gouged(false);
    // A BLITZ_MOVE square given to InitMoving runs the BlitzMove sequence, which has no
    // activation block: taken only when that block would change nothing (no roll, the state
    // as InitActivation leaves it).
    let blitz = pos.acting.action == Some(PlayerAction::BlitzMove);
    // (The two InitMoving entries may be equal: the stack tells the sequences apart.)
    let blitz_seq = blitz && m.current() == Some(&w.blitz_move_cur) && is_constant(&m.stack, &w.blitz_move_rest);
    if blitz_seq && (roll.is_some() || activated != state) {
        return Err(Miss::Negatrait);
    }
    if state.is_pinned() {
        return Err(Miss::Pinned);
    }
    if !activated.is_able_to_move() {
        return Err(Miss::NotAbleToMove);
    }
    if pos.board.player_at(to) != NO_SLOT {
        return Err(Miss::SquareOccupied);
    }
    if pos.g.trap_doors {
        return Err(Miss::TrapDoors);
    }
    if !is_next_move_possible(pos, false) {
        return Err(Miss::NoMoveLeft);
    }
    if is_next_move_going_for_it(pos) {
        return Err(Miss::Rush);
    }
    // A step out of an opposing tackle zone is a dodge: the fast path makes the plain one (see
    // [`plain_dodge`]; 0 = no dodge).
    let dodge = if find_tacklezones(pos, slot) != 0 { plain_dodge(pos, slot, from, to)? } else { 0 };
    // `StepMove`: a ball that is not moving on the mover's square goes along.
    let rides = !pos.g.ball_moving && from == pos.g.ball;
    if pos.g.ball_in_play {
        if pos.g.ball_moving {
            if pos.g.ball == to {
                return Err(Miss::PickUp);
            }
        } else {
            let ball = if rides { to } else { pos.g.ball };
            if ball.is_on_pitch() && (ball.x == 0 || ball.x == FIELD_WIDTH - 1) {
                return Err(Miss::BallInEndZone);
            }
        }
    }

    // The one roll of a plain square, last of the tests: the negatrait the activation block
    // rolls for (Bone Head, Really Stupid, Take Root or Unchannelled Fury). Only with dice that can be taken back: a failed
    // roll puts them back and leaves the command, roll and all, to the machine.
    // After it the dodge roll (MoveDodge, later in the Move sequence), on the same terms: a
    // failed roll puts the dice back as they were before both.
    let mut prompt = None;
    if roll.is_some() || dodge != 0 {
        let Some(before) = ctx.dice.snapshot() else { return Err(if roll.is_some() { Miss::Negatrait } else { Miss::Dodge }) };
        if let Some(skill) = roll {
            // What the roll needs, on the position the step meets: the steps of the Select
            // sequence before it change the mover's own state at most (the stand-up).
            let minimum = negatrait_minimum(pos, slot, skill);
            let rolled = ctx.dice.d6(RollKind::Other);
            if !skill_roll_successful(rolled, minimum) {
                ctx.dice = before;
                return Err(Miss::NegatraitFailed);
            }
        }
        if dodge != 0 {
            let rolled = ctx.dice.d6(RollKind::Dodge);
            if !skill_roll_successful(rolled, dodge) {
                // MoveDodge's `offer_rescue` for a first roll (a mover with Break Tackle or the
                // modifier choice never comes here, [`plain_dodge`]): with no skill that
                // re-rolls a dodge, the re-roll dialog when there is something to offer; the
                // step then waits, the failed roll kept ([`failed_dodge_prompt`]). Everything
                // else (the Dodge skill's re-roll, the fall) is the machine's.
                // The stack is written here, before the position: a prompt that is not at hand
                // leaves the command to the machine with the sequence put back.
                let at_select = m.current().is_some_and(|e| e.step == StepId::InitSelecting);
                let c = &w.dodge[at_select as usize];
                // (Only for MOVE: the prompt's stack is the Move sequence's of a MOVE.)
                let asks = pos.acting.action == Some(PlayerAction::Move) && failed_dodge_asks(pos, c);
                if !asks || !dodge_prompt_stack(&mut m.stack, c, from, to, slot, rolled) {
                    if asks {
                        m.stack.copy_from(if at_select { &w.select_rest } else { &w.move_rest });
                    }
                    ctx.dice = before;
                    return Err(Miss::DodgeFailed);
                }
                prompt = Some((rolled, c.cur));
            }
        }
        // Really Stupid marks through `mark_skill_used` (the player's own set as well when
        // the skill's use is kept outside the activation); the other three mark the
        // activation's set, which is what that function does for them too.
        if let Some(skill) = roll {
            if skill == SkillId::ReallyStupid {
                crate::steps::really_stupid::mark_skill_used(&mut ctx.pos, skill);
            } else {
                ctx.pos.acting.used_skills.insert(skill);
            }
        }
    }

    // From here on nothing is left to the machine.
    let pos = &mut ctx.pos;
    // InitMoving: the square is a move square without a rush, with a dodge or without.
    pos.acting.set_flag(ap::DODGING, dodge != 0);
    pos.acting.set_flag(ap::HAS_MOVED, true);
    pos.acting.set_flag(ap::TOOK_SQUARE, true);
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    if pos.acting.action != Some(PlayerAction::Move) {
        move_part_marks(pos, slot);
    }
    pos.g.concession_possible = false;
    let mut rest = a.path;
    rest.pop_front();
    ctx.path = rest;
    // InitActivation (for the BlitzMove sequence the state is this already, see above): a
    // target selection notes the state before it.
    if !blitz_seq {
        if let Some(t) = pos.target.as_mut() {
            t.old_state = Some(state);
        }
    }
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
    // The update's plan is known: a MOVE, a next move possible, a mover on the pitch square
    // `to` that does not move randomly, a REGULAR turn. So its squares are the free
    // neighbours (`moves::neighbour_squares`, held to the whole update where assertions run).
    debug_assert!(is_next_move_possible(pos, false));
    #[cfg(debug_assertions)]
    let want = {
        let mut whole = *pos;
        let updated = crate::moves::update_move_squares(&mut whole, false);
        assert!(updated.is_ok());
        whole.move_squares
    };
    crate::counters::add(crate::counters::MOVE_SQUARES, 1);
    crate::moves::neighbour_squares(pos, to);
    #[cfg(debug_assertions)]
    assert!(pos.move_squares.as_slice() == want.as_slice(), "the neighbour squares are not the update's");
    // A failed dodge with its re-roll dialog: the Move sequence stops at MoveDodge, with the
    // position as Move left it (which is the above: EndMoving would only have updated the
    // move squares again).
    if let Some((rolled, cur)) = prompt {
        use crate::steps::move_dodge;
        debug_assert!(matches!(crate::reroll::choice(pos, crate::reroll::action::DODGE, false), crate::reroll::Choice::Asked(_)));
        let mut e = cur;
        e.p[move_dodge::FROM] = crate::steps::sq_word(from);
        e.p[move_dodge::TO] = crate::steps::sq_word(to);
        e.p[move_dodge::ROLL] = rolled as i16;
        m.wait_at(e);
        return Ok(Halt::Decision);
    }
    // EndMoving: the BlitzMove sequence for BLITZ_MOVE, else the Move sequence.
    if blitz {
        set_constant(&mut m.stack, &w.blitz_move_rest);
        m.wait_at(w.blitz_move_cur);
    } else {
        set_constant(&mut m.stack, &w.move_rest);
        m.wait_at(w.move_cur);
    }
    Ok(Halt::Decision)
}

/// `Action::EndPlayerAction` given to InitMoving by a plain mover (see [`plain_mover`]).
/// Besides `plain_mover`, left to the machine: a touchdown (the turn ends).
#[inline]
fn plain_end<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, w: &Waits) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    // A tracked skill enhancement goes at the end of the action (`remove_tracked_effects`):
    // left to the machine.
    if pos.players.grant().is_some() {
        return Err(Miss::SpecialMover);
    }
    // (The end of an action runs no activation block: a roll still open stays open. Left to
    // the machine all the same; it does not occur in play at InitMoving.)
    if plain_mover(pos, MOVING_FLAGS, END_COMMAND)?.1.is_some() {
        return Err(Miss::Negatrait);
    }
    // The retirement of a Squig Rage player that stands up is unported.
    if pos.acting.flag(ap::STANDING_UP) && pos.players[pos.acting.slot as usize].has_skill(SkillId::SquigRage) {
        return Err(Miss::SpecialMover);
    }
    if check_touchdown(pos) {
        return Err(Miss::Touchdown);
    }
    // InitMoving: a player that took no square and stands up or was prone has not moved.
    if !pos.acting.flag(ap::TOOK_SQUARE)
        && (pos.acting.flag(ap::STANDING_UP) || pos.acting.old_state.is_some_and(|s| s.base() == PRONE))
    {
        pos.acting.set_flag(ap::HAS_MOVED, false);
    }
    remove_target_selection(pos);
    end_action(pos);
    set_constant(&mut m.stack, &w.select_rest);
    m.wait_at(w.select_cur);
    Ok(Halt::Decision)
}

/// RemoveTargetSelectionState of the EndPlayerAction sequence (it does not retain): the
/// selected player loses his target marks, a committed selection marks the acting player, the
/// selection goes.
#[inline]
fn remove_target_selection(pos: &mut Position) {
    if let Some(t) = pos.target {
        if t.selected != NO_SLOT {
            if let Some(state) = pos.board.state(t.selected) {
                pos.board.set_state(t.selected, state.remove_all_target_selections());
            }
        }
        if t.committed {
            pos.acting.set_flag(ap::HAS_TRIGGERED_EFFECT, true);
        }
        pos.target = None;
    }
}

/// The rest of a run from the first step of an EndPlayerAction sequence (built to end the
/// action, with or without the end of the turn) with nothing under it, for an acting player
/// [`plain_mover`] takes at the end of an action: what [`plain_end`] does from that step on.
/// With the end of the turn, EndFeeding leaves the PickMeUp of [`tail_or_why`]'s turn tail,
/// which is taken at once when it answers; when it does not, the machine goes on from there.
/// Left to the machine: a touchdown, a Squig Rage player (his retirement), an acting player
/// with a state the stalling roll could meet (the stalling mark, by `plain_mover`).
#[inline]
fn action_tail<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, e: &Entry, w: &Waits) -> Result<Tail, Miss> {
    if *e != w.end_cur || m.is_waiting() || m.forwarded().is_some() {
        return Err(Miss::NotWaiting);
    }
    let entries = m.stack.entries();
    let mut shape = 0;
    while shape < END_SHAPES && entries != w.ends[shape].entries() {
        shape += 1;
    }
    if shape == END_SHAPES {
        return Err(Miss::Stack);
    }
    let (end_turn, check_forgo) = (shape & 2 != 0, shape & 4 != 0);
    let pos = &mut ctx.pos;
    // A tracked skill enhancement goes at the end of the action: left to the machine.
    if pos.players.grant().is_some() {
        return Err(Miss::SpecialMover);
    }
    if plain_mover(pos, MOVING_FLAGS, END_TAIL)?.1.is_some() {
        return Err(Miss::Negatrait);
    }
    if pos.players[pos.acting.slot as usize].has_skill(SkillId::SquigRage) {
        return Err(Miss::SpecialMover);
    }
    if check_touchdown(pos) {
        return Err(Miss::Touchdown);
    }
    remove_target_selection(pos);
    if !end_turn {
        end_action(pos);
        set_constant(&mut m.stack, &w.select_rest);
        m.wait_at(w.select_cur);
        return Ok(Tail::Decision);
    }
    // StallingPlayer, then EndFeeding's end of a REGULAR turn: no defender, the acting player
    // retired and cleared, the two windows and PickMeUp.
    pos.g.stalling = false;
    pos.g.defender = NO_SLOT;
    let retired = change_player_action_to_none(pos);
    debug_assert!(retired.is_ok());
    m.stack.copy_from(&w.turn_tail[pos.g.home_playing as usize][check_forgo as usize]);
    match turn_end(m, ctx, w, check_forgo) {
        Ok(_) => Ok(Tail::Decision),
        Err(_) => {
            m.resume_at(w.pick_me_up);
            Ok(Tail::Moved)
        }
    }
}

/// The declaration of a plain MOVE (`act::ACTIVATE` with MOVE) given to the InitSelecting of a
/// bare Select sequence while nobody is acting. The machine hands the command to the step,
/// which parks the player (`init_selecting::plain_move`: the acting-player change, the
/// stalling check, the stand-up movement, the move squares) and waits again; the stack is not
/// touched. The fast path calls the step's own function, so what is left to prove is the way
/// there and back. Left to the machine:
///
/// - any other declaration, a slot that is no slot;
/// - a target selection (the step's blitz arms), a finished game (the machine drops the stack);
/// - a player that is acting already (his retirement can be unported);
/// - a player that cannot be selected (the step waits again without a change);
/// - every turn mode but REGULAR and a player with a property the stalling check or the
///   retirement names as unported (pick-up partners, Squig Rage), so that `plain_move` cannot
///   answer unported after it changed the position. (Should it, the machine's own halt is
///   given: the step stays current with what it wrote.)
#[inline]
fn plain_activation<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, cur: Entry) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    if a.b != PlayerAction::Move as i16 || a.a < 0 || a.a >= SLOTS as i16 {
        return Err(Miss::NotMoveDeclaration);
    }
    let slot = a.a as Slot;
    if pos.acting.slot != NO_SLOT {
        return Err(Miss::ActingPlayer);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !crate::init_selecting::interrupted_by_dump_off(pos, slot);
    if !selectable || !crate::limits::allows(pos, slot, Some(PlayerAction::Move)) {
        return Err(Miss::NotSelectable);
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::CAN_CARRY_PARTNER) || p.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return Err(Miss::UnportedProperty);
    }
    // From here on nothing is left to the machine.
    let mut e = cur;
    let parked = crate::init_selecting::plain_move(pos, &mut ctx.dice, &mut e, slot);
    debug_assert!(parked.is_ok());
    m.wait_at(e);
    if parked.is_err() {
        return Ok(Halt::Unported(e.step));
    }
    Ok(Halt::Decision)
}

/// What the end of a plain turn asks of the players, in one pass over the table. Left to the
/// machine:
///
/// - a player with the Wisdom enhancement (`refresh_players_for_turn_start` cannot take the
///   grant back: unported);
/// - a player with a state that has to miss the turn by the table, or any player under the
///   Baleful Hex (`ov::HEX`: the step removes it from the players it does not set active; the
///   wider test hands more positions back);
/// - a player of the team that is not playing who stands team-mates up and has a prone
///   team-mate near (PickMeUp's own search, `pick_me_up::eligible`: then the step asks a coach;
///   without one it finds nobody and passes);
/// - a player marked as a stab or block target (EndSelecting's `clear_multi_block_targets`).
#[inline]
fn turn_end_players(pos: &Position) -> Result<(), Miss> {
    let with_state = pos.board.state_slots();
    let mut held = false;
    let mut s = 0;
    while s < SLOTS {
        let p = &pos.players[s];
        let on = with_state >> s & 1 == 1;
        held |= p.wisdom_granted | (on & p.has_prop(prop::HAS_TO_MISS_TURN));
        s += 1;
    }
    // A Pick-me-up player (canStandUpTeamMates) of the team that is not playing is the
    // machine's only when PickMeUp finds a prone team-mate to stand up (the step's own search;
    // with none it passes and changes nothing). The touchdown and turn-8 tests that come first
    // in the step are left to the machine by `turn_end` already.
    held |= crate::steps::pick_me_up::eligible(pos) != 0;
    // The Baleful Hex as the overlay holds it (`ov::HEX`), for any player.
    held |= pos.g.overlay.any() && pos.g.overlay.entries().iter().any(|x| x.kind == crate::state::ov::HEX);
    if held {
        return Err(Miss::TurnEndPlayer);
    }
    let mut left = with_state;
    while left != 0 {
        let s = left.trailing_zeros() as Slot;
        left &= left - 1;
        if pos.board.state(s).is_some_and(|ps| ps.has_bit(BIT_SELECTED_STAB_TARGET | BIT_SELECTED_BLOCK_TARGET)) {
            return Err(Miss::BlockTargets);
        }
    }
    Ok(())
}

/// ForgoneStalling at the end of a REGULAR turn with CHECK_FORGO: with the stalling check on,
/// the first active ball carrier of the playing team (in team order) must not be considered
/// stalling (the step's own search and `select::is_considered_stalling`). A staller, and a
/// carrier that function cannot judge, are the machine's.
#[inline]
fn no_forgone_staller(pos: &Position) -> Result<(), Miss> {
    // (`has_ball` holds for nobody without a ball that is in play and not moving.)
    if pos.g.options & opt::ENABLE_STALLING_CHECK == 0 || !pos.g.ball_in_play || pos.g.ball_moving {
        return Ok(());
    }
    let base = if pos.g.home_playing { 0 } else { TEAM_SLOTS };
    let mut i = 0;
    while i < TEAM_SLOTS {
        let slot = (base + i) as Slot;
        i += 1;
        if has_ball(pos, slot) && pos.board.state(slot).is_some_and(|ps| ps.is_active()) {
            return match is_considered_stalling(pos, slot) {
                Ok(false) => Ok(()),
                _ => Err(Miss::Staller),
            };
        }
    }
    Ok(())
}

/// `Action::EndTurn` given to the InitSelecting of a bare Select sequence while nobody is
/// acting, in a REGULAR turn that ends neither the drive nor the half. The machine runs about
/// 70 steps: the rest of the Select sequence from its END_SELECTING label, the EndPlayerAction
/// sequence, PickMeUp, the inducement windows at the end of the own and of the opponent's
/// turn, the EndTurn sequence, the window at the start of the next turn and the Select
/// sequence up to its waiting InitSelecting. Of those, these change the position:
///
/// - StallingPlayer: the stalling mark reset; EndFeeding: no defender;
/// - the two end-of-turn windows: BETWEEN_TURNS and back to REGULAR, twice (the second hands
///   the play to the other team and back);
/// - EndTurn: the secret weapon marks, the stalling mark and the additional assists of the
///   team that played, the hand-over (the other team plays, its turn number, its turn not
///   started), the players refreshed for the turn, the move squares cleared, `start_turn`.
///
/// Every step function is the step's own (`steps::end_turn`); what is left to prove is that
/// the other steps do nothing. Left to the machine:
///
/// - an acting player (his retirement, the feeding, the stalling roll), a target selection;
/// - every turn mode but REGULAR, a finished game;
/// - a touchdown (the drive ends; asked without the pitch bounds, the widest of the three
///   forms the steps ask) and a turn that ends the half;
/// - a team with a wizard, a rock or a weather mage to offer in a window (either team, any
///   of the three: wider than the windows ask);
/// - the players of [`turn_end_players`] and the staller of [`no_forgone_staller`].
#[inline]
fn plain_end_turn<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, w: &Waits) -> Result<Halt, Miss> {
    // (InitSelecting publishes CHECK_FORGO with the command.)
    turn_end(m, ctx, w, true)
}

/// The rest of a run from the PickMeUp EndFeeding pushes at the end of a REGULAR turn, with
/// nothing but its two windows under it: what [`plain_end_turn`] does from that step on, for
/// the end of a turn the machine came to by itself (a turnover, the end of the last action that
/// ends the turn). The position there is one the command's run passes through with the same
/// tests (nobody acting, no defender, no stalling mark: EndFeeding and StallingPlayer ran), and
/// the stack is the one it has there but for CHECK_FORGO, which only ForgoneStalling reads:
/// without it the step passes, so the staller test is not asked.
#[inline]
pub fn tail_or_why<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, e: &Entry) -> Result<Tail, Miss> {
    match e.step {
        StepId::PickMeUp => turn_tail(m, ctx, e, waits()).map(|_| Tail::Decision),
        StepId::PlaceCarriedPlayer => action_tail(m, ctx, e, waits()),
        _ => Err(Miss::WaitingStep),
    }
}

#[inline]
fn turn_tail<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, e: &Entry, w: &Waits) -> Result<(), Miss> {
    if *e != w.pick_me_up || m.is_waiting() || m.forwarded().is_some() {
        return Err(Miss::NotWaiting);
    }
    let t = &w.turn_tail[ctx.pos.g.home_playing as usize];
    let entries = m.stack.entries();
    let check_forgo = if entries == t[0].entries() {
        false
    } else if entries == t[1].entries() {
        true
    } else {
        return Err(Miss::Stack);
    };
    if ctx.pos.g.stalling {
        return Err(Miss::StallingMark);
    }
    if ctx.pos.g.defender != NO_SLOT {
        return Err(Miss::Defender);
    }
    turn_end(m, ctx, w, check_forgo).map(|_| ())
}

/// `Steps::tail` of the BB2025 rule set: [`tail_or_why`]. A build with debug assertions holds
/// every answer to the machine, as [`shortcut`] does.
#[inline]
pub fn tail<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, e: &Entry) -> Tail {
    #[cfg(debug_assertions)]
    {
        if e.step != StepId::PickMeUp && e.step != StepId::PlaceCarriedPlayer {
            return Tail::No;
        }
        let (m0, pos0, path0, calls0) = (*m, ctx.pos, ctx.path, ctx.dice.main_calls());
        let answer = tail_or_why(m, ctx, e).unwrap_or(Tail::No);
        assert!(mark_holds(m), "a tail left a marked stack that is not its constant");
        if answer == Tail::No {
            assert!(same_machine(m, &m0) && same_position(&ctx.pos, &pos0) && ctx.path == path0, "a tail gave up after a change");
            assert!(ctx.dice.main_calls() == calls0, "a tail gave up after a roll");
            return answer;
        }
        assert!(ctx.dice.main_calls() == calls0, "a tail rolled");
        // A tail that moved on is not held to the machine here: the rest of the run may roll,
        // and the machine has no way to stop where the tail did. The test of the action tail
        // and `fast-bench --verify-fastpath` hold the whole run to the machine alone.
        if answer == Tail::Moved {
            assert!(!m.is_waiting() && m.current().is_some(), "a tail moved on to no step");
            return answer;
        }
        let (m1, pos1, path1) = (*m, ctx.pos, ctx.path);
        *m = m0;
        ctx.pos = pos0;
        ctx.path = path0;
        m.resume_at(*e);
        let mut fx = Fx::new();
        let want = m.run::<crate::rules::Bb25<D>>(ctx, &mut fx);
        assert!(want == Halt::Decision, "tail to a decision, machine {want:?}");
        assert!(same_machine(m, &m1), "tail and machine differ in the stack");
        assert!(same_position(&ctx.pos, &pos1), "tail and machine differ in the position");
        assert!(ctx.path == path1, "tail and machine differ in the path");
        assert!(ctx.dice.main_calls() == calls0, "the machine rolled where a tail did not");
        // (The machine's run leaves no mark; the tail's stack is the marked constant.)
        *m = m1;
        answer
    }
    #[cfg(not(debug_assertions))]
    {
        tail_or_why(m, ctx, e).unwrap_or(Tail::No)
    }
}

/// [`plain_end_turn`] and [`tail_or_why`]: the tests and the change. `check_forgo`: what
/// ForgoneStalling is given.
#[inline]
fn turn_end<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, w: &Waits, check_forgo: bool) -> Result<Halt, Miss> {
    if !w.turn_start_is_select {
        return Err(Miss::Stack);
    }
    let pos = &mut ctx.pos;
    if pos.acting.slot != NO_SLOT {
        return Err(Miss::ActingPlayer);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    if end_turn::check_touchdown(pos, false) {
        return Err(Miss::Touchdown);
    }
    if pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8 {
        return Err(Miss::NewHalf);
    }
    if (pos.turn[0].inducements | pos.turn[1].inducements) & (ind::SPELL_OR_ROCK | ind::WEATHER) != 0 {
        return Err(Miss::Inducement);
    }
    // Shadowing rolls of this turn: the machine's EndTurn clears their count.
    if pos.g.shadow_counts != [0; 4] {
        return Err(Miss::TurnEndPlayer);
    }
    turn_end_players(pos)?;
    if check_forgo {
        no_forgone_staller(pos)?;
    }

    // From here on nothing is left to the machine.
    // StallingPlayer (nobody acts), EndFeeding.
    pos.g.stalling = false;
    pos.g.defender = NO_SLOT;
    // The window at the end of the own turn, then the one at the end of the opponent's turn
    // (InitInducement hands the play to the window's team, EndInducement hands it back).
    end_turn::set_turn_mode(pos, TurnMode::BetweenTurns);
    end_turn::set_turn_mode(pos, TurnMode::Regular);
    end_turn::set_turn_mode(pos, TurnMode::BetweenTurns);
    end_turn::set_turn_mode(pos, TurnMode::Regular);
    // EndTurn, its REGULAR arm without a touchdown or a new half.
    end_turn::mark_played_and_secret_weapons(pos);
    pos.g.stalling = false;
    let home = pos.g.home_playing;
    if pos.turn[!home as usize].turn_nr >= 1 {
        if home {
            pos.g.home_additional_assists = 0;
        } else {
            pos.g.away_additional_assists = 0;
        }
    }
    pos.turn[!home as usize].cheering_fans_block_assist = if home { pos.g.home_additional_assists } else { pos.g.away_additional_assists };
    pos.g.home_playing = !home;
    let t = pos.active_turn();
    t.turn_nr += 1;
    t.set_flag(td::TURN_STARTED, false);
    t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, false);
    let refreshed = end_turn::refresh_players_for_turn_start(pos);
    debug_assert!(refreshed.is_ok());
    pos.move_squares.clear();
    end_turn::start_turn(pos);
    set_constant(&mut m.stack, &w.select_rest);
    m.wait_at(w.select_cur);
    Ok(Halt::Decision)
}

/// What the two block declarations ask of the pair, in a REGULAR turn. The steps between the
/// declaration and the block roll that are left to the machine by it:
///
/// - the activation rolls of the attacker (Animal Savagery, Bone Head, Really Stupid, Take
///   Root, Unchannelled Fury, Blood Lust: any player with the skill), Dauntless, a player that
///   moves randomly or rushes after a block (BlockBallAndChain, the second GoForIt), the
///   properties the stalling check and the retirement do not port;
/// - Foul Appearance and Dump-Off of the defender, a defender that may move before being
///   blocked (Trickster);
/// - a moving ball on the attacker's square (PickUp);
/// - a defender of the attacker's team (BlockRoll: unported), a player without a state, off
///   the pitch or not next to the other.
///
/// Every other step before the roll passes: Stab, BlockChainsaw, ProjectileVomit, BreatheFire
/// and Chomp without their block kind, SteadyFooting, HandleDropPlayerContext and Apothecary
/// without a context, CatchScatterThrowIn without a mode, JumpUp for a player that does not
/// stand up. `Ok`: the defender's state.
#[inline]
fn plain_pair(pos: &Position, slot: Slot, defender: Slot) -> Result<PState, Miss> {
    plain_pair_with(pos, slot, defender, false)
}

/// [`plain_pair`]; `any_defender` (m37 r13, the block command at a declared block): a defender
/// of either team anywhere on the pitch (the machine runs the same steps up to the block roll
/// for him; the dual run and the tests hold the result to it).
#[inline]
fn plain_pair_with(pos: &Position, slot: Slot, defender: Slot, any_defender: bool) -> Result<PState, Miss> {
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    if pos.g.timeout_enforced {
        return Err(Miss::TimeoutEnforced);
    }
    if !any_defender && crate::board::is_home_slot(defender) == crate::board::is_home_slot(slot) {
        return Err(Miss::Defender);
    }
    let (at, to) = (pos.board.coord(slot), pos.board.coord(defender));
    if !at.is_on_pitch() || !to.is_on_pitch() || !(any_defender || at.is_adjacent(to)) {
        return Err(Miss::Square);
    }
    let Some(old) = pos.board.state(defender) else { return Err(Miss::NoState) };
    if pos.board.state(slot).is_none() {
        return Err(Miss::NoState);
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::MOVES_RANDOMLY) || p.has_prop(prop::GO_FOR_IT_AFTER_BLOCK) {
        return Err(Miss::SpecialMover);
    }
    if p.has_prop(prop::CAN_CARRY_PARTNER) || p.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return Err(Miss::UnportedProperty);
    }
    if p.has_skill(SkillId::AnimalSavagery)
        || p.has_skill(SkillId::BoneHead)
        || p.has_skill(SkillId::ReallyStupid)
        || p.has_skill(SkillId::TakeRoot)
        || p.has_skill(SkillId::UnchannelledFury)
        || p.has_skill(SkillId::BloodLust)
    {
        return Err(Miss::Negatrait);
    }
    let d = &pos.players[defender as usize];
    if p.has_skill(SkillId::Dauntless)
        || d.has_skill(SkillId::FoulAppearance)
        || d.has_skill(SkillId::DumpOff)
        || d.has_prop(prop::CAN_MOVE_BEFORE_BEING_BLOCKED)
    {
        return Err(Miss::BlockSkill);
    }
    if pos.g.ball_in_play && pos.g.ball_moving && pos.g.ball == at {
        return Err(Miss::PickUp);
    }
    Ok(old)
}

/// The assists `block_roll::block_strength(pos, attacker, strength, defender)` adds to the
/// strength, for a defender on a pitch square from column 2 on: the attacker's team-mates that
/// count are the top players of the eight squares around the defender, and the opponents that
/// mark such a team-mate are the top players of the eight squares around him (`marks` asks for
/// the top player of a square with tackle zones). The walk over every slot finds the same
/// players: it can find more only in the reserve box next to column 0, which column 2 keeps
/// out of both rings.
#[inline]
fn assists(pos: &Position, attacker: Slot, defender: Slot) -> i32 {
    use crate::board::is_home_slot;
    let centre = pos.board.coord(defender);
    let attacker_home = is_home_slot(attacker);
    let defender_home = is_home_slot(defender);
    let guard_can_be_cancelled = pos.g.turn_mode != TurnMode::Blitz && pos.is_active_team(attacker);
    let mut total = 0;
    for c in centre.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let mate = pos.board.player_at(c);
        if mate == NO_SLOT || mate == attacker || is_home_slot(mate) != attacker_home {
            continue;
        }
        let Some(state) = pos.board.state(mate) else { continue };
        if !state.has_tacklezones() || state.is_eye_gouged() {
            continue;
        }
        let mut others = 0;
        let mut canceller = false;
        for o in c.neighbours() {
            if !o.is_on_pitch() {
                continue;
            }
            let opp = pos.board.player_at(o);
            if opp == NO_SLOT || is_home_slot(opp) != defender_home || !pos.board.state(opp).is_some_and(|ps| ps.has_tacklezones()) {
                continue;
            }
            if opp != defender {
                others += 1;
            }
            canceller |= pos.players[opp as usize].has_prop(prop::CANCELS_ASSISTS_BLOCKS_IN_TACKLEZONES);
        }
        let guard = pos.players[mate as usize].has_prop(prop::ASSISTS_BLOCKS_IN_TACKLEZONES);
        if (guard && !(guard_can_be_cancelled && canceller)) || others == 0 {
            total += 1;
        }
    }
    total
}

/// `block_roll::total_block_dice(pos, false, false)` for an attacker and a defender of two
/// teams on pitch squares: the same sums with the assists of [`assists`] where both stand
/// from column 2 on, else (and for two players of one team) the step's own function. (Held to it where assertions run, and by
/// the number of dice in the waiting step wherever a check compares the machines.)
#[inline]
fn block_dice(pos: &Position) -> i32 {
    let (attacker, defender) = (pos.acting.slot, pos.g.defender);
    let (at, to) = (pos.board.coord(attacker), pos.board.coord(defender));
    if at.x < 2 || to.x < 2 || !at.is_on_pitch() || !to.is_on_pitch() || crate::board::is_home_slot(attacker) == crate::board::is_home_slot(defender) {
        return block_roll::total_block_dice(pos, false, false);
    }
    let a = &pos.players[attacker as usize];
    let d = &pos.players[defender as usize];
    let mut attacker_str = a.stats[stat::ST] as i32;
    let defender_str = d.stats[stat::ST] as i32;
    if matches!(pos.acting.action, Some(PlayerAction::Blitz) | Some(PlayerAction::BlitzMove)) {
        if a.has_prop(prop::ADD_STRENGTH_ON_BLITZ) {
            attacker_str += 1;
        }
        if pos.acting.flag(ap::HAS_MOVED) && d.has_prop(prop::WEAKEN_OPPOSING_BLITZER) {
            attacker_str -= 1;
        }
    }
    let attacker_str = attacker_str + assists(pos, attacker, defender);
    let defender_str = defender_str + assists(pos, defender, attacker);
    let additional = if pos.g.home_playing { pos.g.home_additional_assists } else { pos.g.away_additional_assists };
    let n = block_roll::block_dice_count(attacker_str + additional as i32, defender_str);
    debug_assert_eq!(n, block_roll::total_block_dice(pos, false, false));
    n
}

/// BlockStatistics and BlockRoll, the end of both block declarations: the first block of the
/// activation is marked, the number of dice is found on the position as it stands, the dice are
/// rolled in order and the step waits for the coach.
#[inline]
fn block_roll_prompt<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, c: &Prompt) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    if !pos.acting.flag(ap::HAS_BLOCKED) {
        pos.acting.set_flag(ap::HAS_BLOCKED, true);
        pos.active_turn().set_flag(td::TURN_STARTED, true);
        pos.g.concession_possible = false;
    }
    let mut e = c.cur;
    let n = block_dice(pos);
    e.p[block_roll::NR_OF_DICE] = n as i16;
    let count = (n.unsigned_abs() as usize).min(5);
    let mut dice = [0i32; 5];
    let mut i = 0;
    while i < count {
        dice[i] = ctx.dice.block_die();
        i += 1;
    }
    e.p[block_roll::BLOCK_ROLL] = crate::steps::pack_dice(&dice[..count]);
    // The engine's prompt (`block_roll::PH_PROMPT`), as the step's run sets it.
    let half = block_roll::wait_half(&ctx.pos, &e);
    if let Some(h) = half {
        block_roll::set_half(&mut e, h);
    }
    if half.is_none() {
        // The machine holds the rolled step, not waiting (`Machine::run` on `Flow::Unported`).
        m.resume_at(e);
        return Ok(Halt::Unported(StepId::BlockRoll));
    }
    m.wait_at(e);
    Ok(Halt::Decision)
}

/// The declaration of a BLOCK with its defender (`act::ACTIVATE_BLOCK`) given to the
/// InitSelecting of a bare Select sequence while nobody is acting, up to the block roll's wait.
/// The machine runs InitSelecting's dispatch, the end of the Select sequence, and the Block
/// sequence up to BlockRoll: 24 steps, of which these change the position:
///
/// - InitSelecting: the acting-player change, the stalling check (the steps' own functions);
/// - InitBlocking: the defender, the acting strength, the defender BLOCKED;
/// - InitActivation: the attacker's tackle zones back, no eye gouge;
/// - BlockStatistics and BlockRoll ([`block_roll_prompt`]).
///
/// Left to the machine, besides [`plain_pair`]: a player that is acting already, a target
/// selection, a player that cannot be selected or may not block, a prone attacker (the
/// stand-up, Jump Up), dice that cannot be taken back.
#[inline]
fn plain_block<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits) -> Result<Halt, Miss> {
    let c = &w.block;
    if !c.ok {
        return Err(Miss::BlockPrompt);
    }
    let pos = &ctx.pos;
    if a.a < 0 || a.a >= SLOTS as i16 || a.b < 0 || a.b >= SLOTS as i16 {
        return Err(Miss::Defender);
    }
    let (slot, defender) = (a.a as Slot, a.b as Slot);
    if pos.acting.slot != NO_SLOT {
        return Err(Miss::ActingPlayer);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !crate::init_selecting::interrupted_by_dump_off(pos, slot);
    if !selectable || !crate::limits::allows(pos, slot, Some(PlayerAction::Block)) {
        return Err(Miss::NotSelectable);
    }
    let old = plain_pair(pos, slot, defender)?;
    if pos.board.state(slot).is_some_and(|ps| ps.base() == PRONE) {
        return Err(Miss::StandUpRoll);
    }
    // The acting-player change stands the BLOCKED and MOVING players up before InitBlocking
    // reads the defender's state: such a defender is the machine's.
    if matches!(old.base(), BLOCKED | MOVING) {
        return Err(Miss::Defender);
    }
    if ctx.dice.snapshot().is_none() {
        return Err(Miss::Dice);
    }
    // The stack first: an entry that does not take the defender's state or square leaves the
    // command to the machine, with the Select sequence put back.
    m.stack.copy_from(&c.rest);
    if !deliver(&mut m.stack, c, old, pos.board.coord(defender)) {
        m.stack.copy_from(&w.select_rest);
        return Err(Miss::BlockPrompt);
    }
    // From here on nothing is left to the machine.
    let pos = &mut ctx.pos;
    // InitSelecting. (The moving updates do nothing for a BLOCK of a player that does not
    // stand up. Neither function answers unported here: nobody is retired, the action does not
    // move, and `plain_pair` named the properties the stalling check does not port.)
    crate::init_selecting::declare_pass_state(pos, slot, PlayerAction::Block);
    let changed = crate::select::change_player_action(pos, &mut ctx.dice, slot, PlayerAction::Block, false);
    debug_assert!(changed.is_ok() && !pos.acting.flag(ap::STANDING_UP));
    let judged = crate::select::check_for_staller_rec(pos, &mut ctx.dice);
    debug_assert!(judged.is_ok());
    // InitBlocking.
    pos.g.defender = defender;
    pos.acting.strength = pos.players[slot as usize].stats[stat::ST] as i16;
    pos.board.set_state(defender, old.change_base(BLOCKED));
    // InitActivation.
    if let Some(state) = pos.board.state(slot) {
        pos.board.set_state(slot, state.recover_tacklezones().change_eye_gouged(false));
    }
    block_roll_prompt(m, ctx, c)
}

/// The block of a blitz (`act::BLOCK`) given to the InitSelecting of a bare Select sequence on
/// the second pass (the acting player's action is BLITZ_MOVE and a target selection exists), up
/// to the block roll's wait. The machine runs InitSelecting's dispatch, the end of the Select
/// sequence and the BlitzBlock sequence up to BlockRoll, of which these change the position:
///
/// - InitSelecting: the Blood Lust discard settled, the folded blitz target taken (the
///   defender is the command's);
/// - InitBlocking: the defender, the acting strength, the defender BLOCKED, the action BLITZ
///   (the steps' own function);
/// - GoForIt: the blitz of the turn used, one square counted, the rush mark;
/// - Horns: the skill marked used;
/// - BlockStatistics and BlockRoll ([`block_roll_prompt`]).
///
/// Left to the machine, besides [`plain_pair`]: a block that names the acting player (the
/// step refuses it), a blitzer with any flag outside [`PLAIN_FLAGS`] but the Blood Lust
/// discard (standing up, jumping, a block already thrown, a pending Fumblerooskie, Blood
/// Lust), a skill of the target selection or one that adds a block die, a selected player with
/// Foul Appearance (the step reads the selection, not the defender), a block that needs a rush
/// roll, dice that cannot be taken back.
#[inline]
fn plain_blitz_block<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits) -> Result<Halt, Miss> {
    let c = &w.blitz;
    if !c.ok {
        return Err(Miss::BlockPrompt);
    }
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Err(Miss::NoActingPlayer);
    }
    if a.a < 0 || a.a >= SLOTS as i16 || a.a == slot as i16 {
        return Err(Miss::Defender);
    }
    let defender = a.a as Slot;
    let Some(t) = pos.target else { return Err(Miss::NotBlitzWait) };
    if pos.acting.action != Some(PlayerAction::BlitzMove) {
        return Err(Miss::NotBlitzWait);
    }
    if !t.used_skills.is_empty() {
        return Err(Miss::TargetSelection);
    }
    // (A blitzer who stood up is left to the machine too: the flow then runs the steps between
    // InitSelecting and the jump's label, and the position it leaves was found to differ.)
    if pos.acting.flags & !(PLAIN_FLAGS | ap::BLOOD_LUST_DISCARDS_MOVE_STACK) != 0 {
        return Err(Miss::ActingFlags);
    }
    let old = plain_pair(pos, slot, defender)?;
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::CAN_ADD_BLOCK_DIE) || (t.selected != NO_SLOT && pos.players[t.selected as usize].has_skill(SkillId::FoulAppearance)) {
        return Err(Miss::BlockSkill);
    }
    // GoForIt counts the block as a square, and rolls for it beyond the movement.
    if pos.acting.current_move + 1 > pos.ma(slot) as i16 {
        return Err(Miss::Rush);
    }
    if ctx.dice.snapshot().is_none() {
        return Err(Miss::Dice);
    }
    m.stack.copy_from(&c.rest);
    if !deliver(&mut m.stack, c, old, pos.board.coord(defender)) {
        m.stack.copy_from(&w.select_rest);
        return Err(Miss::BlockPrompt);
    }
    // From here on nothing is left to the machine.
    let pos = &mut ctx.pos;
    // InitSelecting.
    pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, false);
    pos.folded_blitz_target = NO_SLOT;
    // InitBlocking. (The action change of the same player retires nobody, and its move squares
    // are not unported: no jump, a REGULAR turn.)
    pos.g.defender = defender;
    pos.acting.strength = pos.players[slot as usize].stats[stat::ST] as i16;
    pos.board.set_state(defender, old.change_base(BLOCKED));
    let changed = crate::select::change_player_action(pos, &mut ctx.dice, slot, PlayerAction::Blitz, false);
    debug_assert!(changed.is_ok());
    // GoForIt, the first of the two (the player does not rush after a block).
    pos.set_blitz_used(true);
    pos.acting.current_move += 1;
    let rush = is_next_move_going_for_it(pos);
    pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    debug_assert!(pos.acting.current_move <= pos.ma(slot) as i16);
    // Horns (`steps::horns`).
    if pos.players[slot as usize].has_skill(SkillId::Horns) {
        let skill = SkillId::Horns;
        pos.acting.used_skills.insert(skill);
        if crate::props::SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 0 {
            pos.used[slot as usize].insert(skill);
        }
    }
    block_roll_prompt(m, ctx, c)
}

/// (m37 r13) The block command (`act::BLOCK`) given to the InitBlocking of a BLOCK declared
/// without its defender (the step waits for it: a player to block is next to the attacker), up
/// to the block roll's wait. The machine runs the rest of the Block sequence up to BlockRoll,
/// of which these change the position:
///
/// - InitBlocking: the defender, the acting strength, the defender BLOCKED;
/// - InitActivation: the attacker's tackle zones back, no eye gouge;
/// - BlockStatistics and BlockRoll ([`block_roll_prompt`]).
///
/// The defender may be any other player on the pitch, of either team and not next to the
/// attacker: the step takes any, and the run up to the block roll is the same steps
/// ([`plain_pair_with`]). Left to the machine, besides [`plain_pair`]'s other tests: an acting
/// player whose action is not BLOCK, a
/// target selection, any acting-player flag outside [`PLAIN_FLAGS`] (a stand-up, a block thrown
/// already), a prone attacker, a block that names the acting player (the step turns it away),
/// a BLOCKED or MOVING defender, dice that cannot be taken back.
#[inline]
fn plain_declared_block<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits) -> Result<Halt, Miss> {
    let c = &w.declared;
    if !c.ok {
        return Err(Miss::BlockPrompt);
    }
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Err(Miss::NoActingPlayer);
    }
    if pos.acting.action != Some(PlayerAction::Block) {
        return Err(Miss::NotBlockWait);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.acting.flags & !PLAIN_FLAGS != 0 {
        return Err(Miss::ActingFlags);
    }
    if a.a < 0 || a.a >= SLOTS as i16 || a.a == slot as i16 {
        return Err(Miss::Defender);
    }
    let defender = a.a as Slot;
    let old = plain_pair_with(pos, slot, defender, true)?;
    if pos.board.state(slot).is_some_and(|ps| ps.base() == PRONE) {
        return Err(Miss::StandUpRoll);
    }
    if matches!(old.base(), BLOCKED | MOVING) {
        return Err(Miss::Defender);
    }
    if ctx.dice.snapshot().is_none() {
        return Err(Miss::Dice);
    }
    let saved = m.stack;
    m.stack.copy_from(&c.rest);
    if !deliver(&mut m.stack, c, old, pos.board.coord(defender)) {
        m.stack.copy_from(&saved);
        return Err(Miss::BlockPrompt);
    }
    // From here on nothing is left to the machine.
    let pos = &mut ctx.pos;
    // InitBlocking.
    pos.g.defender = defender;
    pos.acting.strength = pos.players[slot as usize].stats[stat::ST] as i16;
    pos.board.set_state(defender, old.change_base(BLOCKED));
    // InitActivation.
    if let Some(state) = pos.board.state(slot) {
        pos.board.set_state(slot, state.recover_tacklezones().change_eye_gouged(false));
    }
    block_roll_prompt(m, ctx, c)
}

/// The fast paths alone: `Ok(halt)` with machine and context as the machine would leave them,
/// or the reason with nothing changed.
#[inline]
pub fn fast_or_why<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Result<Halt, Miss> {
    if a.kind != act::MOVE
        && a.kind != act::END_PLAYER_ACTION
        && a.kind != act::ACTIVATE
        && a.kind != act::END_TURN
        && a.kind != act::ACTIVATE_BLOCK
        && a.kind != act::BLOCK
    {
        return Err(Miss::Command);
    }
    if !m.is_waiting() || m.forwarded().is_some() {
        return Err(Miss::NotWaiting);
    }
    let Some(&cur) = m.current() else { return Err(Miss::NotWaiting) };
    let w = waits();
    // (The two InitMoving entries may be equal: the stack tells the sequences apart.)
    let blitz_wait = cur == w.blitz_move_cur && is_constant(&m.stack, &w.blitz_move_rest);
    if cur == w.move_cur && !blitz_wait {
        if a.kind != act::MOVE && a.kind != act::END_PLAYER_ACTION {
            return Err(Miss::Command);
        }
        if !is_constant(&m.stack, &w.move_rest) {
            return Err(Miss::Stack);
        }
        if a.kind == act::MOVE {
            plain_route(m, ctx, a, w, false)
        } else {
            plain_end(m, ctx, w)
        }
    } else if cur == w.blitz_move_cur {
        // A blitzer's InitMoving: his squares (the end of his action is the machine's).
        if a.kind != act::MOVE {
            return Err(Miss::Command);
        }
        if !blitz_wait {
            return Err(Miss::Stack);
        }
        plain_route(m, ctx, a, w, false)
    } else if cur == w.select_cur {
        if a.kind == act::END_PLAYER_ACTION {
            return Err(Miss::Command);
        }
        if !is_constant(&m.stack, &w.select_rest) {
            return Err(Miss::Stack);
        }
        if a.kind == act::MOVE {
            plain_route(m, ctx, a, w, true)
        } else if a.kind == act::END_TURN {
            plain_end_turn(m, ctx, w)
        } else if a.kind == act::ACTIVATE_BLOCK {
            plain_block(m, ctx, a, w)
        } else if a.kind == act::BLOCK {
            plain_blitz_block(m, ctx, a, w)
        } else {
            plain_activation(m, ctx, a, cur)
        }
    } else if cur == w.init_block_cur && cur.step == StepId::InitBlocking {
        if a.kind != act::BLOCK {
            return Err(Miss::Command);
        }
        if m.stack.entries() != w.init_block_rest.entries() {
            return Err(Miss::Stack);
        }
        plain_declared_block(m, ctx, a, w)
    } else {
        Err(Miss::WaitingStep)
    }
}

/// [`fast_or_why`] without the reason: `Some(halt)` with machine and context as the machine
/// would leave them, or `None` with nothing changed.
#[inline]
pub fn fast<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<Halt> {
    fast_or_why(m, ctx, a).ok()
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
        let dice0 = ctx.dice.snapshot();
        assert!(mark_holds(m), "a marked stack is not its constant");
        let answer = fast(m, ctx, a);
        assert!(mark_holds(m), "a fast path left a marked stack that is not its constant");
        match answer {
            None => {
                assert!(same_machine(m, &m0) && same_position(&ctx.pos, &pos0) && ctx.path == path0, "a fast path gave up after a change");
                assert!(ctx.dice.main_calls() == calls0, "a fast path gave up after a roll");
            }
            Some(h) => {
                let (m1, pos1, path1, calls1) = (*m, ctx.pos, ctx.path, ctx.dice.main_calls());
                *m = m0;
                ctx.pos = pos0;
                ctx.path = path0;
                // A fast path that rolled: the machine rolls the same dice again.
                if calls1 != calls0 {
                    match dice0 {
                        Some(dice0) => ctx.dice = dice0,
                        None => panic!("a fast path rolled dice that cannot be taken back"),
                    }
                }
                let mut fx = Fx::new();
                let want = m.apply_generic::<crate::rules::Bb25<D>>(ctx, *a, &mut fx);
                assert!(want == h, "fast path halt {h:?}, machine {want:?}");
                assert!(same_machine(m, &m1), "fast path and machine differ in the stack");
                assert!(same_position(&ctx.pos, &pos1), "fast path and machine differ in the position");
                assert!(ctx.path == path1, "fast path and machine differ in the path");
                assert!(ctx.dice.main_calls() == calls1, "fast path and machine differ in the draws of the dice");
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
    // (m37 r21) The cheap words first, then the stack from the top down: a trial that differs
    // mostly differs in the current step or near the top (a refused trial is the same in all).
    let (x, y) = (a.stack.entries(), b.stack.entries());
    let same = a.current() == b.current()
        && a.is_waiting() == b.is_waiting()
        && a.bad_gotos == b.bad_gotos
        && x.len() == y.len()
        && a.forwarded() == b.forwarded()
        && x.iter().rev().zip(y.iter().rev()).all(|(p, q)| p == q);
    debug_assert_eq!(
        same,
        x == y && a.current() == b.current() && a.is_waiting() == b.is_waiting() && a.forwarded() == b.forwarded() && a.bad_gotos == b.bad_gotos
    );
    same
}

/// Two positions are the same, field for field. (The board through its readers: per slot the
/// square, the state and the arrival stamp, the counter, per pitch square its player and
/// count, and the derived square sets. The move squares in their order.)
pub fn same_position(a: &Position, b: &Position) -> bool {
    // Every field is named, so a new one does not go unseen.
    let Position { target, folded_blitz_target, g, acting, turn, board, players, used, move_squares, pass_block } = a;
    if *target != b.target
        || *folded_blitz_target != b.folded_blitz_target
        || *g != b.g
        || *acting != b.acting
        || *turn != b.turn
        || !same_used(used, &b.used)
        || move_squares.as_slice() != b.move_squares.as_slice()
        || *pass_block != b.pass_block
    {
        return false;
    }
    // (The players of one shared table are the same without a look: `trial` compares a fork
    // with its source, and they share the table unless a step changed it.)
    let shared = players.shares_table(&b.players);
    // F15 round 3: a board equal word for word answers every reader the same (the refused
    // trial's case: a copy nothing wrote to), so only the players remain to be compared. A
    // board that differs in some word goes through the readers, as before.
    if board.same_words(&b.board) {
        let same = (shared || (0..SLOTS).all(|s| players[s] == b.players[s]))
            && players.grant() == b.players.grant()
            && players.wisdom() == b.players.wisdom()
            && players.base_player() == b.players.base_player()
            && players.wisdom_base_player() == b.players.wisdom_base_player();
        debug_assert!(same == same_rest_by_readers(a, b, shared), "the word compare and the readers disagree");
        return same;
    }
    same_rest_by_readers(a, b, shared)
}

/// `a == b` for the used-skill sets of every slot, without a branch per slot (m37 r21: the
/// derived compare of 64 sets took about 86 ns on equal positions, the refused trial's case).
#[inline]
fn same_used(a: &[crate::state::UsedSet; SLOTS], b: &[crate::state::UsedSet; SLOTS]) -> bool {
    let diff = a.iter().zip(b.iter()).fold(0u64, |d, (x, y)| d | (x.0[0] ^ y.0[0]) | (x.0[1] ^ y.0[1]));
    debug_assert_eq!(diff == 0, a == b);
    diff == 0
}

/// The part of [`same_position`] after the plain fields: the players and the board through its
/// readers.
fn same_rest_by_readers(a: &Position, b: &Position, shared: bool) -> bool {
    let (board, players) = (&a.board, &a.players);
    for s in 0..SLOTS {
        let slot = s as Slot;
        if (!shared && players[s] != b.players[s])
            || board.coord(slot) != b.board.coord(slot)
            || board.state(slot) != b.board.state(slot)
            || board.arrival(slot) != b.board.arrival(slot)
        {
            return false;
        }
    }
    if board.arrival_counter() != b.board.arrival_counter()
        || board.state_slots() != b.board.state_slots()
        || board.blocked_or_moving() != b.board.blocked_or_moving()
        || board.occupied_squares() != b.board.occupied_squares()
        || board.tacklezone_squares(true) != b.board.tacklezone_squares(true)
        || board.tacklezone_squares(false) != b.board.tacklezone_squares(false)
        || board.chomps() != b.board.chomps()
        || players.grant() != b.players.grant()
        || players.wisdom() != b.players.wisdom()
        || players.base_player() != b.players.base_player()
        || players.wisdom_base_player() != b.players.wisdom_base_player()
    {
        return false;
    }
    // (Iterator loops: the `while` loops of the first version took about twice as long.)
    (0..FIELD_WIDTH).all(|x| {
        (0..FIELD_HEIGHT).all(|y| {
            let c = Coord::new(x, y);
            board.player_at(c) == b.board.player_at(c) && board.count_at(c) == b.board.count_at(c)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::is_home_slot;
    use crate::dice::SeededDice;
    use crate::geom::{Path, SQUARES};
    use crate::moves::tests::{random_position, Rng};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::rules::Bb25;
    use crate::state::SkillSet;

    type R = Bb25<SeededDice>;

    /// `same_position` as it was written first: every reader, slot by slot and square by square,
    /// with an early exit.
    fn same_position_reference(a: &Position, b: &Position) -> bool {
        let Position { target, folded_blitz_target, g, acting, turn, board, players, used, move_squares, pass_block } = a;
        if *target != b.target
            || *folded_blitz_target != b.folded_blitz_target
            || *g != b.g
            || *acting != b.acting
            || *turn != b.turn
            || *used != b.used
            || move_squares.as_slice() != b.move_squares.as_slice()
            || *pass_block != b.pass_block
        {
            return false;
        }
        for s in 0..SLOTS {
            let slot = s as Slot;
            if players[s] != b.players[s]
                || board.coord(slot) != b.board.coord(slot)
                || board.state(slot) != b.board.state(slot)
                || board.arrival(slot) != b.board.arrival(slot)
            {
                return false;
            }
        }
        if board.arrival_counter() != b.board.arrival_counter()
            || board.state_slots() != b.board.state_slots()
            || board.blocked_or_moving() != b.board.blocked_or_moving()
            || board.occupied_squares() != b.board.occupied_squares()
            || board.tacklezone_squares(true) != b.board.tacklezone_squares(true)
            || board.tacklezone_squares(false) != b.board.tacklezone_squares(false)
            || board.chomps() != b.board.chomps()
            || players.grant() != b.players.grant()
            || players.wisdom() != b.players.wisdom()
            || players.base_player() != b.players.base_player()
            || players.wisdom_base_player() != b.players.wisdom_base_player()
        {
            return false;
        }
        (0..SQUARES).all(|i| {
            let c = Coord::from_index(i);
            board.player_at(c) == b.board.player_at(c) && board.count_at(c) == b.board.count_at(c)
        })
    }

    /// The branch-free `same_position` answers as the reference on random positions and on
    /// copies with one change each: a player moved, a state, an arrival, a used skill, a stat,
    /// the ball, the acting player, the move counter, a slot off the board.
    #[test]
    fn same_position_is_the_reference() {
        let mut r = Rng(0x5A3E_9051_0000_0001);
        let (mut equal, mut differ) = (0u32, 0u32);
        for i in 0..20_000u32 {
            let a = random_position(&mut r);
            let mut b = a;
            let slot = r.below(SLOTS as u64) as Slot;
            match r.below(10) {
                0 => {}
                1 => {
                    let c = Coord::new(r.below(26) as i8, r.below(15) as i8);
                    if b.board.player_at(c) == NO_SLOT {
                        b.board.set_coord(slot, c);
                    }
                }
                2 => {
                    if let Some(st) = b.board.state(slot) {
                        b.board.set_state(slot, PState(st.0 ^ 1 << r.below(12)));
                    }
                }
                3 => b.used[slot as usize].0[r.below(2) as usize] ^= 1 << r.below(64),
                4 => b.players[slot as usize].stats[r.below(5) as usize] += 1,
                5 => b.g.ball = Coord::new(r.below(26) as i8, r.below(15) as i8),
                6 => b.acting.slot = slot,
                7 => b.acting.current_move += 1,
                8 => {
                    if b.board.coord(slot).is_on_pitch() {
                        b.board.set_coord(slot, Coord::NONE);
                    }
                }
                _ => b.turn[r.below(2) as usize].turn_nr ^= 1,
            }
            let (want, got) = (same_position_reference(&a, &b), same_position(&a, &b));
            assert_eq!(got, want, "case {i}");
            assert!(same_position(&a, &a) && same_position(&b, &b), "case {i}");
            if want {
                equal += 1;
            } else {
                differ += 1;
            }
        }
        assert!(equal > 2_000 && differ > 10_000, "{equal} {differ}");
    }

    #[test]
    #[ignore]
    fn probe_same_position_cost() {
        let mut r = Rng(7);
        let mut best = u128::MAX;
        let mut parts = [u128::MAX; 4];
        let mut reference = u128::MAX;
        for _ in 0..200 {
            let a = random_position(&mut r);
            let b = a;
            let t = std::time::Instant::now();
            for _ in 0..64 {
                std::hint::black_box(same_position(std::hint::black_box(&a), std::hint::black_box(&b)));
            }
            best = best.min(t.elapsed().as_nanos() / 64);
            let t = std::time::Instant::now();
            for _ in 0..64 {
                std::hint::black_box(std::hint::black_box(&a).used == std::hint::black_box(&b).used);
            }
            parts[0] = parts[0].min(t.elapsed().as_nanos() / 64);
            let t = std::time::Instant::now();
            for _ in 0..64 {
                std::hint::black_box(same_position_reference(std::hint::black_box(&a), std::hint::black_box(&b)));
            }
            reference = reference.min(t.elapsed().as_nanos() / 64);
            let t = std::time::Instant::now();
            for _ in 0..64 {
                std::hint::black_box(same_position(std::hint::black_box(&a), std::hint::black_box(&b)));
            }
            best = best.min(t.elapsed().as_nanos() / 64);
            let t = std::time::Instant::now();
            for _ in 0..64 {
                let (x, y) = (std::hint::black_box(&a), std::hint::black_box(&b));
                std::hint::black_box((0..SLOTS).all(|s| x.players[s] == y.players[s]));
            }
            parts[1] = parts[1].min(t.elapsed().as_nanos() / 64);
            let t = std::time::Instant::now();
            for _ in 0..64 {
                let (x, y) = (std::hint::black_box(&a), std::hint::black_box(&b));
                std::hint::black_box(x.g == y.g && x.acting == y.acting && x.turn == y.turn && x.pass_block == y.pass_block);
            }
            parts[2] = parts[2].min(t.elapsed().as_nanos() / 64);
            let t = std::time::Instant::now();
            for _ in 0..64 {
                let (x, y) = (std::hint::black_box(&a), std::hint::black_box(&b));
                std::hint::black_box((0..SQUARES).all(|i| {
                    let c = Coord::from_index(i);
                    x.board.player_at(c) == y.board.player_at(c) && x.board.count_at(c) == y.board.count_at(c)
                }));
            }
            parts[3] = parts[3].min(t.elapsed().as_nanos() / 64);
        }
        println!("PROBE same_position {best} ns (reference {reference}); used {} players {} scalars {} squares {}", parts[0], parts[1], parts[2], parts[3]);
    }

    thread_local! {
        static STEPS_LEFT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    /// The BB2025 rule set with a budget of started steps: past it every step answers
    /// unported. For runs on random positions no game has, which the machine alone does not
    /// always bring to a halt; a run that used its budget up is not judged.
    struct Capped;

    impl crate::machine::Steps for Capped {
        type Ctx = Ctx<SeededDice>;
        type Action = Action;
        fn ported(step: StepId) -> bool {
            R::ported(step)
        }
        fn start(ctx: &mut Self::Ctx, e: &mut Entry, fx: &mut Fx) -> crate::machine::Flow {
            let left = STEPS_LEFT.get();
            if left == 0 {
                return crate::machine::Flow::Unported;
            }
            STEPS_LEFT.set(left - 1);
            // A random board counts no team players (`team_players` 0) for teams that have
            // them: the Setup of a new drive (a turn whose stalling rock bounced the ball into
            // an end zone) would take its team for an empty one, end the setup, find it
            // illegal and try again forever. No game has such a board.
            if e.step == StepId::Setup && ctx.pos.g.team_players.iter().any(|&n| n == 0) {
                return crate::machine::Flow::Unported;
            }
            R::start(ctx, e, fx)
        }
        fn command(ctx: &mut Self::Ctx, e: &mut Entry, a: &Action, fx: &mut Fx) -> crate::machine::Flow {
            R::command(ctx, e, a, fx)
        }
        fn set_param(ctx: &mut Self::Ctx, e: &mut Entry, p: &Param) -> Recv {
            R::set_param(ctx, e, p)
        }
        fn takes(step: StepId, key: ParamKey) -> bool {
            R::takes(step, key)
        }
        fn tail(m: &mut Machine<Action>, ctx: &mut Self::Ctx, e: &Entry) -> Tail {
            R::tail(m, ctx, e)
        }
        fn on_push(ctx: &mut Self::Ctx, seq: &[Entry]) {
            R::on_push(ctx, seq)
        }
        fn finished(ctx: &Self::Ctx) -> bool {
            R::finished(ctx)
        }
    }

    const STEP_BUDGET: u32 = 3_000;

    /// A ball held in an end zone (either form of the test), or a turn that ends the half.
    fn drive_ends(pos: &Position) -> bool {
        end_turn::check_touchdown(pos, false) || check_touchdown(pos) || (pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8)
    }

    /// A run of the capped machine, alone or asking for tails; `None`: the budget ran out.
    fn capped_run(m: &mut Machine<Action>, c: &mut Ctx<SeededDice>, fx: &mut Fx, tailed: bool) -> Option<Halt> {
        STEPS_LEFT.set(STEP_BUDGET);
        let h = if tailed { m.run_tailed::<Capped>(c, fx) } else { m.run::<Capped>(c, fx) };
        (STEPS_LEFT.get() > 0).then_some(h)
    }

    /// The negatraits a plain square rolls for.
    const ROLLED: [SkillId; 4] = [SkillId::BoneHead, SkillId::TakeRoot, SkillId::ReallyStupid, SkillId::UnchannelledFury];

    /// Blood Lust first, the others twice as often (the generator's draw).
    const NEGATRAITS: [SkillId; 6] = [
        SkillId::BloodLust,
        SkillId::AnimalSavagery,
        SkillId::BoneHead,
        SkillId::ReallyStupid,
        SkillId::TakeRoot,
        SkillId::UnchannelledFury,
    ];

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
        if r.below(40) == 0 {
            pos.g.status = GameStatus::Finished;
        }
        if r.below(30) == 0 {
            pos.target = Some(crate::state::TargetSel::NEW);
        }
        // For the declaration: often nobody acts, the players are mostly active, and some hold
        // a property the stalling check does not port.
        let nobody = r.below(3) == 0;
        if nobody {
            pos.acting = crate::state::Acting::NONE;
        }
        for slot in 0..SLOTS as Slot {
            if let Some(st) = pos.board.state(slot) {
                if r.below(3) != 0 {
                    let base = if r.below(4) == 0 { PRONE } else { STANDING };
                    pos.board.set_state(slot, if r.below(6) == 0 { st.change_base(base) } else { st.change_base(base).change_active(true) });
                }
            }
            if r.below(40) == 0 {
                let wanted = if r.below(2) == 0 { prop::CAN_CARRY_PARTNER } else { prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION };
                if let Some(skill) = SkillId::ALL.iter().find(|s| crate::props::skill_props(**s).has(wanted)) {
                    let mut skills = *pos.players[slot as usize].skills();
                    skills.insert(*skill);
                    pos.players[slot as usize].set_skills(skills);
                }
            }
            // For the dodge: a skill that acts on one, as a neighbour's or as the mover's.
            if r.below(60) == 0 {
                let skill = [SkillId::Tentacles, SkillId::Shadowing, SkillId::DivingTackle, SkillId::PrehensileTail, SkillId::BreakTackle][r.below(5) as usize];
                let mut skills = *pos.players[slot as usize].skills();
                skills.insert(skill);
                pos.players[slot as usize].set_skills(skills);
            }
        }
        if nobody {
            // The ball: often held by a player (the stalling check of the declaration).
            let holder = r.below(SLOTS as u64) as Slot;
            if r.below(2) == 0 && pos.board.coord(holder).is_on_pitch() {
                pos.g.ball = pos.board.coord(holder);
                pos.g.ball_in_play = true;
                pos.g.ball_moving = r.below(6) == 0;
                if r.below(2) == 0 {
                    pos.g.options |= opt::ENABLE_STALLING_CHECK;
                    pos.g.stalling = r.below(6) == 0;
                    pos.g.home_playing = is_home_slot(holder);
                }
            }
            crate::entry::strip_unfielded(&mut pos);
            return pos;
        }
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
            // A mover that stood up (either flag alone as well).
            if r.below(4) == 0 {
                pos.acting.flags |= [ap::STANDING_UP | ap::WAS_PRONE, ap::STANDING_UP, ap::WAS_PRONE][r.below(3) as usize];
            }
            // A mover with negatraits, each mostly rolled for already (in the activation's
            // set; Animal Savagery also in the player's own).
            if r.below(4) == 0 {
                let mut skills = *pos.players[slot as usize].skills();
                for _ in 0..1 + r.below(2) {
                    let skill = NEGATRAITS[r.below(NEGATRAITS.len() as u64 + 2).min(NEGATRAITS.len() as u64 - 1) as usize];
                    skills.insert(skill);
                    match r.below(8) {
                        0 => {}
                        1 if skill != SkillId::AnimalSavagery => {}
                        1 | 2 => pos.used[slot as usize].insert(skill),
                        _ => pos.acting.used_skills.insert(skill),
                    }
                }
                pos.players[slot as usize].set_skills(skills);
            } else if r.below(6) == 0 {
                // The one roll the squares make, still open.
                let mut skills = *pos.players[slot as usize].skills();
                skills.insert(ROLLED[r.below(4) as usize]);
                pos.players[slot as usize].set_skills(skills);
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
        // (m37) Only positions the entry admits (the class-c sites are asserted).
        crate::entry::strip_unfielded(&mut pos);
        pos
    }

    /// The command: a one-square path to a neighbour (mostly), other paths, the end of the
    /// action, and a command no fast path takes.
    fn command(r: &mut Rng, pos: &Position) -> Action {
        let at = if pos.acting.slot == NO_SLOT { Coord::new(5, 5) } else { pos.board.coord(pos.acting.slot) };
        let step = |r: &mut Rng, c: Coord| Coord::new(c.x.saturating_add(r.below(3) as i8 - 1), c.y.saturating_add(r.below(3) as i8 - 1));
        if pos.acting.slot == NO_SLOT || r.below(12) == 0 {
            // A declaration: mostly a MOVE of a player on the pitch.
            let holder = pos.board.player_at(pos.g.ball);
            let slot = match r.below(10) {
                0 => r.below(80) as i16 - 8,
                1..=4 if holder != NO_SLOT => holder as i16,
                _ => r.below(SLOTS as u64) as i16,
            };
            let declared = match r.below(8) {
                0 => PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize],
                _ => PlayerAction::Move,
            };
            if r.below(10) != 0 {
                return Action::new(act::ACTIVATE, slot, declared as i16);
            }
        }
        match r.below(12) {
            0..=6 => Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[step(r, at)]).unwrap() },
            // A route of two to seven squares (F15 round 3: `plain_route`), mostly a walk from
            // square to neighbouring square.
            7 => {
                let mut squares = [Coord::NONE; 7];
                let mut c = at;
                let n = 2 + r.below(6) as usize;
                for s in squares.iter_mut().take(n) {
                    c = step(r, c);
                    *s = c;
                }
                Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&squares[..n]).unwrap() }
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
        assert_eq!((w.select_rest.mark(), w.move_rest.mark()), (MARK_SELECT, MARK_MOVE));
        let (mut n, mut hits) = (0u32, [0u32; 4]);
        let (mut carried, mut by_mark, mut by_compare, mut activated_carrier) = (0u32, 0u32, 0u32, 0u32);
        let mut misses = [0u32; Miss::COUNT];
        // Fast paths of a mover with each negatrait (settled) and of one that stood up: by
        // square / end of action.
        let (mut settled, mut stood_up) = ([[0u32; 6]; 2], [0u32; 2]);
        // Squares that rolled: at InitMoving / InitSelecting, for Bone Head / Take Root.
        let mut rolled = [[0u32; 4]; 2];
        // Really Stupid rolls with and without a helping team-mate (2+ and 4+).
        let mut helped = [0u32; 2];
        // First squares of a mover that stands up on the way (InitSelecting).
        let mut stands = 0u32;
        let mut turn_ends = 0u32;
        // Squares with a dodge roll: all, with a negatrait roll before it, at InitSelecting.
        let mut dodges = [0u32; 3];
        // Routes of several squares the fast path made: [stopped at a dodge dialog, whole], and
        // their squares.
        let (mut routes, mut route_squares) = ([0u32; 2], 0u32);
        // The move parts of other actions (a stream of their own, so the cases above stay as
        // they were): [made by a fast path per move_part action, BLITZ_MOVE at the BlitzMove
        // sequence's InitMoving].
        let mut r2 = Rng(0x2545_F491_4F6C_DD1D);
        let (mut parts, mut blitz_seq_hits) = ([0u32; 6], 0u32);
        const PARTS: [PlayerAction; 6] = [
            PlayerAction::BlitzMove,
            PlayerAction::HandOverMove,
            PlayerAction::PassMove,
            PlayerAction::FoulMove,
            PlayerAction::ThrowTeamMateMove,
            PlayerAction::KickTeamMateMove,
        ];
        // (One case in four of a MOVE becomes a move part: 160,000 cases keep the MOVE cases
        // of the 120,000 before.)
        for i in 0..160_000u32 {
            let mut pos = position(&mut r);
            let part = if pos.acting.action == Some(PlayerAction::Move) && r2.below(4) == 0 {
                let k = r2.below(PARTS.len() as u64) as usize;
                pos.acting.action = Some(PARTS[k]);
                if k == 0 && r2.below(8) != 0 {
                    let selected = if r2.below(4) == 0 { NO_SLOT } else { r2.below(SLOTS as u64) as Slot };
                    pos.target = Some(TargetSel { status: ts::SELECTED, selected, committed: r2.below(2) == 0, ..TargetSel::NEW });
                }
                Some(k)
            } else {
                None
            };
            let a = command(&mut r, &pos);
            let at_select = if a.kind == act::ACTIVATE { r.below(8) != 0 } else { r.below(2) == 0 };
            let blitz_wait = !at_select && part == Some(0) && r2.below(4) != 0;
            let (cur, rest) = if at_select {
                (w.select_cur, w.select_rest)
            } else if blitz_wait {
                (w.blitz_move_cur, w.blitz_move_rest)
            } else {
                (w.move_cur, w.move_rest)
            };
            let mut m0: Machine<Action> = Machine::at_decision(rest, cur);
            // Sometimes not the bare sequence: a step below it, or a payload that differs.
            // Sometimes the bare sequence without its mark (pushed entry by entry), and once
            // in a while a stack that is the other constant, mark and all.
            match r.below(14) {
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
                3..=6 => {
                    let mut plain = Stack::new();
                    for e in rest.entries() {
                        assert!(plain.push(*e));
                    }
                    assert_eq!(plain.mark(), 0);
                    m0 = Machine::at_decision(plain, cur);
                }
                7 if r.below(4) == 0 => {
                    m0 = Machine::at_decision(if at_select { w.move_rest } else { w.select_rest }, cur);
                }
                _ => {}
            }
            assert!(mark_holds(&m0));
            let marked = m0.stack.mark() != 0;
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer.ok() {
                None => {
                    misses[answer.unwrap_err() as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Some(h) => {
                    by_mark += marked as u32;
                    by_compare += !marked as u32;
                    if let Some(k) = part {
                        parts[k] += 1;
                        blitz_seq_hits += blitz_wait as u32;
                    }
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(same_machine(&m, &gm), "case {i}: machine\n fast {:?}\n want {:?}", m.current(), gm.current());
                    assert!(same_position(&c.pos, &gc.pos), "case {i}: position\n fast {:?} {:?}\n want {:?} {:?}", c.pos.acting, c.pos.g, gc.pos.acting, gc.pos.g);
                    assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
                    // The dice moved only for the one negatrait roll of a square: a mover
                    // with Bone Head or Take Root still open, who has it marked afterwards.
                    // Or for the dodge roll of a square left in an opposing tackle zone (the
                    // mover is then marked as dodging), or for both.
                    // A route of several squares (`plain_route`): the machine's verdict above is
                    // the whole check (its dodges and rolls are per square).
                    if a.kind == act::MOVE && a.path.len() > 1 {
                        routes[(c.path.is_empty()) as usize] += 1;
                        route_squares += (a.path.len() - c.path.len()) as u32;
                        continue;
                    }
                    let dodged = a.kind == act::MOVE && c.pos.acting.flag(ap::DODGING);
                    if a.kind == act::MOVE {
                        assert_eq!(dodged, find_tacklezones(&ctx0.pos, ctx0.pos.acting.slot) != 0, "case {i}: a dodge without a tackle zone, or none in one");
                    }
                    dodges[0] += dodged as u32;
                    assert!(c.dice != ctx0.dice || !dodged, "case {i}: a dodge without a roll");
                    let (before, after) = (&ctx0.pos.acting.used_skills, &c.pos.acting.used_skills);
                    let marks = ROLLED.map(|s| !before.has(s) && after.has(s));
                    let marked = marks.iter().filter(|m| **m).count();
                    assert_eq!(c.dice.main_calls() - ctx0.dice.main_calls(), marked as u64 + dodged as u64, "case {i}: the draws");
                    dodges[1] += (dodged && marked == 1) as u32;
                    dodges[2] += (dodged && at_select) as u32;
                    if c.dice != ctx0.dice && marked != 0 {
                        assert!(a.kind == act::MOVE, "case {i}: a roll off the squares");
                        assert!(marked == 1, "case {i}: a roll without its one mark");
                        let which = marks.iter().position(|m| *m).unwrap();
                        rolled[at_select as usize][which] += 1;
                        if ROLLED[which] == SkillId::ReallyStupid {
                            let help = crate::steps::really_stupid::has_helping_adjacent_teammate(&ctx0.pos, ctx0.pos.acting.slot);
                            helped[help as usize] += 1;
                        }
                    }
                    // The stack behaves as the machine's from here on (its runs included):
                    // the same publish walk.
                    assert_eq!(h, Halt::Decision, "case {i}");
                    // (The end of a turn has its own test below.)
                    if a.kind == act::END_TURN {
                        assert!(at_select && ctx0.pos.acting.slot == NO_SLOT, "case {i}: an end of turn off its path");
                        turn_ends += 1;
                        continue;
                    }
                    assert!(a.kind != act::END_PLAYER_ACTION || !at_select, "InitSelecting takes no EndPlayerAction fast path");
                    assert!(a.kind != act::ACTIVATE || at_select, "InitMoving takes no declaration");
                    hits[(at_select as usize) << 1 | (a.kind == act::MOVE) as usize] += 1;
                    if a.kind != act::ACTIVATE {
                        let mover = &ctx0.pos.players[ctx0.pos.acting.slot as usize];
                        let end = (a.kind != act::MOVE) as usize;
                        for (k, skill) in NEGATRAITS.iter().enumerate() {
                            settled[end][k] += mover.has_skill(*skill) as u32;
                        }
                        stood_up[end] += (ctx0.pos.acting.flags & (ap::STANDING_UP | ap::WAS_PRONE) != 0) as u32;
                        if at_select && ctx0.pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP {
                            stands += 1;
                            assert!(c.pos.acting.flag(ap::HAS_MOVED) && c.pos.acting.flag(ap::STANDING_UP), "case {i}");
                        }
                    }
                    carried += (a.kind == act::MOVE && c.pos.g.ball != ctx0.pos.g.ball) as u32;
                    activated_carrier += (a.kind == act::ACTIVATE && c.pos.g.stalling && !ctx0.pos.g.stalling) as u32;
                }
            }
        }
        let all: u32 = hits.iter().sum();
        println!(
            "FASTPATH random positions={n} fast={all} ({:.1}%) | InitMoving<-EndPlayerAction {} InitMoving<-Move {} InitSelecting<-Move {} \
             InitSelecting<-ActivatePlayer Move {} | stack known by its mark {by_mark}, by comparison {by_compare} | moves that carried the \
             ball {carried}, declarations that marked a staller {activated_carrier}",
            100.0 * all as f64 / n as f64,
            hits[0],
            hits[1],
            hits[3],
            hits[2]
        );
        let mut ranked: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
        ranked.sort_by(|a, b| b.cmp(a));
        println!("FASTPATH random misses by first failed test: {ranked:?} (index = Miss as usize)");
        assert!(hits.iter().all(|h| *h > 500), "{hits:?}");
        assert!(by_mark > 1_000 && by_compare > 500, "{by_mark} {by_compare}");
        assert!(carried > 50 && activated_carrier > 5, "{carried} {activated_carrier}");
        println!("FASTPATH random fast paths of a mover with a settled negatrait [square, end] x {NEGATRAITS:?}: {settled:?}; of a mover that stood up: {stood_up:?}");
        // Blood Lust never; every other negatrait and the stood-up mover on both paths.
        assert!(settled.iter().all(|row| row[0] == 0 && row[1..].iter().all(|n| *n > 10)), "{settled:?}");
        assert!(stood_up.iter().all(|n| *n > 30), "{stood_up:?}");
        println!(
            "FASTPATH random first squares of a mover that stands up on the way: {stands}; left to the machine for the stand-up roll: {}",
            misses[Miss::StandUpRoll as usize]
        );
        assert!(stands > 20 && misses[Miss::StandUpRoll as usize] > 5, "{stands}");
        println!(
            "FASTPATH random squares with the negatrait roll [InitMoving, InitSelecting] x {ROLLED:?}: {rolled:?}; Really Stupid [alone, helped]: {helped:?}; failed rolls left to the machine: {}",
            misses[Miss::NegatraitFailed as usize]
        );
        assert!(rolled.iter().flatten().all(|n| *n > 10) && misses[Miss::NegatraitFailed as usize] > 10, "{rolled:?}");
        assert!(helped.iter().all(|n| *n > 10), "{helped:?}");
        // Nearly every reason occurs (the machine of this test always waits; no player holds
        // the Wisdom enhancement). The reasons of the end of a turn have their own test. (m37:
        // UnportedProperty, I'll Carry You and Squig Rage, is refused at entry: never here.)
        assert!(misses[..=Miss::UnportedProperty as usize].iter().filter(|m| **m == 0).count() <= 5, "{misses:?}");
        println!("FASTPATH random ends of a turn among these positions: {turn_ends}");
        println!(
            "FASTPATH random squares with a dodge roll [all, after a negatrait roll, at InitSelecting]: {dodges:?}; failed dodges left to the machine: {}; \
             dodges left to the machine for the mover or a neighbour: {}",
            misses[Miss::DodgeFailed as usize],
            misses[Miss::DodgeNeighbour as usize]
        );
        assert!(dodges[0] > 60 && dodges[1] > 3 && dodges[2] > 25, "{dodges:?}");
        assert!(misses[Miss::DodgeFailed as usize] > 50 && misses[Miss::DodgeNeighbour as usize] > 20, "{misses:?}");
        println!("FASTPATH random routes of several squares [to a dodge dialog, whole]: {routes:?}, {route_squares} squares");
        assert!(routes[1] > 100 && route_squares > 300, "{routes:?} {route_squares}");
        println!("FASTPATH random move parts by a fast path [BLITZ_MOVE, HAND_OVER_MOVE, PASS_MOVE, FOUL_MOVE, TTM_MOVE, KTM_MOVE]: {parts:?}, BLITZ_MOVE at the BlitzMove sequence {blitz_seq_hits}");
        assert!(parts.iter().all(|k| *k > 30) && blitz_seq_hits > 30, "{parts:?} {blitz_seq_hits}");
    }

    /// The failed dodge of a plain square with its re-roll dialog: random movers next to an
    /// opponent, with and without something to re-roll with (team re-rolls, used or not, the
    /// mascot, Dodge, Pro, a single-die skill, Break Tackle), at both waits. Where the fast path
    /// answers, the machine leaves the same prompt; both then take the same answer to it.
    #[test]
    fn failed_dodges_with_the_re_roll_dialog_equal_the_machine() {
        use crate::steps::move_dodge;
        let w = waits();
        for c in &w.dodge {
            println!(
                "FASTPATH dodge prompt: ok {}, {} entries under MoveDodge, entries that take [from, to, move start, entering player, roll]: {:?}",
                c.ok,
                c.rest.len(),
                c.d.map(|d| d.n)
            );
            assert!(c.ok && c.cur.step == StepId::MoveDodge);
        }
        let mut r = Rng(0xD0D6_E5F0_0D1A_1060);
        let mut fx = Box::new(Fx::new());
        let (mut n, mut hits, mut prompts) = (0u32, 0u32, [0u32; 2]);
        // Prompts by the failed roll (1 to 5), after a negatrait roll, with the ball carried,
        // with the mascot alone, from or to a square of the pitch's edge, of a mover who stood up.
        let (mut by_roll, mut after_negatrait, mut carried, mut mascot, mut edge, mut stood) = ([0u32; 6], 0u32, 0u32, 0u32, 0u32, 0u32);
        // Failed dodges left to the machine: all, of a mover with a skill that re-rolls the
        // dodge, with nothing to re-roll with.
        let mut left = [0u32; 5];
        let mut answers = [0u32; 2];
        // Dialogs with squares of a route still in the path: [made by the fast path (none: the
        // stack under MoveDodge counts the squares left), routes left to the machine].
        let mut route_prompts = [0u32; 2];
        for i in 0..300_000u32 {
            let mut pos = position(&mut r);
            let slot = pos.acting.slot;
            if slot == NO_SLOT || !pos.board.coord(slot).is_on_pitch() {
                continue;
            }
            let at = pos.board.coord(slot);
            let step = |r: &mut Rng, c: Coord| Coord::new(c.x.saturating_add(r.below(3) as i8 - 1), c.y.saturating_add(r.below(3) as i8 - 1));
            // An opponent with tackle zones next to the mover.
            let opponent = ((if is_home_slot(slot) { 32 } else { 0 }) + r.below(32)) as Slot;
            let c = step(&mut r, at);
            if c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
                pos.board.set_coord(opponent, c);
                pos.board.set_state(opponent, PState(STANDING | BIT_ACTIVE));
            }
            for t in 0..2 {
                pos.turn[t].rerolls = r.below(3) as i8;
                if r.below(8) == 0 {
                    pos.turn[t].set_flag(td::REROLL_USED, true);
                }
                if r.below(8) == 0 {
                    pos.turn[t].inducements |= ind::MASCOT;
                }
            }
            if r.below(5) == 0 {
                let wanted = [prop::CAN_REROLL_ONCE_PER_TURN, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD][r.below(2) as usize];
                let skill = match r.below(3) {
                    0 => Some(SkillId::Dodge),
                    _ => SkillId::ALL.iter().copied().find(|s| crate::props::skill_props(*s).has(wanted)),
                };
                if let Some(skill) = skill {
                    let mut skills = *pos.players[slot as usize].skills();
                    skills.insert(skill);
                    pos.players[slot as usize].set_skills(skills);
                    if r.below(3) == 0 {
                        pos.used[slot as usize].insert(skill);
                    }
                }
            }
            pos.players[slot as usize].stats[stat::AG] = 2 + r.below(4) as i8;
            // One in three a route (`plain_route`): the dodge is the first square's, the squares
            // after it stay in the path at the dialog.
            let mut squares = [step(&mut r, at); 4];
            let len = if r.below(3) == 0 { 2 + r.below(3) as usize } else { 1 };
            for k in 1..len {
                squares[k] = step(&mut r, squares[k - 1]);
            }
            let a = Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&squares[..len]).unwrap() };
            let at_select = r.below(2) == 0;
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let m0: Machine<Action> = Machine::at_decision(rest, cur);
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer {
                Err(why) => {
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                    route_prompts[1] += (why == Miss::PathLength && a.path.len() > 1) as u32;
                    if why == Miss::DodgeFailed {
                        // Every failed dodge whose dialog is raised without more ado is taken.
                        left[0] += 1;
                        let own = crate::reroll::unused_action_skill(&ctx0.pos, crate::reroll::action::DODGE).is_some();
                        let choice = crate::reroll::choice(&ctx0.pos, crate::reroll::action::DODGE, false);
                        left[1] += own as u32;
                        left[2] += (!own && choice == crate::reroll::Choice::None) as u32;
                        left[3] += (!own && choice == crate::reroll::Choice::Unknown) as u32;
                        // (The dialog of another action's move part is the machine's.)
                        let moving = ctx0.pos.acting.action == Some(PlayerAction::Move);
                        let asked = matches!(choice, crate::reroll::Choice::Asked(_));
                        left[4] += (!own && !moving && asked) as u32;
                        assert!(own || !moving || !asked, "case {i}: a dialog left to the machine");
                    }
                }
                Ok(h) => {
                    hits += 1;
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(
                        same_machine(&m, &gm),
                        "case {i}: machine\n fast {:?}\n want {:?}\n fast {:?}\n want {:?}",
                        m.current(),
                        gm.current(),
                        m.stack.entries(),
                        gm.stack.entries()
                    );
                    assert!(
                        same_position(&c.pos, &gc.pos),
                        "case {i}: position\n fast {:?} {:?} {:?} {:?}\n want {:?} {:?} {:?} {:?}",
                        c.pos.acting,
                        c.pos.target,
                        c.pos.turn,
                        c.pos.move_squares.as_slice(),
                        gc.pos.acting,
                        gc.pos.target,
                        gc.pos.turn,
                        gc.pos.move_squares.as_slice()
                    );
                    assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
                    let e = *m.current().unwrap();
                    if e.step != StepId::MoveDodge {
                        continue;
                    }
                    prompts[at_select as usize] += 1;
                    route_prompts[0] += !c.path.is_empty() as u32;
                    let roll = e.p[move_dodge::ROLL] as usize;
                    assert!((1..=5).contains(&roll), "case {i}: a failed {roll}");
                    by_roll[roll] += 1;
                    let draws = c.dice.main_calls() - ctx0.dice.main_calls();
                    assert!(draws == 1 || draws == 2, "case {i}: {draws} draws");
                    after_negatrait += (draws == 2) as u32;
                    carried += (c.pos.g.ball != ctx0.pos.g.ball) as u32;
                    let turn = &ctx0.pos.turn[!ctx0.pos.g.home_playing as usize];
                    mascot += (turn.rerolls == 0) as u32;
                    let (from, to) = (ctx0.pos.board.coord(slot), c.pos.board.coord(slot));
                    edge += (from.y == 0 || from.y == 14 || to.y == 0 || to.y == 14 || to.x == 0 || to.x == 25) as u32;
                    stood += (ctx0.pos.acting.flags & (ap::STANDING_UP | ap::WAS_PRONE) != 0) as u32;
                    // The answer to the dialog, by the machine on both.
                    let use_it = r.below(2) == 0;
                    answers[use_it as usize] += 1;
                    let b = Action::new(if use_it { act::USE_RE_ROLL } else { act::DECLINE_RE_ROLL }, 0, 0);
                    let got = m.apply_generic::<R>(&mut c, b, &mut fx);
                    let want = gm.apply_generic::<R>(&mut gc, b, &mut fx);
                    assert_eq!(got, want, "case {i}: the answer's halt");
                    assert!(same_machine(&m, &gm) && same_position(&c.pos, &gc.pos) && c.dice == gc.dice && c.path == gc.path, "case {i}: after the answer");
                }
            }
        }
        println!(
            "FASTPATH failed dodges positions={n} fast={hits} prompts [InitMoving, InitSelecting]={prompts:?} | by failed roll [-, 1..5] {by_roll:?}, after a \
             negatrait roll {after_negatrait}, ball carried {carried}, no team re-roll (mascot or a listed skill) {mascot}, at the pitch's edge {edge}, \
             of a mover who stood up {stood} | answers [declined, used] {answers:?} | failed dodges left to the machine {} (own dodge re-roll {}, \
             nothing to offer {}, a dialog the re-roll rules do not decide {}, the dialog of another action's move part {})",
            left[0], left[1], left[2], left[3], left[4]
        );
        assert_eq!(left[0], left[1] + left[2] + left[3] + left[4]);
        assert!(prompts.iter().all(|p| *p > 200), "{prompts:?}");
        assert!(by_roll[1..=3].iter().all(|k| *k > 50) && by_roll[4] > 10, "{by_roll:?}");
        assert!(after_negatrait > 5 && carried > 30 && mascot > 10 && edge > 30 && stood > 10, "{after_negatrait} {carried} {mascot} {edge} {stood}");
        assert!(answers.iter().all(|k| *k > 100), "{answers:?}");
        assert!(left[..4].iter().all(|k| *k > 50), "{left:?}");
        println!("FASTPATH failed dodges: routes [with a dialog by the fast path, left to the machine]: {route_prompts:?}");
        assert!(route_prompts[0] == 0 && route_prompts[1] > 30, "{route_prompts:?}");
    }

    /// The end of a blitzer's action after his block ([`plain_end`] with the action BLITZ):
    /// random movers made blitzers, with and without the block mark, a target selection (none,
    /// selected or not, committed or not, the selected player with and without his target
    /// marks), defenders left behind, stood-up blitzers, at both waits. Where the fast path
    /// answers, the machine leaves the same state; where it does not, nothing changed.
    #[test]
    fn the_end_of_a_blitzers_action_equals_the_machine() {
        use crate::pstate::BIT_SELECTED_BLITZ_TARGET;
        let w = waits();
        let mut r = Rng(0xB117_2E4D_0FAC_7104);
        let mut fx = Box::new(Fx::new());
        let (mut n, mut hits) = (0u32, 0u32);
        let mut blitz_moves = 0u32;
        let mut misses = [0u32; Miss::COUNT];
        // Answered ends: with a selection, a committed one, a selected player who lost a target
        // mark, a defender or last defender left behind, a blitzer who stood up, one who took
        // no square, one without the block mark, with the stalling mark reset.
        let (mut selections, mut committed, mut unmarked, mut defenders, mut stood, mut no_square, mut no_block, mut stalling) =
            (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
        for i in 0..120_000u32 {
            let mut pos = position(&mut r);
            let slot = pos.acting.slot;
            if slot == NO_SLOT {
                continue;
            }
            pos.acting.action = Some(match r.below(12) {
                0..=4 => PlayerAction::BlitzMove,
                5 => PlayerAction::Move,
                6 => PlayerAction::Block,
                _ => PlayerAction::Blitz,
            });
            if r.below(8) != 0 {
                pos.acting.flags |= ap::HAS_BLOCKED;
            }
            if r.below(30) == 0 {
                pos.acting.flags |= 1 << r.below(25);
            }
            let other = ((if is_home_slot(slot) { 32 } else { 0 }) + r.below(32)) as Slot;
            if pos.board.state(other).is_some() && r.below(2) == 0 {
                let st = pos.board.state(other).unwrap();
                pos.board.set_state(other, PState(st.0 | BIT_SELECTED_BLITZ_TARGET));
            }
            pos.target = match r.below(6) {
                0 => None,
                1 => Some(TargetSel::NEW),
                _ => Some(TargetSel {
                    status: [ts::SELECTED, ts::SELECTED, ts::STARTED, ts::FAILED][r.below(4) as usize],
                    selected: if r.below(8) == 0 { NO_SLOT } else { other },
                    committed: r.below(2) == 0,
                    old_state: if r.below(2) == 0 { Some(PState(STANDING | BIT_ACTIVE)) } else { None },
                    used_skills: SkillSet::EMPTY,
                }),
            };
            if r.below(2) == 0 {
                pos.g.defender = other;
            }
            if r.below(2) == 0 {
                pos.g.last_defender = other;
            }
            pos.folded_blitz_target = if r.below(10) == 0 { other } else { NO_SLOT };
            let a = Action::new(act::END_PLAYER_ACTION, 0, 0);
            let at_select = r.below(10) == 0;
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let m0: Machine<Action> = Machine::at_decision(rest, cur);
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer {
                Err(why) => {
                    misses[why as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Ok(h) => {
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(same_machine(&m, &gm), "case {i}: machine\n fast {:?}\n want {:?}", m.current(), gm.current());
                    assert!(
                        same_position(&c.pos, &gc.pos),
                        "case {i}: position\n fast {:?} {:?} {:?}\n want {:?} {:?} {:?}",
                        c.pos.acting,
                        c.pos.g,
                        c.pos.target,
                        gc.pos.acting,
                        gc.pos.g,
                        gc.pos.target
                    );
                    assert!(c.path == gc.path && c.dice == gc.dice && c.dice == ctx0.dice, "case {i}: path or dice");
                    assert!(!at_select && c.pos.acting == crate::state::Acting::NONE && c.pos.target.is_none(), "case {i}");
                    let p0 = &ctx0.pos;
                    if !matches!(p0.acting.action, Some(PlayerAction::Blitz | PlayerAction::BlitzMove)) {
                        assert!(p0.acting.action == Some(PlayerAction::Move) && p0.target.is_none(), "case {i}: an end that is no mover's and no blitzer's");
                        continue;
                    }
                    hits += 1;
                    blitz_moves += (p0.acting.action == Some(PlayerAction::BlitzMove)) as u32;
                    selections += p0.target.is_some() as u32;
                    committed += p0.target.is_some_and(|t| t.committed) as u32;
                    unmarked += p0.target.is_some_and(|t| t.selected != NO_SLOT && p0.board.state(t.selected) != c.pos.board.state(t.selected)) as u32;
                    defenders += (p0.g.defender != NO_SLOT || p0.g.last_defender != NO_SLOT) as u32;
                    stood += (p0.acting.flags & (ap::STANDING_UP | ap::WAS_PRONE) != 0) as u32;
                    no_square += (!p0.acting.flag(ap::TOOK_SQUARE)) as u32;
                    no_block += (!p0.acting.flag(ap::HAS_BLOCKED)) as u32;
                    stalling += (p0.g.stalling && !c.pos.g.stalling) as u32;
                }
            }
        }
        println!(
            "FASTPATH blitz ends positions={n} fast={hits} (BLITZ_MOVE {blitz_moves}) | with a target selection {selections} (committed {committed}, the selected player's marks \
             taken {unmarked}), defenders left behind {defenders}, stood up {stood}, no square taken {no_square}, no block mark {no_block}, stalling \
             mark reset {stalling}"
        );
        let mut ranked: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
        ranked.sort_by(|a, b| b.cmp(a));
        println!("FASTPATH blitz end misses by first failed test: {ranked:?} (index = Miss as usize)");
        assert!(hits > 5_000 && blitz_moves > 2_000, "{hits} {blitz_moves}");
        for (what, count) in [
            ("selections", selections),
            ("committed", committed),
            ("unmarked", unmarked),
            ("defenders", defenders),
            ("stood", stood),
            ("no_square", no_square),
            ("no_block", no_block),
        ] {
            assert!(count > 100, "{what}: {count}");
        }
        for why in [Miss::NotMoveAction, Miss::ActingFlags, Miss::Command, Miss::Touchdown, Miss::StallingMark, Miss::Negatrait, Miss::TurnMode] {
            assert!(misses[why as usize] > 5, "{why:?}: {}", misses[why as usize]);
        }
    }

    /// One block of a pair, by the machine, stage by stage: the declaration, the first die
    /// (a push), the push to the square straight behind, the follow-up choice.
    fn explore_chain(blitz: bool, variant: bool, follow: bool) -> Vec<Machine<Action>> {
        let w = waits();
        let (att, def): (Slot, Slot) = if variant { (3, 40) } else { (0, 32) };
        let at = if variant { Coord::new(9, 7) } else { Coord::new(5, 5) };
        let to = if variant { Coord::new(10, 8) } else { Coord::new(6, 5) };
        let behind = if variant { Coord::new(11, 9) } else { Coord::new(7, 5) };
        let old = PState(STANDING | BIT_ACTIVE | if variant { crate::pstate::BIT_USED_PRO } else { 0 });
        for seed in 0..200u64 {
            let mut pos = Position::blank();
            pos.board.set_coord(att, at);
            pos.board.set_coord(def, to);
            pos.board.set_state(def, old);
            pos.players[att as usize].stats = [6, 3, 3, 4, 9];
            pos.players[def as usize].stats = [6, 3, 3, 4, 9];
            let a = if blitz {
                pos.board.set_state(att, PState(MOVING | BIT_ACTIVE));
                pos.acting.slot = att;
                pos.acting.action = Some(PlayerAction::BlitzMove);
                pos.target = Some(TargetSel { status: ts::SELECTED, selected: def, ..TargetSel::NEW });
                pos.folded_blitz_target = def;
                Action::new(act::BLOCK, def as i16, 0)
            } else {
                pos.board.set_state(att, PState(STANDING | BIT_ACTIVE));
                Action::new(act::ACTIVATE_BLOCK, att as i16, def as i16)
            };
            let mut m: Machine<Action> = Machine::at_decision(w.select_rest, w.select_cur);
            let mut c = Ctx { pos, dice: SeededDice::new(seed), path: Path::EMPTY };
            let mut fx = Box::new(Fx::new());
            let mut out = Vec::new();
            assert_eq!(m.apply_generic::<R>(&mut c, a, &mut fx), Halt::Decision);
            out.push(m);
            let die = crate::steps::packed_die(m.current().unwrap().p[block_roll::BLOCK_ROLL], 0);
            if die != 3 && die != 4 {
                continue;
            }
            assert_eq!(m.apply_generic::<R>(&mut c, Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Halt::Decision);
            out.push(m);
            assert_eq!(m.apply_generic::<R>(&mut c, Action::new(act::PUSH_TO, behind.pack(), 0), &mut fx), Halt::Decision);
            out.push(m);
            assert_eq!(m.apply_generic::<R>(&mut c, Action::new(act::FOLLOWUP, follow as i16, 0), &mut fx), Halt::Decision);
            out.push(m);
            return out;
        }
        panic!("no push among the seeds");
    }

    /// A probe, not a check (run it with `--ignored --nocapture`): which entries of the block
    /// chain's stacks depend on the pair, stage by stage. For the canonical prompts of the
    /// block's tail, which are not written yet.
    #[test]
    #[ignore]
    fn explore_block_chain() {
        let w = waits();
        for blitz in [false, true] {
            for follow in [false, true] {
                let a = explore_chain(blitz, false, follow);
                let b = explore_chain(blitz, true, follow);
                for (stage, (ma, mb)) in a.iter().zip(&b).enumerate() {
                    let (ca, cb) = (ma.current().unwrap(), mb.current().unwrap());
                    println!("EXPLORE blitz={blitz} follow={follow} stage {stage}: waits at {:?} over {} entries; cur a {:?} {} {:?} b {:?} {} {:?}", ca.step, ma.stack.len(), ca.p, ca.phase, ca.flags, cb.p, cb.phase, cb.flags);
                    assert_eq!(ma.stack.len(), mb.stack.len());
                    for (i, (ea, eb)) in ma.stack.entries().iter().zip(mb.stack.entries()).enumerate() {
                        if ea != eb {
                            println!("EXPLORE   entry {i} {:?}: a {:?} ph {} fl {} | b {:?} ph {} fl {}", ea.step, ea.p, ea.phase, ea.flags, eb.p, eb.phase, eb.flags);
                        }
                    }
                    if stage == 3 {
                        let sel = ma.stack.entries() == w.select_rest.entries() && *ca == w.select_cur;
                        let mov = ma.stack.entries() == w.move_rest.entries() && *ca == w.move_cur;
                        println!("EXPLORE   end: the Select constant {sel}, the Move constant {mov}");
                    }
                }
            }
        }
    }

    /// A random position as a turn ends: players of both teams all over the pitch and in the
    /// boxes, in the states play leaves them in (and now and then any state), a ball that is
    /// held, loose or off the pitch, turn data, marks and scalars a turn change resets, and
    /// in random steps what the fast path leaves to the machine.
    fn turn_end_position(r: &mut Rng) -> Position {
        use crate::pstate::{BIT_USED_PRO, BLOCKED, FALLING, HIT_ON_GROUND, KNOCKED_OUT, RESERVE, STUNNED};
        let mut pos = Position::blank();
        pos.g.home_playing = r.below(2) == 0;
        let plain = r.below(4) != 0;
        for slot in 0..SLOTS as Slot {
            if r.below(3) == 0 {
                continue;
            }
            let boxed = r.below(10) == 0;
            let c = if boxed { Coord::new(crate::geom::RSV_HOME_X, r.below(12) as i8) } else { Coord::new(r.below(26) as i8, r.below(15) as i8) };
            // (Now and then two players on one square.)
            if !boxed && pos.board.player_at(c) != NO_SLOT && r.below(8) != 0 {
                continue;
            }
            pos.board.set_coord(slot, c);
            let base = if boxed {
                [RESERVE, KNOCKED_OUT][r.below(2) as usize]
            } else {
                match r.below(16) {
                    0 | 1 => PRONE,
                    2 | 3 => STUNNED,
                    4 => MOVING,
                    5 => BLOCKED,
                    6 => FALLING,
                    7 => HIT_ON_GROUND,
                    8 if !plain => r.below(20) as u32,
                    _ => STANDING,
                }
            };
            let mut bits = 0;
            if r.below(2) == 0 {
                bits |= BIT_ACTIVE;
            }
            if r.below(8) == 0 {
                bits |= BIT_USED_PRO;
            }
            if !plain && r.below(60) == 0 {
                bits |= [BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_STAB_TARGET][r.below(2) as usize];
            }
            pos.board.set_state(slot, PState(base | bits));
            let mut skills = SkillSet::EMPTY;
            if r.below(6) == 0 {
                skills.insert(SkillId::ALL[r.below(SkillId::COUNT as u64) as usize]);
            }
            if r.below(40) == 0 {
                skills.insert(SkillId::SecretWeapon);
            }
            if !plain && r.below(60) == 0 {
                skills.insert(SkillId::PickMeUp);
            }
            // The Baleful Hex as the fast core holds it: the overlay entry (m37 round 9: a table
            // player with hasToMissTurn is class a, `end_turn::refresh_players_for_turn_start`).
            let hexed = !plain && r.below(80) == 0;
            pos.players[slot as usize] = crate::state::PlayerData::new([1 + r.below(9) as i8, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
            if hexed {
                let _ = pos.g.overlay.add(slot, crate::state::ov::HEX, 0);
            }
            if !plain && r.below(120) == 0 {
                pos.players[slot as usize].wisdom_granted = true;
            }
            for skill in [SkillId::Dodge, SkillId::Pro, SkillId::SureFeet, SkillId::Leader, SkillId::RaidingParty] {
                if r.below(6) == 0 {
                    pos.used[slot as usize].insert(skill);
                }
            }
        }
        for t in 0..2 {
            pos.turn[t].turn_nr = if r.below(6) == 0 { 8 } else { r.below(8) as i16 };
            pos.turn[t].flags = r.below(1 << 13) as u16;
            pos.turn[t].acted = r.below(1 << 32) as u32;
            pos.turn[t].blitzing = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
            pos.turn[t].rerolls = r.below(4) as i8;
            pos.turn[t].cheering_fans_block_assist = r.below(3) as i8;
            if !plain && r.below(12) == 0 {
                pos.turn[t].inducements = 1 << r.below(7);
            }
        }
        pos.g.home_additional_assists = r.below(3) as i8;
        pos.g.away_additional_assists = r.below(3) as i8;
        pos.g.stalling = r.below(3) == 0;
        if r.below(2) == 0 {
            pos.g.options |= opt::ENABLE_STALLING_CHECK;
        }
        pos.g.half = 1 + r.below(2) as i8;
        pos.g.defender = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.last_defender = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.thrower = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.defender_action = if r.below(4) == 0 { Some(PlayerAction::Block) } else { None };
        pos.g.thrower_action = if r.below(4) == 0 { Some(PlayerAction::Pass) } else { None };
        pos.g.pass_coordinate = if r.below(4) == 0 { Coord::new(r.below(26) as i8, r.below(15) as i8) } else { Coord::NONE };
        pos.g.timeout_enforced = r.below(6) == 0;
        pos.g.concession_possible = r.below(2) == 0;
        pos.g.trap_doors = r.below(12) == 0;
        pos.g.secret_weapon_used = [if r.below(8) == 0 { 1 << r.below(32) } else { 0 }, 0];
        pos.g.last_turn_mode = [None, Some(TurnMode::Regular), Some(TurnMode::BetweenTurns), Some(TurnMode::Kickoff)][r.below(4) as usize];
        pos.g.turn_mode_null = r.below(30) == 0;
        if !plain && r.below(3) == 0 {
            pos.g.turn_mode = TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize];
        }
        if !plain && r.below(12) == 0 {
            pos.g.status = GameStatus::Finished;
        }
        if !plain && r.below(10) == 0 {
            pos.target = Some(crate::state::TargetSel::NEW);
        }
        // The ball: nowhere, held (often by the team that plays, now and then in an end
        // zone), loose on a square, moving.
        let holder = r.below(SLOTS as u64) as Slot;
        match r.below(6) {
            0 => {}
            1 => {
                pos.g.ball = Coord::new(r.below(26) as i8, r.below(15) as i8);
                pos.g.ball_in_play = r.below(4) != 0;
                pos.g.ball_moving = r.below(2) == 0;
            }
            _ => {
                let mut at = pos.board.coord(holder);
                if at.is_on_pitch() {
                    if r.below(10) == 0 {
                        at = Coord::new(if r.below(2) == 0 { 0 } else { FIELD_WIDTH - 1 }, at.y);
                        if pos.board.player_at(at) == NO_SLOT {
                            pos.board.set_coord(holder, at);
                        }
                    }
                    pos.g.ball = at;
                    pos.g.ball_in_play = r.below(10) != 0;
                    pos.g.ball_moving = r.below(10) == 0;
                }
            }
        }
        // Nobody acts, mostly; else an acting player, or nobody with fields left behind.
        match r.below(8) {
            0 => {
                pos.acting.slot = r.below(SLOTS as u64) as Slot;
                pos.acting.action = Some(PlayerAction::Move);
            }
            1 => {
                pos.acting.action = [None, Some(PlayerAction::Move), Some(PlayerAction::BlitzMove)][r.below(3) as usize];
                pos.acting.flags = r.below(1 << 25) as u32;
                pos.acting.current_move = r.below(9) as i16;
                pos.acting.strength = r.below(6) as i16;
                pos.acting.old_state = Some(PState(STANDING));
                pos.acting.used_skills.insert(SkillId::Dodge);
            }
            _ => {}
        }
        for _ in 0..r.below(4) {
            pos.move_squares.add(crate::state::MoveSq { c: Coord::new(r.below(26) as i8, r.below(15) as i8), dodge: r.below(7) as u8, gfi: r.below(4) as u8 });
        }
        // (m37) Only positions the entry admits (the class-c sites are asserted).
        crate::entry::strip_unfielded(&mut pos);
        pos
    }

    /// The end of a plain turn ([`plain_end_turn`]): wherever the fast path answers, the
    /// machine leaves the same halt, position, dice, path and machine; wherever it does not,
    /// nothing changed. Over random positions as a turn ends, at both waiting steps, with
    /// stacks that are and are not the bare sequence. Every reason of its own occurs, and so
    /// does every change the turn end makes.
    /// The action tail ([`action_tail`]): the EndPlayerAction sequence is started on random
    /// positions of an acting player (movers, blitzers before and after the block, blockers,
    /// other actions; block and effect marks, target selections, defenders left behind, a
    /// player who fell), in each of its eight ending shapes, now and then in a shape that does
    /// not end the action or with something under it. The machine alone and the machine that
    /// asks for tails must leave the same state; the tail's own answer is held to both.
    #[test]
    fn the_action_tail_equals_the_machine_on_random_positions() {
        use crate::pstate::{BIT_SELECTED_BLITZ_TARGET, STUNNED};
        let w = waits();
        let mut r = Rng(0xAC71_0E7A_11ED_0001);
        let mut fx = Box::new(Fx::new());
        let mut n = 0u32;
        // Per shape: ended at the Select decision, ended through the turn tail, moved on to
        // PickMeUp (the turn tail refused).
        let mut by_shape = [[0u32; 3]; END_SHAPES];
        // Tails taken per action [MOVE, BLITZ, BLITZ_MOVE, BLOCK]; with a target selection,
        // a defender left behind, a fallen acting player, the marks of a block or an effect.
        let mut by_action = [0u32; 4];
        let (mut selections, mut defenders, mut fallen, mut marks) = (0u32, 0u32, 0u32, 0u32);
        let (mut unhalted, mut not_run) = (0u32, 0u32);
        let mut misses = [0u32; Miss::COUNT];
        for i in 0..50_000u32 {
            let mut pos = position(&mut r);
            let slot = pos.acting.slot;
            if slot == NO_SLOT {
                continue;
            }
            pos.acting.action = Some(match r.below(9) {
                0 | 1 => PlayerAction::Move,
                2 | 3 => PlayerAction::BlitzMove,
                4 | 5 => PlayerAction::Block,
                6 => PlayerAction::Foul,
                _ => PlayerAction::Blitz,
            });
            if r.below(2) == 0 {
                pos.acting.flags |= ap::HAS_BLOCKED;
            }
            if r.below(4) == 0 {
                pos.acting.flags |= ap::HAS_TRIGGERED_EFFECT;
            }
            if r.below(30) == 0 {
                pos.acting.flags |= 1 << r.below(25);
            }
            if r.below(6) == 0 {
                if let Some(st) = pos.board.state(slot) {
                    pos.board.set_state(slot, st.change_base(if r.below(2) == 0 { PRONE } else { STUNNED }));
                }
            }
            let other = ((if is_home_slot(slot) { 32 } else { 0 }) + r.below(32)) as Slot;
            if pos.board.state(other).is_some() && r.below(2) == 0 {
                let st = pos.board.state(other).unwrap();
                pos.board.set_state(other, PState(st.0 | BIT_SELECTED_BLITZ_TARGET));
            }
            pos.target = match r.below(6) {
                0 | 1 => None,
                2 => Some(TargetSel::NEW),
                _ => Some(TargetSel {
                    status: [ts::SELECTED, ts::SELECTED, ts::STARTED, ts::FAILED][r.below(4) as usize],
                    selected: if r.below(8) == 0 { NO_SLOT } else { other },
                    committed: r.below(2) == 0,
                    old_state: if r.below(2) == 0 { Some(PState(STANDING | BIT_ACTIVE)) } else { None },
                    used_skills: SkillSet::EMPTY,
                }),
            };
            if r.below(2) == 0 {
                pos.g.defender = other;
            }
            if r.below(2) == 0 {
                pos.g.last_defender = other;
            }
            if r.below(10) == 0 {
                // A Pick-me-up player of the team not playing next to a prone team-mate:
                // PickMeUp has someone to ask for (`pick_me_up::eligible`), the turn end is the
                // machine's.
                let base = if pos.g.home_playing { TEAM_SLOTS } else { 0 };
                let picker = (base + r.below(TEAM_SLOTS as u64) as usize) as Slot;
                let mate = (base + (picker as usize - base + 1) % TEAM_SLOTS) as Slot;
                if picker != slot && mate != slot {
                    let c = Coord::new(1 + r.below(24) as i8, 1 + r.below(13) as i8);
                    pos.board.set_coord(picker, c);
                    pos.board.set_state(picker, PState(STANDING));
                    pos.board.set_coord(mate, Coord::new(c.x + 1, c.y));
                    pos.board.set_state(mate, PState(PRONE));
                    let mut skills = SkillSet::EMPTY;
                    skills.insert(SkillId::PickMeUp);
                    pos.players[picker as usize] = crate::state::PlayerData::new([1, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
                }
            }
            let shape = r.below(END_SHAPES as u64) as usize;
            let (mut cur, mut rest) = (w.end_cur, w.ends[shape]);
            if r.below(12) == 0 {
                // A sequence that does not end the action.
                (cur, rest) = waiting(|fx| {
                    seqs::end_player_action(
                        fx,
                        &seqs::EndPlayerActionParams {
                            feeding_allowed: shape & 1 != 0,
                            end_player_action: false,
                            end_turn: shape & 2 != 0,
                            check_forgo: shape & 4 != 0,
                        },
                    )
                });
            }
            let mut m0: Machine<Action> = Machine::new();
            m0.stack = rest;
            if r.below(15) == 0 {
                assert!(m0.stack.insert(0, Entry::new(StepId::EndTurn)));
            }
            m0.resume_at(cur);
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            n += 1;
            // The tail's own answer.
            let mut tm = m0;
            let mut tc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            let answer = tail_or_why(&mut tm, &mut tc, &cur);
            assert!(mark_holds(&tm), "case {i}: the mark");
            assert!(tc.dice == ctx0.dice, "case {i}: a tail rolled");
            // (The end of a drive or a half: see the test of the turn tail. Not run; no tail
            // may have gone to a decision. Nor is a refused position with an acting flag
            // outside the tail's own set run: with some of them, the fumblerooskie mark over a
            // moving ball for one, a step of the machine alone does not return on these
            // boards.)
            let odd_flags = ctx0.pos.acting.flags & !(MOVING_FLAGS | ap::HAS_BLOCKED | ap::HAS_TRIGGERED_EFFECT) != 0;
            if drive_ends(&ctx0.pos) || (odd_flags && answer.is_err()) {
                match answer {
                    Err(why) => misses[why as usize] += 1,
                    Ok(Tail::Moved) => {}
                    Ok(_) => panic!("case {i}: a tail to a decision at the end of a drive"),
                }
                not_run += 1;
                continue;
            }
            // The machine alone, and the machine that asks.
            let mut gm = m0;
            let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            let Some(want) = capped_run(&mut gm, &mut gc, &mut fx, false) else {
                assert!(!matches!(answer, Ok(Tail::Decision)), "case {i}: a tail to a decision where the machine does not halt");
                unhalted += 1;
                continue;
            };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            let got = capped_run(&mut m, &mut c, &mut fx, true).expect("the machine alone halts, the machine with tails does not");
            assert_eq!(got, want, "case {i}: halt");
            assert!(same_machine(&m, &gm), "case {i}: machine\n tail {:?}\n want {:?}", m.current(), gm.current());
            assert!(
                same_position(&c.pos, &gc.pos),
                "case {i}: position\n tail {:?} {:?} {:?}\n want {:?} {:?} {:?}",
                c.pos.acting,
                c.pos.g,
                c.pos.target,
                gc.pos.acting,
                gc.pos.g,
                gc.pos.target
            );
            assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
            assert!(mark_holds(&m), "case {i}: the mark of the run");
            let p0 = &ctx0.pos;
            match answer {
                Err(why) => {
                    misses[why as usize] += 1;
                    assert!(same_machine(&tm, &m0) && same_position(&tc.pos, &ctx0.pos) && tc.path == ctx0.path, "case {i}: changed and gave up");
                    continue;
                }
                Ok(Tail::No) => panic!("case {i}: an answer that is none"),
                Ok(Tail::Decision) => {
                    assert!(want == Halt::Decision && same_machine(&tm, &gm) && same_position(&tc.pos, &gc.pos), "case {i}: the tail's decision");
                    assert!(tm.current() == Some(&w.select_cur) && tm.stack.mark() == MARK_SELECT && tc.pos.acting == crate::state::Acting::NONE, "case {i}");
                    by_shape[shape][(shape & 2 != 0) as usize] += 1;
                    assert_eq!(tc.pos.g.home_playing != p0.g.home_playing, shape & 2 != 0, "case {i}: whose turn");
                }
                Ok(Tail::Moved) => {
                    assert!(shape & 2 != 0 && tm.current() == Some(&w.pick_me_up) && !tm.is_waiting(), "case {i}: moved on");
                    assert!(tc.pos.acting == crate::state::Acting::NONE && tc.pos.g.home_playing == p0.g.home_playing, "case {i}");
                    by_shape[shape][2] += 1;
                }
            }
            by_action[match p0.acting.action {
                Some(PlayerAction::Move) => 0,
                Some(PlayerAction::Blitz) => 1,
                Some(PlayerAction::BlitzMove) => 2,
                Some(PlayerAction::Block) => 3,
                other => panic!("case {i}: a tail for {other:?}"),
            }] += 1;
            selections += p0.target.is_some() as u32;
            defenders += (p0.g.defender != NO_SLOT || p0.g.last_defender != NO_SLOT) as u32;
            fallen += p0.board.state(slot).is_some_and(|s| s.is_prone_or_stunned()) as u32;
            marks += (p0.acting.flags & (ap::HAS_BLOCKED | ap::HAS_TRIGGERED_EFFECT) != 0) as u32;
        }
        println!(
            "FASTPATH action tails runs={n} per shape [to Select, through the turn tail, moved on to PickMeUp]={by_shape:?} | per action [MOVE, BLITZ, \
             BLITZ_MOVE, BLOCK]={by_action:?}, with a target selection {selections}, defenders left behind {defenders}, a fallen player {fallen}, \
             block or effect marks {marks} | not judged: the machine alone did not halt within {STEP_BUDGET} steps {unhalted}; not run (end of a drive, odd flags) {not_run}"
        );
        let mut ranked: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
        ranked.sort_by(|a, b| b.cmp(a));
        println!("FASTPATH action tail misses by first failed test: {ranked:?} (index = Miss as usize)");
        for (shape, k) in by_shape.iter().enumerate() {
            if shape & 2 == 0 {
                assert!(k[0] > 300, "shape {shape}: {k:?}");
            } else {
                assert!(k[1] > 50 && k[2] > 50, "shape {shape}: {k:?}");
            }
        }
        assert!(by_action.iter().all(|k| *k > 300), "{by_action:?}");
        assert!(selections > 300 && defenders > 300 && fallen > 100 && marks > 300, "{selections} {defenders} {fallen} {marks}");
        for why in [Miss::NotMoveAction, Miss::ActingFlags, Miss::Stack, Miss::Touchdown, Miss::StallingMark, Miss::Negatrait, Miss::TurnMode] {
            assert!(misses[why as usize] > 5, "{why:?}: {}", misses[why as usize]);
        }
    }

    /// The turn tail ([`tail_or_why`]): an EndFeeding that ends the turn is run on random
    /// turn-end positions (now and then with a player still acting, a stalling mark, a
    /// defender, something else on the stack), by the machine alone and by the machine that
    /// asks for tails. Both must leave the same state; the tail must be taken, with and
    /// without CHECK_FORGO, for both teams.
    #[test]
    fn the_turn_tail_equals_the_machine_on_random_positions() {
        use crate::steps::end_feeding::{CHECK_FORGO, END_TURN};
        let w = waits();
        let mut r = Rng(0x7A11_0F7E_E2D0_F7A1);
        let mut fx = Box::new(Fx::new());
        let n = 60_000u32;
        // Tails taken by [team that played][CHECK_FORGO]; with a player who was acting; runs
        // that ended elsewhere (a decision, an unported step, the end of the stack).
        let mut taken = [[0u32; 2]; 2];
        let (mut was_acting, mut other, mut deeper, mut staller_skipped) = (0u32, 0u32, 0u32, 0u32);
        let (mut touchdowns, mut unhalted) = (0u32, 0u32);
        for i in 0..n {
            let mut pos = turn_end_position(&mut r);
            if r.below(3) == 0 {
                // A player of the playing team still acting (a turnover in his action).
                let base = if pos.g.home_playing { 0 } else { TEAM_SLOTS };
                let slot = (base + r.below(TEAM_SLOTS as u64) as usize) as Slot;
                if let Some(st) = pos.board.state(slot) {
                    if r.below(2) == 0 {
                        pos.board.set_state(slot, st.change_base([MOVING, PRONE, STANDING][r.below(3) as usize]));
                    }
                    pos.acting = crate::state::Acting::NONE;
                    pos.acting.slot = slot;
                    pos.acting.action = Some([PlayerAction::Move, PlayerAction::Blitz, PlayerAction::Block][r.below(3) as usize]);
                    pos.acting.flags = [0, ap::ACTED, ap::ACTED | ap::HAS_MOVED, ap::STANDING_UP | ap::WAS_PRONE][r.below(4) as usize];
                    pos.acting.old_state = Some(st);
                }
            }
            if r.below(12) == 0 {
                pos.g.defender = r.below(SLOTS as u64) as Slot;
            }
            let forgo = r.below(2) == 0;
            let mut e = Entry::new(StepId::EndFeeding);
            e.p[END_TURN] = 1;
            e.p[CHECK_FORGO] = forgo as i16;
            let mut m0: Machine<Action> = Machine::new();
            let below = r.below(20) == 0;
            if below {
                assert!(m0.stack.push(Entry::new(StepId::EndTurn)));
            }
            m0.resume_at(e);
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut gm = m0;
            let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            // (The end of a drive or a half on a random board: a step of the machine alone
            // does not always return there (no game has such a board), so a ball held in an
            // end zone and a turn that ends the half are not run. The tail refuses both, which
            // the test of the plain turn end counts.)
            if drive_ends(&ctx0.pos) {
                touchdowns += 1;
                continue;
            }
            let Some(want) = capped_run(&mut gm, &mut gc, &mut fx, false) else {
                unhalted += 1;
                continue;
            };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            let got = capped_run(&mut m, &mut c, &mut fx, true).expect("the machine alone halts, the machine with tails does not");
            assert_eq!(got, want, "case {i}: halt");
            assert!(same_machine(&m, &gm), "case {i}: machine\n tail {:?}\n want {:?}", m.current(), gm.current());
            assert!(
                same_position(&c.pos, &gc.pos),
                "case {i}: position\n tail {:?} {:?} {:?}\n want {:?} {:?} {:?}",
                c.pos.acting,
                c.pos.g,
                c.pos.turn,
                gc.pos.acting,
                gc.pos.g,
                gc.pos.turn
            );
            assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
            assert!(mark_holds(&m), "case {i}: the mark");
            if m.stack.mark() == MARK_SELECT {
                assert!(got == Halt::Decision && m.current() == Some(&w.select_cur) && !below, "case {i}");
                assert!(ctx0.pos.g.turn_mode == TurnMode::Regular && c.pos.g.home_playing != ctx0.pos.g.home_playing, "case {i}");
                taken[ctx0.pos.g.home_playing as usize][forgo as usize] += 1;
                was_acting += (ctx0.pos.acting.slot != NO_SLOT) as u32;
                // Without CHECK_FORGO the staller test is not asked: a turn it would have
                // handed back.
                let mut after = ctx0.pos;
                after.acting = crate::state::Acting::NONE;
                staller_skipped += (!forgo && no_forgone_staller(&after).is_err()) as u32;
            } else {
                other += 1;
                deeper += below as u32;
            }
        }
        println!(
            "FASTPATH turn tails runs={n} taken [away, home] x [no CHECK_FORGO, CHECK_FORGO]={taken:?}, of a player who was acting {was_acting}, \
             without the staller test where it would have refused {staller_skipped} | left to the machine {other} (something under the windows {deeper}) | not run: a ball held in an end zone {touchdowns}; not judged: no halt within {STEP_BUDGET} steps {unhalted}"
        );
        assert!(taken.iter().flatten().all(|k| *k > 1_000), "{taken:?}");
        assert!(was_acting > 1_000 && deeper > 1_000, "{was_acting} {deeper}");
    }

    #[test]
    fn the_end_of_a_plain_turn_equals_the_machine_on_random_positions() {
        use crate::pstate::STUNNED;
        let w = waits();
        // The Select sequence a turn starts with is the constant one, waiting step and all.
        assert!(w.turn_start_is_select);
        let mut r = Rng(0x51A7_E0FF_1CE5_EED5);
        let mut fx = Box::new(Fx::new());
        let (mut n, mut hits) = (0u32, 0u32);
        let mut misses = [0u32; Miss::COUNT];
        // What the answered turn ends did: stunned players turned, busy players stood up,
        // used-Pro marks cleared, per-turn skills freed, secret weapons marked, a carrier of
        // the team that played judged for stalling (not stalling), assists reset, moves
        // squares cleared, a marked stack on the way in.
        let (mut turned, mut stood, mut pro, mut freed, mut weapons, mut carriers, mut assists, mut squares, mut by_mark) =
            (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
        let mut junk_acting = 0u32;
        for i in 0..60_000u32 {
            let pos = turn_end_position(&mut r);
            let a = Action::new(act::END_TURN, 0, 0);
            let at_select = r.below(10) != 0;
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let mut m0: Machine<Action> = Machine::at_decision(rest, cur);
            match r.below(14) {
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
                3..=6 => {
                    let mut bare = Stack::new();
                    for e in rest.entries() {
                        assert!(bare.push(*e));
                    }
                    m0 = Machine::at_decision(bare, cur);
                }
                _ => {}
            }
            assert!(mark_holds(&m0));
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer {
                Err(why) => {
                    misses[why as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Ok(h) => {
                    hits += 1;
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(same_machine(&m, &gm), "case {i}: machine\n fast {:?}\n want {:?}", m.current(), gm.current());
                    assert!(same_position(&c.pos, &gc.pos), "case {i}: position\n fast {:?} {:?} {:?}\n want {:?} {:?} {:?}", c.pos.acting, c.pos.g, c.pos.turn, gc.pos.acting, gc.pos.g, gc.pos.turn);
                    assert!(c.path == gc.path && c.dice == gc.dice && c.dice == ctx0.dice, "case {i}: path or dice");
                    assert_eq!(h, Halt::Decision, "case {i}");
                    assert!(at_select && c.pos.g.home_playing != ctx0.pos.g.home_playing && c.pos.acting == crate::state::Acting::NONE, "case {i}");
                    assert!(m.stack.mark() == MARK_SELECT && m.current() == Some(&w.select_cur), "case {i}");
                    by_mark += (m0.stack.mark() != 0) as u32;
                    junk_acting += (ctx0.pos.acting != crate::state::Acting::NONE) as u32;
                    let (p0, p1) = (&ctx0.pos, &c.pos);
                    for s in 0..SLOTS as Slot {
                        let (Some(s0), Some(s1)) = (p0.board.state(s), p1.board.state(s)) else { continue };
                        turned += (s0.base() == STUNNED && s1.base() == PRONE) as u32;
                        stood += (s0.base() != STANDING && s1.base() == STANDING) as u32;
                        pro += (s0.has_used_pro() && !s1.has_used_pro()) as u32;
                        freed += (p0.used[s as usize] != p1.used[s as usize]) as u32;
                    }
                    weapons += (p0.g.secret_weapon_used != p1.g.secret_weapon_used) as u32;
                    let team = if p0.g.home_playing { 0 } else { TEAM_SLOTS };
                    carriers += (p0.g.options & opt::ENABLE_STALLING_CHECK != 0
                        && (team..team + TEAM_SLOTS).any(|s| has_ball(p0, s as Slot) && p0.board.state(s as Slot).is_some_and(|ps| ps.is_active())))
                        as u32;
                    assists += ((p0.g.home_additional_assists, p0.g.away_additional_assists) != (p1.g.home_additional_assists, p1.g.away_additional_assists)) as u32;
                    squares += (!p0.move_squares.as_slice().is_empty() && p1.move_squares.as_slice().is_empty()) as u32;
                }
            }
        }
        println!(
            "FASTPATH turn ends positions={n} fast={hits} ({:.1}%) | stunned turned {turned}, stood up {stood}, used-Pro cleared {pro}, per-turn skills \
             freed {freed}, secret weapons marked {weapons}, carriers judged not stalling {carriers}, assists reset {assists}, move squares cleared \
             {squares}, marked stacks {by_mark}, nobody acting with fields left behind {junk_acting}",
            100.0 * hits as f64 / n as f64
        );
        let mut ranked: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
        ranked.sort_by(|a, b| b.cmp(a));
        println!("FASTPATH turn end misses by first failed test: {ranked:?} (index = Miss as usize)");
        assert!(hits > 10_000, "{hits}");
        for (what, count) in [
            ("turned", turned),
            ("stood", stood),
            ("pro", pro),
            ("freed", freed),
            ("weapons", weapons),
            ("carriers", carriers),
            ("assists", assists),
            ("squares", squares),
            ("by_mark", by_mark),
            ("junk_acting", junk_acting),
        ] {
            assert!(count > 200, "{what}: {count}");
        }
        for why in [
            Miss::Command,
            Miss::Stack,
            Miss::WaitingStep,
            Miss::ActingPlayer,
            Miss::TargetSelection,
            Miss::TurnMode,
            Miss::GameFinished,
            Miss::Touchdown,
            Miss::NewHalf,
            Miss::Inducement,
            Miss::TurnEndPlayer,
            Miss::BlockTargets,
            Miss::Staller,
        ] {
            assert!(misses[why as usize] > 20, "{why:?}: {}", misses[why as usize]);
        }
    }

    /// A random position for the two block declarations: players of both teams packed into a
    /// small box (at a corner, an edge or the middle of the pitch), mostly standing and active,
    /// with random state marks, strengths and skills (any skill of the game, and often the ones
    /// the block roll counts), a ball that is held, loose or absent, and in random steps what
    /// the paths leave to the machine. `blitz`: a blitzer on the second pass with his target.
    /// The command names an attacker of the playing team and mostly an opponent next to him.
    fn block_position(r: &mut Rng, blitz: bool) -> (Position, Action) {
        use crate::pstate::{BIT_CHOMPED, BIT_CONFUSED, BIT_EYE_GOUGED, BIT_HYPNOTIZED, BIT_ROOTED, BIT_SELECTED_BLITZ_TARGET, BIT_USED_PRO, STUNNED};
        let mut pos = Position::blank();
        pos.g.home_playing = r.below(2) == 0;
        let (ox, oy) = ([0, 3, 18][r.below(3) as usize], [0, 4, 9][r.below(3) as usize]);
        let counted: [SkillId; 4] = [SkillId::Guard, SkillId::Horns, SkillId::Defensive, SkillId::Block];
        for slot in 0..SLOTS as Slot {
            if r.below(5) >= 2 {
                continue;
            }
            let c = Coord::new(ox + r.below(8) as i8, oy + r.below(6) as i8);
            if pos.board.player_at(c) != NO_SLOT {
                continue;
            }
            pos.board.set_coord(slot, c);
            let base = match r.below(14) {
                0 => PRONE,
                1 => STUNNED,
                2 => MOVING,
                3 => BLOCKED,
                _ => STANDING,
            };
            let mut bits = if r.below(10) != 0 { BIT_ACTIVE } else { 0 };
            for bit in [BIT_CONFUSED, BIT_HYPNOTIZED, BIT_USED_PRO, BIT_ROOTED, BIT_EYE_GOUGED, BIT_SELECTED_BLITZ_TARGET, BIT_CHOMPED] {
                if r.below(20) == 0 {
                    bits |= bit;
                }
            }
            pos.board.set_state(slot, PState(base | bits));
            let mut skills = SkillSet::EMPTY;
            if r.below(6) == 0 {
                skills.insert(SkillId::ALL[r.below(SkillId::COUNT as u64) as usize]);
            }
            if r.below(6) == 0 {
                skills.insert(counted[r.below(4) as usize]);
            }
            pos.players[slot as usize] =
                crate::state::PlayerData::new([1 + r.below(8) as i8, 1 + r.below(6) as i8, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
            for skill in [SkillId::Horns, SkillId::Dauntless, SkillId::Pro] {
                if r.below(12) == 0 {
                    pos.used[slot as usize].insert(skill);
                }
            }
        }
        // Now and then players in the reserve box next to column 0, in a state with tackle
        // zones: the walk over every slot counts them as assists, the rings of `assists` do not
        // see them (`block_dice` leaves the first two columns to the walk).
        if r.below(3) == 0 {
            for _ in 0..3 {
                let slot = r.below(SLOTS as u64) as Slot;
                if pos.board.coord(slot) == Coord::NONE {
                    pos.board.set_coord(slot, Coord::new(crate::geom::RSV_HOME_X, oy + r.below(6) as i8));
                    pos.board.set_state(slot, PState(STANDING | BIT_ACTIVE));
                }
            }
        }
        // The ball: held or loose on a player's square, or elsewhere.
        let holder = r.below(SLOTS as u64) as Slot;
        if r.below(2) == 0 && pos.board.coord(holder).is_on_pitch() {
            pos.g.ball = pos.board.coord(holder);
            pos.g.ball_in_play = r.below(8) != 0;
            pos.g.ball_moving = r.below(5) == 0;
        }
        if r.below(3) == 0 {
            pos.g.options |= opt::ENABLE_STALLING_CHECK;
            pos.g.stalling = r.below(4) == 0;
        }
        if r.below(4) == 0 {
            pos.g.home_additional_assists = r.below(3) as i8;
            pos.g.away_additional_assists = r.below(3) as i8;
        }
        pos.g.concession_possible = r.below(2) == 0;
        pos.g.defender = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.last_defender = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.timeout_enforced = r.below(40) == 0;
        if r.below(40) == 0 {
            pos.g.status = GameStatus::Finished;
        }
        if r.below(30) == 0 {
            pos.g.turn_mode = TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize];
        }
        for t in 0..2 {
            pos.turn[t].flags = r.below(1 << 13) as u16;
            if r.below(4) != 0 {
                pos.turn[t].set_flag(td::BLITZ_USED, false);
            }
        }
        // The attacker: a player of the playing team on the pitch (mostly), and an opponent
        // next to him (mostly).
        let team = if pos.g.home_playing { 0 } else { TEAM_SLOTS as u64 };
        let mut slot = (team + r.below(TEAM_SLOTS as u64)) as Slot;
        let mut tries = 40;
        while tries > 0 && !(pos.board.coord(slot).is_on_pitch() && pos.board.state(slot).is_some_and(|s| s.is_active())) {
            slot = (team + r.below(TEAM_SLOTS as u64)) as Slot;
            tries -= 1;
        }
        if r.below(20) == 0 {
            slot = r.below(SLOTS as u64) as Slot;
        }
        let at = pos.board.coord(slot);
        let mut defender = r.below(SLOTS as u64) as i16;
        if at.is_on_pitch() && r.below(12) != 0 {
            let first = r.below(8) as usize;
            for k in 0..8 {
                let c = at.neighbours()[(first + k) % 8];
                if !c.is_on_pitch() {
                    continue;
                }
                let s = pos.board.player_at(c);
                if s != NO_SLOT && is_home_slot(s) != is_home_slot(slot) {
                    defender = s as i16;
                    break;
                }
            }
        }
        if r.below(40) == 0 {
            defender = r.below(90) as i16 - 10;
        }
        if !blitz {
            // Now and then a ball carrier among opponents without tackle zones: the stalling
            // check of the declaration can mark him.
            if r.below(8) == 0 && at.is_on_pitch() {
                for o in 0..SLOTS as Slot {
                    if is_home_slot(o) != is_home_slot(slot) {
                        if let Some(st) = pos.board.state(o) {
                            pos.board.set_state(o, st.change_confused(true));
                        }
                    }
                }
                pos.g.ball = at;
                pos.g.ball_in_play = true;
                pos.g.ball_moving = false;
                pos.g.options |= opt::ENABLE_STALLING_CHECK;
                pos.g.stalling = false;
            }
            match r.below(30) {
                0 => {
                    pos.acting.slot = r.below(SLOTS as u64) as Slot;
                    pos.acting.action = Some(PlayerAction::Move);
                }
                1 => pos.target = Some(TargetSel::NEW),
                // Nobody acting with fields left behind.
                2 | 3 => {
                    pos.acting.flags = r.below(1 << 25) as u32;
                    pos.acting.current_move = r.below(9) as i16;
                    pos.acting.strength = r.below(6) as i16;
                    pos.acting.old_state = Some(PState(PRONE));
                    pos.acting.used_skills.insert(SkillId::Horns);
                }
                _ => {}
            }
            let a = if r.below(40) == 0 { r.below(90) as i16 - 10 } else { slot as i16 };
            crate::entry::strip_unfielded(&mut pos);
            return (pos, Action::new(act::ACTIVATE_BLOCK, a, defender));
        }
        // The blitzer of a second pass: BLITZ_MOVE, moving, some squares on the counter (around
        // the movement), plain flags, the target selected and folded.
        pos.acting.slot = slot;
        pos.acting.action = Some(if r.below(20) == 0 { [PlayerAction::Move, PlayerAction::Blitz, PlayerAction::Block][r.below(3) as usize] } else { PlayerAction::BlitzMove });
        if let Some(st) = pos.board.state(slot) {
            if r.below(10) != 0 {
                pos.board.set_state(slot, st.change_base(MOVING));
            }
        }
        let ma = pos.players[slot as usize].stats[stat::MA].max(0) as u64;
        pos.acting.current_move = if r.below(3) == 0 { ma as i16 - 1 + r.below(3) as i16 - 1 } else { r.below(ma + 2) as i16 };
        pos.acting.strength = r.below(6) as i16;
        pos.acting.old_state = if r.below(6) == 0 { None } else { Some(PState(STANDING | BIT_ACTIVE)) };
        for flag in [ap::GOES_FOR_IT, ap::TOOK_SQUARE, ap::HAS_MOVED, ap::DODGING, ap::BLOOD_LUST_DISCARDS_MOVE_STACK] {
            if r.below(3) == 0 {
                pos.acting.flags |= flag;
            }
        }
        if r.below(12) == 0 {
            pos.acting.flags |= 1 << r.below(25);
        }
        // A blitzer who stood up (with and without a move made since).
        if r.below(4) == 0 {
            pos.acting.flags |= [ap::STANDING_UP | ap::WAS_PRONE, ap::STANDING_UP, ap::WAS_PRONE][r.below(3) as usize];
            if r.below(4) != 0 {
                pos.acting.flags |= ap::HAS_MOVED;
            }
            if r.below(3) == 0 {
                pos.acting.old_state = Some(PState(PRONE | BIT_ACTIVE));
            }
        }
        if r.below(10) == 0 {
            pos.acting.used_skills.insert([SkillId::Horns, SkillId::Dodge, SkillId::Dauntless][r.below(3) as usize]);
        }
        let selected = match r.below(12) {
            0 => NO_SLOT,
            1 => r.below(SLOTS as u64) as Slot,
            _ if defender >= 0 && defender < SLOTS as i16 => defender as Slot,
            _ => NO_SLOT,
        };
        let mut t = TargetSel { status: ts::SELECTED, selected, committed: r.below(3) == 0, ..TargetSel::NEW };
        if r.below(4) == 0 {
            t.old_state = Some(PState(STANDING | BIT_ACTIVE));
        }
        if r.below(30) == 0 {
            t.used_skills.insert(SkillId::Horns);
        }
        if r.below(30) == 0 {
            t.status = [ts::STARTED, ts::SKIPPED, ts::CANCELED, ts::FAILED][r.below(4) as usize];
        }
        pos.target = if r.below(30) == 0 { None } else { Some(t) };
        pos.folded_blitz_target = match r.below(8) {
            0 => NO_SLOT,
            1 => r.below(SLOTS as u64) as Slot,
            _ => selected,
        };
        if r.below(30) == 0 {
            defender = slot as i16;
        }
        // (m37) Only positions the entry admits (the class-c sites are asserted).
        crate::entry::strip_unfielded(&mut pos);
        (pos, Action::new(act::BLOCK, defender, 0))
    }

    /// The two block declarations ([`plain_block`], [`plain_blitz_block`]): wherever a fast path
    /// answers, the machine leaves the same halt, position, dice, path and machine (the block
    /// roll's wait with the defender's state and square delivered to the stack); wherever it
    /// does not, nothing changed. Every number of dice occurs on both paths, and so do the
    /// boundaries of the predicates.
    #[test]
    fn the_block_declarations_equal_the_machine_on_random_positions() {
        let w = waits();
        assert!(
            w.block.ok && w.blitz.ok,
            "the canonical block rolls: {} {:?} {} {} | {} {:?} {} {}",
            w.block.ok,
            w.block.cur,
            w.block.n_old_state,
            w.block.n_position,
            w.blitz.ok,
            w.blitz.cur,
            w.blitz.n_old_state,
            w.blitz.n_position
        );
        println!(
            "FASTPATH block prompts: declared BLOCK {} entries under BlockRoll ({} take the defender's state, {} his square), blitz {} entries ({}, {})",
            w.block.rest.len(),
            w.block.n_old_state,
            w.block.n_position,
            w.blitz.rest.len(),
            w.blitz.n_old_state,
            w.blitz.n_position
        );
        assert!(w.block.n_old_state > 0 && w.block.n_position > 0 && w.blitz.n_old_state > 0 && w.blitz.n_position > 0);
        let mut r = Rng(0xB10C_4B10_C4B1_0C4B);
        let mut fx = Box::new(Fx::new());
        let mut n = [0u32; 2];
        let mut hits = [0u32; 2];
        let mut misses = [[0u32; Miss::COUNT]; 2];
        // By path: the number of dice (-3, -2, 1, 2, 3).
        let mut dice = [[0u32; 7]; 2];
        // Defender states that differ from the canonical one (marks, a moving base); defenders
        // that are not the canonical square's neighbour direction; first blocks that started
        // the turn; declarations that marked a staller; blitzes that count the square as the
        // last of the movement (the rush mark), with Horns marked, whose defender is not the
        // selected player, that used up the blitz of the turn.
        let (mut odd_states, mut started, mut stallers, mut last_square, mut horns, mut other_target, mut blitz_used) =
            (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
        let mut assisted = 0u32;
        let mut corner = 0u32;
        // Blitzers that stood up this activation: with the flag still set, and prone before.
        let mut stood_up = [0u32; 2];
        for i in 0..160_000u32 {
            let blitz = r.below(2) == 0;
            let (pos, a) = block_position(&mut r, blitz);
            let at_select = r.below(12) != 0;
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let mut m0: Machine<Action> = Machine::at_decision(rest, cur);
            match r.below(16) {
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
                3..=8 => {
                    let mut bare = Stack::new();
                    for e in rest.entries() {
                        assert!(bare.push(*e));
                    }
                    m0 = Machine::at_decision(bare, cur);
                }
                _ => {}
            }
            assert!(mark_holds(&m0));
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            let k = blitz as usize;
            n[k] += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer {
                Err(why) => {
                    misses[k][why as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up ({why:?})");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Ok(h) => {
                    hits[k] += 1;
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(
                        same_machine(&m, &gm),
                        "case {i}: machine\n fast {:?}\n want {:?}\n fast {:?}\n want {:?}",
                        m.current(),
                        gm.current(),
                        m.stack.entries(),
                        gm.stack.entries()
                    );
                    assert!(
                        same_position(&c.pos, &gc.pos),
                        "case {i}: position\n fast {:?} {:?} {:?}\n want {:?} {:?} {:?}",
                        c.pos.acting,
                        c.pos.g,
                        c.pos.turn,
                        gc.pos.acting,
                        gc.pos.g,
                        gc.pos.turn
                    );
                    assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
                    assert_eq!(h, Halt::Decision, "case {i}");
                    let e = *m.current().unwrap();
                    assert_eq!(e.step, StepId::BlockRoll, "case {i}");
                    let nr = e.p[block_roll::NR_OF_DICE] as i32;
                    assert!(matches!(nr, -3 | -2 | 1 | 2 | 3), "case {i}: {nr} dice");
                    assert_eq!(c.dice.main_calls() - ctx0.dice.main_calls(), nr.unsigned_abs() as u64, "case {i}: the draws");
                    dice[k][(nr + 3) as usize] += 1;
                    let (p0, p1) = (&ctx0.pos, &c.pos);
                    let (slot, defender) = (p1.acting.slot, p1.g.defender);
                    let old = p0.board.state(defender).unwrap();
                    odd_states += (old != PState(STANDING | BIT_ACTIVE)) as u32;
                    let to = p0.board.coord(defender);
                    corner += (to.pack() == 0) as u32;
                    started += (!p0.turn[!p0.g.home_playing as usize].flag(td::TURN_STARTED)) as u32;
                    stallers += (p1.g.stalling && !p0.g.stalling) as u32;
                    assisted += (nr != block_roll::block_dice_count(
                        p1.players[slot as usize].stats[stat::ST] as i32,
                        p1.players[defender as usize].stats[stat::ST] as i32,
                    )) as u32;
                    if blitz {
                        last_square += p1.acting.flag(ap::GOES_FOR_IT) as u32;
                        horns += (p1.acting.used_skills.has(SkillId::Horns) && !p0.acting.used_skills.has(SkillId::Horns)) as u32;
                        other_target += (p0.target.unwrap().selected != defender) as u32;
                        blitz_used += (!p0.turn[!p0.g.home_playing as usize].flag(td::BLITZ_USED)) as u32;
                        stood_up[0] += p0.acting.flag(ap::STANDING_UP) as u32;
                        stood_up[1] += (p0.acting.flag(ap::WAS_PRONE) && p0.acting.old_state.is_some_and(|s| s.base() == PRONE)) as u32;
                        assert!(p1.acting.action == Some(PlayerAction::Blitz) && p1.folded_blitz_target == NO_SLOT, "case {i}");
                    } else {
                        assert!(p1.acting.action == Some(PlayerAction::Block) && p0.acting.slot == NO_SLOT, "case {i}");
                    }
                    assert!(at_select && p1.acting.flag(ap::HAS_BLOCKED) && p1.board.state(defender).unwrap().base() == BLOCKED, "case {i}");
                }
            }
        }
        println!(
            "FASTPATH blocks positions={n:?} [declared BLOCK, blitz] fast={hits:?} | dice [-3, -2, -, -, 1, 2, 3] {dice:?} | defender states other than \
             standing and active {odd_states}, defenders on square (0, 0) {corner}, dice counts that differ from the bare strengths {assisted}, turns \
             started {started}, stallers marked {stallers} | blitz: last square of the movement {last_square}, Horns marked {horns}, defender not \
             the selected player {other_target}, blitz of the turn used up {blitz_used}"
        );
        for k in 0..2 {
            let mut ranked: Vec<(u32, usize)> = misses[k].iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
            ranked.sort_by(|a, b| b.cmp(a));
            println!("FASTPATH blocks misses of path {k} by first failed test: {ranked:?} (index = Miss as usize)");
        }
        assert!(hits.iter().all(|h| *h > 8_000), "{hits:?}");
        for row in dice {
            for at in [0, 1, 4, 5, 6] {
                assert!(row[at] > 100, "{dice:?}");
            }
        }
        for (what, count) in [
            ("odd_states", odd_states),
            ("assisted", assisted),
            ("started", started),
            ("last_square", last_square),
            ("horns", horns),
            ("other_target", other_target),
            ("blitz_used", blitz_used),
        ] {
            assert!(count > 100, "{what}: {count}");
        }
        assert!(stallers > 10, "{stallers}");
        // A blitzer who stood up is never answered here.
        assert_eq!(stood_up[0], 0);
        let _ = stood_up[1];
        // Every reason of the two paths occurs.
        for (k, why) in [
            (0, Miss::Command),
            (0, Miss::Stack),
            (0, Miss::Defender),
            (0, Miss::ActingPlayer),
            (0, Miss::TargetSelection),
            (0, Miss::NotSelectable),
            (0, Miss::TurnMode),
            (0, Miss::GameFinished),
            (0, Miss::TimeoutEnforced),
            (0, Miss::Square),
            (0, Miss::SpecialMover),
            // (m37: UnportedProperty is refused at entry, `entry::class_c`.)
            (0, Miss::Negatrait),
            (0, Miss::BlockSkill),
            (0, Miss::PickUp),
            (0, Miss::StandUpRoll),
            (1, Miss::Command),
            (1, Miss::Stack),
            (1, Miss::Defender),
            (1, Miss::NotBlitzWait),
            (1, Miss::TargetSelection),
            (1, Miss::ActingFlags),
            (1, Miss::TurnMode),
            (1, Miss::Square),
            (1, Miss::Negatrait),
            (1, Miss::BlockSkill),
            (1, Miss::PickUp),
            (1, Miss::Rush),
        ] {
            assert!(misses[k][why as usize] > 5, "path {k} {why:?}: {}", misses[k][why as usize]);
        }
    }

    /// (m37 r13) The block command given to the InitBlocking of a BLOCK declared without its
    /// defender ([`plain_declared_block`]): wherever the fast path answers, the machine leaves
    /// the same halt, position, dice, path and machine; wherever it does not, nothing changed.
    #[test]
    fn the_block_command_at_a_declared_block_equals_the_machine_on_random_positions() {
        let w = waits();
        assert!(w.init_block_cur.step == StepId::InitBlocking && w.declared.ok, "the canonical declared block: {:?} {}", w.init_block_cur, w.declared.ok);
        println!(
            "FASTPATH declared block: {} entries under InitBlocking, {} under BlockRoll ({} take the defender's state, {} his square)",
            w.init_block_rest.len(),
            w.declared.rest.len(),
            w.declared.n_old_state,
            w.declared.n_position
        );
        let mut r = Rng(0xDEC1_A8ED_B10C_0001);
        let mut fx = Box::new(Fx::new());
        let (mut n, mut hits) = (0u32, 0u32);
        let mut misses = [0u32; Miss::COUNT];
        let mut dice = [0u32; 7];
        for i in 0..80_000u32 {
            let (mut pos, a0) = block_position(&mut r, false);
            let attacker = a0.a;
            if (0..SLOTS as i16).contains(&attacker) && r.below(20) != 0 {
                pos.acting.slot = attacker as Slot;
            }
            pos.acting.action = Some(match r.below(20) {
                0 => PlayerAction::Blitz,
                1 => PlayerAction::Move,
                _ => PlayerAction::Block,
            });
            pos.acting.flags = match r.below(8) {
                0 => r.below(1 << 25) as u32,
                1 => ap::HAS_MOVED,
                _ => 0,
            };
            let mut defender = a0.b;
            // Often any player: a team-mate, an opponent away from the attacker.
            if r.below(2) == 0 {
                defender = r.below(SLOTS as u64) as i16;
            }
            if r.below(30) == 0 {
                defender = attacker;
            }
            let a = Action::new(act::BLOCK, defender, 0);
            let mut m0: Machine<Action> = Machine::at_decision(w.init_block_rest, w.init_block_cur);
            match r.below(16) {
                0 => assert!(m0.stack.insert(0, Entry::new(StepId::EndTurn))),
                1 => {
                    let at = r.below(m0.stack.len() as u64) as usize;
                    m0.stack.entries_mut()[at].p[5] ^= 1;
                }
                2 => {
                    let mut e = w.init_block_cur;
                    e.p[crate::steps::init_blocking::FLAGS] ^= crate::steps::init_blocking::F_ASK_FOR_BLOCK_KIND;
                    m0 = Machine::at_decision(w.init_block_rest, e);
                }
                _ => {}
            }
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            match fast_or_why(&mut m, &mut c, &a) {
                Err(why) => {
                    misses[why as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up ({why:?})");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Ok(h) => {
                    hits += 1;
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(
                        same_machine(&m, &gm),
                        "case {i}: machine\n fast {:?}\n want {:?}\n fast {:?}\n want {:?}",
                        m.current(),
                        gm.current(),
                        m.stack.entries(),
                        gm.stack.entries()
                    );
                    assert!(
                        same_position(&c.pos, &gc.pos),
                        "case {i}: position\n fast {:?} {:?} {:?}\n want {:?} {:?} {:?}",
                        c.pos.acting,
                        c.pos.g,
                        c.pos.turn,
                        gc.pos.acting,
                        gc.pos.g,
                        gc.pos.turn
                    );
                    assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
                    assert_eq!(h, Halt::Decision, "case {i}");
                    let e = *m.current().unwrap();
                    assert_eq!(e.step, StepId::BlockRoll, "case {i}");
                    let nr = e.p[block_roll::NR_OF_DICE] as i32;
                    dice[(nr + 3).clamp(0, 6) as usize] += 1;
                }
            }
        }
        let ranked: Vec<(u32, usize)> = {
            let mut v: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
            v.sort_by(|a, b| b.cmp(a));
            v
        };
        println!("FASTPATH declared block positions={n} fast={hits} dice [-3, -2, -, -, 1, 2, 3] {dice:?} misses by first failed test {ranked:?}");
        assert!(hits > 8_000, "{hits}");
        for at in [0, 1, 4, 5, 6] {
            assert!(dice[at] > 100, "{dice:?}");
        }
        for why in [Miss::WaitingStep, Miss::Stack, Miss::NotBlockWait, Miss::ActingFlags, Miss::Defender, Miss::Square, Miss::BlockSkill] {
            assert!(misses[why as usize] > 5, "{why:?}: {}", misses[why as usize]);
        }
    }

    /// Chains of commands on one game, as a search plays them: declarations, squares and ends
    /// of actions in a row, each applied by the fast paths (or the machine where they give up)
    /// to one machine and by the machine alone to another. The two stay the same after every
    /// command, the marks stay true, and most commands after the first find the stack by its
    /// mark.
    #[test]
    fn chains_of_fast_paths_equal_the_machine() {
        let w = waits();
        let mut r = Rng(0xC0FF_EE11_D15E_A5E5);
        let mut fx = Box::new(Fx::new());
        let (mut commands, mut fast_n, mut marked_n, mut generic_between) = (0u32, 0u32, 0u32, 0u32);
        let mut turn_ends = 0u32;
        let mut chain_dodges = 0u32;
        // Declared BLOCKs and blocks of a blitz answered by a fast path, and the commands the
        // chains went on with after a block roll was resolved.
        let mut chain_blocks = [0u32; 2];
        let mut after_block = 0u32;
        // Re-roll dialogs of a failed dodge raised by a fast path.
        let mut chain_prompts = 0u32;
        for game in 0..900u32 {
            let mut seen_block = false;
            let mut pos = Position::blank();
            // Team re-rolls in two games of three (the dialog of a failed dodge).
            if game % 3 != 0 {
                pos.turn[0].rerolls = 2;
                pos.turn[1].rerolls = 2;
            }
            pos.g.home_playing = r.below(2) == 0;
            for slot in 0..SLOTS as Slot {
                if r.below(3) == 0 {
                    continue;
                }
                let c = Coord::new(r.below(26) as i8, r.below(15) as i8);
                if pos.board.player_at(c) != NO_SLOT {
                    continue;
                }
                pos.board.set_coord(slot, c);
                let base = if r.below(6) == 0 { PRONE } else { STANDING };
                pos.board.set_state(slot, PState(base | BIT_ACTIVE));
                pos.players[slot as usize].stats = [3 + r.below(6) as i8, 3, 3, 4, 9];
            }
            // A held ball, never in an end-zone column: a touchdown ends the drive, and the
            // kick-off of this bare position (no teams) does not come back.
            let holder = r.below(SLOTS as u64) as Slot;
            let at = pos.board.coord(holder);
            if at.is_on_pitch() && at.x > 0 && at.x < FIELD_WIDTH - 1 {
                pos.g.ball = at;
                pos.g.ball_in_play = true;
            }
            // The game starts as a conversion leaves it: the bare sequence without a mark.
            let mut plain = Stack::new();
            for e in w.select_rest.entries() {
                assert!(plain.push(*e));
            }
            let mut m: Machine<Action> = Machine::at_decision(plain, w.select_cur);
            let mut c = Ctx { pos, dice: SeededDice::new(game as u64), path: Path::EMPTY };
            let mut gm = m;
            let mut gc = Ctx { pos: c.pos, dice: c.dice, path: c.path };
            for step in 0..60 {
                // The chain stays on the two waiting steps and off the dice (a roll can end the
                // turn, and this bare position has no teams to kick off with): no dodge, no
                // rush, no carrier into an end zone. Squares off the pitch, occupied squares,
                // players that stand up and players that cannot be selected stay in.
                // (Blocks are in as well: a declared BLOCK and a blitz on a standing opponent
                // next to the player, up to the block roll, whose first die the machine then
                // resolves on both sides; the chain goes on where that leaves one of the waits.)
                let waiting = m.current().map(|e| e.step);
                if !matches!(
                    waiting,
                    Some(StepId::InitSelecting) | Some(StepId::InitMoving) | Some(StepId::BlockRoll) | Some(StepId::SelectBlitzTarget) | Some(StepId::MoveDodge)
                ) {
                    break;
                }
                // The re-roll dialog of a failed dodge (a fast path raised it, or the machine):
                // the machine takes the answer on both sides.
                if waiting == Some(StepId::MoveDodge) {
                    let b = Action::new(if r.below(3) == 0 { act::DECLINE_RE_ROLL } else { act::USE_RE_ROLL }, 0, 0);
                    let h = m.apply_generic::<R>(&mut c, b, &mut fx);
                    let want = gm.apply_generic::<R>(&mut gc, b, &mut fx);
                    assert_eq!(h, want, "game {game} step {step}: the dodge re-roll");
                    assert!(same_machine(&m, &gm) && same_position(&c.pos, &gc.pos) && c.dice == gc.dice, "game {game} step {step}: the dodge re-roll");
                    if h != Halt::Decision {
                        break;
                    }
                    continue;
                }
                let acting = c.pos.acting.slot;
                // A standing opponent next to `slot`.
                let victim = |pos: &Position, slot: Slot| -> Option<Slot> {
                    let at = pos.board.coord(slot);
                    if !at.is_on_pitch() {
                        return None;
                    }
                    at.neighbours().iter().filter(|n| n.is_on_pitch()).map(|n| pos.board.player_at(*n)).find(|o| {
                        *o != NO_SLOT
                            && crate::board::is_home_slot(*o) != crate::board::is_home_slot(slot)
                            && pos.board.state(*o).is_some_and(|s| s.base() == STANDING)
                    })
                };
                let blitz_block = waiting == Some(StepId::InitSelecting)
                    && acting != NO_SLOT
                    && c.pos.acting.action == Some(PlayerAction::BlitzMove)
                    && c.pos.target.is_some();
                let a = if waiting == Some(StepId::BlockRoll) {
                    Action::new(act::BLOCK_CHOICE, 0, 0)
                } else if waiting == Some(StepId::SelectBlitzTarget) {
                    match victim(&c.pos, acting) {
                        Some(o) => Action::new(act::SELECT_PLAYER, o as i16, 0),
                        None => break,
                    }
                } else if blitz_block && victim(&c.pos, acting).is_some() {
                    Action::new(act::BLOCK, victim(&c.pos, acting).unwrap() as i16, 0)
                } else if acting == NO_SLOT && r.below(10) == 0 && {
                    let team = if c.pos.g.home_playing { 0 } else { 32 };
                    (team..team + 32).any(|s| c.pos.board.state(s as Slot).is_some_and(|st| st.is_active() && st.base() == STANDING) && victim(&c.pos, s as Slot).is_some())
                } {
                    let team = if c.pos.g.home_playing { 0 } else { 32 };
                    let slot = (team..team + 32)
                        .map(|s| s as Slot)
                        .find(|s| c.pos.board.state(*s).is_some_and(|st| st.is_active() && st.base() == STANDING) && victim(&c.pos, *s).is_some())
                        .unwrap();
                    if r.below(2) == 0 {
                        Action::new(act::ACTIVATE_BLOCK, slot as i16, victim(&c.pos, slot).unwrap() as i16)
                    } else {
                        Action::new(act::ACTIVATE, slot as i16, PlayerAction::Blitz as i16)
                    }
                } else if acting == NO_SLOT && r.below(8) == 0 {
                    // The turn ends (until the half does: the kick-off of this bare position
                    // does not come back, and the chain ends there).
                    Action::new(act::END_TURN, 0, 0)
                } else if acting == NO_SLOT {
                    // Mostly a player that can be selected.
                    let team = if c.pos.g.home_playing { 0 } else { 32 };
                    let mut slot = (team + r.below(32)) as Slot;
                    let mut tries = r.below(8);
                    while tries > 0 && !c.pos.board.state(slot).is_some_and(|s| s.is_active()) {
                        slot = (team + r.below(32)) as Slot;
                        tries -= 1;
                    }
                    Action::new(act::ACTIVATE, slot as i16, PlayerAction::Move as i16)
                } else {
                    let at = c.pos.board.coord(acting);
                    let to = Coord::new(at.x.saturating_add(r.below(3) as i8 - 1), at.y.saturating_add(r.below(3) as i8 - 1));
                    // (The mover's own square is no command an agent gives.)
                    // (A dodge stays in half the time: a success is a fast path, a failure is
                    // the machine's fall, and the chain goes on where that leaves a decision.)
                    let in_zone = find_tacklezones(&c.pos, acting) != 0;
                    let rolls = to == at
                        || (in_zone && r.below(2) == 0)
                        || is_next_move_going_for_it(&c.pos)
                        || !is_next_move_possible(&c.pos, false)
                        || (c.pos.g.ball == at && (to.x <= 0 || to.x >= FIELD_WIDTH - 1));
                    let parked = m.current().map(|e| e.step) == Some(StepId::InitSelecting);
                    if rolls || r.below(if parked { 12 } else { 4 }) == 0 {
                        Action::new(act::END_PLAYER_ACTION, 0, 0)
                    } else {
                        Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[to]).unwrap() }
                    }
                };
                let marked = m.stack.mark() != 0;
                let h = match fast(&mut m, &mut c, &a) {
                    Some(h) => {
                        fast_n += 1;
                        marked_n += marked as u32;
                        turn_ends += (a.kind == act::END_TURN) as u32;
                        chain_dodges += (a.kind == act::MOVE && c.pos.acting.flag(ap::DODGING)) as u32;
                        chain_prompts += (m.current().map(|e| e.step) == Some(StepId::MoveDodge)) as u32;
                        chain_blocks[0] += (a.kind == act::ACTIVATE_BLOCK) as u32;
                        chain_blocks[1] += (a.kind == act::BLOCK) as u32;
                        h
                    }
                    None => {
                        generic_between += 1;
                        m.apply_generic::<R>(&mut c, a, &mut fx)
                    }
                };
                let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                commands += 1;
                after_block += (seen_block && a.kind != act::BLOCK_CHOICE) as u32;
                seen_block |= a.kind == act::BLOCK_CHOICE;
                assert_eq!(h, want, "game {game} step {step}: halt");
                assert!(mark_holds(&m), "game {game} step {step}: the mark");
                assert!(same_machine(&m, &gm), "game {game} step {step}: machine");
                assert!(same_position(&c.pos, &gc.pos), "game {game} step {step}: position");
                assert!(c.path == gc.path && c.dice == gc.dice, "game {game} step {step}: path or dice");
                if h != Halt::Decision {
                    break;
                }
            }
        }
        println!(
            "FASTPATH chains commands={commands} fast={fast_n} of them with a marked stack {marked_n}, machine {generic_between}, ends of a turn \
             by a fast path {turn_ends}"
        );
        assert!(commands > 8_000 && fast_n > 5_000 && marked_n > 3_000 && generic_between > 300, "{commands} {fast_n} {marked_n} {generic_between}");
        assert!(turn_ends > 300, "{turn_ends}");
        println!("FASTPATH chains dodges by a fast path: {chain_dodges}");
        assert!(chain_dodges > 50, "{chain_dodges}");
        println!("FASTPATH chains blocks by a fast path [declared BLOCK, blitz]: {chain_blocks:?}, commands after a resolved block roll: {after_block}");
        assert!(chain_blocks.iter().all(|n| *n > 30) && after_block > 100, "{chain_blocks:?} {after_block}");
        println!("FASTPATH chains re-roll dialogs of a failed dodge raised by a fast path: {chain_prompts}");
        assert!(chain_prompts > 30, "{chain_prompts}");
    }
}
