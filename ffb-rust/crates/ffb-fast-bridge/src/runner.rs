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
use ffb_fast::geom::Path;
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::rules::{self, act, Action, Bb25, Ctx};
use ffb_fast::stack::{Entry, Stack};
use ffb_fast::steps::FieldKind;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) type Rules = Bb25<SeededDice>;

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
pub fn load_payload(s: &OracleStep, map: &SlotMap) -> Result<Entry, String> {
    let mut e = s.entry;
    let Some(def) = ffb_fast::steps::def(e.step) else { return Ok(e) };
    // The engine's InitFeeding holds `end_player_action` but does not write it to its JSON
    // (as in Java), so a waiting InitFeeding cannot be loaded.
    if e.step == StepId::InitFeeding {
        return Err("InitFeeding.endPlayerAction is not in the stack JSON".into());
    }
    let obj = s.json.as_object().ok_or("step JSON is not an object")?;
    // `null`, `false`, an empty list or string: the field is not set.
    let unset = |v: &Value| match v {
        Value::Null | Value::Bool(false) => true,
        Value::Array(a) => a.is_empty(),
        Value::String(t) => t.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(true) | Value::Number(_) => false,
    };
    for (key, v) in obj {
        // `stepResult` is the same for every step that waits on the stack.
        if key == "stepId" || key == "label" || key == "stepResult" || def.fields.iter().any(|f| f.json == key) {
            continue;
        }
        // A key the engine step writes and never reads.
        if e.step == StepId::MoveDodge && ffb_fast::steps::move_dodge::WRITTEN_ONLY.contains(&key.as_str()) {
            continue;
        }
        // A field the payload does not hold (listed in the step's `UNSET` or not known at all).
        if !unset(v) {
            return Err(format!("{:?}.{key} is set", e.step));
        }
    }
    for f in def.fields {
        let v = obj.get(f.json).unwrap_or(&Value::Null);
        let bad = || format!("{:?}.{}: {v}", e.step, f.json);
        if !v.is_null() {
            e.phase |= f.phase;
        }
        let word = if f.kind == FieldKind::NonEmpty {
            v.as_array().is_some_and(|a| !a.is_empty()) as i16
        } else if f.kind == FieldKind::Dice {
            let dice = match v {
                Value::Null => Vec::new(),
                _ => v.as_array().ok_or_else(bad)?.iter().map(|d| d.as_i64().map(|d| d as i32)).collect::<Option<Vec<_>>>().ok_or_else(bad)?,
            };
            if dice.len() > 5 || dice.iter().any(|d| !(1..=6).contains(d)) {
                return Err(bad());
            }
            ffb_fast::steps::pack_dice(&dice)
        } else if f.kind == FieldKind::PushbackSquare && !v.is_null() {
            let o = v.as_object().ok_or_else(bad)?;
            let xy = o.get("coordinate").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(bad)?;
            let (x, y) = (xy[0].as_i64().ok_or_else(bad)?, xy[1].as_i64().ok_or_else(bad)?);
            let c = ffb_fast::geom::Coord::new(x as i8, y as i8);
            if !(0..=25).contains(&x) || !(0..=14).contains(&y) || !c.is_on_pitch() {
                return Err(bad());
            }
            let name = o.get("direction").and_then(Value::as_str).ok_or_else(bad)?;
            let dir = ffb_fast::steps::pushback::DIR_NAMES.iter().position(|n| *n == name).ok_or_else(bad)?;
            let flag = |key: &str| o.get(key).and_then(Value::as_bool).ok_or_else(bad);
            let dir = ffb_fast::steps::pushback::DIRS[dir];
            ffb_fast::steps::pushback::square_word(c, dir, flag("homeChoice")?, flag("selected")?, flag("locked")?)
        } else if v.is_null() {
            f.absent
        } else {
            f.bias + match f.kind {
                FieldKind::NonEmpty | FieldKind::Dice | FieldKind::PushbackSquare => 0,
                FieldKind::Bool => v.as_bool().ok_or_else(bad)? as i16,
                FieldKind::Int => i16::try_from(v.as_i64().ok_or_else(bad)?).map_err(|_| bad())?,
                FieldKind::Label => match v.as_str().ok_or_else(bad)? {
                    "" => f.absent,
                    l => label_of_java(l)? as i16,
                },
                FieldKind::Player => map.slot(v.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16,
                FieldKind::Coord => {
                    let xy = v.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    let (x, y) = (xy[0].as_i64().ok_or_else(bad)?, xy[1].as_i64().ok_or_else(bad)?);
                    ffb_fast::geom::Coord::new(x as i8, y as i8).pack()
                }
                FieldKind::PlayerAction => {
                    ffb_model::enums::PlayerAction::for_name_loaded(v.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16
                }
                FieldKind::Names(names) => {
                    let name = v.as_str().ok_or_else(bad)?;
                    names.iter().position(|n| *n == name).ok_or_else(bad)? as i16
                }
            }
        };
        if f.bits == 0 {
            e.p[f.at] = word;
        } else {
            // A packed field: `bits` wide, two's complement, OR-ed into the shared word.
            let mask = (1i32 << f.bits) - 1;
            let cut = word as i32 & mask;
            let signed = if cut >> (f.bits - 1) != 0 { cut - (mask + 1) } else { cut };
            if cut != word as i32 && signed != word as i32 {
                return Err(bad());
            }
            e.p[f.at] |= (cut << f.shift) as i16;
        }
    }
    Ok(e)
}

/// The fast core's action for an engine action; `None` while its kind is not ported.
pub fn action_of(a: &EngineAction, map: &SlotMap) -> Option<Action> {
    match a {
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Move, block_defender_id: None } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::Move as i16))
        }
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Blitz, block_defender_id: None } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::Blitz as i16))
        }
        // A ball or team-mate throw declared without its target: the declaration alone.
        EngineAction::ActivatePlayer {
            player_id,
            player_action:
                choice @ (PlayerActionChoice::Pass
                | PlayerActionChoice::HandOff
                | PlayerActionChoice::ThrowTeamMate
                | PlayerActionChoice::KickTeamMate),
            block_defender_id: None,
        } => {
            let declared = match choice {
                PlayerActionChoice::Pass => ffb_fast::enums::PlayerAction::Pass,
                PlayerActionChoice::HandOff => ffb_fast::enums::PlayerAction::HandOver,
                PlayerActionChoice::ThrowTeamMate => ffb_fast::enums::PlayerAction::ThrowTeamMate,
                _ => ffb_fast::enums::PlayerAction::KickTeamMate,
            };
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, declared as i16))
        }
        EngineAction::SelectPlayer { player_id } => Some(Action::new(act::SELECT_PLAYER, map.slot(player_id)? as i16, 0)),
        EngineAction::Block { defender_id } => Some(Action::new(act::BLOCK, map.slot(defender_id)? as i16, 0)),
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Block, block_defender_id } => {
            let defender = match block_defender_id {
                Some(id) => map.slot(id)? as i16,
                None => ffb_fast::steps::NO_PLAYER,
            };
            Some(Action::new(act::ACTIVATE_BLOCK, map.slot(player_id)? as i16, defender))
        }
        // In a multiple block the choice names its target; that sequence is not ported.
        EngineAction::BlockChoice { die_index, target_id: None } => {
            Some(Action::new(act::BLOCK_CHOICE, i16::try_from(*die_index).ok()?, 0))
        }
        EngineAction::UseReRoll { use_reroll: false } => Some(Action::new(act::DECLINE_RE_ROLL, 0, 0)),
        // The bare accept: the source the step recorded. `UseNamedReRoll` / `UseSkillReRoll`
        // (a source the command names) stay unmapped.
        EngineAction::UseReRoll { use_reroll: true } => Some(Action::new(act::USE_RE_ROLL, 0, 0)),
        EngineAction::PushTo { coord } => Some(Action::new(act::PUSH_TO, crate::convert::coord(*coord).ok()?.pack(), 0)),
        EngineAction::FollowUp { follow_up } => Some(Action::new(act::FOLLOWUP, *follow_up as i16, 0)),
        EngineAction::Move { path } => {
            let squares: Vec<_> = path.iter().map(|c| crate::convert::coord(*c).ok()).collect::<Option<_>>()?;
            Some(Action { path: Path::from_slice(&squares)?, ..Action::new(act::MOVE, 0, 0) })
        }
        EngineAction::BlitzMove { path } => {
            let squares: Vec<_> = path.iter().map(|c| crate::convert::coord(*c).ok()).collect::<Option<_>>()?;
            Some(Action { path: Path::from_slice(&squares)?, ..Action::new(act::BLITZ_MOVE, 0, 0) })
        }
        EngineAction::EndPlayerAction => Some(Action::new(act::END_PLAYER_ACTION, 0, 0)),
        EngineAction::EndTurn => Some(Action::new(act::END_TURN, 0, 0)),
        EngineAction::PlacePlayer { player_id, coord } => {
            Some(Action::new(act::PLACE_PLAYER, map.slot(player_id)? as i16, crate::convert::coord(*coord).ok()?.pack()))
        }
        EngineAction::ConfirmSetup => Some(Action::new(act::CONFIRM_SETUP, 0, 0)),
        EngineAction::KickBall { coord } => Some(Action::new(act::KICK_BALL, crate::convert::coord(*coord).ok()?.pack(), 0)),
        EngineAction::Touchback { player_id } => Some(Action::new(act::TOUCHBACK, map.slot(player_id)? as i16, 0)),
        _ => None,
    }
}

