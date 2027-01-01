//! (F17.2 W2) The host carry: class B of `docs/fast/F17_2_MODEL_VIEW.md` (sections 1.4.7, 6.1
//! and 8). History that `Position` drops and the model view needs (the game result, then the
//! inducement sets, blood spots, the dialog carry): written from the fast core's `Rep::Res`
//! records at the engine's write sites (decision 5: not derived from the reports), never read
//! by a rule, not hashed. It rides in the recorder's carry (`reports::RecCarry::host`), so it
//! exists only on recording dice: the search path builds none of it.
//!
//! A fast game entered from the engine starts its carry from the engine's game
//! ([`HostCarry::from_game`]); a game the fast core starts itself starts from the empty carry.
//! The differential runner compares the carry with the engine's game after every recorded apply
//! ([`compare`], `RESULT*` lines of `fast-bench --diff --reports`; counted, never a failure yet).
//!
//! Save and resume (section 2.2): [`HostCarry::to_json`] / [`HostCarry::from_json`], versioned
//! ([`HOST_CARRY_VERSION`]); the decoder checks that what it read writes back the same.

use crate::convert::SlotMap;
use ffb_fast::board::{is_home_slot, Slot, SLOTS};
use ffb_fast::report::{stat, Res};
use ffb_model::model::game::Game;
use ffb_model::model::game_result::{GameResult, PlayerResult};
use ffb_model::model::prayer_state::PrayerState;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The codec's version: a save with another one is refused.
pub const HOST_CARRY_VERSION: u64 = 1;

/// The `PlayerResult` counters by [`stat`] code, as the engine's JSON names them.
pub const STAT_NAMES: [&str; stat::COUNT] = [
    "touchdowns",
    "completions",
    "casualties",
    "interceptions",
    "deflections",
    "landings",
    "blocks",
    "fouls",
    "rushing",
    "passing",
    "playerAwards",
    "turnsPlayed",
    "sppGained",
    "catchesWithAdditionalSpp",
    "completionsWithAdditionalSpp",
    "casualtiesWithAdditionalSpp",
];

/// One player's counters, by [`stat`] code.
pub type Counters = [i32; stat::COUNT];

/// The counters of an engine `PlayerResult`, by [`stat`] code.
pub fn engine_counters(r: &PlayerResult) -> Counters {
    let mut c = [0; stat::COUNT];
    c[stat::TOUCHDOWNS as usize] = r.touchdowns;
    c[stat::COMPLETIONS as usize] = r.completions;
    c[stat::CASUALTIES as usize] = r.casualties;
    c[stat::INTERCEPTIONS as usize] = r.interceptions;
    c[stat::DEFLECTIONS as usize] = r.deflections;
    c[stat::LANDINGS as usize] = r.landings;
    c[stat::BLOCKS as usize] = r.blocks;
    c[stat::FOULS as usize] = r.fouls;
    c[stat::RUSHING as usize] = r.rushing;
    c[stat::PASSING as usize] = r.passing;
    c[stat::PLAYER_AWARDS as usize] = r.player_awards;
    c[stat::TURNS_PLAYED as usize] = r.turns_played;
    c[stat::SPP_GAINED as usize] = r.spp_gained;
    c[stat::CATCHES_WITH_ADDITIONAL_SPP as usize] = r.catches_with_additional_spp;
    c[stat::COMPLETIONS_WITH_ADDITIONAL_SPP as usize] = r.completions_with_additional_spp;
    c[stat::CASUALTIES_WITH_ADDITIONAL_SPP as usize] = r.casualties_with_additional_spp;
    c
}

/// The host carry. A player without an entry has every counter 0 (the engine creates a zero
/// result on read), so an entry that comes back to all zeros is dropped: two carries of the
/// same results are equal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostCarry {
    /// Per slot the `PlayerResult` counters.
    pub players: BTreeMap<Slot, Counters>,
    /// The prayer state's team sets of additional SPP (bit 0 home, bit 1 away), in the order
    /// [`PRAYER_SETS`]: completions, catches, casualties.
    pub spp_teams: [u8; 3],
    /// `PlayerResult::mvp`, a bit per slot.
    pub mvp: u64,
}

