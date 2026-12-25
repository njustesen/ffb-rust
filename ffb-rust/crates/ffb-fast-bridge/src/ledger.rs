//! The coverage ledger (F5.7, docs/fast/COVERAGE_PLAN.md §4): what the existing engine did in
//! each decision interval of a differential game, split by whether the fast core played that
//! interval natively (the comparison at its end passed) or handed it back.
//!
//! An interval is the engine's `apply` of decision `d`; it is native when the runner counted
//! the comparison at decision `d + 1` (or at the end of the game) as native
//! (`runner::diff_game_on` calls [`note_native`]). Counted per interval: the engine's step runs
//! (`ffb_engine::step::take_step_counts`), skill touches (`ffb_model::skill_touch`, the agent's
//! own look-ahead under `suppress`), the prompt answered, the reports added (with kick-off
//! results, prayer rolls and inducement uses by name). Per game: the options the job sets off
//! the base list and the stars it hires, each with the game's native and handed-back intervals.
//! The pregame (before the first decision) goes to the engine total only.
//!
//! `ledger.tsv`: `kind  id  native  handed_back  engine_total`. With `--cache` a ledger game
//! replays the engine's side: a recording keeps each interval's step counts, skill touches,
//! prompt and reports (`cache.rs`), and [`account`] counts them as it counts a live game's.

use crate::convert::SlotMap;
use crate::harness::AgentKind;
use crate::jobs::{new_oracle_game_with, GameSpec};
use crate::runner::{diff_game_on, Ledger};
use crate::view::{prompt_name, EngineSide, Live, Miss, View};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::step::GameState;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

thread_local! {
    /// The decisions whose comparison was native, while a ledger game runs on this thread.
    static NATIVE: RefCell<Option<BTreeSet<usize>>> = const { RefCell::new(None) };
}

/// The runner counted the comparison at decision `k` as native (no-op outside a ledger game).
#[inline]
pub fn note_native(k: usize) {
    NATIVE.with(|n| {
        if let Some(s) = n.borrow_mut().as_mut() {
            s.insert(k);
        }
    });
}

/// `kind, id` → native, handed back, engine total.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct CoverageLedger {
    pub rows: BTreeMap<(String, String), [u64; 3]>,
}

impl CoverageLedger {
    fn add(&mut self, kind: &str, id: &str, native: bool, n: u64) {
        let r = self.rows.entry((kind.to_string(), id.to_string())).or_default();
        if native {
            r[0] += n;
        } else {
            r[1] += n;
        }
        r[2] += n;
    }

    fn add_total(&mut self, kind: &str, id: &str, n: u64) {
        self.rows.entry((kind.to_string(), id.to_string())).or_default()[2] += n;
    }

    fn add_split(&mut self, kind: &str, id: &str, native: u64, handed: u64) {
        let r = self.rows.entry((kind.to_string(), id.to_string())).or_default();
        r[0] += native;
        r[1] += handed;
        r[2] += native + handed;
    }

    pub fn merge(&mut self, o: &CoverageLedger) {
        for (k, v) in &o.rows {
            let r = self.rows.entry(k.clone()).or_default();
            for i in 0..3 {
                r[i] += v[i];
            }
        }
    }

    pub fn tsv(&self) -> String {
        let mut s = String::from("kind\tid\tnative\thanded_back\tengine_total\n");
        for ((k, id), v) in &self.rows {
            s.push_str(&format!("{k}\t{id}\t{}\t{}\t{}\n", v[0], v[1], v[2]));
        }
        s
    }

    /// Reads a `ledger.tsv` (the header line skipped).
    pub fn read_tsv(text: &str) -> Result<CoverageLedger, String> {
        let mut l = CoverageLedger::default();
        for line in text.lines().skip(1).filter(|l| !l.trim().is_empty()) {
            let f: Vec<&str> = line.split('\t').collect();
            let [k, id, a, b, c] = f.as_slice() else { return Err(format!("ledger line: {line}")) };
            let n = |x: &str| x.parse::<u64>().map_err(|_| format!("ledger number: {line}"));
            let r = l.rows.entry((k.to_string(), id.to_string())).or_default();
            r[0] += n(a)?;
            r[1] += n(b)?;
            r[2] += n(c)?;
        }
        Ok(l)
    }
}