/// The variant name of an engine action (its `Debug` form up to the fields), with what keeps a
/// partly mapped variant out: the OUT reason of an action `action_of` does not map.
pub fn action_name(a: &EngineAction) -> String {
    let d = format!("{a:?}");
    let name = d.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string();
    match a {
        EngineAction::ActivatePlayer { player_action, block_defender_id, .. } => {
            format!("{name} {player_action:?}{}", if block_defender_id.is_some() { " with a defender" } else { "" })
        }
        EngineAction::UseReRoll { use_reroll } => format!("{name} {use_reroll}"),
        EngineAction::BlockChoice { target_id: Some(_), .. } => format!("{name} for a target"),
        EngineAction::UseSkill { skill_id, use_skill } => format!("{name} {skill_id:?} {use_skill}"),
        _ => name,
    }
}

pub(crate) struct Fast {
    pub(crate) m: Machine<Action>,
    pub(crate) ctx: Ctx<SeededDice>,
}

/// The one path the stack steps hold (`moveStack`), for `Ctx::path`. Steps with different
/// paths cannot be held.
fn stack_path(os: &OracleStack) -> Result<Path, String> {
    let mut found: Option<Vec<ffb_fast::geom::Coord>> = None;
    for s in os.current.iter().chain(os.steps.iter()) {
        let Some(list) = s.json.get("moveStack").and_then(|v| v.as_array()) else { continue };
        if list.is_empty() {
            continue;
        }
        let mut squares = Vec::new();
        for c in list {
            // Java `FieldCoordinate.toJsonValue`: `[x, y]`.
            let xy = c.as_array().filter(|a| a.len() == 2).ok_or("moveStack square")?;
            let (x, y) = (xy[0].as_i64().ok_or("moveStack x")?, xy[1].as_i64().ok_or("moveStack y")?);
            squares.push(ffb_fast::geom::Coord::new(x as i8, y as i8));
        }
        match &found {
            Some(have) if *have != squares => return Err("two move stacks".into()),
            _ => found = Some(squares),
        }
    }
    match found {
        Some(squares) => Path::from_slice(&squares).ok_or_else(|| "a long move stack".to_string()),
        None => Ok(Path::EMPTY),
    }
}