/// The names of [`HostCarry::spp_teams`] in the save form.
pub const PRAYER_SETS: [&str; 3] = ["additionalCompletionSppTeams", "additionalCatchSppTeams", "additionalCasSppTeams"];
const COMPLETION_TEAMS: usize = 0;
const CATCH_TEAMS: usize = 1;
/// `SppCalc::mvp_spp(Bb2025)`.
const MVP_SPP: i32 = 4;

impl HostCarry {
    /// One record.
    pub fn apply(&mut self, r: Res) {
        match r {
            Res::Add { slot, stat, n } => self.add(slot, stat, n as i32),
            Res::Completion { slot, prayer_spp } => {
                self.add(slot, stat::COMPLETIONS, 1);
                self.add(slot, stat::SPP_GAINED, 1);
                if self.in_set(COMPLETION_TEAMS, slot) {
                    self.add(slot, stat::COMPLETIONS_WITH_ADDITIONAL_SPP, 1);
                    if prayer_spp {
                        self.add(slot, stat::SPP_GAINED, 1);
                    }
                }
            }
            Res::Catch { slot } => {
                if self.in_set(CATCH_TEAMS, slot) {
                    self.add(slot, stat::CATCHES_WITH_ADDITIONAL_SPP, 1);
                }
            }
            Res::Mvp { slot } => {
                self.mvp |= 1u64 << (slot as usize % SLOTS);
                self.add(slot, stat::PLAYER_AWARDS, 1);
                self.add(slot, stat::SPP_GAINED, MVP_SPP);
            }
        }
    }

    fn in_set(&self, set: usize, slot: Slot) -> bool {
        self.spp_teams[set] >> (!is_home_slot(slot) as u8) & 1 != 0
    }

    fn add(&mut self, slot: Slot, stat: u8, n: i32) {
        let i = stat as usize;
        if i >= stat::COUNT {
            debug_assert!(false, "Res::Add: stat code {stat}");
            return;
        }
        let c = self.players.entry(slot).or_insert([0; stat::COUNT]);
        c[i] += n;
        if c.iter().all(|&v| v == 0) {
            self.players.remove(&slot);
        }
    }

    /// The counters of the player in `slot`.
    pub fn counters(&self, slot: Slot) -> Counters {
        self.players.get(&slot).copied().unwrap_or([0; stat::COUNT])
    }

    /// The carry of a fast game entered from the engine's `game`.
    pub fn from_game(game: &Game, map: &SlotMap) -> HostCarry {
        HostCarry::from_parts(&game.game_result, &game.prayer_state, map)
    }

    /// The carry of a fast game entered from the engine's game: what its result `r` and its
    /// prayer state `p` hold for the players and teams of `map`.
    pub fn from_parts(r: &GameResult, p: &PrayerState, map: &SlotMap) -> HostCarry {
        let mut h = HostCarry { spp_teams: engine_spp_teams(p, map), mvp: engine_mvp(r, map), ..HostCarry::default() };
        for s in 0..SLOTS.min(map.ids.len()) {
            let c = engine_of(r, map, s as Slot);
            if c.iter().any(|&v| v != 0) {
                h.players.insert(s as Slot, c);
            }
        }
        h
    }

    /// The save form: `{"version", "players": [[slot, {name: value}]]}` (non-zero counters only).
    pub fn to_json(&self) -> Value {
        let players: Vec<Value> = self
            .players
            .iter()
            .map(|(&s, c)| {
                let mut o = serde_json::Map::new();
                for (i, &v) in c.iter().enumerate() {
                    if v != 0 {
                        o.insert(STAT_NAMES[i].into(), v.into());
                    }
                }
                json!([s, o])
            })
            .collect();
        let mut v = json!({ "version": HOST_CARRY_VERSION, "players": players });
        for (i, name) in PRAYER_SETS.iter().enumerate() {
            v[*name] = json!(self.spp_teams[i]);
        }
        v["mvp"] = json!((0..SLOTS).filter(|&s| self.mvp >> s & 1 != 0).collect::<Vec<_>>());
        v
    }

