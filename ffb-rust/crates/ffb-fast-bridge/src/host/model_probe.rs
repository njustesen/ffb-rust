//! F17.2 W0: the measurement probe `fast-bench --model-probe` (`docs/fast/F17_2_W0_PLAN.md`).
//!
//! `fast-bench --model-probe --matchup HOME,AWAY [--seeds A-B] [--agent random|heuristic|both]`
//! `                          [--timing] [--out FILE]`
//!
//! Plays the existing engine's games (live, no cache, one thread) and measures, at every
//! decision, on the engine's own `Game`:
//!
//! 1. **Sizes** (always): `serde_json::to_vec(&game.to_json_value())` in bytes, whole and per
//!    top-level section (the keys of `Game::to_json_value`: `teamHome`, `teamAway`,
//!    `turnDataHome`, `turnDataAway`, `fieldModel`, `actingPlayer`, `gameResult`, `gameOptions`,
//!    `dialogParameter` when present, and every other key together as `scalars`). The report
//!    list is not a key of the `Game` JSON; its own JSON (`ReportList::to_json_value`) is
//!    measured beside it as `reportList(outside)`. The snapshots of item 4 are measured whole.
//! 2. **Build-cost bracket** (`--timing` only): `Game::clone`, `Game::from_java_json` of
//!    `to_json_value`, the clones of the parts (both teams, the field model, both turn data, the
//!    game result), `SlotMap::of`, `convert::position_of`, the engine's `state_hash`.
//! 3. **Side-file fill** (`--timing` only): each game's actions are recorded, then replayed on a
//!    new engine with no agent, once applying only, once applying and hashing every section of
//!    the `Game` JSON (one 64-bit hash each), so the hash share of the fill is measured. TODO
//!    (W5): the fill proper reads the cache's recordings (`Recorder::rerun`); this replays the
//!    probe's own games, which costs the same per decision but is not run over the cert sets.
//! 4. **Snapshots per apply** (always): `begin_report_snapshots` before each apply and
//!    `take_report_snapshots` after it: the number of model copies the server would sync.
//!
//! Timings are only meaningful on a quiet machine (W0 plan: one thread, `fast` profile, 5
//! interleaved rounds, medians). Nothing here is on a certified path: the mode is its own, and
//! the module is in neither cache key.

use crate::harness::{AgentKind, Player};
use crate::jobs::{GameSpec, Side};
use ffb_engine::game_engine::GameEngine;
use ffb_model::model::game::Game;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

/// The top-level keys of `Game::to_json_value` measured one by one; every other key is a
/// scalar.
const SECTIONS: &[&str] =
    &["teamHome", "teamAway", "turnDataHome", "turnDataAway", "fieldModel", "actingPlayer", "gameResult", "gameOptions", "dialogParameter"];

/// One distribution of values (bytes or ns).
#[derive(Default, Clone)]
struct Dist(Vec<u64>);

impl Dist {
    fn push(&mut self, v: u64) {
        self.0.push(v);
    }

    /// `n=.. min=.. median=.. p99=.. max=.. mean=..` (nearest rank).
    fn line(&self) -> String {
        if self.0.is_empty() {
            return "n=0".to_string();
        }
        let mut v = self.0.clone();
        v.sort_unstable();
        let at = |q: f64| v[(((v.len() as f64) * q).ceil() as usize).saturating_sub(1).min(v.len() - 1)];
        let mean = v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
        format!("n={} min={} median={} p99={} max={} mean={:.0}", v.len(), v[0], at(0.5), at(0.99), v[v.len() - 1], mean)
    }
}

#[derive(Default)]
struct Probe {
    games: u64,
    decisions: u64,
    /// Whole `Game` JSON bytes per decision.
    total: Dist,
    /// Per section: bytes per decision (a decision without the section counts nothing).
    sections: BTreeMap<String, Dist>,
    /// The report list's own JSON per decision (not part of the `Game` JSON).
    report_list: Dist,
    /// Snapshots per apply: count → applies.
    snaps: BTreeMap<usize, u64>,
    applies: u64,
    /// Whole `Game` JSON bytes of each snapshot.
    snap_bytes: Dist,
    /// Sum of the JSON bytes of every decision's game and every snapshot.
    bytes_with_snaps: u64,
    /// `--timing`: ns per decision per measure.
    timings: BTreeMap<&'static str, Dist>,
    /// `position_of` refusals (timed anyway).
    position_of_err: u64,
}

