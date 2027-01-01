//! F12.27: the standalone start held to the existing engine, and timed.
//!
//! - [`standalone_diff`]: the fast game from `ffb_fast_start::start` (no engine involved) is
//!   compared with the engine's game of the same job from decision 0 on (the decision-0
//!   differential), then played with the agent's actions to its end (the whole-game
//!   differential, `runner::diff_game_from`); it is never entered from the engine.
//! - `fast-bench --standalone`: those differentials over matchups and seeds, then (`--reps N`)
//!   the fast core alone, from the start, replaying each game's actions: games per second.

use crate::harness::AgentKind;
use crate::jobs::{live_for, GameSpec, Side};
use crate::runner::{diff_game_from, Fast, Ledger, Rules};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::step::GameState;
use ffb_fast::machine::{Fx, Halt};
use ffb_fast::rules::Action;
use ffb_fast_start::TeamSpec;
use std::time::Instant;

/// The directories `team_file_path` looks in when `FFB_TEAMS_DIR` is not set, in its order.
const TEAM_DIR_CANDIDATES: [&str; 12] = [
    "data/teams",
    "../data/teams",
    "../../data/teams",
    r"C:\Users\Admin\niels\ffb-rust\ffb-rust\data\teams",
    "data/teams_skills",
    "../data/teams_skills",
    "../../data/teams_skills",
    r"C:\Users\Admin\niels\ffb-rust\ffb-rust\data\teams_skills",
    "data/teams_stats",
    "../data/teams_stats",
    "../../data/teams_stats",
    r"C:\Users\Admin\niels\ffb-rust\ffb-rust\data\teams_stats",
];

static TEAMS_DIR: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();

/// Fixes the `FFB_TEAMS_DIR` the standalone teams read to its value now: `jobs::side_team`
/// changes the variable for the time it builds a side (under its own lock), so a thread
/// reading it meanwhile would see a side's directory. Call before any thread runs a job.
pub fn pin_teams_dir() {
    let _ = TEAMS_DIR.set(std::env::var_os("FFB_TEAMS_DIR"));
}

/// `FFB_TEAMS_DIR` as pinned, else as it is now.
fn teams_dir_var() -> Option<std::ffi::OsString> {
    match TEAMS_DIR.get() {
        Some(v) => v.clone(),
        None => std::env::var_os("FFB_TEAMS_DIR"),
    }
}

/// The team of one side of a job, read without the engine (`ffb-fast-io`), from where the
/// bridge's engine game reads it: a plain job without options is `harness::new_oracle_game`,
/// which reads `FFB_TEAMS_DIR` (or the harness's candidates) whatever the name; any other job
/// builds its sides with `jobs::side_team`, which reads the side's own directory (`@dir`,
/// `_sk`, `_st`) first.
pub fn standalone_team(spec: &GameSpec, side: &Side, which: &str) -> Result<TeamSpec, String> {
    // `stars::hire_gate`: inducement cash and a coverage bias above 0.
    let bias = std::env::var("FFB_COVERAGE_BIAS").ok().and_then(|s| s.trim().parse::<f32>().ok()).is_some_and(|b| b > 0.0);
    if crate::jobs::inducement_cash().is_some() && bias {
        return Err("the hire gate (stars offered at the buy prompt: purchases are not ported)".into());
    }
    team_of(spec, side, which)
}

/// [`standalone_team`] without the hire-gate refusal: the team file (or drafted roster) of the
/// side as the engine's game reads it.
fn team_of(spec: &GameSpec, side: &Side, which: &str) -> Result<TeamSpec, String> {
    let plain = spec.is_plain() && spec.options().is_empty();
    let dirs: Vec<std::path::PathBuf> = match side.team_dir().filter(|_| !plain) {
        Some(d) => vec![d],
        None => match teams_dir_var() {
            Some(d) => vec![d.into()],
            None => TEAM_DIR_CANDIDATES.iter().map(std::path::PathBuf::from).collect(),
        },
    };
    ffb_fast_io::team_or_drafted(&side.name, which, &dirs, side.star.as_deref())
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
    Ok((standalone_team(spec, &spec.home, "home")?, standalone_team(spec, &spec.away, "away")?, standalone_options(spec)))
}