    /// Reads [`HostCarry::to_json`]; refuses another version, an unknown name, and a form that
    /// does not write back the same.
    pub fn from_json(v: &Value) -> Result<HostCarry, String> {
        let version = v.get("version").and_then(Value::as_u64).ok_or("host carry: no version")?;
        if version != HOST_CARRY_VERSION {
            return Err(format!("host carry: version {version}, this build reads {HOST_CARRY_VERSION}"));
        }
        let mut h = HostCarry::default();
        for (i, name) in PRAYER_SETS.iter().enumerate() {
            h.spp_teams[i] = v.get(*name).and_then(Value::as_u64).filter(|&b| b < 4).ok_or_else(|| format!("host carry: no {name}"))? as u8;
        }
        for s in v.get("mvp").and_then(Value::as_array).ok_or("host carry: no mvp")? {
            let s = s.as_u64().filter(|&s| (s as usize) < SLOTS).ok_or("host carry: a bad mvp slot")?;
            h.mvp |= 1 << s;
        }
        for p in v.get("players").and_then(Value::as_array).ok_or("host carry: no players")? {
            let slot = p.get(0).and_then(Value::as_u64).filter(|&s| (s as usize) < SLOTS).ok_or("host carry: a bad slot")? as Slot;
            let mut c = [0; stat::COUNT];
            for (k, n) in p.get(1).and_then(Value::as_object).ok_or("host carry: no counters")? {
                let i = STAT_NAMES.iter().position(|x| x == k).ok_or_else(|| format!("host carry: unknown counter {k}"))?;
                c[i] = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("host carry: {k} is no i32"))?;
            }
            if h.players.insert(slot, c).is_some() {
                return Err(format!("host carry: slot {slot} twice"));
            }
        }
        if h.to_json() != *v {
            return Err("host carry: the form does not write back the same".into());
        }
        Ok(h)
    }

    /// Where the carry differs from the engine's game result `r` and prayer state `p`: (slot,
    /// counter name, engine, carry); a prayer set under its name with slot 0 (home) or 32
    /// (away), as 0 / 1.
    pub fn differences(&self, r: &GameResult, p: &PrayerState, map: &SlotMap) -> Vec<(Slot, &'static str, i32, i32)> {
        let mut out = Vec::new();
        let sets = engine_spp_teams(p, map);
        for (i, name) in PRAYER_SETS.iter().enumerate() {
            for t in 0..2 {
                let (e, c) = (sets[i] >> t & 1, self.spp_teams[i] >> t & 1);
                if e != c {
                    out.push(((t as usize * ffb_fast::board::TEAM_SLOTS) as Slot, *name, e as i32, c as i32));
                }
            }
        }
        let mvp = engine_mvp(r, map);
        for s in 0..SLOTS.min(map.ids.len()) {
            let e = engine_of(r, map, s as Slot);
            let c = self.counters(s as Slot);
            for i in 0..stat::COUNT {
                if e[i] != c[i] {
                    out.push((s as Slot, STAT_NAMES[i], e[i], c[i]));
                }
            }
            let (e, c) = (mvp >> s & 1, self.mvp >> s & 1);
            if e != c {
                out.push((s as Slot, "mvp", e as i32, c as i32));
            }
        }
        out
    }
}

/// The engine's `PlayerResult::mvp` as [`HostCarry::mvp`] bits.
fn engine_mvp(r: &GameResult, map: &SlotMap) -> u64 {
    let mut bits = 0u64;
    for s in 0..SLOTS.min(map.ids.len()) {
        let Some(id) = map.id(s as Slot) else { continue };
        let tr = if is_home_slot(s as Slot) { &r.home } else { &r.away };
        if tr.player_result(id).is_some_and(|p| p.mvp) {
            bits |= 1 << s;
        }
    }
    bits
}