/// What the engine did in one interval (live: [`Counting`]; from a recording: `cache.rs`).
#[derive(Default)]
pub(crate) struct Interval {
    pub d: usize,
    pub steps: HashMap<String, u32>,
    /// Skill touches by the skill's name (`{SkillId:?}`).
    pub skills: Vec<(String, u64)>,
    pub prompt: String,
    pub reports: Vec<(&'static str, String)>,
}

/// One report as (kind, id) rows: the report by its id; kick-off results, prayer rolls and
/// inducement uses also by name.
pub(crate) fn report_rows(id: &str, json: Option<&serde_json::Value>, out: &mut Vec<(&'static str, String)>) {
    if let Some(v) = json {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
        match id {
            "kickoffResult" => {
                if let Some(k) = s("kickoffResult") {
                    out.push(("kickoff", k));
                }
            }
            "prayerRoll" => {
                if let Some(n) = v.get("roll").and_then(|x| x.as_i64()) {
                    out.push(("prayer", n.to_string()));
                }
            }
            "inducement" => {
                if let Some(k) = s("inducementType") {
                    out.push(("inducement", k));
                }
            }
            // Not a report: an itemised inducement row ([`inducement_rows`]) as a recording
            // keeps it, the JSON a string (the row's id).
            INDUCEMENT_ROW => {
                if let Some(k) = v.as_str() {
                    out.push(("inducement", k.to_string()));
                }
                return;
            }
            _ => {}
        }
    }
    out.push(("report", id.to_string()));
}

/// The id under which a recording keeps an itemised inducement row among the reports.
pub(crate) const INDUCEMENT_ROW: &str = "~inducementRow";

/// Both teams' inducement sets: (team, type, value, uses) sorted, and the stars on the rosters.
pub(crate) type SetCounts = (Vec<(usize, String, i32, i32)>, usize);

pub(crate) fn set_counts(g: &GameState) -> SetCounts {
    let mut v = Vec::new();
    for (t, td) in [&g.game.turn_data_home, &g.game.turn_data_away].into_iter().enumerate() {
        for i in td.inducement_set.get_inducements() {
            v.push((t, i.type_id.clone(), i.value, i.uses));
        }
    }
    // The set's order is its map's: sorted, a recording's rows are the same in every run
    // (`--cache-confirm` compares them in order).
    v.sort();
    let stars = [&g.game.turn_data_home, &g.game.turn_data_away].iter().map(|td| td.inducement_set.get_star_player_position_ids().len()).sum();
    (v, stars)
}

/// The itemised inducement rows of one interval: each type whose count went up (bought) or
/// whose uses went up (used), once per unit, under the id of the denominator
/// (`data/inducements/bb2025_inducements.json`, [`ledger_id`]). A hired star is the set's
/// `starPlayers` count (one row a star, as `starPlayer`); the stars on the rosters are not
/// counted again.
pub(crate) fn inducement_rows(before: &SetCounts, after: &SetCounts) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (t, id, value, uses) in &after.0 {
        let (v0, u0) = before.0.iter().find(|(t0, id0, _, _)| t0 == t && id0 == id).map(|b| (b.2, b.3)).unwrap_or((0, 0));
        for _ in 0..(value - v0).max(0) + (uses - u0).max(0) {
            out.push(("inducement", ledger_id(id).to_string()));
        }
    }
    out
}

/// The denominator's id of an inducement type: the set's type ids `biasedRef`,
/// `bloodweiserBabes` and `starPlayers` are `biasedReferee`, `bloodweiserKegs` and `starPlayer`
/// there; every other id is the same.
pub fn ledger_id(type_id: &str) -> &str {
    match type_id {
        "biasedRef" => "biasedReferee",
        "bloodweiserBabes" => "bloodweiserKegs",
        "starPlayers" => "starPlayer",
        other => other,
    }
}

/// The reports added since `seen`, as (kind, id) rows ([`report_rows`]).
fn new_reports(g: &GameState, seen: &mut usize) -> Vec<(&'static str, String)> {
    let reports = g.game.report_list.get_reports();
    let mut out = Vec::new();
    for r in &reports[(*seen).min(reports.len())..] {
        report_rows(r.get_id().get_name(), r.to_json().as_ref(), &mut out);
    }
    *seen = reports.len();
    out
}

/// Starts noting the native decisions of a ledger game on this thread ([`note_native`]).
pub(crate) fn natives_begin() {
    NATIVE.with(|n| *n.borrow_mut() = Some(BTreeSet::new()));
}

/// The native decisions noted since [`natives_begin`]; stops noting.
pub(crate) fn natives_end() -> BTreeSet<usize> {
    NATIVE.with(|n| n.borrow_mut().take()).unwrap_or_default()
}

/// The coverage of one game: the pregame to the engine total, each interval native or handed
/// back by `natives`, the job's options and stars with the game's intervals.
pub(crate) fn account(pre: &Interval, intervals: &[Interval], natives: &BTreeSet<usize>, spec: &GameSpec, cov: &mut CoverageLedger) {
    for (k, n) in &pre.steps {
        cov.add_total("step", k, *n as u64);
    }
    for (id, n) in &pre.skills {
        cov.add_total("skill", id, *n);
    }
    for (k, id) in &pre.reports {
        cov.add_total(k, id, 1);
    }
    let (mut native_n, mut handed_n) = (0u64, 0u64);
    for iv in intervals {
        let native = natives.contains(&(iv.d + 1));
        if native {
            native_n += 1;
        } else {
            handed_n += 1;
        }
        cov.add("decision", "all", native, 1);
        cov.add("prompt", &iv.prompt, native, 1);
        for (k, n) in &iv.steps {
            cov.add("step", k, native, *n as u64);
        }
        for (id, n) in &iv.skills {
            cov.add("skill", id, native, *n);
        }
        for (k, id) in &iv.reports {
            cov.add(k, id, native, 1);
        }
    }
    // Per game: the options off the base list and the stars, with the game's intervals.
    for (k, v) in spec.options() {
        cov.add_split("option", &format!("{k}={v}"), native_n, handed_n);
    }
    for s in [&spec.home.star, &spec.away.star].into_iter().flatten() {
        cov.add_split("star", s, native_n, handed_n);
    }
}

/// The live engine with the engine's work of each interval written down.
struct Counting<'t> {
    live: Live<'t>,
    intervals: Vec<Interval>,
    d: usize,
    reports_seen: usize,
}