fn collections_seed(g: &GameState) -> Result<u64, String> {
    // `JavaRandom` keeps its state private and prints it.
    let d = format!("{:?}", g.game().collections_rng);
    let digits: String = d.split("seed: ").nth(1).unwrap_or("").chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().map_err(|_| format!("collections stream: {d}"))
}

fn loaded(os: &OracleStack, map: &SlotMap) -> Result<(Stack, Option<Entry>), String> {
    let mut stack = Stack::new();
    for s in os.steps.iter().rev() {
        if !stack.push(load_payload(s, map)?) {
            return Err("stack overflow".into());
        }
    }
    Ok((stack, os.current.as_ref().map(|s| load_payload(s, map)).transpose()?))
}

pub(crate) fn enter(g: &GameState, seed: u64, map: &SlotMap) -> Result<Fast, String> {
    let os = oracle_stack(g)?;
    let (stack, current) = loaded(&os, map)?;
    let current = current.ok_or("no waiting step")?;
    if !rules::ported(current.step) {
        return Err(format!("{:?}", current.step));
    }
    if os.self_on_stack {
        return Err("self on stack".into());
    }
    // `StepEndSelecting::move_start` has no JSON key: once InitSelecting has published it, an
    // EndSelecting on the stack cannot be loaded.
    if current.step != StepId::InitSelecting && stack.entries().iter().any(|e| e.step == StepId::EndSelecting) {
        return Err("EndSelecting below a waiting step (moveStart has no JSON key)".into());
    }
    let pos = position_of(g.game(), map)?;
    let dice = SeededDice::resume(seed, g.rng_call_count(), collections_seed(g)?);
    Ok(Fast { m: Machine::at_decision(stack, current), ctx: Ctx { pos, dice, path: stack_path(&os)? } })
}

