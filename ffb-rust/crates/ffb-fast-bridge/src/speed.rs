//! F6.7: the fast core's time on the decisions it answers natively, against the existing
//! engine's time on the same decisions.
//!
//! Per game three passes, all on one thread:
//!   1. and 2. the engine plays the game alone (engine + agent, nothing else); the time of every
//!      `apply` is kept per decision. The game repeats for its seed, so decision `d` is the same
//!      decision in every pass.
//!   3. the differential pass of the runner (`diff_game`), with timing: at a decision the fast
//!      core holds, the entered state (machine with its stack, position, dice, path: plain `Copy`
//!      values) is kept; after the fast core answered and halted at its next decision, the same
//!      answer is applied `reps` times to copies of the kept state, in `BATCHES` batches. Every
//!      copy starts from the same dice state, so every repetition does the same work. A decision
//!      counts when the next comparison with the engine finds no difference.
//!
//! Timed: `GameEngine::apply` on the engine side, `Machine::apply` on the fast side. Not timed:
//! the conversion engine → fast, the comparison, the agent, the stack JSON.

use crate::convert::SlotMap;
use crate::harness::{new_oracle_game, AgentKind, Player};
use crate::runner::{action_name, action_of, compare, enter, Fast, Rules};
use ffb_engine::game_engine::GameEngine;
use ffb_fast::dice::SeededDice;
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::rules::{Action, Ctx};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

pub const BATCHES: usize = 3;

/// Sums over the timed decisions; every time in nanoseconds.
#[derive(Default, Clone, Copy, Debug)]
pub struct Row {
    pub n: u64,
    /// The engine alone, mean of the two engine-only passes.
    pub engine_mean: f64,
    /// The engine alone, the faster of the two passes per decision.
    pub engine_min: f64,
    /// The engine inside the differential pass (after conversion and fast work touched the
    /// caches).
    pub engine_in_diff: f64,
    /// Copy of the entered state + `Machine::apply`, mean over the batches.
    pub fast_mean: f64,
    /// The same, fastest batch.
    pub fast_min: f64,
    /// The copy of the entered state alone, fastest batch.
    pub copy_min: f64,
    /// The fast core's work counters of one run of each decision (`ffb_fast::counters`; all 0
    /// unless built with the feature `counters`).
    pub counts: [u64; ffb_fast::counters::N],
}

impl Row {
    fn add(&mut self, o: &Row) {
        for (a, b) in self.counts.iter_mut().zip(&o.counts) {
            *a += *b;
        }
        self.n += o.n;
        self.engine_mean += o.engine_mean;
        self.engine_min += o.engine_min;
        self.engine_in_diff += o.engine_in_diff;
        self.fast_mean += o.fast_mean;
        self.fast_min += o.fast_min;
        self.copy_min += o.copy_min;
    }
}

#[derive(Default, Debug)]
pub struct Speed {
    pub games: u64,
    pub decisions: u64,
    pub total: Row,
    /// Waiting step and command → sums.
    pub kinds: BTreeMap<String, Row>,
    /// Engine time of every decision of the games (mean of the two engine-only passes).
    pub engine_all_ns: f64,
    /// Answered natively to a halt at a decision, but the game had no next decision to compare.
    pub unconfirmed: u64,
    pub differences: Vec<String>,
    /// `--only`: time only the decisions whose kind (`waiting step <- command`) contains this.
    pub only: Option<String>,
    /// The work counters over every timed repetition (all 0 without the feature `counters`).
    pub rep_counts: [u64; ffb_fast::counters::N],
    /// Clock ticks and runs per step kind over every timed repetition.
    pub kind_ticks: Vec<u64>,
    pub kind_runs: Vec<u64>,
    /// `--micro`: also time single functions at every `InitSelecting <- Move` decision.
    pub micro: Option<Micro>,
    /// `--verify-fastpath`: hold every fast path to the machine, in this (release) build.
    pub verify: Option<Verify>,
    /// `--split` (with `--verify-fastpath`): the KIND rows keep the decisions a fast path took
    /// at all but did not answer apart, as `... (machine)`.
    pub split: bool,
    /// `--split-next`: the KIND rows also keep apart where the command ended (the next waiting
    /// step, and whether the other team plays).
    pub split_next: bool,
}

/// `--verify-fastpath`: at every decision the fast core answers, the fast paths
/// (`ffb_fast::fastpath::fast`) and the machine alone (`Machine::apply_generic`) each run the
/// command on a copy of the entered state. Where a fast path answers, halt, machine (stack,
/// waiting step, forwarded command), position, path and dice must be the same; where it does
/// not, it must have changed nothing.
#[derive(Default, Debug)]
pub struct Verify {
    /// Decisions checked, and those a fast path answered.
    pub checked: u64,
    pub fast: u64,
    /// Waiting step and command → (decisions, answered by a fast path).
    pub kinds: BTreeMap<String, (u64, u64)>,
    /// (Waiting step and command, the first test of the fast paths that failed) → decisions.
    /// Only for the kinds a fast path takes at all.
    pub misses: BTreeMap<(String, String), u64>,
    /// Decisions entered with a marked stack (`Stack::mark`), each held to its constant.
    pub marked: u64,
    /// Decisions the machine ran with a tail taken (`Steps::tail`), each held to the machine
    /// alone, and their kinds.
    pub tails: u64,
    pub tail_kinds: BTreeMap<String, u64>,
}