impl EngineSide for Counting<'_> {
    fn game(&self) -> Option<&GameState> {
        self.live.game()
    }
    fn over(&mut self) -> Result<(bool, bool), Miss> {
        self.live.over()
    }
    fn calls(&mut self) -> Result<u64, Miss> {
        self.live.calls()
    }
    fn still_key(&mut self) -> Result<(String, String, String), Miss> {
        self.live.still_key()
    }
    fn prompt_name(&mut self) -> Result<String, Miss> {
        self.live.prompt_name()
    }
    fn covers(&mut self, map: &SlotMap) -> Result<bool, Miss> {
        self.live.covers(map)
    }
    fn slot_map(&mut self) -> Result<Option<SlotMap>, Miss> {
        self.live.slot_map()
    }
    fn view(&mut self, map: &SlotMap) -> Result<View, Miss> {
        self.live.view(map)
    }
    fn act(&mut self, d: usize) -> Result<(TeamSide, EngineAction), Miss> {
        self.d = d;
        // The agent's look-ahead is not the game's: its steps are dropped, its touches not counted.
        let _ = ffb_engine::step::take_step_counts();
        let r = {
            let _quiet = ffb_model::skill_touch::suppress();
            self.live.act(d)
        };
        let _ = ffb_engine::step::take_step_counts();
        r
    }
    fn apply(&mut self, side: TeamSide, action: EngineAction) -> Result<Result<(), (String, String)>, Miss> {
        let prompt = prompt_name(&self.live.g);
        let _ = ffb_engine::step::take_step_counts();
        let _ = ffb_model::skill_touch::take();
        let before = set_counts(&self.live.g);
        let r = self.live.apply(side, action)?;
        let mut reports = new_reports(&self.live.g, &mut self.reports_seen);
        reports.extend(inducement_rows(&before, &set_counts(&self.live.g)));
        self.intervals.push(Interval {
            d: self.d,
            steps: ffb_engine::step::take_step_counts(),
            skills: ffb_model::skill_touch::take().into_iter().map(|(id, n)| (format!("{id:?}"), n)).collect(),
            prompt,
            reports,
        });
        Ok(r)
    }
}

