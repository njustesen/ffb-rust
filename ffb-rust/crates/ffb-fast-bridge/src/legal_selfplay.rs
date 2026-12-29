//! F13: whole games played on the legal lists alone (`fast-bench --selfplay`), the search
//! agent's reference loop and the end-to-end cost with `legal()` included.
//!
//! Each game: `ffb_fast_start::start_game` (no existing engine), then
//! `ffb_fast::legal::selfplay::play_random` (legal → a random listed code → apply on a seed) to
//! the end. A first pass plays every game with the refusal check (a listed code the step turns
//! away ends the game as `Refused`, which must never happen) and counts how the games ended; a
//! second pass, one thread, times the same games without the check.

use crate::jobs::{GameSpec, Side};
use ffb_fast::enums::StepId;
use ffb_fast::game::Game;
use ffb_fast::legal::selfplay::{play_random, End, Pick, Played};
use ffb_fast::legal::{LegalBuf, Scratch};
use ffb_fast::machine::Fx;
use ffb_fast_start::TeamSpec;
use std::collections::BTreeMap;
use std::time::Instant;

/// The buffers of one thread.
pub struct Bufs {
    pub buf: Box<LegalBuf>,
    pub s: Box<Scratch>,
    pub fx: Box<Fx>,
    pub prev: Box<Option<Game>>,
}

impl Bufs {
    pub fn new() -> Bufs {
        let mut s = Box::new(Scratch::new());
        // (m37 r17) `--early-unchecked`: the lists' trials stop at their first die.
        s.early |= EARLY_UNCHECKED.load(std::sync::atomic::Ordering::Relaxed);
        Bufs { buf: Box::new(LegalBuf::new()), s, fx: Box::new(Fx::new()), prev: Box::new(None) }
    }
}

impl Default for Bufs {
    fn default() -> Self {
        Bufs::new()
    }
}

/// One game: the start of `seed`, then the random play with the generator of `seed`. `Err`
/// when the start refuses the teams.
pub fn play(home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], seed: u64, max: u32, pick: Pick, check: bool, b: &mut Bufs) -> Result<Played, String> {
    let (mut g, _) = ffb_fast_start::start_game(home, away, options, seed)?;
    let prev = b.prev.get_or_insert_with(|| g.clone());
    Ok(play_random(&mut g, prev, &mut b.buf, &mut b.s, &mut b.fx, seed ^ 0x5e1f_91a7, max, pick, check))
}

fn step_name(s: StepId) -> String {
    format!("{s:?}")
}

/// The name of an end for the report (the step for the ends that have one).
pub fn end_key(e: &End) -> String {
    match e {
        End::Over(_) => "over".into(),
        End::Unported(s) => format!("unported {s:?}"),
        End::Unsupported(s) => format!("unsupported {s:?}"),
        End::Refused(s) => format!("REFUSED {s:?}"),
        End::Empty(s) => format!("empty list {s:?}"),
        End::Overflow(s) => format!("overflow {s:?}"),
        End::Stopped(s) => format!("stopped {s:?}"),
        End::Capped => "capped".into(),
    }
}

/// The totals of a set of games.
#[derive(Default)]
pub struct Tally {
    pub games: u64,
    pub start_errors: BTreeMap<String, u64>,
    pub ends: BTreeMap<String, u64>,
    pub over: u64,
    pub refused: u64,
    pub decisions: u64,
    pub listed: u64,
    pub fallbacks: u64,
    /// Per end step of the unported / unsupported games.
    pub out_steps: BTreeMap<String, u64>,
    /// Decisions per waiting step kind.
    pub per_step: Vec<u64>,
    /// (12-29) Actions applied per action kind (`act`): what the self-play reaches.
    pub per_kind: Vec<u64>,
}

/// The step of a `StepId` discriminant.
fn step_of(i: usize) -> Option<StepId> {
    StepId::ALL.iter().copied().find(|s| *s as usize == i)
}

impl Tally {
    pub fn add(&mut self, p: &Played) {
        self.games += 1;
        *self.ends.entry(end_key(&p.end)).or_default() += 1;
        self.decisions += p.decisions as u64;
        self.listed += p.listed;
        self.fallbacks += p.fallbacks as u64;
        self.per_step.resize(p.per_step.len(), 0);
        for (i, n) in p.per_step.iter().enumerate() {
            self.per_step[i] += *n as u64;
        }
        self.per_kind.resize(p.per_kind.len(), 0);
        for (i, n) in p.per_kind.iter().enumerate() {
            self.per_kind[i] += *n as u64;
        }
        match p.end {
            End::Over(_) => self.over += 1,
            End::Refused(_) => self.refused += 1,
            End::Unported(s) | End::Unsupported(s) => *self.out_steps.entry(step_name(s)).or_default() += 1,
            _ => {}
        }
    }

    pub fn merge(&mut self, o: &Tally) {
        self.games += o.games;
        for (k, n) in &o.start_errors {
            *self.start_errors.entry(k.clone()).or_default() += n;
        }
        for (k, n) in &o.ends {
            *self.ends.entry(k.clone()).or_default() += n;
        }
        for (k, n) in &o.out_steps {
            *self.out_steps.entry(k.clone()).or_default() += n;
        }
        if self.per_step.len() < o.per_step.len() {
            self.per_step.resize(o.per_step.len(), 0);
        }
        for (i, n) in o.per_step.iter().enumerate() {
            self.per_step[i] += n;
        }
        if self.per_kind.len() < o.per_kind.len() {
            self.per_kind.resize(o.per_kind.len(), 0);
        }
        for (i, n) in o.per_kind.iter().enumerate() {
            self.per_kind[i] += n;
        }
        self.over += o.over;
        self.refused += o.refused;
        self.decisions += o.decisions;
        self.listed += o.listed;
        self.fallbacks += o.fallbacks;
    }

    pub fn lines(&self) -> String {
        let mut s = String::new();
        let mut ends: Vec<(&String, &u64)> = self.ends.iter().collect();
        ends.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (k, n) in ends {
            s.push_str(&format!("SELFPLAY-END {n:>7} {k}\n"));
        }
        for (k, n) in &self.start_errors {
            s.push_str(&format!("SELFPLAY-START-ERROR {n:>7} {k}\n"));
        }
        let mut steps: Vec<(usize, u64)> = self.per_step.iter().copied().enumerate().filter(|p| p.1 > 0).collect();
        steps.sort_by(|a, b| b.1.cmp(&a.1));
        for (i, n) in steps.iter().take(10) {
            s.push_str(&format!(
                "SELFPLAY-STEP {n:>9} {:>5.1}% {:?}\n",
                *n as f64 * 100.0 / self.decisions.max(1) as f64,
                step_of(*i).map(step_name).unwrap_or_else(|| i.to_string())
            ));
        }
        // (12-29) The reach: every waiting step and every action kind played, and the numbers
        // 1 to 101 (the highest `act` kind) never played (some numbers name no kind).
        for (i, n) in steps.iter().skip(10) {
            s.push_str(&format!("SELFPLAY-STEP-ALL {n:>9} {:?}\n", step_of(*i).map(step_name).unwrap_or_else(|| i.to_string())));
        }
        let top = self.per_kind.iter().rposition(|n| *n > 0).unwrap_or(0);
        for (k, n) in self.per_kind.iter().enumerate().filter(|p| *p.1 > 0) {
            s.push_str(&format!("SELFPLAY-KIND {k:>3} {n:>9}\n"));
        }
        let never: Vec<String> = (1..=top.max(101)).filter(|k| self.per_kind.get(*k).copied().unwrap_or(0) == 0).map(|k| k.to_string()).collect();
        s.push_str(&format!("SELFPLAY-KIND-NEVER {}\n", never.join(" ")));
        s.push_str(&format!(
            "SELFPLAY games={} over={} refused={} decisions={} codes/decision={:.1} purchase inputs={}\n",
            self.games,
            self.over,
            self.refused,
            self.decisions,
            self.listed as f64 / self.decisions.max(1) as f64,
            self.fallbacks
        ));
        s
    }
}