impl Verify {
    /// `Ok(true)`: the fast paths take this kind of decision, and did not answer this one.
    fn check(&mut self, key: &str, m0: &Machine<Action>, ctx0: &Ctx<SeededDice>, a: Action, fx: &mut Fx) -> Result<bool, String> {
        use ffb_fast::fastpath::{fast_or_why, mark_holds, same_machine, same_position, Miss};
        if !mark_holds(m0) {
            return Err(format!("{key}: entered with a marked stack that is not its constant"));
        }
        self.marked += (m0.stack.mark() != 0) as u64;
        let (mut m, mut c) = copy_of(m0, ctx0);
        let answer = fast_or_why(&mut m, &mut c, &a);
        if !mark_holds(&m) {
            return Err(format!("{key}: left a marked stack that is not its constant"));
        }
        self.checked += 1;
        let row = self.kinds.entry(key.to_string()).or_default();
        row.0 += 1;
        let mut missed = false;
        match answer {
            Err(why) => {
                if !matches!(why, Miss::Command | Miss::WaitingStep) {
                    *self.misses.entry((key.to_string(), format!("{why:?}"))).or_default() += 1;
                    missed = true;
                }
                if !(same_machine(&m, m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path && c.dice == ctx0.dice) {
                    return Err(format!("{key}: gave up after a change"));
                }
                // The machine that asks for tails (`Machine::apply`) against the machine alone.
                let (mut tm, mut tc) = copy_of(m0, ctx0);
                let got = tm.apply::<Rules>(&mut tc, a, fx);
                let (mut gm, mut gc) = copy_of(m0, ctx0);
                let want = gm.apply_generic::<Rules>(&mut gc, a, fx);
                if got != want || !same_machine(&tm, &gm) || !same_position(&tc.pos, &gc.pos) || tc.path != gc.path || tc.dice != gc.dice {
                    return Err(format!("{key}: with a tail the machine differs from the machine alone"));
                }
                if !mark_holds(&tm) {
                    return Err(format!("{key}: a tail left a marked stack that is not its constant"));
                }
                // (The machine alone leaves no mark.)
                if tm.stack.mark() != 0 {
                    self.tails += 1;
                    *self.tail_kinds.entry(key.to_string()).or_default() += 1;
                }
            }
            Ok(h) => {
                row.1 += 1;
                self.fast += 1;
                let (mut gm, mut gc) = copy_of(m0, ctx0);
                let want = gm.apply_generic::<Rules>(&mut gc, a, fx);
                if h != want {
                    return Err(format!("{key}: halt {h:?}, the machine {want:?}"));
                }
                if !same_machine(&m, &gm) {
                    return Err(format!("{key}: the machine state differs"));
                }
                if !same_position(&c.pos, &gc.pos) {
                    return Err(format!("{key}: the position differs"));
                }
                if c.path != gc.path || c.dice != gc.dice {
                    return Err(format!("{key}: the path or the dice differ"));
                }
            }
        }
        Ok(missed)
    }
}

/// What `--micro` times, each in a loop of its own on the state of a parked Move decision.
pub const MICRO_NAMES: [&str; MICRO_ROWS] = [
    "emit Move sequence (template into the effects, patched)",
    "emit EndPlayerAction sequence",
    "stack: copy the live stack (the base of the two below)",
    "stack: copy + push the Move sequence (46 entries)",
    "stack: copy + push the EndPlayerAction sequence (15 entries)",
    "update_move_squares",
    "is_considered_stalling, acting player without the ball",
    "is_considered_stalling, acting player with the ball",
    "activation: copy of the position (the base of the three below)",
    "activation: copy + change_acting_player",
    "activation: copy + the whole InitSelecting command",
    "activation: copy + the command without the move squares and the stalling check",
    "activation: slots_with_base (BLOCKED, MOVING)",
    "activation: limits::allows",
    "activation: update_move_squares on the activated position",
    "end of action: copy + change_player_action_to_none",
    "end of action: check_touchdown",
    "end of action: compare the stack with a copy of itself (45 entries)",
    "end of action: copy of the position",
    "move squares: the plan alone (move_squares_unported)",
    "move squares: is_next_move_possible",
    "move squares: find_tacklezones",
    "move squares: is_next_move_going_for_it",
    "fork: the whole position into a kept node",
    "fork: the machine (Machine::copy_from) into a kept node",
];

const MICRO_ROWS: usize = 25;

/// Sums of nanoseconds per call and the number of decisions they were taken at, per
/// [`MICRO_NAMES`] row.
#[derive(Default, Debug, Clone, Copy)]
pub struct Micro {
    pub ns: [f64; MICRO_ROWS],
    pub n: [u64; MICRO_ROWS],
}

/// The single functions of a MOVE declaration, each timed on the state of the decision.
fn micro_activation(ctx0: &Ctx<SeededDice>, m0: &Machine<Action>, a: &Action, reps: u32, fx: &mut Fx, out: &mut Micro) {
    use ffb_fast::enums::PlayerAction;
    let Some(e0) = m0.current().copied() else { return };
    let slot = a.a as ffb_fast::board::Slot;
    let mut add = |row: usize, ns: f64| {
        out.ns[row] += ns;
        out.n[row] += 1;
    };
    let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
    add(8, micro_loop(reps, || {
        c.pos = black_box(ctx0).pos;
        black_box(&mut c);
    }));
    add(9, micro_loop(reps, || {
        c.pos = black_box(ctx0).pos;
        let _ = black_box(ffb_fast::acting::change_acting_player(&mut c.pos, black_box(slot), PlayerAction::Move, false));
        black_box(&mut c);
    }));
    add(10, micro_loop(reps, || {
        c.pos = black_box(ctx0).pos;
        let mut e = e0;
        fx.clear();
        black_box(ffb_fast::init_selecting::command(&mut c, &mut e, black_box(a), fx));
        black_box((&mut c, &mut e));
    }));
    add(11, micro_loop(reps, || {
        c.pos = black_box(ctx0).pos;
        let ok = ffb_fast::limits::allows(&c.pos, black_box(slot), Some(PlayerAction::Move));
        let _ = black_box(ffb_fast::select::change_player_action_before_moving_updates(&mut c.pos, &mut c.dice, slot, PlayerAction::Move, false));
        black_box((&mut c, ok));
    }));
    add(12, micro_loop(reps, || {
        black_box(black_box(&ctx0.pos).board.slots_with_base(ffb_fast::pstate::BLOCKED, ffb_fast::pstate::MOVING));
    }));
    add(13, micro_loop(reps, || {
        black_box(ffb_fast::limits::allows(black_box(&ctx0.pos), black_box(slot), Some(PlayerAction::Move)));
    }));
    c.pos = ctx0.pos;
    let mut e = e0;
    fx.clear();
    let _ = ffb_fast::init_selecting::command(&mut c, &mut e, a, fx);
    add(14, micro_loop(reps, || {
        let _ = black_box(ffb_fast::moves::update_move_squares(black_box(&mut c.pos), false));
    }));
}

/// The single functions of the end of a plain mover's action.
fn micro_end(ctx0: &Ctx<SeededDice>, m0: &Machine<Action>, reps: u32, out: &mut Micro) {
    let mut add = |row: usize, ns: f64| {
        out.ns[row] += ns;
        out.n[row] += 1;
    };
    let mut pos = ctx0.pos;
    add(18, micro_loop(reps, || {
        pos = black_box(ctx0).pos;
        black_box(&mut pos);
    }));
    let mut node = Box::new((*m0, ctx0.pos));
    add(23, micro_loop(reps, || {
        node.1 = black_box(ctx0).pos;
        black_box(&mut node);
    }));
    add(24,micro_loop(reps, || {
        node.0.copy_from(black_box(m0));
        black_box(&mut node);
    }));
    add(15, micro_loop(reps, || {
        pos = black_box(ctx0).pos;
        let _ = black_box(ffb_fast::steps::end_feeding::change_player_action_to_none(&mut pos));
        black_box(&mut pos);
    }));
    add(16, micro_loop(reps, || {
        black_box(ffb_fast::steps::end_feeding::check_touchdown(black_box(&ctx0.pos)));
    }));
    let other = m0.stack;
    add(17, micro_loop(reps, || {
        black_box(black_box(&m0.stack).entries() == black_box(&other).entries());
    }));
}

fn micro_loop(reps: u32, mut f: impl FnMut()) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..BATCHES {
        let t0 = Instant::now();
        for _ in 0..reps {
            f();
        }
        best = best.min(t0.elapsed().as_nanos() as f64 / reps as f64);
    }
    best
}