/// (F17.1) The teams and options of a job for the pregame report window
/// (`reports::compare_pregame`): [`standalone_inputs`] without the hire-gate refusal. The hire
/// gate adds the squad's stars to what the buy prompt offers, which the start's purchase dialog
/// shows; the reports up to that first decision do not read them, and the window holds the
/// recording start to the plain one and every report to the engine's.
pub fn pregame_inputs(spec: &GameSpec) -> Result<(TeamSpec, TeamSpec, Vec<(String, String)>), String> {
    Ok((team_of(spec, &spec.home, "home")?, team_of(spec, &spec.away, "away")?, standalone_options(spec)))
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
    let mut g = ffb_fast_start::start_in(home, away, options, seed, fx).expect("the start ran in the differential");
    let mut halt = Halt::Decision;
    for a in actions {
        halt = g.m.apply::<Rules>(&mut g.ctx, *a, fx);
    }
    halt
}

/// One line of a matchups file, as `fast-bench --diff` reads it (`#` starts a comment):
/// `HOME[+star.X][@dir] AWAY[+star.Y][@dir] [A-B] [opts=k=v,k=v..]`; a line without its own
/// seeds plays `seeds`. `None` for an empty line.
pub fn matchup_line(line: &str, seeds: (u64, u64)) -> Result<Option<(GameSpec, u64, u64)>, String> {
    let line = line.split('#').next().unwrap_or("");
    let mut w: Vec<&str> = line.split_whitespace().collect();
    if w.is_empty() {
        return Ok(None);
    }
    let mut opts = Vec::new();
    if let Some(o) = w.last().and_then(|x| x.strip_prefix("opts=")) {
        opts = GameSpec::parse_opts(o)?;
        w.pop();
    }
    let (h, a, (x, y)) = match w.as_slice() {
        [h, a] => (*h, *a, seeds),
        [h, a, s] => {
            let (x, y) = s.split_once('-').unwrap_or((s, s));
            let n = |t: &str| t.parse::<u64>().map_err(|_| format!("seeds A-B: {line}"));
            (*h, *a, (n(x)?, n(y)?))
        }
        _ => return Err(format!("--matchups line: {line}")),
    };
    Ok(Some((GameSpec { home: Side::parse(h)?, away: Side::parse(a)?, opts }, x, y)))
}

