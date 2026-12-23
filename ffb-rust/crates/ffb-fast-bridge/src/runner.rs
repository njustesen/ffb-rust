//! The differential runner (F5.1, F5.3, F5.6): the existing engine plays a whole game; the fast
//! core enters at a decision, plays natively while every step it reaches is ported, and drops
//! out at an unported one. While it is in, its state is compared with the existing engine's at
//! every decision: position, step stack with the ported kinds' payloads, dice counters.

use crate::convert::{diff, position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use crate::stack_convert::{label_of_java, oracle_stack, OracleStack, OracleStep};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::action::PlayerActionChoice;
use ffb_engine::game_engine::GameEngine;
use ffb_engine::step::GameState;
use ffb_fast::dice::SeededDice;
use ffb_fast::enums::{Label, StepId};
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::rules::{self, act, goto_label, Action, Bb25, Ctx};
use ffb_fast::stack::{Entry, Stack};
use std::collections::BTreeMap;

type Rules = Bb25<SeededDice>;

/// What ran where (the coverage ledger).
#[derive(Default, Debug)]
pub struct Ledger {
    pub games: u64,
    pub decisions: u64,
    /// Decisions at which the fast core went in.
    pub entered: u64,
    /// Decisions the fast core answered and reached the next decision equal to the engine.
    pub native: u64,
    /// Why the fast core was out: the step kind (or reason) → times.
    pub out: BTreeMap<String, u64>,
    /// The first difference of each game that had one.
    pub differences: Vec<String>,
}

/// The payload of a ported kind from the engine step's JSON. An unported kind keeps an empty
/// payload: the machine halts before it runs.
pub fn load_payload(s: &OracleStep) -> Result<Entry, String> {
    let mut e = s.entry;
    let j = &s.json;
    let label = |key: &str| -> Result<i16, String> {
        match j.get(key).and_then(|v| v.as_str()) {
            Some(l) if !l.is_empty() => Ok(label_of_java(l)? as i16),
            _ => Ok(Label::None as i16),
        }
    };
    if e.step == StepId::GotoLabel {
        e.p[goto_label::GOTO] = label("gotoLabel")?;
        e.p[goto_label::ALTERNATE] = label("gotoLabelOnBlock")?;
        e.p[goto_label::USE_ALTERNATE] = j.get("useAlternateLabel").and_then(|v| v.as_bool()).unwrap_or(false) as i16;
    }
    if e.step == StepId::InitSelecting {
        use ffb_fast::init_selecting as s;
        let flag = |key: &str| j.get(key).and_then(|v| v.as_bool()).unwrap_or(false) as i16;
        e.p[s::GOTO_ON_END] = label("gotoLabelOnEnd")?;
        e.p[s::DISPATCH] = match j.get("dispatchPlayerAction").and_then(|v| v.as_str()) {
            Some(name) => ffb_model::enums::PlayerAction::for_name_loaded(name)
                .ok_or_else(|| format!("unknown player action {name}"))? as i16,
            None => s::NO_ACTION,
        };
        e.p[s::END_TURN] = flag("endTurn");
        e.p[s::END_PLAYER_ACTION] = flag("endPlayerAction");
        e.p[s::FORCE_GOTO] = flag("forceGotoOnDispatch");
    }
    Ok(e)
}

/// The fast core's action for an engine action; `None` while its kind is not ported.
pub fn action_of(a: &EngineAction, map: &SlotMap) -> Option<Action> {
    match a {
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Move, block_defender_id: None } => {
            Some(Action { kind: act::ACTIVATE, a: map.slot(player_id)? as i16, b: ffb_fast::enums::PlayerAction::Move as i16 })
        }
        _ => None,
    }
}

struct Fast {
    m: Machine<Action>,
    ctx: Ctx<SeededDice>,
}

fn collections_seed(g: &GameState) -> Result<u64, String> {
    // `JavaRandom` keeps its state private and prints it.
    let d = format!("{:?}", g.game().collections_rng);
    let digits: String = d.split("seed: ").nth(1).unwrap_or("").chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().map_err(|_| format!("collections stream: {d}"))
}