/// `runner::diff_game` for a job, live, with its coverage ledger.
pub fn diff_game_ledger(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, cov: &mut CoverageLedger) {
    ffb_model::skill_touch::set_enabled(true);
    let _ = ffb_engine::step::take_step_counts();
    let _ = ffb_model::skill_touch::take();
    let g = new_oracle_game_with(seed, spec, &[]);
    let pre_steps = ffb_engine::step::take_step_counts();
    let pre_skills = ffb_model::skill_touch::take();
    let tweak = |_: &GameState, _: usize, a: EngineAction| a;
    let mut live = Live::new(seed, "lineman", "lineman", agent, &tweak);
    live.g = g;
    let _ = ffb_engine::step::take_step_counts();
    let _ = ffb_model::skill_touch::take();
    let mut reports_seen = 0;
    let pre_reports = new_reports(&live.g, &mut reports_seen);
    let mut side = Counting { live, intervals: Vec::new(), d: 0, reports_seen };
    natives_begin();
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| diff_game_on(seed, &mut side, ledger)));
    let natives = natives_end();
    let pre = Interval {
        steps: pre_steps,
        skills: pre_skills.into_iter().map(|(id, n)| (format!("{id:?}"), n)).collect(),
        reports: pre_reports,
        ..Interval::default()
    };
    account(&pre, &side.intervals, &natives, spec, cov);
    match ran {
        Ok(Ok(())) => {}
        Ok(Err(m)) => unreachable!("the live engine answers every question: {m:?}"),
        Err(p) => std::panic::resume_unwind(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::diff_game;

    /// The itemised inducement rows: a type bought twice is two rows, a use one, an unchanged
    /// type none, the other team's set apart; a star hired is `starPlayer` once (the set's
    /// `starPlayers`, not again from the roster), and the set ids the denominator names otherwise
    /// take its ids (12-25: `biasedRef`, `bloodweiserBabes`, `starPlayers` had counted as EXTRA
    /// rows beside the denominator's never-reached ids). A recording keeps a row as the report
    /// [`INDUCEMENT_ROW`], which [`report_rows`] gives back as the row alone.
    #[test]
    fn inducements_bought_and_used_are_itemised() {
        let before: SetCounts = (vec![(0, "bribes".into(), 1, 0), (1, "bribes".into(), 1, 0)], 0);
        let after: SetCounts = (
            vec![
                (0, "bribes".into(), 1, 1),
                (1, "bribes".into(), 1, 0),
                (1, "teamMascot".into(), 2, 0),
                (0, "starPlayers".into(), 1, 0),
                (1, "biasedRef".into(), 1, 0),
                (1, "bloodweiserBabes".into(), 1, 0),
            ],
            1,
        );
        let rows = inducement_rows(&before, &after);
        let ids: Vec<&str> = rows.iter().map(|(k, id)| {
            assert_eq!(*k, "inducement");
            id.as_str()
        }).collect();
        assert_eq!(ids, ["bribes", "teamMascot", "teamMascot", "starPlayer", "biasedReferee", "bloodweiserKegs"]);
        assert!(inducement_rows(&after, &after).is_empty());
        let mut out = Vec::new();
        report_rows(INDUCEMENT_ROW, Some(&serde_json::Value::String("starPlayer".into())), &mut out);
        assert_eq!(out, [("inducement", "starPlayer".to_string())]);
        // Every id of the denominator is a type id of the collection under `ledger_id`, or a
        // type the newest collection has.
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/inducements/bb2025_inducements.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        for d in json["inducements"].as_array().unwrap() {
            let id = d["id"].as_str().unwrap();
            assert!(ffb_fast::state::ity::NAMES.iter().any(|n| ledger_id(n) == id), "{id}");
        }
    }

    /// The ledger game gives the runner's own ledger, and its intervals add up: every decision
    /// is one interval, the native ones are the runner's native count.
    #[test]
    fn the_ledger_game_counts_every_interval_once() {
        for (seed, home, away, agent) in
            [(5u64, "lineman", "lineman", AgentKind::Random), (7, "skaven", "dwarf", AgentKind::Heuristic { temp_scale: 1.0 })]
        {
            let spec = GameSpec::plain(home, away);
            let (mut l, mut cov) = (Ledger::default(), CoverageLedger::default());
            diff_game_ledger(seed, &spec, agent, &mut l, &mut cov);
            let mut plain = Ledger::default();
            diff_game(seed, home, away, agent, &mut plain);
            assert_eq!(l, plain);
            let all = cov.rows[&("decision".to_string(), "all".to_string())];
            assert_eq!(all[2], l.decisions, "{home} v {away}");
            assert_eq!(all[0], l.native, "{home} v {away}");
            assert!(cov.rows.keys().any(|(k, id)| k == "step" && id == "InitSelecting"), "{:?}", cov.rows.keys().take(20).collect::<Vec<_>>());
            assert!(home == "lineman" || cov.rows.keys().any(|(k, _)| k == "skill"));
            assert!(cov.rows.keys().any(|(k, _)| k == "kickoff"));
            let back = CoverageLedger::read_tsv(&cov.tsv()).unwrap();
            assert_eq!(back, cov);
        }
    }
}