/// The `Game` JSON split into its sections: (name, bytes). `scalars` holds every key not in
/// [`SECTIONS`].
fn section_bytes(game: &Game) -> Result<Vec<(String, Vec<u8>)>, String> {
    let v = game.to_json_value()?;
    let obj = v.as_object().ok_or("Game JSON is not an object")?;
    let mut out = Vec::new();
    let mut scalars = serde_json::Map::new();
    for (k, x) in obj {
        if SECTIONS.contains(&k.as_str()) {
            out.push((k.clone(), serde_json::to_vec(x).map_err(|e| e.to_string())?));
        } else {
            scalars.insert(k.clone(), x.clone());
        }
    }
    out.push(("scalars".to_string(), serde_json::to_vec(&serde_json::Value::Object(scalars)).map_err(|e| e.to_string())?));
    Ok(out)
}

/// FNV-1a 64 of a byte string: the section hash the side file would keep (any 64-bit hash of
/// the canonical bytes costs about the same next to the serialization).
fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The section hashes of a game (what the side file would write per decision).
fn section_hashes(game: &Game) -> Vec<u64> {
    section_bytes(game).map(|s| s.iter().map(|(_, b)| fnv64(b)).collect()).unwrap_or_default()
}

fn time<T>(p: &mut Probe, name: &'static str, f: impl FnOnce() -> T) -> T {
    let t0 = Instant::now();
    let r = black_box(f());
    p.timings.entry(name).or_default().push(t0.elapsed().as_nanos() as u64);
    r
}

/// Item 1 at one decision.
fn measure_sizes(game: &Game, p: &mut Probe) {
    let secs = section_bytes(game).expect("the engine's game writes its JSON");
    let total = serde_json::to_vec(&game.to_json_value().unwrap()).unwrap().len() as u64;
    p.total.push(total);
    p.bytes_with_snaps += total;
    for (k, b) in &secs {
        p.sections.entry(k.clone()).or_default().push(b.len() as u64);
    }
    p.report_list.push(serde_json::to_vec(&game.report_list.to_json_value()).unwrap().len() as u64);
}

/// Item 2 at one decision.
fn measure_build(game: &Game, p: &mut Probe) {
    time(p, "game_clone", || game.clone());
    time(p, "game_from_json(to_json)", || {
        let v = game.to_json_value().unwrap();
        Game::from_java_json(&v).map(|_| ()).map_err(|e| e.to_string())
    });
    time(p, "to_json_value", || game.to_json_value().unwrap());
    time(p, "teams_clone(2)", || (game.team_home.clone(), game.team_away.clone()));
    time(p, "field_model_clone", || game.field_model.clone());
    time(p, "turn_data_clone(2)", || (game.turn_data_home.clone(), game.turn_data_away.clone()));
    time(p, "game_result_clone", || game.game_result.clone());
    let map = time(p, "slot_map_of", || crate::convert::SlotMap::of(game));
    if let Ok(map) = map {
        let r = time(p, "position_of", || crate::convert::position_of(game, &map).is_ok());
        p.position_of_err += (!r) as u64;
    }
    time(p, "state_hash", || ffb_model::util::state_hash::state_hash(game));
    time(p, "section_hashes", || section_hashes(game));
}

/// The game of a job as the bridge builds it (`jobs::new_oracle_game_with`).
fn game_of(seed: u64, spec: &GameSpec) -> ffb_engine::step::GameState {
    crate::jobs::new_oracle_game_with(seed, spec, &[])
}

/// One game: items 1, 2 and 4 live, then (timing) item 3 by replaying its actions.
fn probe_game(seed: u64, spec: &GameSpec, kind: AgentKind, timing: bool, p: &mut Probe) {
    let mut gs = game_of(seed, spec);
    let mut player = Player::new(kind, seed);
    let mut actions = Vec::new();
    for _ in 0..100_000usize {
        if gs.is_finished() || gs.current_prompt().is_none() {
            break;
        }
        p.decisions += 1;
        measure_sizes(&gs.game, p);
        if timing {
            measure_build(&gs.game, p);
        }
        let side = gs.active_side();
        let action = player.act(&gs);
        actions.push((side, action.clone()));
        gs.begin_report_snapshots();
        let r = gs.apply(side, action);
        let snaps = gs.take_report_snapshots();
        p.applies += 1;
        *p.snaps.entry(snaps.len()).or_default() += 1;
        for (g, _) in &snaps {
            let b = serde_json::to_vec(&g.to_json_value().unwrap()).unwrap().len() as u64;
            p.snap_bytes.push(b);
            p.bytes_with_snaps += b;
        }
        if r.is_err() {
            break;
        }
    }
    p.games += 1;
    if !timing {
        return;
    }
    // Item 3: the replay without the agent, bare and with the section hashes.
    for with_hash in [false, true] {
        let mut g = game_of(seed, spec);
        for (side, a) in &actions {
            let t0 = Instant::now();
            let _ = g.apply(*side, a.clone());
            if with_hash {
                black_box(section_hashes(&g.game));
            }
            let ns = t0.elapsed().as_nanos() as u64;
            p.timings.entry(if with_hash { "replay_apply+hashes" } else { "replay_apply" }).or_default().push(ns);
        }
    }
}

