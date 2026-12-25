//! F12.27: the standalone start held to the existing engine, and timed.
//!
//! - [`standalone_diff`]: the fast game from `ffb_fast_start::start` (no engine involved) is
//!   compared with the engine's game of the same job from decision 0 on (the decision-0
//!   differential), then played with the agent's actions to its end (the whole-game
//!   differential, `runner::diff_game_from`); it is never entered from the engine.
//! - `fast-bench --standalone`: those differentials over matchups and seeds, then (`--reps N`)
//!   the fast core alone, from the start, replaying each game's actions: games per second.

use crate::harness::AgentKind;
use crate::jobs::{live_for, root, GameSpec, Side};
use crate::runner::{diff_game_from, Fast, Ledger, Rules};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::step::GameState;
use ffb_fast::machine::{Fx, Halt};
use ffb_fast::rules::Action;
use ffb_fast_start::TeamSpec;
use std::time::Instant;

/// The team of one side of a job, read without the engine (`ffb-fast-io`), from the directory
/// the harness reads it from.
pub fn standalone_team(side: &Side, which: &str) -> Result<TeamSpec, String> {
    if side.star.is_some() {
        return Err("a hired star (not supported by the standalone start)".into());
    }
    let dir = side
        .team_dir()
        .or_else(|| std::env::var_os("FFB_TEAMS_DIR").map(std::path::PathBuf::from))
        .unwrap_or_else(|| root().join("data/teams"));
    ffb_fast_io::team(&side.name, which, &dir)
}

/// The options of a job's game: the harness's base list, then the job's (`new_oracle_game_with`).
pub fn standalone_options(spec: &GameSpec) -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> =
        ffb_parity::harness_api::BASELINE_SETUP_OPTIONS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    o.extend(spec.options());
    o
}

/// The teams and options of a job, ready for `start`.
pub fn standalone_inputs(spec: &GameSpec) -> Result<(TeamSpec, TeamSpec, Vec<(String, String)>), String> {
    Ok((standalone_team(&spec.home, "home")?, standalone_team(&spec.away, "away")?, standalone_options(spec)))
}

fn pairs(o: &[(String, String)]) -> Vec<(&str, &str)> {
    o.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

/// The fast game of a job at its first decision, from the standalone start.
pub(crate) fn start_fast(seed: u64, spec: &GameSpec) -> Result<Fast, String> {
    let (home, away, options) = standalone_inputs(spec)?;
    let g = ffb_fast_start::start(&home, &away, &pairs(&options), seed)?;
    Ok(Fast { m: g.m, ctx: g.ctx })
}

/// The whole-game differential of a job from the standalone start against the live engine.
/// A start that fails is an out reason. `sink` collects the fast actions.
pub fn standalone_diff(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, sink: Option<&mut Vec<Action>>) {
    let first = match start_fast(seed, spec) {
        Ok(f) => f,
        Err(e) => {
            ledger.games += 1;
            *ledger.out.entry(format!("standalone start: {e}")).or_default() += 1;
            return;
        }
    };
    let tweak = |_: &GameState, _: usize, a: EngineAction| a;
    let mut live = live_for(seed, spec, agent, &tweak);
    if let Err(m) = diff_game_from(seed, &mut live, ledger, Some(first), sink) {
        unreachable!("the live engine answers every question: {m:?}");
    }
}

/// The fast core alone from the standalone start, replaying `actions`: the halt of the last.
pub fn replay(seed: u64, home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], actions: &[Action], fx: &mut Fx) -> Halt {
    let mut g = ffb_fast_start::start(home, away, options, seed).expect("the start ran in the differential");
    let mut halt = Halt::Decision;
    for a in actions {
        halt = g.m.apply::<Rules>(&mut g.ctx, *a, fx);
    }
    halt
}