type Job = (TeamSpec, TeamSpec, Vec<(String, String)>, u64, String);

/// `--kinds`: the cost of `legal()` per waiting step on the self-play mix, beside the same
/// decision's game copy and apply (one thread; the loop of `play_random` with timers).
#[derive(Default, Clone, Copy)]
struct KindCost {
    decisions: u64,
    codes: u64,
    trials: u64,
    legal_ns: u128,
    copy_ns: u128,
    apply_ns: u128,
    /// `Game::hash` of the decision's game (timed apart, before the copy).
    hash_ns: u128,
    /// The same apply hot, as `--speed` times it: the fastest of four batches of eight forks
    /// applied on the same dice, less the fastest batch of the forks alone.
    apply_hot_ns: u128,
    /// The squares of the action's path (a move code names its whole route).
    squares: u64,
    /// With an acting player on the pitch: one route search of his (`Routes::search` through
    /// the ball, hot: the fastest of four batches of four), its cells and layers, and the move
    /// squares the step computes (`moves::update_move_squares` on a copy of the position, hot).
    searches: u64,
    route_ns: u128,
    cells: u64,
    layers: u64,
    move_squares_ns: u128,
    /// One `legal::trial` of the picked command on the decision's game, hot (what `legal()`
    /// pays per tried code), and the comparison a refused trial ends with on two equal games
    /// (`fastpath::same_machine` and `same_position`, the longest it takes), hot.
    trial_ns: u128,
    cmp_ns: u128,
    /// `legal()` again on the same game, hot: the fastest of four.
    legal_hot_ns: u128,
    /// One more `legal()` with the trials counted and timed (round 4): refused trials,
    /// accepted trials that drew a die, the ticks inside the trials and in the whole call.
    refused: u64,
    rolled: u64,
    trial_ticks: u128,
    legal_ticks: u128,
    /// (m37 r6) Trials of that list stopped early (`Scratch::early`).
    early: u64,
    /// (m37 r21) Of that list's trials, those that compared the machines and those that went
    /// on to compare the positions (`Scratch::cmp`); and `same_machine` alone on two equal
    /// games, hot (part of `cmp_ns`).
    to_mcmp: u64,
    to_pcmp: u64,
    mcmp_ns: u128,
}

/// The time stamp counter's ticks per ns, measured once against `Instant`.
fn ticks_per_ns() -> f64 {
    static TPN: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *TPN.get_or_init(|| {
        let t = Instant::now();
        let k = tsc();
        while t.elapsed().as_millis() < 20 {}
        (tsc() - k) as f64 / t.elapsed().as_nanos() as f64
    })
}

fn tsc() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        unsafe { core::arch::x86_64::_rdtsc() }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        0
    }
}

/// (m37 r21) The parts of a self-play decision, in time stamp counter ticks.
#[derive(Default)]
struct Split {
    games: u64,
    decisions: u64,
    start: u64,
    status: u64,
    legal: u64,
    pick: u64,
    apply: u64,
    total: u64,
    /// `FFB_SPLIT_TOUCH` (see [`split_game`]; the touches count in `rest`).
    touch: u32,
}

impl Split {
    fn line(&self) -> String {
        let tpn = ticks_per_ns();
        let d = self.decisions.max(1) as f64;
        let ns = |t: u64| t as f64 / tpn / d;
        let rest = self.total.saturating_sub(self.start + self.status + self.legal + self.pick + self.apply);
        format!(
            "SELFPLAY-SIZES game={} position={} machine={} scratch={} legalbuf={} routes={} fx={} bytes\nSELFPLAY-SPLIT touch={} games={} decisions={} ns/decision={:.0}: start={:.0} status={:.0} legal={:.0} pick={:.0} apply={:.0} rest={:.0}\n",
            std::mem::size_of::<Game>(),
            std::mem::size_of::<ffb_fast::state::Position>(),
            std::mem::size_of::<ffb_fast::machine::Machine<ffb_fast::rules::Action>>(),
            std::mem::size_of::<Scratch>(),
            std::mem::size_of::<LegalBuf>(),
            std::mem::size_of::<ffb_fast::legal::Routes>(),
            std::mem::size_of::<Fx>(),
            self.touch,
            self.games,
            self.decisions,
            ns(self.total),
            ns(self.start),
            ns(self.status),
            ns(self.legal),
            ns(self.pick),
            ns(self.apply),
            ns(rest)
        )
    }
}

/// `play` with its parts timed into `sp` (no check; the loop of `play_random`).
#[allow(clippy::too_many_arguments)]
fn split_game(home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], seed: u64, max: u32, pick: Pick, b: &mut Bufs, sp: &mut Split) {
    use ffb_fast::dice::SeededDice;
    use ffb_fast::game::Status as GameStatus;
    use ffb_fast::legal::selfplay::{pick_at, Rng};
    use ffb_fast::legal::Status;
    let k0 = tsc();
    let Ok((mut g, _)) = ffb_fast_start::start_game(home, away, options, seed) else { return };
    let k1 = tsc();
    sp.start += k1 - k0;
    sp.games += 1;
    let mut rng = Rng(seed ^ 0x5e1f_91a7);
    for _ in 0..max {
        let a0 = tsc();
        let step = match g.status() {
            GameStatus::Decision(d) => d.step,
            _ => break,
        };
        // (m37 r21, the cold gap) `FFB_SPLIT_TOUCH`: before the timed list, read the given
        // memory once (1 the game, 2 the scratch, 4 the route table, 8 the listed codes), or
        // (16) list once untimed first: which memory a cold list waits for.
        if sp.touch != 0 {
            if sp.touch & 1 != 0 {
                touch(&g);
            }
            if sp.touch & 2 != 0 {
                touch(&*b.s);
            }
            if sp.touch & 4 != 0 {
                touch(&b.buf.routes);
            }
            if sp.touch & 8 != 0 {
                touch(&b.buf.codes[..b.buf.n.max(1)]);
            }
            if sp.touch & 16 != 0 {
                let _ = g.legal(&mut b.buf, &mut b.s);
            }
        }
        let a1 = tsc();
        let dice_seed = rng.next();
        let st = g.legal(&mut b.buf, &mut b.s);
        let a2 = tsc();
        let action = match st {
            Status::Listed if b.buf.n > 0 => {
                let code = pick_at(b.buf.as_slice(), g.pos(), step, pick, &mut rng);
                ffb_fast::legal::decode(code, &b.buf)
            }
            Status::Unsupported(StepId::BuyInducements) => ffb_fast::rules::Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0),
            _ => break,
        };
        let a3 = tsc();
        *g.dice_mut() = SeededDice::new(dice_seed);
        g.apply(action, &mut b.fx);
        let a4 = tsc();
        sp.status += a1 - a0;
        sp.legal += a2 - a1;
        sp.pick += a3 - a2;
        sp.apply += a4 - a3;
        sp.decisions += 1;
    }
    drop(g);
    sp.total += tsc() - k0;
}

/// Reads one byte of every cache line of `x` (the cold-gap measurement of [`split_game`]).
fn touch<T: ?Sized>(x: &T) {
    let p = x as *const T as *const u8;
    let n = std::mem::size_of_val(x);
    let mut sum = 0u8;
    let mut i = 0;
    while i < n {
        // SAFETY: `i < size_of_val(x)`, inside the borrowed value.
        sum = sum.wrapping_add(unsafe { std::ptr::read_volatile(p.add(i)) });
        i += 64;
    }
    std::hint::black_box(sum);
}