/// The single functions of a Move, each timed alone on the state `m0` / `ctx0` of a decision
/// where the acting player is parked (fastest of the batches).
fn micro(m0: &Machine<Action>, ctx0: &Ctx<SeededDice>, reps: u32, fx: &mut Fx, out: &mut Micro) {
    use ffb_fast::seqs;
    let slot = ctx0.pos.acting.slot;
    if slot == ffb_fast::board::NO_SLOT {
        return;
    }
    let mut add = |row: usize, ns: f64| {
        out.ns[row] += ns;
        out.n[row] += 1;
    };
    let mv = seqs::MoveParams {
        move_stack_len: 1,
        gaze_victim: ffb_fast::board::NO_SLOT,
        move_start: ctx0.pos.board.coord(slot),
        bloodlust_action: None,
    };
    add(0, micro_loop(reps, || {
        fx.clear();
        seqs::move_(fx, black_box(&mv));
        black_box(&mut *fx);
    }));
    let mut move_seq = [ffb_fast::stack::Entry::new(ffb_fast::enums::StepId::NoOp); 64];
    let move_len = fx.pushed().len();
    move_seq[..move_len].copy_from_slice(fx.pushed());
    let epa = seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: false, check_forgo: false };
    add(1, micro_loop(reps, || {
        fx.clear();
        seqs::end_player_action(fx, black_box(&epa));
        black_box(&mut *fx);
    }));
    let mut epa_seq = [ffb_fast::stack::Entry::new(ffb_fast::enums::StepId::NoOp); 64];
    let epa_len = fx.pushed().len();
    epa_seq[..epa_len].copy_from_slice(fx.pushed());
    fx.clear();
    let mut s = m0.stack;
    add(2, micro_loop(reps, || {
        s.copy_from(black_box(&m0.stack));
        black_box(&mut s);
    }));
    add(3, micro_loop(reps, || {
        s.copy_from(black_box(&m0.stack));
        black_box(s.push_sequence(black_box(&move_seq[..move_len])));
        black_box(&mut s);
    }));
    add(4, micro_loop(reps, || {
        s.copy_from(black_box(&m0.stack));
        black_box(s.push_sequence(black_box(&epa_seq[..epa_len])));
        black_box(&mut s);
    }));
    let mut pos = ctx0.pos;
    add(5, micro_loop(reps, || {
        let _ = black_box(ffb_fast::moves::update_move_squares(black_box(&mut pos), false));
    }));
    let pos = ctx0.pos;
    add(19, micro_loop(reps, || {
        let _ = black_box(ffb_fast::moves::move_squares_unported(black_box(&pos), false));
    }));
    add(20, micro_loop(reps, || {
        black_box(ffb_fast::moves::is_next_move_possible(black_box(&pos), false));
    }));
    add(21, micro_loop(reps, || {
        black_box(ffb_fast::moves::find_tacklezones(black_box(&pos), black_box(slot)));
    }));
    add(22, micro_loop(reps, || {
        black_box(ffb_fast::moves::is_next_move_going_for_it(black_box(&pos)));
    }));
    let row = if ffb_fast::select::has_ball(&pos, slot) { 7 } else { 6 };
    add(row, micro_loop(reps, || {
        let _ = black_box(ffb_fast::select::is_considered_stalling(black_box(&pos), black_box(slot)));
    }));
}