/// The prayer state's team sets of additional SPP as [`HostCarry::spp_teams`] bits.
fn engine_spp_teams(p: &PrayerState, map: &SlotMap) -> [u8; 3] {
    let bits = |set: &std::collections::HashSet<String>| (0..2).filter(|&t| set.contains(&map.teams[t])).fold(0u8, |b, t| b | 1 << t);
    [bits(p.get_additional_completion_spp_teams()), bits(p.get_additional_catches_spp_teams()), bits(p.get_additional_cas_spp_teams())]
}

/// The engine's counters of the player in `slot` (zeros for none).
fn engine_of(r: &GameResult, map: &SlotMap, s: Slot) -> Counters {
    let Some(id) = map.id(s) else { return [0; stat::COUNT] };
    let tr = if is_home_slot(s) { &r.home } else { &r.away };
    tr.player_result(id).map(engine_counters).unwrap_or([0; stat::COUNT])
}

// ---------------------------------------------------------------------------------------------
// The comparison with the engine (`fast-bench --diff --reports`).

#[derive(Default)]
struct Tally {
    decisions: u64,
    equal: u64,
    /// Per counter name: decisions where every player agreed, decisions where one did not.
    fields: BTreeMap<&'static str, [u64; 2]>,
    examples: Vec<String>,
}

static TALLY: Mutex<Option<Tally>> = Mutex::new(None);

/// Every name [`HostCarry::differences`] reports under.
fn compared_names() -> impl Iterator<Item = &'static str> {
    STAT_NAMES.into_iter().chain(["mvp"]).chain(PRAYER_SETS)
}

/// The fields whose records are not all written yet (`docs/fast/F17_2_MODEL_VIEW.md` section
/// 8.5): a difference on one of them is counted only. A difference on any other field is a
/// `RESULTFAIL` line, which fails the `fast-bench` run. The commit that finishes a field takes
/// it out of this list.
pub const OPEN_FIELDS: &[&str] = &["casualties"];

const EXAMPLES: usize = 40;

/// Compares the carry after a recorded apply with the engine's game after it.
pub(crate) fn compare(seed: u64, d: usize, h: &HostCarry, game: &Game, map: &SlotMap) {
    let diffs = h.differences(&game.game_result, &game.prayer_state, map);
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.get_or_insert_with(Tally::default);
    t.decisions += 1;
    if diffs.is_empty() {
        t.equal += 1;
    }
    for name in compared_names() {
        let bad = diffs.iter().any(|x| x.1 == name);
        t.fields.entry(name).or_default()[bad as usize] += 1;
    }
    // The example shown is a failing field's when there is one.
    let first = diffs.iter().find(|x| !OPEN_FIELDS.contains(&x.1)).or(diffs.first());
    if let Some(&(s, name, e, c)) = first {
        if t.examples.len() < EXAMPLES {
            t.examples.push(format!("seed {seed} decision {d}: slot {s} ({}) {name}: engine {e} carry {c}", map.id(s).unwrap_or("?")));
        }
    }
}

/// The comparison's lines: `RESULTS` (decisions compared, all equal), a `RESULTFIELD` per
/// counter (`open` for a field of [`OPEN_FIELDS`]), a `RESULTFAIL` per finished field that
/// differed, the first differences (`RESULTDIFF`).
pub fn report() -> String {
    let t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    render(t.as_ref().unwrap_or(&Tally::default()))
}