#[allow(clippy::too_many_arguments)]
fn kinds_game(
    home: &TeamSpec,
    away: &TeamSpec,
    options: &[(&str, &str)],
    seed: u64,
    max: u32,
    pick: Pick,
    by_action: bool,
    b: &mut Bufs,
    out: &mut BTreeMap<String, KindCost>,
    mut probe: Option<&mut BTreeMap<(String, String), u64>>,
) {
    use ffb_fast::dice::SeededDice;
    use ffb_fast::game::Status as GameStatus;
    use ffb_fast::legal::selfplay::{pick_at, Rng};
    use ffb_fast::legal::Status;
    let Ok((mut g, _)) = ffb_fast_start::start_game(home, away, options, seed) else { return };
    let mut copy = g.clone();
    let mut hot = g.clone();
    let mut routes = Box::new(ffb_fast::legal::Routes::new());
    let mut rng = Rng(seed ^ 0x5e1f_91a7);
    for _ in 0..max {
        let step = match g.status() {
            GameStatus::Decision(d) => d.step,
            _ => return,
        };
        let dice_seed = rng.next();
        let t0 = Instant::now();
        let st = g.legal(&mut b.buf, &mut b.s);
        let legal_ns = t0.elapsed().as_nanos();
        let action = match st {
            Status::Listed if b.buf.n > 0 => {
                let code = pick_at(b.buf.as_slice(), g.pos(), step, pick, &mut rng);
                ffb_fast::legal::decode(code, &b.buf)
            }
            Status::Unsupported(StepId::BuyInducements) => ffb_fast::rules::Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0),
            _ => return,
        };
        let mut key = format!("{step:?}");
        if step == StepId::InitSelecting {
            key.push_str(if g.pos().acting.slot == ffb_fast::board::NO_SLOT { " (select)" } else { " (declared)" });
        }
        if by_action && matches!(step, StepId::InitSelecting | StepId::InitMoving) {
            key.push_str(&format!(" act {}", action.kind));
            let n = action.path.len();
            if n > 0 {
                key.push_str(match n {
                    1 => " 1 sq",
                    2..=3 => " 2-3 sq",
                    _ => " 4+ sq",
                });
            }
        }
        // The hash of the decision's game, hot: the fastest of four batches of sixteen (the
        // clock's own cost is about that of one hash; a loaded machine preempts some batches).
        let mut hash_ns = u128::MAX;
        for _ in 0..4 {
            let th = Instant::now();
            for _ in 0..16 {
                std::hint::black_box(std::hint::black_box(&g).hash());
            }
            hash_ns = hash_ns.min(th.elapsed().as_nanos() / 16);
        }
        // The acting player's route search and move squares, hot.
        let acting = g.pos().acting.slot;
        let searched = acting != ffb_fast::board::NO_SLOT && g.pos().board.coord(acting).is_on_pitch() && g.pos().board.state(acting).is_some();
        let (mut route_ns, mut ms_ns) = (u128::MAX, u128::MAX);
        if searched {
            routes.through_ball = true;
            for _ in 0..4 {
                let t = Instant::now();
                for _ in 0..4 {
                    routes.search(std::hint::black_box(g.pos()));
                }
                route_ns = route_ns.min(t.elapsed().as_nanos() / 4);
                let t = Instant::now();
                for _ in 0..4 {
                    let mut squares = *std::hint::black_box(g.pos());
                    let _ = std::hint::black_box(ffb_fast::moves::update_move_squares(&mut squares, false));
                }
                ms_ns = ms_ns.min(t.elapsed().as_nanos() / 4);
            }
        }
        // The copy of the decision's game, hot: the fastest of four batches of eight (m35: one
        // `Instant` pair around a single copy read 130-140 ns, most of it the clock's own cost
        // and its 100 ns steps on Windows; the batches give the copy's own 40-50 ns).
        let mut copy_ns = u128::MAX;
        for _ in 0..4 {
            let t1 = Instant::now();
            for _ in 0..8 {
                std::hint::black_box(&mut copy).copy_from(std::hint::black_box(&g));
            }
            copy_ns = copy_ns.min(t1.elapsed().as_nanos() / 8);
        }
        // A trial of the picked command, and the comparison of two equal games, hot. The
        // list again, hot (the fastest of four).
        let (mut trial_ns, mut cmp_ns, mut legal_hot_ns, mut mcmp_ns) = (u128::MAX, u128::MAX, u128::MAX, u128::MAX);
        for _ in 0..4 {
            let t = Instant::now();
            std::hint::black_box(g.legal(&mut b.buf, &mut b.s));
            legal_hot_ns = legal_hot_ns.min(t.elapsed().as_nanos());
            let t = Instant::now();
            for _ in 0..4 {
                std::hint::black_box(ffb_fast::legal::trial(g.machine(), g.ctx(), std::hint::black_box(action), &mut b.s));
            }
            trial_ns = trial_ns.min(t.elapsed().as_nanos() / 4);
            let t = Instant::now();
            for _ in 0..4 {
                let same = ffb_fast::fastpath::same_machine(std::hint::black_box(copy.machine()), g.machine())
                    && ffb_fast::fastpath::same_position(std::hint::black_box(copy.pos()), g.pos());
                std::hint::black_box(same);
            }
            cmp_ns = cmp_ns.min(t.elapsed().as_nanos() / 4);
            let k = tsc();
            for _ in 0..16 {
                std::hint::black_box(ffb_fast::fastpath::same_machine(std::hint::black_box(copy.machine()), g.machine()));
            }
            mcmp_ns = mcmp_ns.min(((tsc() - k) as f64 / ticks_per_ns() / 16.0) as u128);
        }
        // The trials of one more list, counted and timed.
        b.s.cmp = [0; 2];
        b.s.refused = 0;
        b.s.rolled = 0;
        b.s.trial_ticks = 0;
        b.s.early_stops = 0;
        let probing = probe.is_some();
        let early_before = b.s.early;
        if probing {
            b.s.early = true;
            b.s.early_probe = true;
            b.s.early_nearest = [0; 256];
            b.s.early_any = [0; 256];
            b.s.early_no_step = 0;
        }
        b.s.time_trials = true;
        let k0 = tsc();
        std::hint::black_box(g.legal(&mut b.buf, &mut b.s));
        let legal_ticks = tsc() - k0;
        b.s.time_trials = false;
        if let Some(p) = probe.as_deref_mut() {
            b.s.early = early_before;
            b.s.early_probe = false;
            let note = |p: &mut BTreeMap<(String, String), u64>, what: String, n: u64| {
                if n > 0 {
                    *p.entry((key.clone(), what)).or_default() += n;
                }
            };
            note(p, "(no step after the die)".into(), b.s.early_no_step as u64);
            for (k, n) in b.s.early_nearest.iter().enumerate() {
                if let Some(st) = StepId::ALL.iter().find(|s| **s as usize == k) {
                    note(p, format!("nearest {st:?}"), *n as u64);
                }
            }
            for (k, n) in b.s.early_any.iter().enumerate() {
                if let Some(st) = StepId::ALL.iter().find(|s| **s as usize == k) {
                    note(p, format!("on stack {st:?}"), *n as u64);
                }
            }
        }
        *g.dice_mut() = SeededDice::new(dice_seed);
        let t2 = Instant::now();
        g.apply(action, &mut b.fx);
        let apply_ns = t2.elapsed().as_nanos();
        // The same apply hot, forked from the decision's game (`copy`) as a search does.
        let (mut best, mut fork_only) = (u128::MAX, u128::MAX);
        for _ in 0..4 {
            let t = Instant::now();
            for _ in 0..8 {
                hot.copy_from(std::hint::black_box(&copy));
                *hot.dice_mut() = SeededDice::new(dice_seed);
                std::hint::black_box(hot.apply(std::hint::black_box(action), &mut b.fx));
            }
            best = best.min(t.elapsed().as_nanos() / 8);
            let t = Instant::now();
            for _ in 0..8 {
                hot.copy_from(std::hint::black_box(&copy));
                *hot.dice_mut() = SeededDice::new(dice_seed);
                std::hint::black_box(&hot);
            }
            fork_only = fork_only.min(t.elapsed().as_nanos() / 8);
        }
        let e = out.entry(key).or_default();
        e.apply_hot_ns += best.saturating_sub(fork_only);
        e.trial_ns += trial_ns;
        e.cmp_ns += cmp_ns;
        e.legal_hot_ns += legal_hot_ns;
        e.refused += b.s.refused;
        e.rolled += b.s.rolled;
        e.early += b.s.early_stops;
        e.to_mcmp += b.s.cmp[0];
        e.to_pcmp += b.s.cmp[1];
        e.mcmp_ns += mcmp_ns;
        e.trial_ticks += b.s.trial_ticks as u128;
        e.legal_ticks += legal_ticks as u128;
        if searched {
            e.searches += 1;
            e.route_ns += route_ns;
            e.cells += routes.len() as u64;
            e.layers += routes.layers as u64;
            e.move_squares_ns += ms_ns;
        }
        e.squares += action.path.len() as u64;
        e.decisions += 1;
        e.codes += b.buf.n as u64;
        e.trials += b.buf.trials as u64;
        e.legal_ns += legal_ns;
        e.copy_ns += copy_ns;
        e.apply_ns += apply_ns;
        e.hash_ns += hash_ns;
    }
}

