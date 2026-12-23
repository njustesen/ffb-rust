//! What the existing engine runs in a game (F5.6, the denominator of the coverage ledger):
//! how often each step kind runs, and which step kinds wait for a command with which prompt.

use crate::harness::{new_oracle_game, AgentKind, Player};
use crate::stack_convert::oracle_stack;
use ffb_engine::game_engine::GameEngine;
use std::collections::BTreeMap;

#[derive(Default, Debug)]
pub struct Census {
    pub games: u64,
    pub decisions: u64,
    /// Step kind (engine `Debug` name) → runs.
    pub runs: BTreeMap<String, u64>,
    /// (waiting step, prompt kind) → decisions.
    pub waits: BTreeMap<(String, String), u64>,
    pub deepest_stack: usize,
    /// Waiting step, command kind and the steps started until the next decision → times.
    pub trails: BTreeMap<String, u64>,
}

fn prompt_kind(p: &ffb_model::prompts::AgentPrompt) -> String {
    let d = format!("{p:?}");
    d.split([' ', '{', '(']).next().unwrap_or("").to_string()
}

pub fn census_game(seed: u64, home: &str, away: &str, agent: AgentKind, c: &mut Census) {
    let _ = ffb_engine::step::take_step_counts();
    let mut g = new_oracle_game(seed, home, away);
    let mut p = Player::new(agent, seed);
    for _ in 0..100_000usize {
        if g.is_finished() {
            break;
        }
        let Some(prompt) = g.current_prompt() else { break };
        let kind = prompt_kind(prompt);
        if let Ok(os) = oracle_stack(&g) {
            c.deepest_stack = c.deepest_stack.max(os.steps.len());
            let step = os.current.map(|s| format!("{:?}", s.entry.step)).unwrap_or_else(|| "-".into());
            *c.waits.entry((step, kind)).or_default() += 1;
        }
        c.decisions += 1;
        let side = g.active_side();
        let action = p.act(&g);
        let at = oracle_stack(&g).ok().and_then(|os| os.current).map(|s| format!("{:?}", s.entry.step)).unwrap_or_default();
        let what = format!("{action:?}");
        let what = what.split([' ', '{', '(']).next().unwrap_or("").to_string();
        g.begin_step_log();
        let failed = g.apply(side, action).is_err();
        let mut trail = format!("{at} <{what}>");
        for (_, line) in g.take_step_log() {
            if let Some(name) = line.strip_prefix("Current Step is ") {
                trail.push(' ');
                trail.push_str(name);
            }
        }
        *c.trails.entry(trail).or_default() += 1;
        if failed {
            break;
        }
    }
    for (k, v) in ffb_engine::step::take_step_counts() {
        *c.runs.entry(k).or_default() += v as u64;
    }
    c.games += 1;
}

impl Census {
    pub fn print(&self) {
        let total: u64 = self.runs.values().sum();
        println!("CENSUS games={} decisions={} step_runs={} deepest_stack={}", self.games, self.decisions, total, self.deepest_stack);
        let mut runs: Vec<_> = self.runs.iter().collect();
        runs.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let mut acc = 0u64;
        for (k, v) in runs {
            acc += v;
            println!("RUN {v:>8} {:>5.1}% {k}", 100.0 * acc as f64 / total.max(1) as f64);
        }
        let mut waits: Vec<_> = self.waits.iter().collect();
        waits.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for ((step, prompt), v) in waits {
            println!("WAIT {v:>8} {step} {prompt}");
        }
        let mut trails: Vec<_> = self.trails.iter().collect();
        trails.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (trail, v) in trails.iter().take(60) {
            println!("TRAIL {v:>7} {trail}");
        }
        println!("TRAILS {} kinds", trails.len());
    }
}