fn loaded(os: &OracleStack) -> Result<(Stack, Option<Entry>), String> {
    let mut stack = Stack::new();
    for s in os.steps.iter().rev() {
        if !stack.push(load_payload(s)?) {
            return Err("stack overflow".into());
        }
    }
    Ok((stack, os.current.as_ref().map(load_payload).transpose()?))
}

fn enter(g: &GameState, seed: u64, map: &SlotMap) -> Result<Fast, String> {
    let os = oracle_stack(g)?;
    let (stack, current) = loaded(&os)?;
    let current = current.ok_or("no waiting step")?;
    if !rules::ported(current.step) {
        return Err(format!("{:?}", current.step));
    }
    if os.self_on_stack {
        return Err("self on stack".into());
    }
    let pos = position_of(g.game(), map)?;
    let dice = SeededDice::resume(seed, g.rng_call_count(), collections_seed(g)?);
    Ok(Fast { m: Machine::at_decision(stack, current), ctx: Ctx { pos, dice } })
}

/// The fast core against the engine at a decision both reached.
fn compare(g: &GameState, f: &Fast, map: &SlotMap) -> Result<(), String> {
    let want = position_of(g.game(), map)?;
    let d = diff(&want, &f.ctx.pos, map);
    if !d.is_empty() {
        return Err(d.join("; "));
    }
    if f.ctx.dice.calls != g.rng_call_count() {
        return Err(format!("dice calls: engine {} fast {}", g.rng_call_count(), f.ctx.dice.calls));
    }
    if f.ctx.dice.java_seed() != collections_seed(g)? {
        return Err("collections stream differs".into());
    }
    let (stack, current) = loaded(&oracle_stack(g)?)?;
    let same = |a: &Entry, b: &Entry| a.step == b.step && a.label == b.label && (!rules::ported(a.step) || a.p == b.p);
    match (current.as_ref(), f.m.current()) {
        (Some(a), Some(b)) if same(a, b) => {}
        (a, b) => return Err(format!("waiting step: engine {a:?} fast {b:?}")),
    }
    if stack.len() != f.m.stack.len() {
        return Err(format!("stack depth: engine {} fast {}", stack.len(), f.m.stack.len()));
    }
    for (i, (a, b)) in stack.entries().iter().zip(f.m.stack.entries()).enumerate() {
        if !same(a, b) {
            return Err(format!("stack entry {i}: engine {a:?} fast {b:?}"));
        }
    }
    Ok(())
}

pub fn diff_game(seed: u64, home: &str, away: &str, agent: AgentKind, ledger: &mut Ledger) {
    let mut g = new_oracle_game(seed, home, away);
    let mut p = Player::new(agent, seed);
    let mut fx = Box::new(Fx::new());
    let mut fast: Option<Fast> = None;
    let mut map: Option<SlotMap> = None;
    ledger.games += 1;
    let mut out = |ledger: &mut Ledger, why: String| *ledger.out.entry(why).or_default() += 1;
    for d in 0..100_000usize {
        if g.is_finished() || g.current_prompt().is_none() {
            break;
        }
        ledger.decisions += 1;
        if map.is_none() {
            map = SlotMap::of(g.game()).ok();
        }
        let Some(mp) = map.as_ref() else {
            out(ledger, "no slot map".into());
            break;
        };
        if let Some(f) = &fast {
            match compare(&g, f, mp) {
                Ok(()) => ledger.native += 1,
                Err(e) => {
                    ledger.differences.push(format!("seed {seed} decision {d}: {e}"));
                    return;
                }
            }
        } else {
            match enter(&g, seed, mp) {
                Ok(f) => {
                    ledger.entered += 1;
                    fast = Some(f);
                }
                Err(why) => out(ledger, why),
            }
        }
        let side = g.active_side();
        let action = p.act(&g);
        if let Some(f) = fast.as_mut() {
            let halt = match action_of(&action, mp) {
                Some(a) => f.m.apply::<Rules>(&mut f.ctx, a, &mut fx),
                None => {
                    out(ledger, "action kind".into());
                    Halt::Empty
                }
            };
            match halt {
                Halt::Decision => {}
                Halt::Unported(step) => {
                    out(ledger, format!("{step:?}"));
                    fast = None;
                }
                Halt::Overflow => {
                    ledger.differences.push(format!("seed {seed} decision {d}: buffer overflow"));
                    return;
                }
                Halt::Empty | Halt::Finished => fast = None,
            }
        }
        if g.apply(side, action).is_err() {
            break;
        }
    }
}

