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
}

/// The engine alone: nanoseconds of `apply` per decision.
fn engine_pass(seed: u64, home: &str, away: &str, agent: AgentKind) -> (Vec<u64>, u64) {
    let mut g = new_oracle_game(seed, home, away);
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
    let (mut m, mut c) = copy_of(m0, ctx0);
    for _ in 0..BATCHES {
        let t0 = Instant::now();
        for _ in 0..reps {
            fork_into(&mut m, &mut c, black_box(m0), black_box(ctx0));
            let h = m.apply::<Rules>(&mut c, black_box(a), fx);
            assert!(h == want, "a repetition halted at {h:?}, the first run at {want:?}");
            black_box((&mut m, &mut c));
        }
        let t = t0.elapsed().as_nanos() as f64 / reps as f64;
        sum += t;
        best = best.min(t);
        let t0 = Instant::now();
        for _ in 0..reps {
            fork_into(&mut m, &mut c, black_box(m0), black_box(ctx0));
            black_box((&mut m, &mut c));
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

    let mut g = new_oracle_game(seed, home, away);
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
                    match f.m.apply::<Rules>(&mut f.ctx, a, &mut fx) {
                        Halt::Decision => {
                            let key = format!("{} <- {}", step.map(|s| format!("{s:?}")).unwrap_or_default(), action_name(&action));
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
            let (mean, min, copy) = time_fast(&m0, &ctx0, a, Halt::Decision, reps, &mut fx);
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
            for (key, r) in kinds {
                let k = r.n.max(1) as f64;
                println!("COUNT {:>7} {}  {key}", r.n, r.counts.map(|c| format!("{:>12.1}", c as f64 / k)).join(" "));
            }
        }
        if ffb_fast::counters::ENABLED {
            // The clock per step kind, over every run of the process (the repetitions too). An
            // interval holds the clock's own cost: the COUNT column ns_clock per step.
            let mut rows: Vec<(u64, u64, ffb_fast::enums::StepId)> = ffb_fast::enums::StepId::ALL
                .into_iter()
                .map(|s| {
                    let (ns, n) = ffb_fast::counters::kind_clock(s as usize);
                    (ns, n, s)
                })
                .filter(|r| r.1 > 0)
                .collect();
            rows.sort_by(|a, b| b.0.cmp(&a.0));
            let all: u64 = rows.iter().map(|r| r.0).sum();
            println!("STEPNS {:>6} {:>12} {:>9}  step kind", "pct", "runs", "ns/run");
            for (ns, n, s) in rows.iter().take(45) {
                println!("STEPNS {:>6.1} {:>12} {:>9.1}  {s:?}", 100.0 * *ns as f64 / all.max(1) as f64, n, *ns as f64 / *n as f64);
            }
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