/// Nanoseconds per tick of `ffb_fast::counters::now` (the time stamp counter), measured against
/// the system clock over 50 ms.
fn tick_ns() -> f64 {
    let t0 = Instant::now();
    let c0 = ffb_fast::counters::now();
    while t0.elapsed().as_millis() < 50 {
        std::hint::spin_loop();
    }
    let c1 = ffb_fast::counters::now();
    t0.elapsed().as_nanos() as f64 / (c1.wrapping_sub(c0)).max(1) as f64
}

/// The engine alone: nanoseconds of `apply` per decision.
fn engine_pass(seed: u64, home: &str, away: &str, agent: AgentKind) -> (Vec<u64>, u64) {
    let mut g = game_of(seed, home, away);
    let mut p = Player::new(agent, seed);
    let mut ns = Vec::new();
    for _ in 0..100_000usize {
        if g.is_finished() || g.current_prompt().is_none() {
            break;
        }
        let side = g.active_side();
        let action = p.act(&g);
        let t0 = Instant::now();
        let r = g.apply(side, action);
        ns.push(t0.elapsed().as_nanos() as u64);
        if r.is_err() {
            break;
        }
    }
    (ns, g.rng_call_count())
}

/// The game of a side pair as a matchup line writes it (`human`, `human_sk`,
/// `lineman+star.X`, `orc@dir`: `jobs::Side`); a plain pair is `new_oracle_game`'s.
fn game_of(seed: u64, home: &str, away: &str) -> ffb_engine::step::GameState {
    if !home.contains(['+', '@']) && !away.contains(['+', '@']) && !home.ends_with("_sk") && !away.ends_with("_sk") {
        return new_oracle_game(seed, home, away);
    }
    let spec = crate::jobs::GameSpec { home: crate::jobs::Side::parse(home).unwrap(), away: crate::jobs::Side::parse(away).unwrap(), opts: Vec::new() };
    crate::jobs::new_oracle_game_with(seed, &spec, &[])
}

fn copy_of(m: &Machine<Action>, ctx: &Ctx<SeededDice>) -> (Machine<Action>, Ctx<SeededDice>) {
    (*m, Ctx { pos: ctx.pos, dice: ctx.dice, path: ctx.path })
}