fn kinds_report(all: &BTreeMap<String, KindCost>) -> String {
    let mut total = KindCost::default();
    for v in all.values() {
        total.decisions += v.decisions;
        total.codes += v.codes;
        total.trials += v.trials;
        total.legal_ns += v.legal_ns;
        total.copy_ns += v.copy_ns;
        total.apply_ns += v.apply_ns;
        total.hash_ns += v.hash_ns;
        total.apply_hot_ns += v.apply_hot_ns;
        total.squares += v.squares;
        total.searches += v.searches;
        total.route_ns += v.route_ns;
        total.cells += v.cells;
        total.layers += v.layers;
        total.move_squares_ns += v.move_squares_ns;
        total.trial_ns += v.trial_ns;
        total.cmp_ns += v.cmp_ns;
        total.legal_hot_ns += v.legal_hot_ns;
        total.refused += v.refused;
        total.rolled += v.rolled;
        total.trial_ticks += v.trial_ticks;
        total.legal_ticks += v.legal_ticks;
        total.early += v.early;
        total.to_mcmp += v.to_mcmp;
        total.to_pcmp += v.to_pcmp;
        total.mcmp_ns += v.mcmp_ns;
    }
    let tpn = ticks_per_ns();
    let mut rows: Vec<(&String, &KindCost)> = all.iter().collect();
    rows.sort_by(|a, b| b.1.legal_ns.cmp(&a.1.legal_ns));
    let mut s = String::from(
        "KINDS step\tdecisions\tshare%\tavg_n\tavg_trials\tlegal_ns\ttime_share%\tcopy_ns\tapply_ns\thash_ns\tapply_hot_ns\tapply_hot_share%\tsquares\tsearch%\troute_ns\tcells\tlayers\tmove_sq_ns\ttrial_ns\tcmp_ns\tlegal_hot_ns\tlegal_hot_share%\trefused\trolled\tns_per_trial\ttrial_time%\tearly\tto_mcmp\tto_pcmp\tmcmp_ns\n",
    );
    let d = |x: u128, n: u64| x as f64 / n.max(1) as f64;
    for (k, v) in rows.iter().chain(std::iter::once(&(&"TOTAL".to_string(), &total))) {
        s.push_str(&format!(
            "KINDS {k}\t{}\t{:.1}\t{:.1}\t{:.1}\t{:.0}\t{:.1}\t{:.0}\t{:.0}\t{:.0}\t{:.0}\t{:.1}\t{:.1}\t{:.0}\t{:.0}\t{:.0}\t{:.1}\t{:.0}\t{:.0}\t{:.0}\t{:.0}\t{:.1}\t{:.1}\t{:.1}\t{:.0}\t{:.1}\t{:.1}\t{:.2}\t{:.2}\t{:.0}\n",
            v.decisions,
            v.decisions as f64 * 100.0 / total.decisions.max(1) as f64,
            d(v.codes as u128, v.decisions),
            d(v.trials as u128, v.decisions),
            d(v.legal_ns, v.decisions),
            v.legal_ns as f64 * 100.0 / total.legal_ns.max(1) as f64,
            d(v.copy_ns, v.decisions),
            d(v.apply_ns, v.decisions),
            d(v.hash_ns, v.decisions),
            d(v.apply_hot_ns, v.decisions),
            v.apply_hot_ns as f64 * 100.0 / total.apply_hot_ns.max(1) as f64,
            d(v.squares as u128, v.decisions),
            v.searches as f64 * 100.0 / v.decisions.max(1) as f64,
            d(v.route_ns, v.searches),
            d(v.cells as u128, v.searches),
            d(v.layers as u128, v.searches),
            d(v.move_squares_ns, v.searches),
            d(v.trial_ns, v.decisions),
            d(v.cmp_ns, v.decisions),
            d(v.legal_hot_ns, v.decisions),
            v.legal_hot_ns as f64 * 100.0 / total.legal_hot_ns.max(1) as f64,
            d(v.refused as u128, v.decisions),
            d(v.rolled as u128, v.decisions),
            v.trial_ticks as f64 / tpn / v.trials.max(1) as f64,
            v.trial_ticks as f64 * 100.0 / v.legal_ticks.max(1) as f64,
            d(v.early as u128, v.decisions),
            d(v.to_mcmp as u128, v.decisions),
            d(v.to_pcmp as u128, v.decisions),
            d(v.mcmp_ns, v.decisions),
        ));
    }
    s
}

/// `--early-probe`: per decision kind, its accepted trials that drew a die by what kept each
/// from an early stop (`EARLY kind  what  trials  per_decision  share_of_rolled%`), and the
/// early stops made (`EARLY kind  stopped ..`).
fn early_report(all: &BTreeMap<String, KindCost>, blk: &BTreeMap<(String, String), u64>) -> String {
    let mut s = String::from("EARLY step\twhat\ttrials\tper_decision\tshare_of_rolled%\n");
    for (k, v) in all {
        let rolled: u64 = blk.iter().filter(|((kk, w), _)| kk == k && (w.starts_with("nearest") || w.starts_with("(no step"))).map(|(_, n)| *n).sum();
        s.push_str(&format!("EARLY {k}\tstopped\t{}\t{:.2}\t-\n", v.early, v.early as f64 / v.decisions.max(1) as f64));
        let mut rows: Vec<(&String, &u64)> = blk.iter().filter(|((kk, _), _)| kk == k).map(|((_, w), n)| (w, n)).collect();
        rows.sort_by(|a, b| b.1.cmp(a.1));
        for (w, n) in rows {
            s.push_str(&format!(
                "EARLY {k}\t{w}\t{n}\t{:.2}\t{:.1}\n",
                *n as f64 / v.decisions.max(1) as f64,
                *n as f64 * 100.0 / rolled.max(1) as f64
            ));
        }
    }
    s
}