fn render(t: &Tally) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    writeln!(s, "RESULTS decisions={} equal={}", t.decisions, t.equal).unwrap();
    let mut fails = Vec::new();
    for name in compared_names() {
        let v = t.fields.get(name).copied().unwrap_or_default();
        let open = OPEN_FIELDS.contains(&name);
        writeln!(s, "RESULTFIELD {name} equal={} differences={}{}", v[0], v[1], if open { " open" } else { "" }).unwrap();
        if v[1] > 0 && !open {
            fails.push((name, v[1]));
        }
    }
    for (name, n) in fails {
        writeln!(s, "RESULTFAIL {name} differences={n} (a finished field of the host carry)").unwrap();
    }
    for e in &t.examples {
        writeln!(s, "RESULTDIFF {e}").unwrap();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::Rec;
    use ffb_fast::dice::{Dice, SeededDice};
    use ffb_fast::report::Rep;

    /// A difference on a field outside [`OPEN_FIELDS`] writes a `RESULTFAIL` line (the run fails);
    /// one on an open field is counted only. Every open field is a compared name.
    #[test]
    fn a_finished_field_fails_and_an_open_one_only_counts() {
        for f in OPEN_FIELDS {
            assert!(compared_names().any(|n| n == *f), "{f} is no compared field");
        }
        let finished = compared_names().find(|n| !OPEN_FIELDS.contains(n)).unwrap();
        let mut t = Tally { decisions: 3, equal: 2, ..Tally::default() };
        t.fields.insert(finished, [2, 1]);
        let r = render(&t);
        assert!(r.lines().any(|l| l.starts_with(&format!("RESULTFAIL {finished} differences=1"))), "{r}");
        if let Some(open) = OPEN_FIELDS.first() {
            let mut t = Tally { decisions: 3, equal: 2, ..Tally::default() };
            t.fields.insert(open, [2, 1]);
            let r = render(&t);
            assert!(!r.contains("RESULTFAIL"), "{r}");
            assert!(r.contains(&format!("RESULTFIELD {open} equal=2 differences=1 open")), "{r}");
        }
        assert!(!render(&Tally::default()).contains("RESULTFAIL"));
    }

    fn map() -> SlotMap {
        let mut ids = vec![String::new(); SLOTS];
        ids[0] = "home_01".into();
        ids[3] = "home_04".into();
        ids[40] = "away_09".into();
        SlotMap { ids, teams: ["teamHome".into(), "teamAway".into()], customs: Vec::new(), raise: [Vec::new(), Vec::new()] }
    }

    fn sample() -> HostCarry {
        let mut h = HostCarry { spp_teams: [0, 0, 0], ..HostCarry::default() };
        h.apply(Res::Add { slot: 3, stat: stat::BLOCKS, n: 2 });
        h.apply(Res::Add { slot: 3, stat: stat::RUSHING, n: -4 });
        h.apply(Res::Add { slot: 40, stat: stat::TOUCHDOWNS, n: 1 });
        h.apply(Res::Add { slot: 40, stat: stat::CASUALTIES_WITH_ADDITIONAL_SPP, n: 1 });
        h
    }

    /// Section 2.2: every carry type decodes what it wrote; another version, an unknown name, a
    /// slot twice and a non-canonical form are refused.
    #[test]
    fn the_codec_round_trips_and_checks_itself() {
        let mut h = sample();
        h.spp_teams = [1, 2, 3];
        h.apply(Res::Mvp { slot: 40 });
        assert_eq!((h.mvp, h.counters(40)[stat::SPP_GAINED as usize], h.counters(40)[stat::PLAYER_AWARDS as usize]), (1 << 40, 4, 1));
        let v = h.to_json();
        assert_eq!(HostCarry::from_json(&v).unwrap(), h);
        assert_eq!(HostCarry::from_json(&HostCarry::default().to_json()).unwrap(), HostCarry::default());
        let mut bad = v.clone();
        bad["version"] = json!(HOST_CARRY_VERSION + 1);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("version"));
        let mut bad = v.clone();
        bad["players"][0][1]["yards"] = json!(3);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("unknown counter"));
        let mut bad = v.clone();
        let first = bad["players"][0].clone();
        bad["players"].as_array_mut().unwrap().push(first);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("twice"));
        // A zero written out is not the canonical form.
        let mut bad = v.clone();
        bad["players"][0][1]["fouls"] = json!(0);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("write back"));
    }

    /// A counter that comes back to 0 leaves no entry: equal results, equal carries.
    #[test]
    fn zero_counters_leave_no_entry() {
        let mut h = HostCarry::default();
        h.apply(Res::Add { slot: 5, stat: stat::RUSHING, n: 2 });
        h.apply(Res::Add { slot: 5, stat: stat::RUSHING, n: -2 });
        assert_eq!(h, HostCarry::default());
    }

    /// The carry of an entered game is the engine's; the comparison names what differs.
    #[test]
    fn the_carry_starts_from_the_engines_results_and_compares_with_them() {
        let mut r = GameResult::default();
        r.home.player_result_mut("home_04").blocks = 2;
        r.home.player_result_mut("home_04").rushing = -4;
        r.away.player_result_mut("away_09").touchdowns = 1;
        r.away.player_result_mut("away_09").casualties_with_additional_spp = 1;
        // A zero result the engine created on read is no entry.
        r.home.player_result_mut("home_01");
        let m = map();
        let mut p = PrayerState::default();
        let h = HostCarry::from_parts(&r, &p, &m);
        assert_eq!(h, sample());
        assert!(h.differences(&r, &p, &m).is_empty());
        r.home.player_result_mut("home_01").fouls = 1;
        assert_eq!(h.differences(&r, &p, &m), vec![(0, "fouls", 1, 0)]);
        p.add_get_additional_catches_spp("teamAway");
        assert_eq!(h.differences(&r, &p, &m)[0], (32, "additionalCatchSppTeams", 1, 0));
        assert_eq!(HostCarry::from_parts(&r, &p, &m).spp_teams, [0, 2, 0]);
    }

    /// The completion and the catch: SPP and the prayer teams' extra counters (and SPP only
    /// where the step adds it).
    #[test]
    fn completions_and_catches_follow_the_prayer_sets() {
        let mut h = HostCarry::default();
        h.apply(Res::Completion { slot: 3, prayer_spp: true });
        h.apply(Res::Catch { slot: 4 });
        assert_eq!(h.counters(3)[stat::COMPLETIONS as usize], 1);
        assert_eq!(h.counters(3)[stat::SPP_GAINED as usize], 1);
        assert_eq!(h.counters(3)[stat::COMPLETIONS_WITH_ADDITIONAL_SPP as usize], 0);
        assert_eq!(h.counters(4), [0; stat::COUNT]);
        h.spp_teams = [1, 1, 0];
        h.apply(Res::Completion { slot: 3, prayer_spp: true });
        h.apply(Res::Completion { slot: 3, prayer_spp: false });
        h.apply(Res::Catch { slot: 4 });
        h.apply(Res::Catch { slot: 40 });
        let c = h.counters(3);
        assert_eq!((c[stat::COMPLETIONS as usize], c[stat::SPP_GAINED as usize], c[stat::COMPLETIONS_WITH_ADDITIONAL_SPP as usize]), (3, 4, 2));
        assert_eq!(h.counters(4)[stat::CATCHES_WITH_ADDITIONAL_SPP as usize], 1);
        assert_eq!(h.counters(40), [0; stat::COUNT]);
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
    }

    /// The recorder keeps a `Res` record in its carry, not in its records.
    #[test]
    fn the_recorder_keeps_res_records_in_the_host_carry() {
        let mut d = Rec::new(SeededDice::new(1));
        d.report(Rep::Res(Res::Add { slot: 3, stat: stat::BLOCKS, n: 1 }));
        assert!(d.recs.is_empty());
        assert_eq!(d.carry.host.counters(3)[stat::BLOCKS as usize], 1);
        assert_eq!(crate::reports::engine_json(&[Rep::Res(Res::Add { slot: 3, stat: stat::BLOCKS, n: 1 })], &map()).unwrap(), vec![]);
    }

    /// The names are the engine's JSON names of the counters (`PlayerResult::to_json_value`).
    #[test]
    fn the_counter_names_are_the_engines() {
        let mut r = PlayerResult::default();
        r.touchdowns = 1;
        r.completions = 2;
        r.casualties = 3;
        r.interceptions = 4;
        r.deflections = 5;
        r.landings = 6;
        r.blocks = 7;
        r.fouls = 8;
        r.rushing = 9;
        r.passing = 10;
        r.player_awards = 11;
        r.turns_played = 12;
        r.spp_gained = 13;
        r.catches_with_additional_spp = 14;
        r.completions_with_additional_spp = 15;
        r.casualties_with_additional_spp = 16;
        let c = engine_counters(&r);
        assert_eq!(c.to_vec(), (1..=16).collect::<Vec<i32>>());
    }
}