/// A fork into a machine and a context the caller holds (what a search does with its node
/// buffers): of the stack only the live entries are copied.
#[inline]
fn fork_into(m: &mut Machine<Action>, c: &mut Ctx<SeededDice>, m0: &Machine<Action>, ctx0: &Ctx<SeededDice>) {
    m.copy_from(m0);
    c.pos = ctx0.pos;
    c.dice = ctx0.dice;
    c.path = ctx0.path;
}

/// (mean, fastest batch, fastest copy-only batch), nanoseconds per repetition.
fn time_fast(m0: &Machine<Action>, ctx0: &Ctx<SeededDice>, a: Action, want: Halt, reps: u32, fx: &mut Fx) -> (f64, f64, f64) {
    let (mut sum, mut best, mut best_copy) = (0f64, f64::MAX, f64::MAX);
    // The node a search forks into is a buffer of its own, not a neighbour of the source on
    // this thread's stack (see `fork_into`).
    let mut node = Box::new(copy_of(m0, ctx0));
    let (m, c) = (&mut node.0, &mut node.1);
    for _ in 0..BATCHES {
        let t0 = Instant::now();
        for _ in 0..reps {
            fork_into(m, c, black_box(m0), black_box(ctx0));
            let h = m.apply::<Rules>(c, black_box(a), fx);
            assert!(h == want, "a repetition halted at {h:?}, the first run at {want:?}");
            black_box((&mut *m, &mut *c));
        }
        let t = t0.elapsed().as_nanos() as f64 / reps as f64;
        sum += t;
        best = best.min(t);
        let t0 = Instant::now();
        for _ in 0..reps {
            fork_into(m, c, black_box(m0), black_box(ctx0));
            black_box((&mut *m, &mut *c));
        }
        best_copy = best_copy.min(t0.elapsed().as_nanos() as f64 / reps as f64);
    }
    (sum / BATCHES as f64, best, best_copy)
}