/// (m37 r17) `--early-unchecked` ([`Bufs::new`]).
static EARLY_UNCHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn pairs(o: &[(String, String)]) -> Vec<(&str, &str)> {
    o.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

/// `fast-bench --selfplay [--matchups FILE|H:A,H:A] [--seeds A-B] [--threads N] [--max N]
/// [--pick kind|uniform] [--reps N] [--out DIR]`.
pub fn selfplay_bench(args: &[String]) {
    let (mut matchups, mut seeds, mut threads, mut max, mut pick, mut reps) =
        ("lineman:lineman".to_string(), (1u64, 20u64), 1usize, 20_000u32, Pick::Guided, 1u32);
    let mut out_dir = None::<String>;
    let mut kinds = 0u32;
    let mut by_action = false;
    let mut early_probe = false;
    let mut scaling: Vec<usize> = Vec::new();
    let mut cert = false;
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--matchups" | "--matchup" => matchups = v,
            "--seeds" => {
                let (a, b) = v.split_once('-').unwrap_or((&v, &v));
                seeds = (a.parse().expect("--seeds A-B"), b.parse().expect("--seeds A-B"));
            }
            "--threads" => threads = v.parse().expect("--threads N"),
            "--max" => max = v.parse().expect("--max N"),
            "--reps" => reps = v.parse().expect("--reps N"),
            "--kinds" => kinds = v.parse().expect("--kinds N"),
            // `--kinds` rows split by the command's kind and route length at InitSelecting and
            // InitMoving (a flag: no value).
            "--kinds-by-action" => {
                by_action = true;
                i += 1;
                continue;
            }
            // (m37 r6) With `--kinds`: the counted list of each decision runs its trials with
            // the early stop and its probe (`Scratch::early_probe`); EARLY rows per decision
            // kind (a flag: no value).
            "--early-probe" => {
                early_probe = true;
                i += 1;
                continue;
            }
            // (12-29) A certification run: a FAIL line and a non-zero exit unless every game ends over
            // (`cert_failures`). A flag: no value.
            "--cert" => {
                cert = true;
                i += 1;
                continue;
            }
            // (m37 r17) The early stop on, unchecked, as if no blocking post-die site were
            // left: what it would save (a measurement; the verdicts are not checked here, the
            // side check is `--diff --legal-early`). A flag: no value.
            "--early-unchecked" => {
                EARLY_UNCHECKED.store(true, std::sync::atomic::Ordering::Relaxed);
                ffb_fast::legal::enable_early_unchecked();
                i += 1;
                continue;
            }
            // F15.7: games/s at each thread count (`1,2,4,8`): every thread plays the whole job
            // list `--reps` times, no check, all threads at once.
            "--scaling" => scaling = v.split(',').map(|t| t.parse().expect("--scaling N,N,..")).collect(),
            "--out" => out_dir = Some(v),
            "--pick" => {
                pick = match v.as_str() {
                    "kind" => Pick::ByKind,
                    "guided" => Pick::Guided,
                    "uniform" => Pick::Uniform,
                    other => panic!("--pick kind|uniform, not {other}"),
                }
            }
            other => panic!("fast-bench --selfplay: unknown argument {other}"),
        }
        i += 2;
    }
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    crate::start_run::pin_teams_dir();
    let mut cells: Vec<(GameSpec, u64, u64)> = Vec::new();
    if std::path::Path::new(&matchups).is_file() {
        let text = std::fs::read_to_string(&matchups).expect("read --matchups");
        for line in text.lines() {
            if let Some(c) = crate::start_run::matchup_line(line, seeds).unwrap_or_else(|e| panic!("{e}")) {
                cells.push(c);
            }
        }
    } else {
        for m in matchups.split(',').filter(|m| !m.is_empty()) {
            let (h, a) = m.split_once(':').expect("--matchups HOME:AWAY,..");
            cells.push((GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() }, seeds.0, seeds.1));
        }
    }
    if std::env::var_os("FFB_STARS_DIR").is_none() && cells.iter().any(|c| c.0.home.star.is_some() || c.0.away.star.is_some()) {
        std::env::set_var("FFB_STARS_DIR", crate::jobs::root().join("data/star_players"));
    }
    let mut start_errors: BTreeMap<String, u64> = BTreeMap::new();
    let mut jobs: Vec<Job> = Vec::new();
    for (spec, a, b) in &cells {
        match crate::start_run::standalone_inputs(spec) {
            Ok((h, w, o)) => {
                for s in *a..=*b {
                    jobs.push((h.clone(), w.clone(), o.clone(), s, format!("{} v {}", spec.home.text(), spec.away.text())));
                }
            }
            Err(e) => *start_errors.entry(e).or_default() += b - a + 1,
        }
    }
    // Pass 1: every game with the refusal check, `threads` threads.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wall = Instant::now();
    let work = || {
        let mut b = Bufs::new();
        let mut t = Tally::default();
        let mut notes: Vec<String> = Vec::new();
        loop {
            let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some((h, a, o, seed, name)) = jobs.get(idx) else { break };
            // (12-29) A panic (a debug assertion) ends its game, with its seed, not the run.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play(h, a, &pairs(o), *seed, max, pick, true, &mut b)));
            let r = match r {
                Ok(r) => r,
                Err(e) => {
                    let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    let msg: String = msg.chars().take(160).collect();
                    notes.push(format!("SELFPLAY-GAME {name} seed {seed}: PANIC {msg}"));
                    *t.ends.entry(format!("PANIC {}", msg.chars().take(80).collect::<String>())).or_default() += 1;
                    t.games += 1;
                    b = Bufs::new();
                    continue;
                }
            };
            match r {
                Ok(p) => {
                    if !matches!(p.end, End::Over(_)) {
                        notes.push(format!(
                            "SELFPLAY-GAME {name} seed {seed}: {} after {} decisions, last action kind {} a {} b {} path {:?}",
                            end_key(&p.end),
                            p.decisions,
                            p.last.kind,
                            p.last.a,
                            p.last.b,
                            p.last.path.as_slice().iter().map(|c| (c.x, c.y)).collect::<Vec<_>>()
                        ));
                    }
                    t.add(&p);
                }
                Err(e) => *t.start_errors.entry(e).or_default() += 1,
            }
        }
        (t, notes)
    };
    let mut tally = Tally { start_errors, ..Tally::default() };
    let mut notes: Vec<String> = Vec::new();
    std::thread::scope(|s| {
        let hs: Vec<_> =
            (0..threads.max(1)).map(|_| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, &work).expect("spawn")).collect();
        for h in hs {
            let (t, n) = h.join().expect("a worker died");
            tally.merge(&t);
            notes.extend(n);
        }
    });
    notes.sort();
    let check_s = wall.elapsed().as_secs_f64();
    let mut report = String::new();
    for n in notes.iter().take(200) {
        report.push_str(n);
        report.push('\n');
    }
    report.push_str(&tally.lines());
    report.push_str(&format!("SELFPLAY-CHECK wall={check_s:.2}s threads={threads} pick={pick:?} max={max}\n"));
    // (m37 r18 step 4) The start alone, once more over the jobs (the tables kept already) and
    // the forms each game's positions read (its table's 148, and its variant forms).
    if !jobs.is_empty() {
        let (mut n, mut forms_sum, mut forms_max, mut with) = (0u64, 0usize, 0usize, 0u64);
        let t0 = Instant::now();
        for (h, a, o, seed, _) in &jobs {
            if let Ok((g, _)) = ffb_fast_start::start_game(h, a, &pairs(o), *seed) {
                let f = g.pos().players.forms();
                n += 1;
                forms_sum += f;
                forms_max = forms_max.max(f);
                with += (f > ffb_fast::players::FORMS) as u64;
            }
        }
        let us = t0.elapsed().as_secs_f64() * 1e6 / n.max(1) as f64;
        report.push_str(&format!(
            "SELFPLAY-START games={n} start_us={us:.1} forms_mean={:.1} forms_max={forms_max} games_with_variants={with} form_bytes={}\n",
            forms_sum as f64 / n.max(1) as f64,
            std::mem::size_of::<ffb_fast::state::PlayerData>()
        ));
    }
    // Pass 2: one thread, no check, `reps` times: games per second and ns per decision with the
    // start, legal() and the apply included.
    if reps > 0 && !jobs.is_empty() {
        let mut b = Bufs::new();
        let mut decisions = 0u64;
        let mut games = 0u64;
        let t0 = Instant::now();
        for _ in 0..reps {
            for (h, a, o, seed, _) in &jobs {
                if let Ok(p) = play(h, a, &pairs(o), *seed, max, pick, false, &mut b) {
                    decisions += p.decisions as u64;
                    games += 1;
                }
            }
        }
        let s = t0.elapsed().as_secs_f64();
        report.push_str(&format!(
            "SELFPLAY-SPEED games={games} decisions={decisions} wall={s:.3}s games/s={:.1} us/game={:.1} ns/decision={:.0} (start + legal + pick + apply, one thread)\n",
            games as f64 / s,
            s * 1e6 / games.max(1) as f64,
            s * 1e9 / decisions.max(1) as f64
        ));
    }
    // Pass 2a (m37 r21): the same loop once more with its parts timed by the time stamp counter:
    // the game's start, `g.status()`, `legal()`, the pick (with the decode), the apply.
    if reps > 0 && !jobs.is_empty() {
        let mut b = Bufs::new();
        let mut sp = Split { touch: std::env::var("FFB_SPLIT_TOUCH").ok().and_then(|v| v.parse().ok()).unwrap_or(0), ..Split::default() };
        for _ in 0..reps {
            for (h, a, o, seed, _) in &jobs {
                split_game(h, a, &pairs(o), *seed, max, pick, &mut b, &mut sp);
            }
        }
        report.push_str(&sp.line());
    }
    // Pass 2b (`--scaling N,N,..`): the same loop on N threads at once; decisions per second.
    let mut base_rate = 0f64;
    for &n in &scaling {
        let t0 = Instant::now();
        let counts: Vec<(u64, u64)> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..n.max(1))
                .map(|_| {
                    std::thread::Builder::new()
                        .stack_size(64 << 20)
                        .spawn_scoped(s, || {
                            let mut b = Bufs::new();
                            let (mut d, mut g) = (0u64, 0u64);
                            for _ in 0..reps.max(1) {
                                for (h, a, o, seed, _) in &jobs {
                                    if let Ok(p) = play(h, a, &pairs(o), *seed, max, pick, false, &mut b) {
                                        d += p.decisions as u64;
                                        g += 1;
                                    }
                                }
                            }
                            (d, g)
                        })
                        .expect("spawn")
                })
                .collect();
            hs.into_iter().map(|h| h.join().expect("a worker died")).collect()
        });
        let s = t0.elapsed().as_secs_f64();
        let d: u64 = counts.iter().map(|c| c.0).sum();
        let g: u64 = counts.iter().map(|c| c.1).sum();
        let rate = d as f64 / s;
        if base_rate == 0.0 {
            base_rate = rate / n.max(1) as f64;
        }
        report.push_str(&format!(
            "SELFPLAY-SCALING threads={n} games={g} decisions={d} wall={s:.3}s games/s={:.1} decisions/s={:.0} per_thread={:.0} efficiency={:.2}\n",
            g as f64 / s,
            rate,
            rate / n.max(1) as f64,
            rate / n.max(1) as f64 / base_rate
        ));
    }
    // Pass 3 (`--kinds N`): one thread, N times, the cost per waiting step.
    if kinds > 0 && !jobs.is_empty() {
        let mut b = Bufs::new();
        let mut all: BTreeMap<String, KindCost> = BTreeMap::new();
        let mut blk: BTreeMap<(String, String), u64> = BTreeMap::new();
        for _ in 0..kinds {
            for (h, a, o, seed, _) in &jobs {
                kinds_game(h, a, &pairs(o), *seed, max, pick, by_action, &mut b, &mut all, early_probe.then_some(&mut blk));
            }
        }
        report.push_str(&kinds_report(&all));
        if early_probe {
            report.push_str(&early_report(&all, &blk));
        }
    }
    // (m37 r18 step 5) What the form stores hold after the games (the pre-game's prayers append
    // their forms to the table's store, once per distinct form).
    let (tables, forms, bytes) = ffb_fast_start::game_start::store_stats();
    report.push_str(&format!("FORM-STORES tables={tables} forms={forms} bytes={bytes}\n"));
    // (12-29) `--cert`: every game ends over, or in one of the engine's own stalls (`cert_failures`:
    // the step waits without a prompt, nothing is listed); no start error. The purchases are
    // the start's input (empty lists), counted as `purchase inputs`.
    let fail = cert_failures(&tally);
    if cert {
        if fail.is_empty() {
            report.push_str("SELFPLAY-CERT ok\n");
        } else {
            report.push_str(&format!("FAIL {fail}\n"));
        }
    }
    print!("{report}");
    if let Some(d) = &out_dir {
        std::fs::create_dir_all(d).expect("--out DIR");
        std::fs::write(std::path::Path::new(d).join("selfplay.txt"), &report).expect("write selfplay.txt");
    }
    if cert && !fail.is_empty() {
        // A non-zero exit (the fast crates name no process API: ground rule 2).
        panic!("FAIL: a certification self-play: {fail}");
    }
}