/// One game of a standalone run: its job, seed and agent, and the agent's name.
type Job = (GameSpec, u64, AgentKind, &'static str);

/// The standalone differential of one job: through the cache when there is one (the engine's
/// side from the job's recording), else (or when the recording cannot answer) live.
pub fn standalone_job(
    seed: u64,
    spec: &GameSpec,
    agent: AgentKind,
    cache: Option<&crate::cache_run::Cache>,
    ledger: &mut Ledger,
    stats: &mut crate::cache_run::CacheStats,
    mut sink: Option<&mut Vec<Action>>,
) {
    if let Some(c) = cache {
        match start_fast(seed, spec) {
            Err(e) => {
                ledger.games += 1;
                *ledger.out.entry(format!("standalone start: {e}")).or_default() += 1;
                return;
            }
            Ok(_) => {
                let start = || start_fast(seed, spec).expect("the start ran once");
                if c.standalone_game(seed, spec, agent, &start, ledger, stats, sink.as_deref_mut()) {
                    return;
                }
            }
        }
    }
    standalone_diff(seed, spec, agent, ledger, sink);
}

/// `fast-bench --standalone [--matchups FILE|H:A,H:A] [--seeds A-B] [--agent
/// random|heuristic|both] [--scale F] [--threads N] [--reps N] [--cache DIR] [--cache-only]
/// [--out DIR]`.
pub fn standalone_bench(args: &[String]) {
    let (mut matchups, mut seeds, mut agent, mut scale, mut threads, mut reps) =
        ("lineman:lineman".to_string(), (1u64, 10u64), "random".to_string(), 1.0f32, 1usize, 0u32);
    let (mut cache_dir, mut cache_only, mut out_dir) = (None::<String>, false, None::<String>);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--matchups" | "--matchup" => matchups = v,
            "--seeds" => {
                let (a, b) = v.split_once('-').unwrap_or((&v, &v));
                seeds = (a.parse().expect("--seeds A-B"), b.parse().expect("--seeds A-B"));
            }
            "--agent" => agent = v,
            "--scale" => scale = v.parse().expect("--scale F"),
            "--threads" => threads = v.parse().expect("--threads N"),
            "--reps" => reps = v.parse().expect("--reps N"),
            "--cache" => cache_dir = Some(v),
            "--out" => out_dir = Some(v),
            "--cache-only" => {
                cache_only = true;
                i += 1;
                continue;
            }
            other => panic!("fast-bench --standalone: unknown argument {other}"),
        }
        i += 2;
    }
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    pin_teams_dir();
    let agents: Vec<(&'static str, AgentKind)> = match agent.as_str() {
        "random" => vec![("random", AgentKind::Random)],
        "heuristic" => vec![("heuristic", AgentKind::Heuristic { temp_scale: scale })],
        "both" => vec![("random", AgentKind::Random), ("heuristic", AgentKind::Heuristic { temp_scale: scale })],
        other => panic!("unknown agent {other}"),
    };
    let mut cells: Vec<(GameSpec, u64, u64)> = Vec::new();
    if std::path::Path::new(&matchups).is_file() {
        let text = std::fs::read_to_string(&matchups).expect("read --matchups");
        for line in text.lines() {
            if let Some(c) = matchup_line(line, seeds).unwrap_or_else(|e| panic!("{e}")) {
                cells.push(c);
            }
        }
    } else {
        for m in matchups.split(',').filter(|m| !m.is_empty()) {
            let (h, a) = m.split_once(':').expect("--matchups HOME:AWAY,..");
            cells.push((GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() }, seeds.0, seeds.1));
        }
    }
    let mut jobs: Vec<Job> = Vec::new();
    for (spec, a, b) in cells {
        for s in a..=b {
            for (name, kind) in &agents {
                jobs.push((spec.clone(), s, *kind, name));
            }
        }
    }
    // The star catalogue of this checkout for the engine's stars (`jobs::side_team`).
    if std::env::var_os("FFB_STARS_DIR").is_none() && jobs.iter().any(|j| j.0.home.star.is_some() || j.0.away.star.is_some()) {
        std::env::set_var("FFB_STARS_DIR", crate::jobs::root().join("data/star_players"));
    }
    let cache = cache_dir.as_ref().map(|d| crate::cache_run::Cache::new(d, cache_only));
    let next = std::sync::atomic::AtomicUsize::new(0);
    type Done = (usize, Ledger, Vec<Action>, Option<String>);
    let wall = Instant::now();
    let work = || {
        let mut out: Vec<Done> = Vec::new();
        let mut stats = crate::cache_run::CacheStats::default();
        loop {
            let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some((spec, seed, kind, _)) = jobs.get(idx) else { break };
            let mut l = Ledger::default();
            let mut acts = Vec::new();
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                standalone_job(*seed, spec, *kind, cache.as_ref(), &mut l, &mut stats, Some(&mut acts))
            }));
            let panic = ran.err().map(|p| {
                p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "?".into())
            });
            out.push((idx, l, acts, panic));
        }
        (out, stats)
    };
    let mut stats = crate::cache_run::CacheStats::default();
    let mut done: Vec<Done> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads.max(1))
            .map(|_| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, &work).expect("spawn"))
            .collect();
        let mut all = Vec::new();
        for h in hs {
            let (o, st) = h.join().expect("a worker died");
            all.extend(o);
            stats.add(&st);
        }
        all
    });
    done.sort_by_key(|d| d.0);
    let diff_s = wall.elapsed().as_secs_f64();
    let mut report = String::new();
    let (mut games, mut decisions, mut native, mut differences, mut outs, mut stops, mut panics, mut clean) = (0, 0, 0, 0, 0, 0, 0, 0);
    let mut out_reasons: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for (idx, l, _, panic) in &done {
        let (spec, seed, _, agent_name) = &jobs[*idx];
        for (k, n) in &l.out {
            *out_reasons.entry(k.clone()).or_default() += n;
        }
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
            let mut first = format!("{:?}", l.differences.first());
            first.truncate(600);
            report.push_str(&format!(
                "STANDALONE-GAME {} v {} seed {seed} {agent_name}: decisions {} native {} first difference {first} out {:?} stops {:?} panic {:?}\n",
                spec.home.text(),
                spec.away.text(),
                l.decisions,
                l.native,
                l.out.keys().next(),
                l.stops.keys().next(),
                panic
            ));
        }
    }
    for (k, n) in &out_reasons {
        report.push_str(&format!("STANDALONE-OUT {n:>6} {k}\n"));
    }
    report.push_str(&format!(
        "STANDALONE-DIFF agent={agent} games={games} clean={clean} decisions={decisions} native={native} differences={differences} out={outs} stops={stops} panics={panics} wall={diff_s:.1}s\n"
    ));
    if let Some(c) = &cache {
        report.push_str(&stats.lines(c));
    }
    print!("{report}");
    if let Some(d) = &out_dir {
        std::fs::create_dir_all(d).expect("--out DIR");
        std::fs::write(std::path::Path::new(d).join("summary.txt"), &report).expect("write summary.txt");
    }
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
        let (spec, seed, _, _) = &jobs[idx];
        let (h, a, o) = standalone_inputs(spec).expect("inputs");
        let end = replay(*seed, &h, &a, &pairs(&o), &acts, &mut fx);
        assert!(matches!(end, Halt::Finished | Halt::Empty), "seed {seed}: the replay ended at {end:?}");
        played.push((*seed, h, a, o, acts));
    }
    let actions: usize = played.iter().map(|p| p.4.len()).sum();
    let options: Vec<Vec<(&str, &str)>> = played.iter().map(|p| pairs(&p.3)).collect();
    let t0 = Instant::now();
    for _ in 0..reps {
        for ((seed, h, a, _, _), o) in played.iter().zip(&options) {
            std::hint::black_box(ffb_fast_start::start_in(h, a, o, *seed, &mut fx).is_ok());
        }
    }
    let start_s = t0.elapsed().as_secs_f64();
    let t0 = Instant::now();
    for _ in 0..reps {
        for ((seed, h, a, _, acts), o) in played.iter().zip(&options) {
            std::hint::black_box(replay(*seed, h, a, o, acts, &mut fx));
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
    use crate::jobs::root;
    use ffb_fast_start::game_start::{build, player_data as start_player_data, Slots};
    use ffb_fast_start::Options;

    fn teams_dir() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams");
        // (Under the team lock: `jobs::side_team` changes the variable for the time it builds a
        // side.)
        let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
        if std::env::var_os("FFB_TEAMS_DIR").is_none() {
            std::env::set_var("FFB_TEAMS_DIR", dir);
            // (Other tests change the variable for a moment while they build a side.)
            let _ = TEAMS_DIR.set(Some(dir.into()));
        }
        pin_teams_dir();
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
            let mut team = crate::jobs::make_team("lineman", "home");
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
                let away = crate::jobs::make_team("lineman", "away");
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

    /// `game_start::trainable` of every position's player (team file, hire candidate, riotous
    /// rookie), of the synthetic lineman and of every star's player is `convert::trainable`'s
    /// count, which the generator wrote beside each.
    #[test]
    fn trainable_counts_are_the_bridges() {
        use ffb_fast_start::data25::{LINEMAN, LINEMAN_TRAINABLE, POSITIONS, STAR_PLAYERS};
        use ffb_fast_start::game_start::trainable;
        assert_eq!(trainable(&LINEMAN), LINEMAN_TRAINABLE);
        let mut nonzero = 0;
        for p in POSITIONS.iter() {
            assert_eq!(trainable(&p.team), p.team_trainable, "{}", p.id);
            assert_eq!(trainable(&p.hire), p.hire_trainable, "{} (hire)", p.id);
            assert_eq!(trainable(&p.rookie), p.rookie_trainable, "{} (rookie)", p.id);
            nonzero += usize::from(p.team_trainable > 0);
        }
        for p in STAR_PLAYERS.iter() {
            assert_eq!(trainable(&p.proto), p.trainable, "{}", p.id);
        }
        assert!(nonzero > 100, "{nonzero}");
    }

    /// F12.27 advancements: every position with every skill as an advancement (no value, a
    /// number, a roll), and with stacked stat increases, built by `with_advancements`, equals
    /// `convert::player_data` of the engine's player (`make_team_from_file`: the skill added
    /// when not held, then `apply_player_modifiers_from_behaviours`).
    #[test]
    fn every_advancement_builds_the_bridges_player_data() {
        use ffb_fast_start::data25::{POSITIONS, ROSTERS, SKILLS};
        use ffb_fast_start::game_start::{trainable, with_advancements};
        use ffb_fast_start::tables::skill_flag as f;
        use ffb_model::model::skill_def::SkillWithValue;
        let rosters = ffb_model::data::loader::bb2025_rosters();
        let rules = ffb_model::enums::Rules::Bb2025;
        let stat_ids = [
            ffb_model::enums::SkillId::MovementIncrease,
            ffb_model::enums::SkillId::StrengthIncrease,
            ffb_model::enums::SkillId::AgilityIncrease,
            ffb_model::enums::SkillId::PassingIncrease,
            ffb_model::enums::SkillId::ArmourIncrease,
        ];
        let mut lists: Vec<Vec<(ffb_model::enums::SkillId, Option<&str>)>> = Vec::new();
        for (e, _) in crate::enum_maps::SKILL_IDS.iter() {
            // (Refused by `with_advancements`, as is Working in Tandem's value.)
            if SKILLS[*e as usize].flags & (f::SINGLE_SKULL | f::PASS_BALL_ON) != 0 || *e == ffb_model::enums::SkillId::WorkingInTandem {
                continue;
            }
            for v in [None, Some("2"), Some("3+"), Some(" 4+ ")] {
                lists.push(vec![(*e, v)]);
            }
        }
        // Stacked advancements: every pair of stat increases, the values of a list read in order.
        for a in stat_ids {
            for b in stat_ids {
                lists.push(vec![(a, None), (b, None), (ffb_model::enums::SkillId::MightyBlow, Some("2"))]);
            }
        }
        lists.push(vec![(ffb_model::enums::SkillId::Loner, Some("5+")), (ffb_model::enums::SkillId::SecretWeapon, Some("3"))]);
        let mut checked = 0;
        for (ri, rj) in rosters.iter().enumerate() {
            let row = &ROSTERS[ri];
            let mut team = crate::jobs::make_team("lineman", "home");
            team.players.clear();
            for (k, pos) in rj.positions.iter().chain(rj.infamous_staff.iter()).enumerate() {
                let rp = ffb_model::data::loader::position_json_to_roster_position(pos, &rj.id, rj.undead, rules);
                team.players.push(ffb_model::model::player::Player::from_position(format!("home_{k:02}"), "p", k as i32, &rp));
            }
            let all = team.players.clone();
            for (c, chunk) in all.chunks(16).enumerate() {
                let mut t = team.clone();
                t.players = chunk.to_vec();
                let away = crate::jobs::make_team("lineman", "away");
                let g = ffb_model::model::game::Game::new(t, away, rules);
                let map = SlotMap::of(&g).expect("slot map");
                let slots = Slots { ids: map.ids.clone(), customs: map.customs.clone(), raise: [Vec::new(), Vec::new()] };
                for (k, base) in chunk.iter().enumerate() {
                    let i = row.first as usize + c * 16 + k;
                    for list in &lists {
                        let mut p = base.clone();
                        for (id, v) in list {
                            if !p.all_skill_ids().any(|s| s == *id) {
                                p.extra_skills.push(SkillWithValue { skill_id: *id, value: v.map(str::to_string) });
                            }
                        }
                        ffb_engine::skill_behaviour::registry::apply_player_modifiers_from_behaviours(&mut p, rules);
                        let want = player_data(&p, &map).unwrap();
                        let extras: Vec<(u8, Option<&str>)> = list.iter().map(|(id, v)| (*id as u8, *v)).collect();
                        let proto = with_advancements(&POSITIONS[i].team, &extras).unwrap();
                        let got = start_player_data(&proto, &slots);
                        assert!(got == want, "{} {list:?}: start {got:?}\nbridge {want:?}", POSITIONS[i].id);
                        assert_eq!(trainable(&proto), crate::convert::trainable(&p), "{} {list:?}: Intensive Training", POSITIONS[i].id);
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 100_000, "{checked}");
    }

    /// `team::skill_by_name` is `SkillId::from_class_name` for every skill name of the data
    /// (team files, squads, rosters, the star catalogue), for each skill's own names and for
    /// their case and spacing variants.
    #[test]
    fn skill_names_resolve_as_the_engines() {
        let mut names: Vec<String> = Vec::new();
        for (e, _) in crate::enum_maps::SKILL_IDS.iter() {
            let n = e.category_and_name_for(ffb_model::enums::Rules::Bb2025).1.to_string();
            names.extend([format!("{e:?}"), n.clone(), n.to_uppercase(), n.to_lowercase(), n.replace(' ', "_"), n.replace(' ', "-")]);
        }
        names.extend(["+ma", "+St", "SideStep", "Sidestep", "sidestep", "Side Step", "claws", "Claw", "no such skill", ""].map(String::from));
        for d in ["data/teams", "data/teams_skills", "data/teams_stats", "data/star_players"] {
            crate::start_gen::skill_names_under(&root().join(d), &mut names);
        }
        assert!(names.len() > 2000, "{}", names.len());
        for n in &names {
            let want = ffb_model::enums::SkillId::from_class_name(n).map(|s| s as u8);
            assert_eq!(ffb_fast_start::team::skill_by_name(n), want, "{n:?}");
        }
    }

    /// The sides of the parity matrix the start reads (the team files of `data/teams/bb2025`).
    fn matrix_names() -> Vec<String> {
        names_in("teams")
    }

    /// The squad names of `data/<dir>/bb2025`.
    fn names_in(dir: &str) -> Vec<String> {
        let dir = root().join("data").join(dir).join("bb2025");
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
        let n_matrix = pairs.len();
        // The skill and stat squads, mirrored and against each other. (A plain job of a squad
        // name reads `FFB_TEAMS_DIR` like any plain job: the squad's directory is named.)
        let squads: Vec<String> = names_in("teams_skills").into_iter().chain(names_in("teams_stats")).collect();
        let dir_of = |n: &str| if n.ends_with("_st") { "data/teams_stats" } else { "data/teams_skills" };
        for (i, n) in squads.iter().enumerate() {
            let o = &squads[(i + 5) % squads.len()];
            pairs.push((format!("{n}@{}", dir_of(n)), format!("{n}@{}", dir_of(n))));
            pairs.push((format!("{n}@{}", dir_of(n)), format!("{o}@{}", dir_of(o))));
        }
        // Teams without a team file: drafted from each roster (by its id), through the aliases,
        // and the lineman team for a name no roster matches.
        let drafted: Vec<String> = ffb_fast_start::data25::ROSTERS
            .iter()
            .map(|r| r.id.to_string())
            .chain(["renegades", "chaos_chosen", "dark_elf_league_fumbbl", "khemri_fumbbl", "slann_fumbbl", "Chaos Dwarf", "no_such_race"].map(String::from))
            .collect();
        for (i, n) in drafted.iter().enumerate() {
            pairs.push((n.clone(), drafted[(i + 3) % drafted.len()].clone()));
        }
        let checked = check_built(&pairs, &variations, n_matrix);
        assert!(checked > 300, "{checked}");
    }

    /// (m37) The class-c refusal at entry (`ffb_fast::entry::class_c`) refuses no game of the
    /// comparison sets: every matchup line of the eleven sets (`D:/ffb_fast/runs/matchups`;
    /// a missing file is skipped), every roster drafted, and every star hired by each squad
    /// that may hire it, with the line's options, pass it.
    #[test]
    fn no_game_of_the_sets_is_refused_at_entry() {
        teams_dir();
        const SETS: [&str; 11] =
            ["skill", "skill_dir", "star", "cross", "mirror", "forced", "forced2", "forced3", "options", "options2", "inducement"];
        let mut lines: Vec<(String, String, Vec<(String, String)>)> = Vec::new();
        for set in SETS {
            let path = format!("D:/ffb_fast/runs/matchups/{set}.txt");
            let Ok(text) = std::fs::read_to_string(&path) else {
                eprintln!("skipped {path}");
                continue;
            };
            for line in text.lines() {
                let line = line.split('#').next().unwrap_or("");
                let mut w: Vec<&str> = line.split_whitespace().collect();
                if w.is_empty() {
                    continue;
                }
                let mut opts = Vec::new();
                if let Some(o) = w.last().and_then(|x| x.strip_prefix("opts=")) {
                    opts = GameSpec::parse_opts(o).unwrap();
                    w.pop();
                }
                lines.push((w[0].to_string(), w[1].to_string(), opts));
            }
        }
        let drafted: Vec<String> = ffb_fast_start::data25::ROSTERS.iter().map(|r| r.id.to_string()).collect();
        for (i, n) in drafted.iter().enumerate() {
            lines.push((n.clone(), drafted[(i + 3) % drafted.len()].clone(), Vec::new()));
        }
        let names = matrix_names();
        for s in ffb_fast_start::data25::STARS.iter() {
            for e in s.eligible {
                if names.iter().any(|n| n == e) {
                    lines.push((format!("{e}+{}", s.id), "human".to_string(), Vec::new()));
                }
            }
        }
        let mut refused = Vec::new();
        for (h, a, opts) in &lines {
            let job = GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: opts.clone() };
            let mut options: Vec<(&str, &str)> = ffb_parity::harness_api::BASELINE_SETUP_OPTIONS.to_vec();
            options.extend(opts.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            let home = standalone_team(&job, &job.home, "home").unwrap_or_else(|e| panic!("{h}: {e}"));
            let away = standalone_team(&job, &job.away, "away").unwrap_or_else(|e| panic!("{a}: {e}"));
            let built = build(&home, &away, &Options::new(&options)).unwrap_or_else(|e| panic!("{h} v {a}: {e}"));
            if let Some(why) = ffb_fast::entry::class_c(&built.pos) {
                refused.push(format!("{h} v {a} {opts:?}: {why}"));
            }
        }
        assert!(lines.len() > 300, "{}", lines.len());
        assert!(refused.is_empty(), "{} of {} refused: {refused:?}", refused.len(), lines.len());
    }

    /// Every star, hired by each squad that may hire it (a team file of data/teams or a skill
    /// squad), against a starred or plain side: the built position is the bridge's; and one
    /// starred game from the start. (`jobs::side_team` sets `FFB_HOME_STAR` / `FFB_AWAY_STAR`
    /// for the time it builds a side under the team lock; every team of the bridge's tests is
    /// built under that lock: `jobs::make_team`, `harness::new_oracle_game`.)
    #[test]
    fn every_star_builds_the_bridges_position() {
        teams_dir();
        let names = matrix_names();
        let squads: Vec<String> = names_in("teams_skills").into_iter().chain(names_in("teams_stats")).collect();
        let files: Vec<String> = names.iter().cloned().chain(squads.iter().cloned()).collect();
        let mut starred: Vec<String> = Vec::new();
        for s in ffb_fast_start::data25::STARS.iter() {
            for e in s.eligible {
                for sq in files.iter().filter(|f| f.as_str() == *e || f.strip_suffix("_sk").or_else(|| f.strip_suffix("_st")) == Some(e)) {
                    starred.push(format!("{sq}+{}", s.id));
                }
            }
        }
        let mut pairs = Vec::new();
        for (i, n) in starred.iter().enumerate() {
            let other = if i % 2 == 0 { starred[(i + 11) % starred.len()].clone() } else { names[i % names.len()].clone() };
            pairs.push((n.clone(), other));
        }
        let checked = check_built(&pairs, &[vec![]], 0);
        assert!(checked > 500, "{checked}");
        let star = ffb_fast_start::data25::STARS.iter().find(|s| s.eligible.contains(&"human")).expect("a star for human").id;
        let job = GameSpec { home: Side::parse(&format!("human+{star}")).unwrap(), away: Side::plain("orc"), opts: Vec::new() };
        let mut l = Ledger::default();
        standalone_diff(1, &job, AgentKind::Random, &mut l, None);
        assert!(l.differences.is_empty() && l.out.is_empty() && l.stops.is_empty() && l.native == l.decisions + 1, "{l:?}");
    }

    /// The built positions of `pairs` against the bridge's (`variations` for the first
    /// `n_full` pairs, the base options for the rest): the number of positions compared.
    fn check_built(pairs: &[(String, String)], variations: &[Vec<(&str, &str)>], n_full: usize) -> usize {
        let mut checked = 0;
        for (pi, (h, a)) in pairs.iter().enumerate() {
            for opts in if pi < n_full { variations } else { &variations[..1] } {
                let mut options: Vec<(&str, &str)> = ffb_parity::harness_api::BASELINE_SETUP_OPTIONS.to_vec();
                options.extend(opts.iter().copied());
                let job = GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() };
                let home = standalone_team(&job, &job.home, "home").unwrap_or_else(|e| panic!("{h}: {e}"));
                let away = standalone_team(&job, &job.away, "away").unwrap_or_else(|e| panic!("{a}: {e}"));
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
        checked
    }

    /// The standalone differential through the cache: a miss records the job (as `--diff`
    /// does) and replays it, a hit replays; both give the live standalone ledger and actions;
    /// `only` fails a job without a recording.
    #[test]
    fn the_standalone_game_reads_the_diff_cache() {
        use crate::cache_run::{Cache, CacheStats};
        teams_dir();
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join(format!("standalone-cache-test-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
        let _ = std::fs::remove_dir_all(&dir);
        let job = GameSpec::plain("human", "lineman");
        let agent = AgentKind::Random;
        let (mut live, mut live_acts) = (Ledger::default(), Vec::new());
        standalone_diff(6, &job, agent, &mut live, Some(&mut live_acts));
        assert!(live.differences.is_empty() && live.native == live.decisions + 1, "{live:?}");
        let only = Cache::new(&dir, true);
        let (mut l0, mut s0) = (Ledger::default(), CacheStats::default());
        standalone_job(6, &job, agent, Some(&only), &mut l0, &mut s0, None);
        assert_eq!((s0.failed, s0.hits), (1, 0));
        let cache = Cache::new(&dir, false);
        for round in 0..2 {
            let (mut l, mut s, mut acts) = (Ledger::default(), CacheStats::default(), Vec::new());
            standalone_job(6, &job, agent, Some(&cache), &mut l, &mut s, Some(&mut acts));
            assert_eq!((s.hits, s.recorded), (1, if round == 0 { 1 } else { 0 }), "round {round}: {s:?}");
            assert_eq!(l, live, "round {round}");
            assert_eq!(acts, live_acts, "round {round}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F12.27 decision 0 and whole games: the standalone fast game against the engine, lineman
    /// and a few matrix matchups.
    #[test]
    fn standalone_games_match_the_engine() {
        teams_dir();
        // (A starred game: `every_star_builds_the_bridges_position`.)
        for (h, a, seeds) in [
            ("lineman", "lineman", 1..=3u64),
            ("human", "orc", 1..=2),
            ("dwarf", "lineman", 1..=1),
            ("human_sk@data/teams_skills", "orc_sk@data/teams_skills", 1..=1),
            ("dwarf_st@data/teams_stats", "human_st@data/teams_stats", 1..=1),
            // A plain job of squad names: the harness reads `FFB_TEAMS_DIR` (no file there).
            ("human_sk", "orc_sk", 1..=1),
            ("amazon.lrb6", "renegades", 1..=1),
        ] {
            for seed in seeds {
                let mut l = Ledger::default();
                let job = GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() };
                standalone_diff(seed, &job, AgentKind::Random, &mut l, None);
                assert!(l.differences.is_empty() && l.out.is_empty() && l.stops.is_empty(), "{h} v {a} seed {seed}: {l:?}");
                // Every decision, decision 0 included, and the end of the game were compared.
                assert_eq!(l.native, l.decisions + 1, "{h} v {a} seed {seed}");
            }
        }
    }
}
