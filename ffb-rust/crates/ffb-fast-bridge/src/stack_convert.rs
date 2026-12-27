//! Engine → fast for the step stack (F3.8, F6.1): the existing engine's current step and stack
//! as fast-core entries (step id and label), each with the JSON of the engine step's fields, from
//! which a ported step kind reads its payload.

use crate::enum_maps::STEP_IDS;
use ffb_engine::factory::step_id_factory::StepIdFactory;
use ffb_engine::step::generator::sequence::labels;
use ffb_engine::step::GameState;
use ffb_fast::enums::{Label, StepId};
use ffb_fast::stack::Entry;
use serde_json::Value;

/// One engine step: its fast-core entry (payload not filled) and the engine's JSON for it.
#[derive(Clone, Debug)]
pub struct OracleStep {
    pub entry: Entry,
    pub json: Value,
}

/// The engine's step state at a decision.
#[derive(Clone, Debug)]
pub struct OracleStack {
    /// The step waiting for a command.
    pub current: Option<OracleStep>,
    /// The stack, top first.
    pub steps: Vec<OracleStep>,
    /// The current step is also the stack top (Swarming's wait).
    pub self_on_stack: bool,
}

fn engine_id(step: StepId) -> ffb_engine::step::StepId {
    STEP_IDS[step as usize].0
}

fn step_of_name(name: &str) -> Result<StepId, String> {
    STEP_IDS
        .iter()
        .find(|(e, _)| StepIdFactory::name_for(*e) == name)
        .map(|(_, f)| *f)
        .ok_or_else(|| format!("unknown step id {name}"))
}

pub fn label_of_java(java: &str) -> Result<Label, String> {
    let rust = labels::from_java(java);
    Label::ALL
        .iter()
        .copied()
        .find(|l| *l != Label::None && l.name() == rust)
        .ok_or_else(|| format!("unknown label {java}"))
}

fn oracle_step(json: Value) -> Result<OracleStep, String> {
    let name = json.get("stepId").and_then(|v| v.as_str()).ok_or("step JSON has no stepId")?;
    let step = step_of_name(name)?;
    let label = match json.get("label").and_then(|v| v.as_str()) {
        Some(l) => label_of_java(l)?,
        None => Label::None,
    };
    Ok(OracleStep { entry: Entry::labelled(step, label), json })
}

/// The engine's step state as its JSON: the current step, the stack top first, whether the
/// current step is also the stack top (`GameState::step_stack_json`).
pub type RawStack = (Option<Value>, Vec<Value>, bool);

/// The key under which a step's JSON carries what the engine step holds outside its JSON
/// (`GameState::step_stack_unsaved_json`, m34), when it holds anything. A BuyInducements entry
/// also carries there whether each team's inducement set holds a bought Josef Bugman (game
/// state, not a step field: `josefBugmanHome` / `josefBugmanAway`).
pub const UNSAVED: &str = "rustUnsaved";

pub fn raw_stack(gs: &GameState) -> RawStack {
    // A step writes the keys of an upstream revision only to data of that revision
    // (`loading_revision`); the fast core is the newest revision, so the stack is written as
    // that.
    let _revision = ffb_model::model::server_revision::LoadingRevision::set(
        ffb_model::model::server_revision::ServerRevision::newest(),
    );
    let (mut current, mut steps, self_on_stack) = gs.step_stack_json();
    let (current_unsaved, steps_unsaved) = gs.step_stack_unsaved_json();
    let josef = |home: bool| {
        let t = if home { &gs.game.turn_data_home } else { &gs.game.turn_data_away };
        t.inducement_set.for_usage(ffb_model::inducement::usage::Usage::BUGMAN).is_some()
    };
    let buy = StepIdFactory::name_for(engine_id(StepId::BuyInducements));
    let merge = |json: &mut Value, mut unsaved: serde_json::Map<String, Value>| {
        if json.get("stepId").and_then(Value::as_str) == Some(buy) {
            unsaved.insert("josefBugmanHome".into(), josef(true).into());
            unsaved.insert("josefBugmanAway".into(), josef(false).into());
        }
        if let (false, Some(obj)) = (unsaved.is_empty(), json.as_object_mut()) {
            obj.insert(UNSAVED.into(), Value::Object(unsaved));
        }
    };
    if let (Some(c), Some(u)) = (current.as_mut(), current_unsaved) {
        merge(c, u);
    }
    for (s, u) in steps.iter_mut().zip(steps_unsaved) {
        merge(s, u);
    }
    (current, steps, self_on_stack)
}

pub fn oracle_stack(gs: &GameState) -> Result<OracleStack, String> {
    oracle_stack_of(raw_stack(gs))
}

/// [`oracle_stack`] of the engine's JSON (a recorded one too, `cache.rs`).
pub fn oracle_stack_of((current, steps, self_on_stack): RawStack) -> Result<OracleStack, String> {
    Ok(OracleStack {
        current: current.map(oracle_step).transpose()?,
        steps: steps.into_iter().map(oracle_step).collect::<Result<_, _>>()?,
        self_on_stack,
    })
}

/// The engine's `step_stack_digest` format for fast-core entries: the current step, then the
/// stack top first, each `stepname:label`.
pub fn digest<'a>(current: Option<&Entry>, top_first: impl Iterator<Item = &'a Entry>, self_on_stack: bool) -> String {
    let norm = |s: &str| s.replace('_', "").to_lowercase();
    let one = |e: &Entry| {
        let label = if e.label == Label::None { "-".to_string() } else { norm(&labels::to_java(e.label.name())) };
        format!("{}:{}", norm(&StepIdFactory::java_constant(engine_id(e.step))), label)
    };
    let mut s = current.map(one).unwrap_or_else(|| "-".to_string());
    if let (true, Some(c)) = (self_on_stack, current) {
        s.push(';');
        s.push_str(&one(c));
    }
    for e in top_first {
        s.push(';');
        s.push_str(&one(e));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{new_oracle_game, AgentKind, Player};
    use ffb_engine::game_engine::GameEngine;
    use ffb_fast::stack::{Stack, STACK_CAP};

    /// At every decision the engine's stack converts, fits the fast stack, and the fast
    /// entries print the engine's own digest.
    #[test]
    fn the_stack_of_every_decision_converts_and_prints_the_engine_digest() {
        let mut deepest = 0;
        for seed in [3u64, 4] {
            let mut g = new_oracle_game(seed, "lineman", "lineman");
            let mut p = Player::new(AgentKind::Random, seed);
            let mut decisions = 0;
            while !g.is_finished() && g.current_prompt().is_some() {
                let os = oracle_stack(&g).unwrap();
                let mut stack = Stack::new();
                for s in os.steps.iter().rev() {
                    assert!(stack.push(s.entry), "stack deeper than {STACK_CAP}");
                }
                deepest = deepest.max(stack.len());
                let got = digest(os.current.as_ref().map(|c| &c.entry), stack.entries().iter().rev(), os.self_on_stack);
                assert_eq!(got, g.step_stack_digest(), "seed {seed} decision {decisions}");
                decisions += 1;
                let side = g.active_side();
                let action = p.act(&g);
                if g.apply(side, action).is_err() {
                    break;
                }
            }
            assert!(decisions > 100);
        }
        assert!(deepest > 5 && deepest < STACK_CAP, "deepest stack {deepest}");
        println!("deepest stack at a decision: {deepest}");
    }
}