/// The reasons a certification self-play fails (empty: none). See `selfplay_bench`.
fn cert_failures(t: &Tally) -> String {
    let mut why = Vec::new();
    for (k, n) in &t.ends {
        // The engine's own stalls, where its step waits without a prompt: the referee's JD-002
        // and a throw-in from inside the pitch (catch_scatter_throw_in.rs, a punt into the crowd).
        if k != "over" && k != "empty list Referee" && k != "empty list CatchScatterThrowIn" {
            why.push(format!("{n} games end {k}"));
        }
    }
    let starts: u64 = t.start_errors.values().sum();
    if starts > 0 {
        why.push(format!("{starts} games do not start"));
    }
    // (12-29, main's option 3) A purchase is a game-start input (the empty list here), not a
    // decision without a list: `purchase inputs` does not fail.
    why.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team(name: &str, side: &str) -> TeamSpec {
        let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
        ffb_fast_io::team(name, side, &[dir], None).expect("team file")
    }

    /// A diagnostic: the game before the first refused code of a lineman game
    /// (`FFB_SELFPLAY_SEED`, default 3).
    #[test]
    #[ignore]
    fn show_a_refusal() {
        let seed = std::env::var("FFB_SELFPLAY_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(3u64);
        let options = ffb_fast_start::data25::BASELINE_OPTIONS;
        let mut b = Bufs::new();
        let side = |var: &str, s: &str| match std::env::var(var) {
            Ok(n) => team(&n, s),
            Err(_) => TeamSpec::lineman(s, "lineman"),
        };
        let p = play(&side("FFB_SELFPLAY_HOME", "home"), &side("FFB_SELFPLAY_AWAY", "away"), options, seed, 20_000, Pick::Guided, true, &mut b)
            .expect("start");
        eprintln!("end {:?} after {} decisions, last {:?}", p.end, p.decisions, p.last);
        if let (End::Refused(_) | End::Stopped(_) | End::Capped, Some(g)) = (p.end, b.prev.as_ref()) {
            let pos = g.pos();
            eprintln!(
                "half {} turns {} {} score {:?}",
                pos.g.half,
                pos.turn[0].turn_nr,
                pos.turn[1].turn_nr,
                pos.g.score
            );
            let slot = pos.acting.slot;
            eprintln!(
                "waiting {:?} acting {slot} action {:?} flags {:#x} move {} at {:?} ma {} ball {:?} in_play {} moving {} turn_mode {:?}",
                g.waiting().map(|e| (e.step, e.phase, e.p)),
                pos.acting.action,
                pos.acting.flags,
                pos.acting.current_move,
                if slot != ffb_fast::board::NO_SLOT { Some(pos.board.coord(slot)) } else { None },
                if slot != ffb_fast::board::NO_SLOT { pos.ma(slot) } else { 0 },
                pos.g.ball,
                pos.g.ball_in_play,
                pos.g.ball_moving,
                pos.g.turn_mode
            );
            let mut buf = Box::new(LegalBuf::new());
            let mut s = Box::new(Scratch::new());
            let st = g.legal(&mut buf, &mut s);
            let kinds: BTreeMap<u8, usize> = buf.as_slice().iter().fold(BTreeMap::new(), |mut m, &c| {
                *m.entry(ffb_fast::legal::kind_of(c)).or_default() += 1;
                m
            });
            eprintln!("list {st:?} n {} kinds {kinds:?} move squares {:?}", buf.n, pos.move_squares.as_slice());
            let w = g.waiting().map(|e| e.step);
            let thrower = pos.g.thrower;
            eprintln!(
                "target {:?} defender {} defender_action {:?} thrower {thrower} thrower_action {:?} pass_coordinate {:?} timeout {} stack {:?}",
                pos.target.map(|t| (t.selected, t.committed)),
                pos.g.defender,
                pos.g.defender_action,
                pos.g.thrower_action,
                pos.g.pass_coordinate,
                pos.g.timeout_enforced,
                (w, g.machine().stack.entries().len())
            );
            for e in g.machine().stack.entries() {
                eprintln!("  stack {:?} phase {} p {:?}", e.step, e.phase, e.p);
            }
        }
    }

    /// F15 round 5 probe (m35): for every listed code at the decisions of random self-play games,
    /// the code run by the step machine alone on a copy (no shortcut, no tail), with the step
    /// after which the first die was drawn, the steps run after it and the time on each side.
    /// `FFB_PROBE_TEAMS` (a teams dir), `FFB_PROBE_HOME` / `FFB_PROBE_AWAY`, `FFB_PROBE_SEEDS`
    /// (`a-b`, default 1-20).
    #[test]
    #[ignore]
    fn probe_where_a_trial_draws_its_first_die() {
        use ffb_fast::dice::{Dice, SeededDice};
        use ffb_fast::game::Status as GameStatus;
        use ffb_fast::legal::selfplay::{pick_at, Rng};
        use ffb_fast::legal::Status;
        use ffb_fast::machine::{Flow, Fx, Halt, Machine, Param, Recv, Steps};
        use ffb_fast::rules::{Action, Bb25, Ctx};
        use ffb_fast::stack::Entry;
        use std::cell::Cell;
        thread_local! {
            static BASE: Cell<u64> = const { Cell::new(0) };
            static DIE_AT: Cell<u64> = const { Cell::new(0) };
            static DIE_STEP: Cell<u16> = const { Cell::new(u16::MAX) };
            static AFTER: Cell<u32> = const { Cell::new(0) };
            static BEFORE: Cell<u32> = const { Cell::new(0) };
        }
        fn note(calls: u64, step: StepId) {
            if DIE_STEP.with(|d| d.get()) == u16::MAX {
                BEFORE.with(|b| b.set(b.get() + 1));
                if calls != BASE.with(|b| b.get()) {
                    DIE_STEP.with(|d| d.set(step as u16));
                    DIE_AT.with(|d| d.set(tsc()));
                }
            } else {
                AFTER.with(|a| a.set(a.get() + 1));
            }
        }
        struct P<D>(std::marker::PhantomData<D>);
        impl<D: Dice> Steps for P<D> {
            type Ctx = Ctx<D>;
            type Action = Action;
            fn ported(step: StepId) -> bool {
                <Bb25<D> as Steps>::ported(step)
            }
            fn start(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
                let f = <Bb25<D> as Steps>::start(ctx, e, fx);
                note(ctx.dice.main_calls(), e.step);
                f
            }
            fn command(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
                let f = <Bb25<D> as Steps>::command(ctx, e, a, fx);
                note(ctx.dice.main_calls(), e.step);
                f
            }
            fn set_param(ctx: &mut Ctx<D>, e: &mut Entry, p: &Param) -> Recv {
                <Bb25<D> as Steps>::set_param(ctx, e, p)
            }
            fn takes(step: StepId, key: ffb_fast::enums::ParamKey) -> bool {
                <Bb25<D> as Steps>::takes(step, key)
            }
            fn on_push(ctx: &mut Ctx<D>, seq: &[Entry]) {
                <Bb25<D> as Steps>::on_push(ctx, seq)
            }
            fn finished(ctx: &Ctx<D>) -> bool {
                <Bb25<D> as Steps>::finished(ctx)
            }
        }
        #[derive(Default)]
        struct Row {
            trials: u64,
            rolled: u64,
            unported: u64,
            unported_after_die: u64,
            ticks: u64,
            ticks_after: u64,
            before: u64,
            after: u64,
            die_steps: BTreeMap<String, u64>,
            counts: [u64; ffb_fast::counters::N],
        }
        let teams = std::env::var("FFB_PROBE_TEAMS").ok();
        let side = |var: &str, s: &str| match (std::env::var(var), &teams) {
            (Ok(n), Some(dir)) => ffb_fast_io::team(&n, s, &[std::path::PathBuf::from(dir)], None).expect("team"),
            (Ok(n), None) => team(&n, s),
            _ => TeamSpec::lineman(s, "lineman"),
        };
        let (home, away) = (side("FFB_PROBE_HOME", "home"), side("FFB_PROBE_AWAY", "away"));
        let seeds = std::env::var("FFB_PROBE_SEEDS").unwrap_or_else(|_| "1-20".into());
        let (a, b) = seeds.split_once('-').unwrap();
        let options = ffb_fast_start::data25::BASELINE_OPTIONS;
        let mut b2 = Bufs::new();
        let mut rows: BTreeMap<String, Row> = BTreeMap::new();
        let mut fx = Box::new(Fx::new());
        let mut m2 = Box::new(Machine::<Action>::new());
        for seed in a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap() {
            let Ok((mut g, _)) = ffb_fast_start::start_game(&home, &away, options, seed) else { continue };
            let mut rng = Rng(seed ^ 0x5e1f_91a7);
            for _ in 0..20_000 {
                let step = match g.status() {
                    GameStatus::Decision(d) => d.step,
                    _ => break,
                };
                let dice_seed = rng.next();
                let action = match g.legal(&mut b2.buf, &mut b2.s) {
                    Status::Listed if b2.buf.n > 0 => {
                        let code = pick_at(b2.buf.as_slice(), g.pos(), step, Pick::Guided, &mut rng);
                        ffb_fast::legal::decode(code, &b2.buf)
                    }
                    Status::Unsupported(StepId::BuyInducements) => ffb_fast::rules::Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0),
                    _ => break,
                };
                let mut key = format!("{step:?}");
                if step == StepId::InitSelecting {
                    key.push_str(if g.pos().acting.slot == ffb_fast::board::NO_SLOT { " (select)" } else { " (declared)" });
                }
                if g.pos().acting.flag(ffb_fast::state::ap::JUMPING) {
                    key.push_str(" jumping");
                }
                let r = rows.entry(key).or_default();
                for &c in b2.buf.as_slice().iter().take(400) {
                    let a = ffb_fast::legal::decode(c, &b2.buf);
                    m2.copy_from(g.machine());
                    let mut c2 = Ctx { pos: g.ctx().pos, dice: g.ctx().dice.clone(), path: g.ctx().path };
                    BASE.with(|x| x.set(c2.dice.main_calls()));
                    DIE_STEP.with(|d| d.set(u16::MAX));
                    AFTER.with(|x| x.set(0));
                    BEFORE.with(|x| x.set(0));
                    let _ = ffb_fast::counters::take();
                    let t0 = tsc();
                    let h = m2.apply_generic::<P<SeededDice>>(&mut c2, a, &mut fx);
                    let t1 = tsc();
                    for (x, y) in r.counts.iter_mut().zip(ffb_fast::counters::take()) {
                        *x += y;
                    }
                    r.trials += 1;
                    r.ticks += t1 - t0;
                    let die = DIE_STEP.with(|d| d.get());
                    r.before += BEFORE.with(|x| x.get()) as u64;
                    if matches!(h, Halt::Unported(_)) {
                        r.unported += 1;
                    }
                    if die != u16::MAX {
                        r.rolled += 1;
                        r.ticks_after += t1 - DIE_AT.with(|d| d.get());
                        r.after += AFTER.with(|x| x.get()) as u64;
                        if matches!(h, Halt::Unported(_)) {
                            r.unported_after_die += 1;
                        }
                        let name = StepId::ALL.iter().find(|s| **s as u16 == die).map(|s| format!("{s:?}")).unwrap_or_default();
                        *r.die_steps.entry(name).or_default() += 1;
                    }
                }
                *g.dice_mut() = SeededDice::new(dice_seed);
                g.apply(action, &mut b2.fx);
            }
        }
        let tpn = ticks_per_ns();
        let mut v: Vec<_> = rows.iter().collect();
        v.sort_by(|x, y| y.1.ticks.cmp(&x.1.ticks));
        for (k, r) in v.iter().take(14) {
            let mut ds: Vec<_> = r.die_steps.iter().collect();
            ds.sort_by(|x, y| y.1.cmp(x.1));
            eprintln!(
                "PROBE {k}: codes {} rolled {} unported {} (after die {}) ns/code {:.0} ns after die/rolled {:.0} steps before {:.1} after/rolled {:.1} first-die steps {:?}",
                r.trials,
                r.rolled,
                r.unported,
                r.unported_after_die,
                r.ticks as f64 / tpn / r.trials.max(1) as f64,
                r.ticks_after as f64 / tpn / r.rolled.max(1) as f64,
                r.before as f64 / r.trials.max(1) as f64,
                r.after as f64 / r.rolled.max(1) as f64,
                &ds[..ds.len().min(5)]
            );
            if ffb_fast::counters::ENABLED {
                let per: Vec<String> = (0..ffb_fast::counters::N)
                    .map(|i| {
                        let v = r.counts[i] as f64 / r.trials.max(1) as f64;
                        let v = if ffb_fast::counters::is_time(i) { v / tpn } else { v };
                        format!("{}={v:.1}", ffb_fast::counters::NAMES[i])
                    })
                    .collect();
                eprintln!("PROBE-COUNTS {k}: {}", per.join(" "));
            }
        }
    }

    /// F15 (hash and fork): at every decision of random games on the legal lists a fork
    /// (`Game::copy_from` into a game of an earlier decision) hashes as its source, and a fork
    /// whose stack lost its fast-path mark (the same entries) hashes the same.
    #[test]
    fn a_fork_hashes_as_its_source_at_every_decision_of_random_games() {
        use ffb_fast::game::Status as GameStatus;
        use ffb_fast::legal::selfplay::{pick_at, Rng};
        use ffb_fast::legal::Status;
        let options = ffb_fast_start::data25::BASELINE_OPTIONS;
        let mut b = Bufs::new();
        let (mut checked, mut marked) = (0u64, 0u64);
        let mut games = vec![(TeamSpec::lineman("home", "lineman"), TeamSpec::lineman("away", "lineman"))];
        for (h, a) in [("human", "orc"), ("skaven", "lizardman"), ("undead", "chaos")] {
            games.push((team(h, "home"), team(a, "away")));
        }
        for (home, away) in &games {
            for seed in 1..=3u64 {
                let Ok((mut g, _)) = ffb_fast_start::start_game(home, away, options, seed) else { continue };
                let mut rng = Rng(seed ^ 0x5e1f_91a7);
                let mut fork = g.clone();
                for _ in 0..3_000 {
                    let step = match g.status() {
                        GameStatus::Decision(d) => d.step,
                        _ => break,
                    };
                    let h = g.hash();
                    fork.copy_from(&g);
                    assert_eq!(fork.hash(), h, "seed {seed}: a fork hashes apart");
                    if g.machine().stack.mark() != 0 {
                        marked += 1;
                        fork.parts_mut().0.stack.set_mark(0);
                        assert_eq!(fork.hash(), h, "seed {seed}: an unmarked copy of a marked stack hashes apart");
                    }
                    checked += 1;
                    let action = match g.legal(&mut b.buf, &mut b.s) {
                        Status::Listed if b.buf.n > 0 => {
                            let code = pick_at(b.buf.as_slice(), g.pos(), step, Pick::Guided, &mut rng);
                            ffb_fast::legal::decode(code, &b.buf)
                        }
                        Status::Unsupported(StepId::BuyInducements) => ffb_fast::rules::Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0),
                        _ => break,
                    };
                    *g.dice_mut() = ffb_fast::dice::SeededDice::new(rng.next());
                    g.apply(action, &mut b.fx);
                }
            }
        }
        eprintln!("hash checks {checked}, of them at a marked stack {marked}");
        assert!(checked > 2_000 && marked > 150, "checked {checked} marked {marked}");
    }

    /// Whole games from the standalone start on the legal lists alone: lineman v lineman and a
    /// sample of team files, random codes (both picks for the lineman games), with the refusal
    /// check. No listed code is ever turned away; every game ends over, or at a step the fast
    /// core does not play (counted).
    #[test]
    fn whole_games_on_the_legal_lists_never_meet_a_refused_code() {
        let options = ffb_fast_start::data25::BASELINE_OPTIONS;
        let mut b = Bufs::new();
        let mut t = Tally::default();
        let lineman = TeamSpec::lineman("home", "lineman");
        let lineman_away = TeamSpec::lineman("away", "lineman");
        for seed in 1..=3u64 {
            for pick in [Pick::Guided, Pick::ByKind] {
                let p = play(&lineman, &lineman_away, options, seed, 20_000, pick, true, &mut b).expect("start");
                assert!(!matches!(p.end, End::Refused(_)), "lineman seed {seed} {pick:?}: {p:?}");
                t.add(&p);
            }
        }
        for (h, a) in [("human", "orc"), ("dwarf", "wood_elf"), ("skaven", "lizardman"), ("undead", "chaos")] {
            let (home, away) = (team(h, "home"), team(a, "away"));
            for seed in 1..=2u64 {
                match play(&home, &away, options, seed, 20_000, Pick::Guided, true, &mut b) {
                    Ok(p) => {
                        assert!(!matches!(p.end, End::Refused(_)), "{h} v {a} seed {seed}: {p:?}");
                        t.add(&p);
                    }
                    Err(e) => *t.start_errors.entry(e).or_default() += 1,
                }
            }
        }
        // The refusals self-play found: an end already flagged at InitPassing (amazon v goblin
        // seed 6), a bomb by a player without Bombardier (necromantic v nurgle seed 1).
        for (h, a, seed) in [("amazon", "goblin", 6u64), ("necromantic", "nurgle", 1)] {
            if let Ok(p) = play(&team(h, "home"), &team(a, "away"), options, seed, 20_000, Pick::Guided, true, &mut b) {
                assert!(!matches!(p.end, End::Refused(_)), "{h} v {a} seed {seed}: {p:?}");
                t.add(&p);
            }
        }
        eprint!("{}", t.lines());
        assert_eq!(t.refused, 0);
        assert!(t.over >= 3, "{}", t.lines());
    }
}