/// The fast core against the engine at a decision both reached.
pub(crate) fn compare(g: &GameState, f: &Fast, map: &SlotMap) -> Result<(), String> {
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
    let os = oracle_stack(g)?;
    // The squares matter only while a step holds a path (the payloads say which do).
    let want = stack_path(&os)?;
    if !want.is_empty() && want != f.ctx.path {
        return Err(format!("move stack: engine {:?} fast {:?}", want.as_slice(), f.ctx.path.as_slice()));
    }
    let (stack, current) = loaded(&os, map)?;
    // What the engine's step JSON does not carry cannot be compared: `StepEndSelecting` holds
    // `move_start` with no JSON key (the fast step keeps it above bit 0 of its MOVE word). It
    // shows once a step between InitSelecting and EndSelecting waits (a re-roll offer of a
    // negative trait).
    let seen = |e: &Entry| {
        let mut p = e.p;
        if e.step == StepId::EndSelecting {
            p[ffb_fast::steps::end_selecting::MOVE] &= 1;
        }
        // `StepTakeRoot::old_player_state`: no JSON key either.
        if e.step == StepId::TakeRoot {
            p[ffb_fast::steps::take_root::OLD_BASE] = 0;
        }
        p
    };
    let same = |a: &Entry, b: &Entry| {
        a.step == b.step && a.label == b.label && (!rules::ported(a.step) || seen(a) == seen(b))
    };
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
                    let at = f.m.current().map(|e| e.step);
                    out(ledger, format!("action kind: {} at {at:?}", action_name(&action)));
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

    fn a_map() -> SlotMap {
        SlotMap::of(new_oracle_game(1, "lineman", "lineman").game()).unwrap()
    }

    fn load(s: &OracleStep) -> Result<Entry, String> {
        load_payload(s, &a_map())
    }

    /// A field the step's table does not name stops the entry when it is set, and only then.
    #[test]
    fn an_unknown_set_field_refuses_the_step() {
        let step = |json| OracleStep { entry: Entry::new(StepId::GotoLabel), json };
        assert!(load(&step(serde_json::json!({"stepId": "gotoLabel", "gotoLabel": "next", "other": null, "list": []}))).is_ok());
        assert!(load(&step(serde_json::json!({"gotoLabel": "next", "other": 0}))).is_err());
        assert!(load(&step(serde_json::json!({"gotoLabel": "next", "other": true}))).is_err());
        // An unported kind is taken as it is.
        let unported = OracleStep { entry: Entry::new(StepId::Pass), json: serde_json::json!({"other": 3}) };
        assert!(load(&unported).is_ok());
    }

    #[test]
    fn an_init_selecting_payload_loads_from_the_engine_json() {
        use ffb_fast::init_selecting as s;
        use ffb_fast::rules::goto_label;
        let load_payload = |s: &OracleStep| load(s);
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
        assert_eq!(load_payload(&step).unwrap().p[s::DISPATCH], s::dispatch_word(ffb_fast::enums::PlayerAction::BlitzSelect));
    }

    #[test]
    fn a_goto_label_payload_loads_from_the_engine_json() {
        use ffb_fast::rules::goto_label;
        let load_payload = |s: &OracleStep| load(s);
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