pub fn speed_game(seed: u64, home: &str, away: &str, agent: AgentKind, reps: u32, out: &mut Speed) {
    let (e1, calls1) = engine_pass(seed, home, away, agent);
    let (e2, calls2) = engine_pass(seed, home, away, agent);
    assert!(e1.len() == e2.len() && calls1 == calls2, "seed {seed}: the game does not repeat");
    out.games += 1;
    out.decisions += e1.len() as u64;
    out.engine_all_ns += e1.iter().zip(&e2).map(|(a, b)| (*a + *b) as f64 / 2.0).sum::<f64>();

    let mut g = game_of(seed, home, away);
    let mut p = Player::new(agent, seed);
    let mut fx = Box::new(Fx::new());
    let mut fast: Option<Fast> = None;
    let mut map: Option<SlotMap> = None;
    // The decision answered natively and not yet compared.
    let mut pending: Option<(String, Row)> = None;
    for d in 0..100_000usize {
        if g.is_finished() || g.current_prompt().is_none() {
            break;
        }
        assert!(d < e1.len(), "seed {seed}: the differential pass is longer than the engine pass");
        if !map.as_ref().is_some_and(|m| m.covers(g.game())) {
            map = SlotMap::of(g.game()).ok();
        }
        let Some(mp) = map.as_ref() else { break };
        if let Some(f) = &fast {
            if let Err(e) = compare(&g, f, mp) {
                out.differences.push(format!("seed {seed} decision {d}: {e}"));
                return;
            }
            if let Some((key, row)) = pending.take() {
                out.total.add(&row);
                out.kinds.entry(key).or_default().add(&row);
            }
        } else {
            pending = None;
            fast = enter(&g, seed, mp).ok();
        }
        let side = g.active_side();
        let action = p.act(&g);
        let mut timed: Option<(String, Machine<Action>, Ctx<SeededDice>, Action)> = None;
        if let Some(f) = fast.as_mut() {
            match action_of(&action, mp) {
                Some(a) => {
                    let (m0, ctx0) = copy_of(&f.m, &f.ctx);
                    let step = f.m.current().map(|e| e.step);
                    let mut key = format!("{} <- {}", step.map(|s| format!("{s:?}")).unwrap_or_default(), action_name(&action));
                    if let Some(v) = out.verify.as_mut() {
                        match v.check(&key, &m0, &ctx0, a, &mut fx) {
                            Err(e) => {
                                out.differences.push(format!("seed {seed} decision {d}: fast path: {e}"));
                                return;
                            }
                            Ok(true) if out.split => key.push_str(" (machine)"),
                            Ok(_) => {}
                        }
                    }
                    let halt = f.m.apply::<Rules>(&mut f.ctx, a, &mut fx);
                    if out.split_next {
                        let next = f.m.current().map(|e| format!("{:?}", e.step)).unwrap_or_default();
                        let turn = if f.ctx.pos.g.home_playing != ctx0.pos.g.home_playing { ", the other team's turn" } else { "" };
                        key.push_str(&format!(" -> {next}{turn}"));
                    }
                    match halt {
                        Halt::Decision => {
                            timed = Some((key, m0, ctx0, a));
                        }
                        Halt::Overflow => {
                            out.differences.push(format!("seed {seed} decision {d}: buffer overflow"));
                            return;
                        }
                        Halt::Unported(_) | Halt::Empty | Halt::Finished => fast = None,
                    }
                }
                None => fast = None,
            }
        }
        let t0 = Instant::now();
        let r = g.apply(side, action);
        let in_diff = t0.elapsed().as_nanos() as f64;
        if r.is_err() {
            break;
        }
        let timed = timed.filter(|t| out.only.as_ref().map_or(true, |o| t.0.contains(o.as_str())));
        if let (Some((key, m0, ctx0, a)), Some(f)) = (timed, fast.as_ref()) {
            // One run outside the timing: the copy does what the first run did.
            let (mut m, mut c) = copy_of(&m0, &ctx0);
            let _ = ffb_fast::counters::take();
            let h = m.apply::<Rules>(&mut c, a, &mut fx);
            let counts = ffb_fast::counters::take();
            assert!(h == Halt::Decision && c.dice == f.ctx.dice && m.stack.len() == f.m.stack.len(), "seed {seed} decision {d}: the copy ran differently");
            // The fork the timing uses, into the used machine: it runs to the same stack.
            fork_into(&mut m, &mut c, &m0, &ctx0);
            let h = m.apply::<Rules>(&mut c, a, &mut fx);
            let counts2 = ffb_fast::counters::take();
            let _ = counts2;
            assert!(
                h == Halt::Decision && c.dice == f.ctx.dice && m.stack.entries() == f.m.stack.entries() && m.current() == f.m.current(),
                "seed {seed} decision {d}: the fork ran differently"
            );
            if let Some(mi) = out.micro.as_mut() {
                if key == "InitSelecting <- Move" {
                    micro(&m0, &ctx0, reps, &mut fx, mi);
                } else if key == "InitSelecting <- ActivatePlayer Move" {
                    micro_activation(&ctx0, &m0, &a, reps, &mut fx, mi);
                } else if key == "InitMoving <- EndPlayerAction" {
                    micro_end(&ctx0, &m0, reps, mi);
                }
                let _ = ffb_fast::counters::take();
            }
            ffb_fast::counters::reset_kinds();
            let (mean, min, copy) = time_fast(&m0, &ctx0, a, Halt::Decision, reps, &mut fx);
            if ffb_fast::counters::ENABLED {
                for (sum, c) in out.rep_counts.iter_mut().zip(ffb_fast::counters::take()) {
                    *sum += c;
                }
                out.kind_ticks.resize(ffb_fast::counters::KINDS, 0);
                out.kind_runs.resize(ffb_fast::counters::KINDS, 0);
                for k in 0..ffb_fast::counters::KINDS {
                    let (ticks, runs) = ffb_fast::counters::kind_clock(k);
                    out.kind_ticks[k] += ticks;
                    out.kind_runs[k] += runs;
                }
            }
            let row = Row {
                n: 1,
                engine_mean: (e1[d] + e2[d]) as f64 / 2.0,
                engine_min: e1[d].min(e2[d]) as f64,
                engine_in_diff: in_diff,
                fast_mean: mean,
                fast_min: min,
                copy_min: copy,
                counts,
            };
            pending = Some((key, row));
        }
    }
    out.unconfirmed += pending.is_some() as u64;
}