/// `fast-bench --model-probe ...` (see the module text). Prints the report and writes it to
/// `--out FILE` when given.
pub fn model_probe_main(args: &[String]) {
    let mut matchup = "lineman,lineman".to_string();
    let (mut first, mut last) = (1u64, 20u64);
    let mut agent = "both".to_string();
    let mut timing = false;
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let value = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--timing" => {
                timing = true;
                i += 1;
                continue;
            }
            "--matchup" => matchup = value,
            "--agent" => agent = value,
            "--out" => out = Some(value),
            "--seeds" => {
                let (a, b) = value.split_once('-').unwrap_or((&value, &value));
                first = a.parse().expect("--seeds A-B");
                last = b.parse().expect("--seeds A-B");
            }
            other => panic!("--model-probe: unknown argument {other}"),
        }
        i += 2;
    }
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    let (h, a) = matchup.split_once(',').expect("--matchup HOME,AWAY");
    let spec = GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() };
    if (spec.home.star.is_some() || spec.away.star.is_some()) && std::env::var_os("FFB_STARS_DIR").is_none() {
        std::env::set_var("FFB_STARS_DIR", crate::jobs::root().join("data/star_players"));
    }
    let kinds: Vec<(&str, AgentKind)> = match agent.as_str() {
        "random" => vec![("random", AgentKind::Random)],
        "heuristic" => vec![("heuristic", AgentKind::Heuristic { temp_scale: 1.0 })],
        "both" => vec![("random", AgentKind::Random), ("heuristic", AgentKind::Heuristic { temp_scale: 1.0 })],
        other => panic!("unknown agent {other}"),
    };
    let wall = Instant::now();
    let mut p = Probe::default();
    for seed in first..=last {
        for (_, k) in &kinds {
            probe_game(seed, &spec, *k, timing, &mut p);
        }
    }
    let text = report(&p, &format!("matchup={matchup} seeds={first}-{last} agent={agent} timing={timing}"), wall.elapsed().as_secs_f64());
    print!("{text}");
    if let Some(f) = out {
        std::fs::write(&f, &text).expect("write --out");
        println!("MODELPROBE wrote {f}");
    }
}

fn report(p: &Probe, what: &str, wall_s: f64) -> String {
    let mut t = String::new();
    writeln!(t, "MODELPROBE {what} games={} decisions={} applies={} wall_s={wall_s:.1}", p.games, p.decisions, p.applies).unwrap();
    writeln!(t, "SIZE game_json_bytes {}", p.total.line()).unwrap();
    for (k, d) in &p.sections {
        writeln!(t, "SIZE section={k} {}", d.line()).unwrap();
    }
    writeln!(t, "SIZE reportList(outside) {}", p.report_list.line()).unwrap();
    writeln!(t, "SIZE snapshot_game_json_bytes {}", p.snap_bytes.line()).unwrap();
    writeln!(
        t,
        "SIZE bytes_per_decision_with_snapshots={:.0}",
        p.bytes_with_snaps as f64 / p.decisions.max(1) as f64
    )
    .unwrap();
    let snaps: u64 = p.snaps.iter().map(|(k, n)| *k as u64 * n).sum();
    writeln!(t, "SNAPSHOTS applies={} snapshots={snaps} mean={:.3}", p.applies, snaps as f64 / p.applies.max(1) as f64).unwrap();
    for (k, n) in &p.snaps {
        writeln!(t, "SNAPSHOTS per_apply={k} applies={n} share={:.4}", *n as f64 / p.applies.max(1) as f64).unwrap();
    }
    for (k, d) in &p.timings {
        writeln!(t, "TIMING_NS {k} {}", d.line()).unwrap();
    }
    if !p.timings.is_empty() {
        writeln!(t, "TIMING position_of_refused={}", p.position_of_err).unwrap();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe runs one short lineman game end to end: sizes at every decision, one snapshot
    /// row per apply, every timing row when asked.
    #[test]
    fn the_probe_measures_a_lineman_game() {
        let spec = GameSpec::plain("lineman", "lineman");
        let mut p = Probe::default();
        probe_game(1, &spec, AgentKind::Random, true, &mut p);
        assert_eq!(p.games, 1);
        assert!(p.decisions > 100);
        assert_eq!(p.total.0.len() as u64, p.decisions);
        assert_eq!(p.snaps.values().sum::<u64>(), p.applies);
        for k in ["teamHome", "teamAway", "fieldModel", "gameResult", "scalars"] {
            assert_eq!(p.sections[k].0.len() as u64, p.decisions, "{k}");
        }
        for k in ["game_clone", "position_of", "state_hash", "replay_apply", "replay_apply+hashes"] {
            assert!(p.timings.contains_key(k), "{k}");
        }
        let text = report(&p, "test", 0.0);
        assert!(text.contains("SNAPSHOTS applies="));
    }
}