impl Ledger {
    pub fn print(&self) {
        println!(
            "FASTDIFF games={} decisions={} entered={} native={} native_pct={:.2} differences={}",
            self.games,
            self.decisions,
            self.entered,
            self.native,
            100.0 * self.native as f64 / self.decisions.max(1) as f64,
            self.differences.len()
        );
        let mut out: Vec<_> = self.out.iter().collect();
        out.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (why, n) in out {
            println!("OUT {n:>8} {why}");
        }
        for d in &self.differences {
            println!("DIFF {d}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plumbing on one game: no difference, every decision accounted for (in, or out with a
    /// reason).
    #[test]
    fn a_game_runs_through_the_runner_without_a_difference() {
        let mut l = Ledger::default();
        diff_game(5, "lineman", "lineman", AgentKind::Random, &mut l);
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(l.decisions > 100);
        let outs: u64 = l.out.values().sum();
        assert!(l.native + outs >= l.decisions, "native {} out {} decisions {}", l.native, outs, l.decisions);
    }

    /// The first native decisions: a plain MOVE declaration answered by the fast core reaches
    /// the next decision equal to the engine (position with move squares, stack, dice), on
    /// lineman and skilled games.
    #[test]
    fn move_declarations_run_natively_without_a_difference() {
        let mut l = Ledger::default();
        for (home, away) in [("lineman", "lineman"), ("skaven", "dwarf"), ("ogre", "wood_elf")] {
            for seed in [5, 6] {
                diff_game(seed, home, away, AgentKind::Random, &mut l);
            }
        }
        l.print();
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(l.native > 1_000, "native {}", l.native);
    }

    #[test]
    fn an_init_selecting_payload_loads_from_the_engine_json() {
        use ffb_fast::init_selecting as s;
        let step = OracleStep {
            entry: Entry::new(StepId::InitSelecting),
            json: serde_json::json!({"gotoLabelOnEnd": "endSelecting", "dispatchPlayerAction": null, "endTurn": false,
                "endPlayerAction": true, "forceGotoOnDispatch": false}),
        };
        let e = load_payload(&step).unwrap();
        assert_eq!(e.p[s::GOTO_ON_END], Label::END_SELECTING as i16);
        assert_eq!(e.p[s::DISPATCH], s::NO_ACTION);
        assert_eq!((e.p[s::END_TURN], e.p[s::END_PLAYER_ACTION], e.p[s::FORCE_GOTO]), (0, 1, 0));
        let step = OracleStep {
            entry: Entry::new(StepId::InitSelecting),
            json: serde_json::json!({"gotoLabelOnEnd": "endSelecting",
                "dispatchPlayerAction": ffb_model::enums::PlayerAction::BlitzSelect.name()}),
        };
        assert_eq!(load_payload(&step).unwrap().p[s::DISPATCH], ffb_fast::enums::PlayerAction::BlitzSelect as i16);
    }

    #[test]
    fn a_goto_label_payload_loads_from_the_engine_json() {
        let s = OracleStep {
            entry: Entry::new(StepId::GotoLabel),
            json: serde_json::json!({"gotoLabel": "next", "gotoLabelOnBlock": "endSelecting", "useAlternateLabel": true}),
        };
        let e = load_payload(&s).unwrap();
        assert_eq!(e.p[goto_label::GOTO], Label::NEXT as i16);
        assert_eq!(e.p[goto_label::ALTERNATE], Label::END_SELECTING as i16);
        assert_eq!(e.p[goto_label::USE_ALTERNATE], 1);
        let s = OracleStep { entry: Entry::new(StepId::GotoLabel), json: serde_json::json!({"gotoLabel": "dodgeAgain", "gotoLabelOnBlock": null}) };
        let e = load_payload(&s).unwrap();
        assert_eq!(e.p[goto_label::GOTO], Label::RETRY_DODGE as i16);
        assert_eq!(e.p[goto_label::ALTERNATE], Label::None as i16);
    }
}