impl Speed {
    pub fn print(&self, name: &str, reps: u32) {
        let t = &self.total;
        let n = t.n.max(1) as f64;
        println!(
            "SPEED {name} games={} decisions={} timed={} timed_pct={:.1} reps={reps}x{BATCHES} unconfirmed={} differences={} \
             sizes: position={} machine={} ctx={} bytes",
            self.games,
            self.decisions,
            t.n,
            100.0 * t.n as f64 / self.decisions.max(1) as f64,
            self.unconfirmed,
            self.differences.len(),
            std::mem::size_of::<ffb_fast::state::Position>(),
            std::mem::size_of::<Machine<Action>>(),
            std::mem::size_of::<Ctx<SeededDice>>(),
        );
        println!(
            "SPEED {name} engine_ns_per_decision: alone_mean={:.0} alone_min={:.0} in_diff_pass={:.0} | all {} decisions of the games: {:.0}",
            t.engine_mean / n,
            t.engine_min / n,
            t.engine_in_diff / n,
            self.decisions,
            self.engine_all_ns / self.decisions.max(1) as f64,
        );
        println!(
            "SPEED {name} fast_ns_per_decision: copy+apply_mean={:.1} copy+apply_min={:.1} copy={:.1} apply_mean={:.1} apply_min={:.1}",
            t.fast_mean / n,
            t.fast_min / n,
            t.copy_min / n,
            (t.fast_mean - t.copy_min) / n,
            (t.fast_min - t.copy_min) / n,
        );
        println!(
            "SPEED {name} ratio: engine_alone_mean/fast_apply_mean={:.1} engine_alone_mean/fast_copy+apply_mean={:.1} \
             engine_alone_min/fast_apply_mean={:.1} engine_in_diff/fast_apply_mean={:.1}",
            t.engine_mean / (t.fast_mean - t.copy_min),
            t.engine_mean / t.fast_mean,
            t.engine_min / (t.fast_mean - t.copy_min),
            t.engine_in_diff / (t.fast_mean - t.copy_min),
        );
        println!("KIND {:>7} {:>6} {:>10} {:>9} {:>9} {:>7} {:>7}  waiting step <- command", "n", "eng%", "engine_ns", "fast_ns", "+copy_ns", "ratio", "ratio+c");
        let mut kinds: Vec<_> = self.kinds.iter().collect();
        kinds.sort_by(|a, b| b.1.engine_mean.total_cmp(&a.1.engine_mean));
        for (key, r) in kinds {
            let k = r.n.max(1) as f64;
            let apply = r.fast_mean - r.copy_min;
            println!(
                "KIND {:>7} {:>6.1} {:>10.0} {:>9.1} {:>9.1} {:>7.1} {:>7.1}  {key}",
                r.n,
                100.0 * r.engine_mean / t.engine_mean.max(1.0),
                r.engine_mean / k,
                apply / k,
                r.fast_mean / k,
                r.engine_mean / apply,
                r.engine_mean / r.fast_mean,
            );
        }
        if ffb_fast::counters::ENABLED {
            // Per decision, means over the timed decisions of the kind.
            println!("COUNT {:>7} {}  waiting step <- command", "n", ffb_fast::counters::NAMES.map(|s| format!("{s:>12}")).join(" "));
            let mut kinds: Vec<(&str, &Row)> = self.kinds.iter().map(|(k, r)| (k.as_str(), r)).collect();
            kinds.sort_by(|a, b| b.1.engine_mean.total_cmp(&a.1.engine_mean));
            kinds.insert(0, ("(all)", t));
            // The time columns: clock ticks made nanoseconds.
            let tick = tick_ns();
            for (key, r) in kinds {
                let k = r.n.max(1) as f64;
                let mut i = 0;
                let cells = r.counts.map(|c| {
                    let v = c as f64 / k * if ffb_fast::counters::is_time(i) { tick } else { 1.0 };
                    i += 1;
                    format!("{v:>12.1}")
                });
                println!("COUNT {:>7} {}  {key}", r.n, cells.join(" "));
            }
            // The picture of one apply, over the timed repetitions: every figure is per apply.
            // An interval holds the clock's own cost (`clock`, measured once a step): `net`
            // figures have one clock cost taken off per interval.
            use ffb_fast::counters as c;
            let rc = &self.rep_counts;
            let applies = rc[c::APPLIES].max(1) as f64;
            let per = |which: usize| rc[which] as f64 / applies;
            let clock = rc[c::NS_CLOCK] as f64 / rc[c::STEPS].max(1) as f64 * tick;
            println!(
                "PICTURE applies={} tick_ns={tick:.4} clock_ns_per_interval={clock:.1} | per apply: steps={:.1} plain_steps={:.1} \
                 inert_steps={:.1} entries={:.1} emits={:.2} publishes={:.2} set_param={:.2} move_squares={:.2} stalling={:.2}",
                rc[c::APPLIES],
                per(c::STEPS),
                per(c::PLAIN_STEPS),
                per(c::INERT_STEPS),
                per(c::ENTRIES),
                per(c::EMITS),
                per(c::PUBLISHES),
                per(c::SET_PARAM),
                per(c::MOVE_SQUARES),
                per(c::STALLING),
            );
            let part = |name: &str, which: usize, intervals: f64| {
                let raw = per(which) * tick;
                let n = intervals / applies;
                println!(
                    "PART {name:<22} ns_per_apply raw={raw:>8.1} net={:>8.1}  intervals_per_apply={n:>6.2} net_ns_per_interval={:>7.1}",
                    raw - n * clock,
                    if n > 0.0 { (raw - n * clock) / n } else { 0.0 }
                );
            };
            part("apply (all)", c::NS_APPLY, applies);
            part("steps (start/command)", c::NS_STEP, rc[c::STEPS] as f64);
            part("finish (push+publish)", c::NS_FINISH, (rc[c::STEPS] - rc[c::PLAIN_STEPS]) as f64);
            part("  stack push", c::NS_PUSH, rc[c::EMITS] as f64);
            part("  publish walks", c::NS_PUBLISH, rc[c::PUBLISHES] as f64);
            part("in steps: emit", c::NS_EMIT, rc[c::EMITS] as f64);
            part("in steps: move squares", c::NS_MOVE_SQUARES, rc[c::MOVE_SQUARES] as f64);
            part("in steps: stalling", c::NS_STALLING, rc[c::STALLING] as f64);
            let mut rows: Vec<(u64, u64, ffb_fast::enums::StepId)> = ffb_fast::enums::StepId::ALL
                .into_iter()
                .filter(|s| (*s as usize) < self.kind_runs.len() && self.kind_runs[*s as usize] > 0)
                .map(|s| (self.kind_ticks[s as usize], self.kind_runs[s as usize], s))
                .collect();
            rows.sort_by(|a, b| b.0.cmp(&a.0));
            let all: f64 = rows.iter().map(|r| r.0 as f64 * tick - r.1 as f64 * clock).sum();
            println!("STEPNS {:>6} {:>9} {:>9} {:>9} {:>11}  step kind (net of the clock)", "pct", "runs/app", "ns/run", "net/run", "net/apply");
            for (ticks, n, s) in rows.iter().take(60) {
                let raw = *ticks as f64 * tick;
                let net = raw - *n as f64 * clock;
                println!(
                    "STEPNS {:>6.1} {:>9.2} {:>9.1} {:>9.1} {:>11.1}  {s:?}",
                    100.0 * net / all.max(1.0),
                    *n as f64 / applies,
                    raw / *n as f64,
                    net / *n as f64,
                    net / applies
                );
            }
            println!("STEPNS total net/apply={:.1}", all / applies);
        }
        if ffb_fast::counters::ENABLED {
            // The publishes per parameter key, over every run of the process.
            // (A key's name is read off the interest table; a key no wired kind takes prints
            // its number.)
            let name = |k: usize| {
                ffb_fast::interest::TAKES
                    .iter()
                    .flat_map(|(_, keys)| keys.iter())
                    .find(|key| **key as usize == k)
                    .map(|key| format!("{key:?}"))
                    .unwrap_or_else(|| format!("key {k}"))
            };
            let mut rows: Vec<((u64, u64, u64), String)> = (0..ffb_fast::enums::ParamKey::COUNT)
                .map(|k| (ffb_fast::counters::key_count(k), name(k)))
                .filter(|r| r.0 .0 > 0)
                .collect();
            rows.sort_by(|a, b| b.0 .2.cmp(&a.0 .2));
            let all: u64 = rows.iter().map(|r| r.0 .2).sum();
            println!("KEYS {:>6} {:>12} {:>9} {:>9}  parameter key", "walk%", "publishes", "calls/p", "walked/p");
            for ((n, called, walked), k) in rows.iter().take(40) {
                println!(
                    "KEYS {:>6.1} {:>12} {:>9.2} {:>9.1}  {k}",
                    100.0 * *walked as f64 / all.max(1) as f64,
                    n,
                    *called as f64 / *n as f64,
                    *walked as f64 / *n as f64
                );
            }
        }
        if let Some(v) = &self.verify {
            println!(
                "FASTPATH {name} checked={} fast={} fast_pct={:.1} mismatches={}",
                v.checked,
                v.fast,
                100.0 * v.fast as f64 / v.checked.max(1) as f64,
                self.differences.iter().filter(|d| d.contains("fast path:")).count()
            );
            for (key, (n, hit)) in &v.kinds {
                println!("FASTPATH {:>7} {:>7} {:>6.1}%  {key}", n, hit, 100.0 * *hit as f64 / (*n).max(1) as f64);
            }
            println!("FASTPATH decisions entered with a marked stack (each held to its constant): {}", v.marked);
            println!("FASTPATH decisions of the machine with a tail taken (each held to the machine alone): {}", v.tails);
            for (key, n) in &v.tail_kinds {
                println!("TAIL {:>7}  {key}", n);
            }
            let mut misses: Vec<_> = v.misses.iter().collect();
            misses.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            for ((key, why), n) in misses {
                println!("MISS {:>7} {:>5.2}%  {why:<20} {key}", n, 100.0 * *n as f64 / v.checked.max(1) as f64);
            }
        }
        if let Some(mi) = &self.micro {
            for (row, name) in MICRO_NAMES.iter().enumerate() {
                println!("MICRO {:>8.1} ns  n={:>6}  {name}", mi.ns[row] / mi.n[row].max(1) as f64, mi.n[row]);
            }
        }
        for d in &self.differences {
            println!("DIFF {d}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plumbing: a game is timed, the copies run as the first run did (asserted inside), and
    /// the kinds add up to the total.
    #[test]
    fn a_game_is_timed_without_a_difference() {
        let mut s = Speed::default();
        speed_game(5, "lineman", "lineman", AgentKind::Random, 2, &mut s);
        assert!(s.differences.is_empty(), "{:?}", s.differences);
        assert!(s.total.n > 100, "timed {}", s.total.n);
        assert_eq!(s.kinds.values().map(|r| r.n).sum::<u64>(), s.total.n);
        assert!(s.total.fast_mean > 0.0 && s.total.engine_mean > 0.0);
    }
}