/// `fast-bench --standalone [--matchups H:A,H:A] [--seeds A-B] [--agent random|heuristic]
/// [--scale F] [--threads N] [--reps N]`.
pub fn standalone_bench(args: &[String]) {
    let (mut matchups, mut seeds, mut agent, mut scale, mut threads, mut reps) =
        ("lineman:lineman".to_string(), (1u64, 10u64), "random".to_string(), 1.0f32, 1usize, 0u32);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--matchups" | "--matchup" => matchups = v.replace(',', " ").split_whitespace().map(|m| m.replacen(' ', ":", 1)).collect::<Vec<_>>().join(","),
            "--seeds" => {
                let (a, b) = v.split_once('-').unwrap_or((&v, &v));
                seeds = (a.parse().expect("--seeds A-B"), b.parse().expect("--seeds A-B"));
            }
            "--agent" => agent = v,
            "--scale" => scale = v.parse().expect("--scale F"),
            "--threads" => threads = v.parse().expect("--threads N"),
            "--reps" => reps = v.parse().expect("--reps N"),
            other => panic!("fast-bench --standalone: unknown argument {other}"),
        }
        i += 2;
    }
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    let kind = match agent.as_str() {
        "random" => AgentKind::Random,
        "heuristic" => AgentKind::Heuristic { temp_scale: scale },
        other => panic!("unknown agent {other}"),
    };
    let mut jobs: Vec<(GameSpec, u64)> = Vec::new();
    for m in matchups.split(',').filter(|m| !m.is_empty()) {
        let (h, a) = m.split_once(':').expect("--matchups HOME:AWAY,..");
        let spec = GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() };
        for s in seeds.0..=seeds.1 {
            jobs.push((spec.clone(), s));
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    type Done = (usize, Ledger, Vec<Action>, Option<String>);
    let wall = Instant::now();
    let work = || {
        let mut out: Vec<Done> = Vec::new();
        loop {
            let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some((spec, seed)) = jobs.get(idx) else { break };
            let mut l = Ledger::default();
            let mut acts = Vec::new();
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| standalone_diff(*seed, spec, kind, &mut l, Some(&mut acts))));
            let panic = ran.err().map(|p| {
                p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "?".into())
            });
            out.push((idx, l, acts, panic));
        }
        out
    };
    let mut done: Vec<Done> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads.max(1))
            .map(|_| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, &work).expect("spawn"))
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("a worker died")).collect()
    });
    done.sort_by_key(|d| d.0);
    let diff_s = wall.elapsed().as_secs_f64();
    let (mut games, mut decisions, mut native, mut differences, mut outs, mut stops, mut panics, mut clean) = (0, 0, 0, 0, 0, 0, 0, 0);
    for (idx, l, _, panic) in &done {
        let (spec, seed) = &jobs[*idx];
        games += 1;
        decisions += l.decisions;
        native += l.native;
        differences += l.differences.len();
        let o: u64 = l.out.values().sum();
        outs += o;
        stops += l.stops.len();
        panics += panic.is_some() as u64;
        let ok = l.differences.is_empty() && o == 0 && panic.is_none() && l.stops.is_empty();
        clean += ok as u64;
        if !ok {
            println!(
                "STANDALONE-GAME {} v {} seed {seed}: decisions {} native {} first difference {:?} out {:?} stops {:?} panic {:?}",
                spec.home.text(),
                spec.away.text(),
                l.decisions,
                l.native,
                l.differences.first(),
                l.out.keys().next(),
                l.stops.keys().next(),
                panic
            );
        }
    }
    println!(
        "STANDALONE-DIFF agent={agent} games={games} clean={clean} decisions={decisions} native={native} differences={differences} out={outs} stops={stops} panics={panics} wall={diff_s:.1}s"
    );
    if reps == 0 {
        return;
    }
    // The fast core alone, one thread: every clean game from its start, `reps` times.
    let mut fx = Box::new(Fx::new());
    let mut played: Vec<(u64, TeamSpec, TeamSpec, Vec<(String, String)>, Vec<Action>)> = Vec::new();
    for (idx, l, acts, panic) in done {
        if !(l.differences.is_empty() && l.out.is_empty() && panic.is_none() && l.stops.is_empty()) {
            continue;
        }
        let (spec, seed) = &jobs[idx];
        let (h, a, o) = standalone_inputs(spec).expect("inputs");
        let end = replay(*seed, &h, &a, &pairs(&o), &acts, &mut fx);
        assert!(matches!(end, Halt::Finished | Halt::Empty), "seed {seed}: the replay ended at {end:?}");
        played.push((*seed, h, a, o, acts));
    }
    let actions: usize = played.iter().map(|p| p.4.len()).sum();
    let t0 = Instant::now();
    for _ in 0..reps {
        for (seed, h, a, o, _) in &played {
            std::hint::black_box(ffb_fast_start::start(h, a, &pairs(o), *seed).is_ok());
        }
    }
    let start_s = t0.elapsed().as_secs_f64();
    let t0 = Instant::now();
    for _ in 0..reps {
        for (seed, h, a, o, acts) in &played {
            std::hint::black_box(replay(*seed, h, a, &pairs(o), acts, &mut fx));
        }
    }
    let s = t0.elapsed().as_secs_f64();
    let n = (played.len() as f64 * reps as f64).max(1.0);
    println!(
        "STANDALONE-SPEED games={} reps={reps} actions_per_game={:.0} games_per_s={:.0} us_per_game={:.1} start_us={:.2} ns_per_action={:.0}",
        played.len(),
        actions as f64 / played.len().max(1) as f64,
        n / s,
        1e6 * s / n,
        1e6 * start_s / n,
        1e9 * s / (actions as f64 * reps as f64).max(1.0),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{player_data, position_of, SlotMap};
    use ffb_fast_start::game_start::{build, player_data as start_player_data, Slots};
    use ffb_fast_start::Options;

    fn spec(h: &str, a: &str) -> GameSpec {
        GameSpec::plain(h, a)
    }

    fn teams_dir() {
        if std::env::var_os("FFB_TEAMS_DIR").is_none() {
            std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
        }
    }

    /// F12.27 P1/P5: every bb2025 position's player, as the start builds him from `data25`,
    /// equals `convert::player_data` of the engine's player of that position (team-file build,
    /// then a raise candidate), keywords resolved against a match that holds every custom
    /// keyword of the roster.
    #[test]
    fn every_position_builds_the_bridges_player_data() {
        use ffb_fast_start::data25::{POSITIONS, ROSTERS};
        let rosters = ffb_model::data::loader::bb2025_rosters();
        assert_eq!(rosters.len(), ROSTERS.len());
        let rules = ffb_model::enums::Rules::Bb2025;
        for (ri, rj) in rosters.iter().enumerate() {
            let row = &ROSTERS[ri];
            assert_eq!(row.id, rj.id);
            // A lineman team of this roster's players, one of each position (at most 16), so the
            // slot map holds the roster's custom keywords.
            let mut team = ffb_parity::harness_api::make_team("lineman", "home", "bb2025");
            team.players.clear();
            let mut protos = Vec::new();
            for (k, pos) in rj.positions.iter().chain(rj.infamous_staff.iter()).enumerate() {
                let rp = ffb_model::data::loader::position_json_to_roster_position(pos, &rj.id, rj.undead, rules);
                let mut p = ffb_model::model::player::Player::from_position(format!("home_{k:02}"), "p", k as i32, &rp);
                ffb_engine::skill_behaviour::registry::apply_player_modifiers_from_behaviours(&mut p, rules);
                let raise = ffb_model::model::player::Player::from_position("raise candidate", "raise candidate", 0, &rp);
                protos.push((row.first as usize + k, p.clone(), raise));
                team.players.push(p);
            }
            for chunk in protos.chunks(16) {
                let mut t = team.clone();
                t.players = chunk.iter().map(|c| c.1.clone()).collect();
                let away = ffb_parity::harness_api::make_team("lineman", "away", "bb2025");
                let g = ffb_model::model::game::Game::new(t, away, rules);
                let map = SlotMap::of(&g).expect("slot map");
                let slots = Slots { ids: map.ids.clone(), customs: map.customs.clone(), raise: [Vec::new(), Vec::new()] };
                for (i, p, raise) in chunk {
                    let want = player_data(p, &map).unwrap();
                    let got = start_player_data(&POSITIONS[*i].team, &slots);
                    assert!(got == want, "{} {}: start {got:?}\nbridge {want:?}", rj.id, POSITIONS[*i].id);
                    let want = player_data(raise, &map).unwrap();
                    let got = start_player_data(&POSITIONS[*i].raise, &slots);
                    assert!(got == want, "{} {} (raise): start {got:?}\nbridge {want:?}", rj.id, POSITIONS[*i].id);
                }
            }
        }
    }

    /// The sides of the parity matrix the start reads (the team files of `data/teams/bb2025`).
    fn matrix_names() -> Vec<String> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams/bb2025");
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|n| n.strip_prefix("team_")?.strip_suffix(".json").map(str::to_string))
            .collect();
        v.sort();
        v
    }

    /// F12.27 P3/P5/P6: for every team file (and the lineman team) against another, the
    /// position the start builds before its sequence equals the bridge's `position_of` of the
    /// engine's game before its sequence (slot map, squads, board, scalars, pregame, raise),
    /// under the base options and under option variations.
    #[test]
    fn the_built_position_is_the_bridges() {
        teams_dir();
        let names = matrix_names();
        let mut pairs: Vec<(String, String)> = vec![("lineman".into(), "lineman".into())];
        for (i, n) in names.iter().enumerate() {
            pairs.push((n.clone(), names[(i + 7) % names.len()].clone()));
        }
        let variations: Vec<Vec<(&str, &str)>> = vec![
            vec![],
            vec![("freeInducementCash", "150000")],
            vec![("inducements", "false"), ("overtime", "true"), ("chainsawTurnover", "never"), ("maxPlayersOnField", "10")],
            vec![("inducementPrayersCost", "0"), ("inducementPrayersAvailableForUnderdog", "no"), ("foulBonus", "1"), ("spikedBall", "yes")],
            vec![("grabCancelsSidestepDuringBlitz", "false"), ("extraMvp", "true"), ("mvpNominations", "2")],
        ];
        let mut checked = 0;
        for (h, a) in &pairs {
            for opts in &variations {
                let mut options: Vec<(&str, &str)> = ffb_parity::harness_api::BASELINE_SETUP_OPTIONS.to_vec();
                options.extend(opts.iter().copied());
                let job = spec(h, a);
                let home = standalone_team(&job.home, "home").unwrap();
                let away = standalone_team(&job.away, "away").unwrap();
                if home.players.iter().chain(&away.players).any(|p| !p.extra_skills.is_empty()) {
                    continue;
                }
                let built = build(&home, &away, &Options::new(&options)).unwrap_or_else(|e| panic!("{h} v {a}: {e}"));
                let eh = crate::jobs::side_team(&job.home, "home");
                let ea = crate::jobs::side_team(&job.away, "away");
                // `new_full_pregame` before its start sequence is pushed.
                let mut g = ffb_model::model::game::Game::new(eh, ea, ffb_model::enums::Rules::Bb2025);
                for (k, v) in &options {
                    g.options.set(*k, *v);
                }
                ffb_model::util::util_box::UtilBox::box_all_players_at_game_start(&mut g);
                let map = SlotMap::of(&g).expect("slot map");
                assert_eq!(built.slots.ids, map.ids, "{h} v {a}: slot ids");
                assert_eq!(built.slots.customs, map.customs, "{h} v {a}: customs");
                assert_eq!(built.slots.raise, map.raise, "{h} v {a}: raise positions");
                assert_eq!(built.slots.id_rank(), map.id_rank(), "{h} v {a}: id rank");
                let want = position_of(&g, &map).unwrap_or_else(|e| panic!("{h} v {a}: bridge {e}"));
                let got = &built.pos;
                let d = crate::convert::diff(&want, got, &map);
                assert!(d.is_empty(), "{h} v {a} {opts:?}: {d:?}");
                assert!(want.g == got.g, "{h} v {a} {opts:?}: scalars\nbridge {:?}\nstart  {:?}", want.g, got.g);
                assert!(want.players.raise() == got.players.raise(), "{h} v {a}: raise");
                checked += 1;
            }
        }
        assert!(checked > 100, "{checked}");
    }

    /// F12.27 decision 0 and whole games: the standalone fast game against the engine, lineman
    /// and a few matrix matchups.
    #[test]
    fn standalone_games_match_the_engine() {
        teams_dir();
        for (h, a, seeds) in [("lineman", "lineman", 1..=3u64), ("human", "orc", 1..=2), ("dwarf", "lineman", 1..=1)] {
            for seed in seeds {
                let mut l = Ledger::default();
                standalone_diff(seed, &spec(h, a), AgentKind::Random, &mut l, None);
                assert!(l.differences.is_empty() && l.out.is_empty() && l.stops.is_empty(), "{h} v {a} seed {seed}: {l:?}");
                // Every decision, decision 0 included, and the end of the game were compared.
                assert_eq!(l.native, l.decisions + 1, "{h} v {a} seed {seed}");
            }
        }
    }
}
