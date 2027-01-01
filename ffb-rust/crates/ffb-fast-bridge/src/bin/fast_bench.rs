//! F1.1: engine time per game through the engine seam, one thread, no other process.
//!
//! `fast-bench [--home R] [--away R] [--seeds A-B] [--agent random|heuristic] [--scale F] [--census]`
//! `fast-bench --speed [--matchup HOME,AWAY] [--seeds A-B] [--reps N] [--only KIND]` (F6.7, see `speed.rs`;
//! `--only "InitSelecting <- Move"` times only the decisions whose kind contains the text; built with the
//! feature `counters` it also prints the cost picture of one apply: PICTURE, PART, STEPNS; `--micro` adds
//! loops over single functions at every `InitSelecting <- Move` decision: MICRO)
//! `fast-bench --diff --matchups FILE|H:A,H:A.. --out DIR [--seeds A-B] [--agent random|heuristic|both]`
//! `           [--scale F] [--threads N] [--max-seconds S]` (the parallel differential run, see `diff_run`)
//! `           [--cache DIR [--cache-only] [--cache-confirm]] [--no-cache]` (the engine's side from
//! recordings under DIR, made on a miss, used on a hit, converted again after a change of the
//! conversion; `--cache-only` fails a game without a recording; `--cache-confirm` plays every
//! game from a recording live too and counts the disagreements as mismatches; see `cache.rs`)
//! `           [--coverage-bias F] [--inducement-cash N] [--hire-same-star]` (the agents' bias, the
//! purchase gate with option freeInducementCash, the double star hire; set before any thread)
//! `           [--ledger]` (writes `ledger.tsv`, the coverage ledger, from the cache when given: see
//! `ledger.rs`)
//! A matchup line is `HOME[+star.X][@dir] AWAY[+star.Y][@dir] [A-B] [opts=k=v,..]` (`jobs.rs`).
//! `fast-bench --ledger-merge DIR,DIR.. --out FILE` (the runs' ledgers merged, zeros against the
//! denominators)
//! `fast-bench --model-probe --matchup H,A [--seeds A-B] [--agent random|heuristic|both] [--timing]
//! [--out FILE]` (F17.2 W0, `host/model_probe.rs`)
//!
//! Prints one line of totals: games, decisions, engine ms per game, engine µs per decision,
//! agent ms per game, setup ms per game, dice per game.

use ffb_fast_bridge::harness::{bench_game, new_oracle_game, AgentKind, BenchTotals, Player};
use ffb_fast_bridge::jobs::{GameSpec, Side};
use ffb_fast_bridge::ledger::{diff_game_ledger, CoverageLedger};
use ffb_fast_bridge::runner::Ledger;
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

struct DiffJob {
    /// The sides as the line writes them (the names alone for a plain job).
    home: String,
    away: String,
    spec: GameSpec,
    seed: u64,
    agent: &'static str,
    kind: AgentKind,
}

/// What one worker thread gathered.
#[derive(Default)]
struct DiffPart {
    ledger: Ledger,
    /// (job index, the line `DIFF` prints) of each game with a difference or a panic.
    differences: Vec<(usize, String)>,
    panics: u64,
    /// The fewest decisions a game had, with that game.
    shortest: Option<(u64, String)>,
    /// (agent, the game was stopped before its end) → games, decisions, entered, native,
    /// games with a difference.
    split: BTreeMap<(&'static str, bool), [u64; 5]>,
    /// What the cache did (`--cache`).
    cache: ffb_fast_bridge::cache::CacheStats,
    /// The coverage ledger (`--ledger`).
    cov: CoverageLedger,
}

thread_local! {
    /// The message and place of the last panic of this thread (set by the hook of `diff_run`).
    static LAST_PANIC: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// A text with every run of digits replaced by `#`: the key the differences are grouped by.
fn without_numbers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_digits = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                out.push('#');
            }
            in_digits = true;
        } else {
            in_digits = false;
            out.push(c);
        }
    }
    out
}

/// One line of a `--matchups` file (`#` starts a comment):
/// `HOME[+star.X][@dir] AWAY[+star.Y][@dir] [A-B] [opts=k=v,k=v..]` (see `jobs.rs`). A line
/// without its own seeds plays `seeds`. `None` for an empty line.
fn matchup_line(line: &str, seeds: (u64, u64)) -> Result<Option<(GameSpec, u64, u64)>, String> {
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

/// The jobs of `--matchups`: a file of [`matchup_line`]s, or a list `HOME:AWAY,HOME:AWAY`.
fn diff_jobs(matchups: &str, seeds: (u64, u64), agents: &[(&'static str, AgentKind)]) -> Vec<DiffJob> {
    let mut cells: Vec<(GameSpec, u64, u64)> = Vec::new();
    if std::path::Path::new(matchups).is_file() {
        let text = std::fs::read_to_string(matchups).expect("read --matchups");
        for line in text.lines() {
            if let Some(c) = matchup_line(line, seeds).unwrap_or_else(|e| panic!("{e}")) {
                cells.push(c);
            }
        }
    } else {
        for m in matchups.split(',').filter(|m| !m.is_empty()) {
            let (h, a) = m.split_once(':').expect("--matchups HOME:AWAY,..");
            let spec = GameSpec { home: Side::parse(h).unwrap(), away: Side::parse(a).unwrap(), opts: Vec::new() };
            cells.push((spec, seeds.0, seeds.1));
        }
    }
    let mut jobs = Vec::new();
    for (spec, a, b) in cells {
        // A plain job writes the names alone (as before); another the sides and options.
        let (home, away) = if spec.opts.is_empty() {
            (spec.home.text(), spec.away.text())
        } else {
            let opts: Vec<String> = spec.opts.iter().map(|(k, v)| format!("{k}={v}")).collect();
            (spec.home.text(), format!("{} opts={}", spec.away.text(), opts.join(",")))
        };
        for seed in a..=b {
            for (agent, kind) in agents {
                jobs.push(DiffJob { home: home.clone(), away: away.clone(), spec: spec.clone(), seed, agent, kind: *kind });
            }
        }
    }
    jobs
}

/// The parallel differential run: `diff_game` over every job on `threads` threads, each game
/// with its own ledger; a panic is that game's failure. Writes `games.tsv` (one line per game,
/// as it ends) and `summary.txt` (what is printed) under `out_dir`.
#[allow(clippy::too_many_arguments)]
fn diff_run(
    matchups: &str,
    seeds: (u64, u64),
    agent: &str,
    scale: f32,
    threads: usize,
    out_dir: &str,
    max_seconds: u64,
    cache: Option<(&str, bool, bool)>,
    ledger_mode: bool,
) {
    assert!(!matchups.is_empty() && !out_dir.is_empty(), "--diff needs --matchups and --out");
    // The team files of this checkout, whatever the working directory (the harness would
    // otherwise look relative to it and then in the main checkout).
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    let agents: Vec<(&'static str, AgentKind)> = match agent {
        "random" => vec![("random", AgentKind::Random)],
        "heuristic" => vec![("heuristic", AgentKind::Heuristic { temp_scale: scale })],
        "both" => vec![("random", AgentKind::Random), ("heuristic", AgentKind::Heuristic { temp_scale: scale })],
        other => panic!("unknown agent {other}"),
    };
    let jobs = diff_jobs(matchups, seeds, &agents);
    assert!(!jobs.is_empty(), "no games");
    // A cached game is recorded without its constructed scene (constructed.rs), so a scene
    // line under `--cache` would silently play the plain game: refuse the run.
    if cache.is_some() {
        if let Some(j) = jobs.iter().find(|j| ffb_fast_bridge::forced::constructed::scenes(&j.spec) != 0) {
            panic!("a matchup line asks for a harness scene ({}), which plays live only: run it with --no-cache", j.spec.home.text());
        }
    }
    // The star catalogue of this checkout when a job hires a star or the hire gate is on
    // (cash and bias: the rosters offer the squad's stars); never for the plain matrix, whose
    // cache key reads the environment.
    let hire_gate = ffb_fast_bridge::jobs::inducement_cash().is_some()
        && std::env::var("FFB_COVERAGE_BIAS").ok().and_then(|s| s.trim().parse::<f32>().ok()).is_some_and(|b| b > 0.0);
    if std::env::var_os("FFB_STARS_DIR").is_none()
        && (hire_gate || jobs.iter().any(|j| j.spec.home.star.is_some() || j.spec.away.star.is_some()))
    {
        std::env::set_var("FFB_STARS_DIR", ffb_fast_bridge::jobs::root().join("data/star_players"));
    }
    // (F17.1) The pregame window reads the teams without the engine (`start_run::pregame_inputs`):
    // the team directory fixed before any thread (`jobs::side_team` changes it for a moment).
    if ffb_fast_bridge::reports::pregame_on() {
        assert!(ffb_fast_bridge::reports::on(), "--pregame-reports is an option of --diff --reports");
        ffb_fast_bridge::start_run::pin_teams_dir();
    }
    // `--cache DIR`: recordings of the engine's side (made on a miss, used on a hit); its key
    // reads the environment, so it is made after the team directory is set.
    let cache = cache.map(|(dir, only, confirm)| {
        let mut c = ffb_fast_bridge::cache::Cache::new(dir, only);
        c.confirm = confirm;
        c
    });
    let cache = cache.as_ref();
    // Every side is a roster the harness knows: an unknown one becomes a lineman team, which
    // has one position.
    let mut sides: Vec<&Side> = jobs.iter().flat_map(|j| [&j.spec.home, &j.spec.away]).collect();
    sides.sort();
    sides.dedup();
    let mut names: Vec<&str> = sides.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    names.dedup();
    for side in &sides {
        if side.name == "lineman" {
            continue;
        }
        let team = ffb_fast_bridge::jobs::side_team(side, "home");
        let positions: std::collections::BTreeSet<&str> = team.players.iter().map(|p| p.position_id.as_str()).collect();
        assert!(positions.len() > 1, "{} is not a roster the harness knows: positions {positions:?}", side.text());
    }
    std::fs::create_dir_all(out_dir).expect("create --out");
    let games_path = format!("{out_dir}/games.tsv");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&games_path).expect("create games.tsv"));
    writeln!(file, "job\thome\taway\tagent\tseed\tdecisions\tentered\tnative\tout\tdifferences\tpanic\tms\tfirst_diff\tstop\tcache").unwrap();
    let file = Mutex::new(file);
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let wall = Instant::now();
    std::panic::set_hook(Box::new(|info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "?".to_string());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        LAST_PANIC.with(|p| *p.borrow_mut() = Some(format!("{msg} [{at}]")));
    }));
    let work = || {
        let mut part = DiffPart::default();
        loop {
            if max_seconds > 0 && wall.elapsed().as_secs() >= max_seconds {
                break;
            }
            let idx = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(idx) else { break };
            let mut l = Ledger::default();
            let t0 = Instant::now();
            let before = (part.cache.hits, part.cache.recorded, part.cache.failed, part.cache.reconverted);
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // (F17.1) The pregame report window of the job (`--pregame-reports`): its own
                // live engine start, whatever the cache does (`reports::compare_pregame`).
                if ffb_fast_bridge::reports::pregame_on() {
                    ffb_fast_bridge::reports::compare_pregame(job.seed, &job.spec);
                }
                match cache {
                    _ if ffb_fast_bridge::legal_bridge::on() => ffb_fast_bridge::legal_bridge::bridge_game(job.seed, &job.spec, job.kind, &mut l),
                    Some(c) if ledger_mode => c.diff_game_ledger(job.seed, &job.spec, job.kind, &mut l, &mut part.cov, &mut part.cache),
                    None if ledger_mode => diff_game_ledger(job.seed, &job.spec, job.kind, &mut l, &mut part.cov),
                    Some(c) => c.diff_game_spec(job.seed, &job.spec, job.kind, &mut l, &mut part.cache),
                    None => ffb_fast_bridge::forced::diff_game_spec(job.seed, &job.spec, job.kind, &mut l),
                }
            }));
            let ms = t0.elapsed().as_millis();
            // The cache's part in the game: a hit, converted again, played live (and recorded),
            // failed, or none.
            let cached = if cache.is_none() {
                "-"
            } else if part.cache.hits > before.0 {
                "hit"
            } else if part.cache.reconverted > before.3 {
                "reconverted"
            } else if part.cache.failed > before.2 {
                "failed"
            } else if part.cache.recorded > before.1 {
                "recorded"
            } else {
                "live"
            };
            let panicked = ran.is_err();
            if panicked {
                let what = LAST_PANIC.with(|p| p.borrow_mut().take()).unwrap_or_else(|| "?".to_string());
                l.games = 1;
                // The ledger counts a decision before anything is done at it.
                l.differences.push(format!("seed {} decision {}: PANIC {what}", job.seed, l.decisions.saturating_sub(1)));
                part.panics += 1;
            }
            let first = l.differences.first().map(|d| d.replace(['\t', '\n', '\r'], " ")).unwrap_or_default();
            let outs: u64 = l.out.values().sum();
            // Why the game was stopped before its end (not a difference): at most one reason.
            let stopped = l.stops.keys().next().map(|s| s.replace(['\t', '\n', '\r'], " ")).unwrap_or_default();
            {
                let s = part.split.entry((job.agent, !stopped.is_empty())).or_default();
                s[0] += 1;
                s[1] += l.decisions;
                s[2] += l.entered;
                s[3] += l.native;
                s[4] += !l.differences.is_empty() as u64;
            }
            {
                let mut f = file.lock().unwrap();
                writeln!(
                    f,
                    "{idx}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{outs}\t{}\t{}\t{ms}\t{first}\t{stopped}\t{cached}",
                    job.home,
                    job.away,
                    job.agent,
                    job.seed,
                    l.decisions,
                    l.entered,
                    l.native,
                    l.differences.len(),
                    panicked as u8
                )
                .unwrap();
                f.flush().unwrap();
            }
            if part.shortest.as_ref().map_or(true, |s| l.decisions < s.0) {
                part.shortest = Some((l.decisions, format!("{} v {} agent={} seed {}", job.home, job.away, job.agent, job.seed)));
            }
            part.ledger.games += l.games;
            part.ledger.decisions += l.decisions;
            part.ledger.entered += l.entered;
            part.ledger.native += l.native;
            for (why, n) in l.out {
                *part.ledger.out.entry(why).or_default() += n;
            }
            for (why, n) in l.stops {
                *part.ledger.stops.entry(why).or_default() += n;
            }
            for d in l.differences {
                part.differences.push((idx, format!("{} v {} agent={} {d}", job.home, job.away, job.agent)));
            }
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 500 == 0 {
                eprintln!("fast-bench --diff: {n}/{} games, {:.0} s", jobs.len(), wall.elapsed().as_secs_f64());
            }
        }
        part
    };
    let parts: Vec<DiffPart> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads.max(1))
            .map(|t| {
                std::thread::Builder::new()
                    .name(format!("diff-{t}"))
                    .stack_size(64 << 20)
                    .spawn_scoped(s, &work)
                    .expect("spawn")
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("a worker died outside a game")).collect()
    });
    let _ = std::panic::take_hook();
    let mut total = DiffPart::default();
    for p in parts {
        total.ledger.games += p.ledger.games;
        total.ledger.decisions += p.ledger.decisions;
        total.ledger.entered += p.ledger.entered;
        total.ledger.native += p.ledger.native;
        for (why, n) in p.ledger.out {
            *total.ledger.out.entry(why).or_default() += n;
        }
        for (why, n) in p.ledger.stops {
            *total.ledger.stops.entry(why).or_default() += n;
        }
        for (key, s) in p.split {
            let t = total.split.entry(key).or_default();
            for i in 0..5 {
                t[i] += s[i];
            }
        }
        total.differences.extend(p.differences);
        total.panics += p.panics;
        total.cache.add(&p.cache);
        total.cov.merge(&p.cov);
        if let Some(s) = p.shortest {
            if total.shortest.as_ref().map_or(true, |t| s.0 < t.0) {
                total.shortest = Some(s);
            }
        }
    }
    total.differences.sort();
    let l = &total.ledger;
    let mut text = String::new();
    use std::fmt::Write as _;
    writeln!(
        text,
        "FASTDIFF set=diff games={} of {} decisions={} entered={} native={} native_pct={:.2} differences={} panics={} \
         threads={threads} agent={agent} rosters={} wall_s={:.1}",
        l.games,
        jobs.len(),
        l.decisions,
        l.entered,
        l.native,
        100.0 * l.native as f64 / l.decisions.max(1) as f64,
        total.differences.len(),
        total.panics,
        names.len(),
        wall.elapsed().as_secs_f64()
    )
    .unwrap();
    if let Some((n, game)) = &total.shortest {
        writeln!(text, "SHORTEST decisions={n} {game}").unwrap();
    }
    // The games by agent and by whether they were stopped before their end (`STOP` says why).
    for ((agent, stopped), s) in &total.split {
        writeln!(
            text,
            "SPLIT agent={agent} stopped={} games={} decisions={} entered={} native={} native_pct={:.2} differences={}",
            if *stopped { "yes" } else { "no" },
            s[0],
            s[1],
            s[2],
            s[3],
            100.0 * s[3] as f64 / s[1].max(1) as f64,
            s[4]
        )
        .unwrap();
    }
    let mut stops: Vec<_> = l.stops.iter().collect();
    stops.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    writeln!(text, "STOPS games={} reasons={}", l.stops.values().sum::<u64>(), stops.len()).unwrap();
    for (why, n) in stops {
        writeln!(text, "STOP {n:>8} {why}").unwrap();
    }
    let mut out: Vec<_> = l.out.iter().collect();
    out.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let outs: u64 = l.out.values().sum();
    writeln!(text, "OUTS total={outs} reasons={}", out.len()).unwrap();
    for (why, n) in out {
        writeln!(text, "OUT {n:>8} {why}").unwrap();
    }
    // The differences by their text without numbers, each with its first game.
    let mut groups: BTreeMap<String, (u64, &str)> = BTreeMap::new();
    for (_, d) in &total.differences {
        // `HOME v AWAY agent=A seed S decision D: TEXT`
        let body = d.split_once(": ").map_or(d.as_str(), |x| x.1);
        let key: String = without_numbers(body).chars().take(400).collect();
        groups.entry(key).or_insert((0, d.as_str())).0 += 1;
    }
    let mut ranked: Vec<_> = groups.iter().collect();
    ranked.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    writeln!(text, "DIFFGROUPS {}", ranked.len()).unwrap();
    for (key, (n, example)) in ranked {
        writeln!(text, "DIFFGROUP {n:>6} {key}").unwrap();
        writeln!(text, "  EXAMPLE {example}").unwrap();
    }
    // What the cache did (one line, then the reasons of its misses).
    if let Some(c) = cache {
        text.push_str(&total.cache.lines(c));
    }
    for (_, d) in &total.differences {
        writeln!(text, "DIFF {d}").unwrap();
    }
    std::fs::write(format!("{out_dir}/summary.txt"), &text).expect("write summary.txt");
    if ffb_fast_bridge::legal_bridge::on() {
        std::fs::write(format!("{out_dir}/bridge.txt"), ffb_fast_bridge::legal_bridge::report()).expect("write bridge.txt");
        std::fs::write(format!("{out_dir}/engine_selfplay.txt"), ffb_fast_bridge::legal_bridge::selfplay_report()).expect("write engine_selfplay.txt");
    }
    let mut cert_fail = false;
    if ffb_fast_bridge::legal_probe::on() {
        std::fs::write(format!("{out_dir}/legal.txt"), ffb_fast_bridge::legal_probe::report()).expect("write legal.txt");
        println!("fast-bench --diff: wrote {out_dir}/legal.txt");
        // (12-29) The oracle checks the listed decisions only: the unlisted ones beside it.
        let (lines, unlisted) = ffb_fast_bridge::legal_probe::coverage();
        text.push_str(&lines);
        if unlisted && ffb_fast_bridge::legal_probe::cert() {
            text.push_str("FAIL a certification run with decisions that have no list (LEGAL-UNLISTED)\n");
            cert_fail = true;
        }
        // (12-30) The lists' own faults: bad codes (incl. route codes decoded to another path
        // than the oracle's), listed codes turned away, lists unequal to the oracle's.
        if let Some(faults) = ffb_fast_bridge::legal_probe::cert_faults() {
            text.push_str(&faults);
            if ffb_fast_bridge::legal_probe::cert() {
                text.push_str("FAIL a certification run with list faults (LEGAL-FAULT)\n");
                cert_fail = true;
            }
        }
        std::fs::write(format!("{out_dir}/summary.txt"), &text).expect("write summary.txt");
    } else if ffb_fast_bridge::legal_probe::cert() && !ffb_fast_bridge::legal_bridge::on() {
        text.push_str("FAIL a certification run (--cert) without the legal probe (--legal-oracle)\n");
        std::fs::write(format!("{out_dir}/summary.txt"), &text).expect("write summary.txt");
        cert_fail = true;
    }
    // (12-29) A certification engine self-play: every listed code played has an engine command,
    // and the fast core stays with the engine (`legal_bridge::selfplay_cert_failure`).
    if ffb_fast_bridge::legal_bridge::on() && ffb_fast_bridge::legal_probe::cert() {
        if let Some(why) = ffb_fast_bridge::legal_bridge::selfplay_cert_failure() {
            writeln!(text, "FAIL a certification engine self-play: {why}").unwrap();
            std::fs::write(format!("{out_dir}/summary.txt"), &text).expect("write summary.txt");
            cert_fail = true;
        }
    }
    // (m38) A certification run fails on any difference or panic (the m38 debug sets panicked
    // on a debug assert and still exited 0).
    if ffb_fast_bridge::legal_probe::cert() && (!total.differences.is_empty() || total.panics > 0) {
        writeln!(text, "FAIL a certification run with differences={} panics={}", total.differences.len(), total.panics).unwrap();
        std::fs::write(format!("{out_dir}/summary.txt"), &text).expect("write summary.txt");
        cert_fail = true;
    }
    // (F17.1) The report comparison: its file, and its total and kind lines in the summary.
    if ffb_fast_bridge::reports::on() {
        // (F17.2 W2) The host carry's comparison follows (`RESULT*` lines): a difference on a
        // finished field (`RESULTFAIL`) fails the run, one on an open field is counted only.
        let r = ffb_fast_bridge::reports::report() + &ffb_fast_bridge::host::carry::report();
        std::fs::write(format!("{out_dir}/reports.txt"), &r).expect("write reports.txt");
        let kept = ["REPORTS ", "REPORTKIND ", "REPORTMODELVIEW ", "REPORTFAIL ", "REPORTPREGAME ", "REPORTPREGAMEKIND ", "RESULTS ", "RESULTSITE ", "RESULTFIELD ", "RESULTFAIL "];
        for line in r.lines().filter(|l| kept.iter().any(|k| l.starts_with(k))) {
            writeln!(text, "{line}").unwrap();
        }
        std::fs::write(format!("{out_dir}/summary.txt"), &text).expect("write summary.txt");
        // Any report difference, unnamed rebuild failure or differing copy fails the run.
        if r.lines().any(|l| l.starts_with("REPORTFAIL ") || l.starts_with("RESULTFAIL ")) {
            cert_fail = true;
        }
    }
    if ledger_mode {
        std::fs::write(format!("{out_dir}/ledger.tsv"), total.cov.tsv()).expect("write ledger.tsv");
        println!("fast-bench --diff: wrote {out_dir}/ledger.tsv ({} rows)", total.cov.rows.len());
    }
    // The list of every difference is in the file; the screen gets the rest.
    for line in text.lines().filter(|l| !l.starts_with("DIFF ")) {
        println!("{line}");
    }
    println!("fast-bench --diff: wrote {games_path} and {out_dir}/summary.txt");
    if cert_fail {
        // A non-zero exit (the fast crates name no process API: ground rule 2).
        panic!("FAIL: a certification run (summary.txt: differences, panics, LEGAL-UNLISTED, LEGAL-TRUNCATED, LEGAL-FAULT, the engine self-play, or REPORTFAIL / RESULTFAIL in reports.txt)");
    }
}

/// Lower-case letters and digits only (step ids `ALL_YOU_CAN_EAT` / `AllYouCanEat`, kick-off
/// names `Time-out` / `TIME_OUT` meet).
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// The denominators of the ledger (COVERAGE_PLAN §4): kind → ids, from this checkout's sources.
fn ledger_denominators() -> Vec<(&'static str, Vec<String>)> {
    let root = ffb_fast_bridge::jobs::root();
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let json = |p: &str| -> serde_json::Value { serde_json::from_str(&read(p)).unwrap_or_else(|e| panic!("{p}: {e}")) };
    let mut out: Vec<(&'static str, Vec<String>)> = Vec::new();
    // Step kinds Java dispatches for bb2025.
    let mut steps: Vec<String> = read("crates/ffb-engine/src/step/java_step_dispatch.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 3 && f[2] == "bb2025").then(|| f[0].to_string())
        })
        .collect();
    steps.sort();
    steps.dedup();
    out.push(("step", steps));
    let mut skills: Vec<String> = ffb_model::factory::ruleset_skill_names::RULESET_SKILL_NAMES
        .iter()
        .filter(|(r, _, _)| *r == ffb_model::enums::Rules::Bb2025)
        .map(|(_, _, id)| format!("{id:?}"))
        .collect();
    skills.sort();
    skills.dedup();
    out.push(("skill", skills));
    // Options read on a live BB2025 path (docs/fast/options.md, status "read live").
    let options: Vec<String> = read("docs/fast/options.md")
        .lines()
        .filter(|l| l.starts_with("| ") && l.trim_end().ends_with("| read live |"))
        .filter_map(|l| l.split('|').nth(3).map(|c| c.trim().trim_matches('`').to_string()))
        .collect();
    out.push(("option", options));
    let stars = json("data/star_players/bb2025.json");
    let stars: Vec<String> = stars["stars"]
        .as_array()
        .map(|a| a.iter().filter_map(|s| s["id"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    out.push(("star", stars));
    let ind = json("data/inducements/bb2025_inducements.json");
    let ind: Vec<String> = ind["inducements"]
        .as_array()
        .map(|a| a.iter().filter_map(|s| s["id"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    out.push(("inducement", ind));
    out.push(("prayer", (1..=16).map(|r| r.to_string()).collect()));
    let kick: Vec<String> =
        (2..=12).filter_map(ffb_model::kickoff::kickoff_event_bb2025).map(|k| k.name().to_string()).collect();
    out.push(("kickoff", kick));
    out
}

/// `--ledger-merge DIR,DIR.. --out FILE`: the `ledger.tsv` of every run merged (written beside
/// FILE as `FILE.tsv`), and FILE: per kind of the denominators, the ids without a native count
/// (with what the engine did: never reached, or reached and handed back), and the ledger's ids
/// the denominator does not name.
fn ledger_merge(dirs: &str, out: &str) {
    let mut all = CoverageLedger::default();
    let mut runs = Vec::new();
    for d in dirs.split(',').filter(|d| !d.is_empty()) {
        let p = format!("{d}/ledger.tsv");
        let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"));
        all.merge(&CoverageLedger::read_tsv(&text).unwrap_or_else(|e| panic!("{p}: {e}")));
        runs.push(d.to_string());
    }
    std::fs::write(format!("{out}.tsv"), all.tsv()).expect("write merged ledger");
    use std::fmt::Write as _;
    let mut text = String::new();
    writeln!(text, "LEDGER runs={}", runs.join(",")).unwrap();
    for (kind, ids) in ledger_denominators() {
        // The ledger's rows of this kind by normalized id (an option row is `name=value`).
        let mut have: BTreeMap<String, [u64; 3]> = BTreeMap::new();
        let mut named: BTreeMap<String, String> = BTreeMap::new();
        // A skill counts its touches and the reports that name it (`skillrep`,
        // `ledger::skill_evidence`); the skills seen by reports alone are listed (SKILLREP).
        let mut touched: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for ((k, id), v) in &all.rows {
            if kind == "skill" && k == "skill" && v[0] > 0 {
                touched.insert(norm(id));
            }
            if k != kind && !(kind == "skill" && k == "skillrep") {
                continue;
            }
            let key = norm(if kind == "option" { id.split('=').next().unwrap_or(id) } else { id });
            let r = have.entry(key.clone()).or_default();
            for i in 0..3 {
                r[i] += v[i];
            }
            named.insert(key, id.clone());
        }
        let wanted: std::collections::BTreeSet<String> = ids.iter().map(|i| norm(i)).collect();
        let zero: Vec<(&String, [u64; 3])> =
            ids.iter().map(|i| (i, have.get(&norm(i)).copied().unwrap_or_default())).filter(|(_, v)| v[0] == 0).collect();
        let never = zero.iter().filter(|(_, v)| v[2] == 0).count();
        writeln!(
            text,
            "KIND {kind} denominator={} native={} zero={} (never reached {never}, reached and handed back {})",
            ids.len(),
            ids.len() - zero.len(),
            zero.len(),
            zero.len() - never
        )
        .unwrap();
        for (id, v) in &zero {
            let what = if v[2] == 0 { "never reached".to_string() } else { format!("handed back {} engine total {}", v[1], v[2]) };
            writeln!(text, "ZERO {kind} {id}: {what}").unwrap();
        }
        if kind == "skill" {
            for i in ids.iter().filter(|i| !touched.contains(&norm(i))) {
                if let Some(v) = have.get(&norm(i)).filter(|v| v[0] > 0) {
                    writeln!(text, "SKILLREP {i}: native by reports only, native={} handed_back={} engine_total={}", v[0], v[1], v[2]).unwrap();
                }
            }
        }
        for (key, v) in &have {
            if !wanted.contains(key) {
                writeln!(text, "EXTRA {kind} {} native={} handed_back={} engine_total={}", named[key], v[0], v[1], v[2]).unwrap();
            }
        }
    }
    // The kinds without a denominator: what handed back most.
    for kind in ["prompt", "report"] {
        let mut rows: Vec<(&String, &[u64; 3])> = all.rows.iter().filter(|((k, _), _)| k == kind).map(|((_, id), v)| (id, v)).collect();
        rows.sort_by(|a, b| b.1[1].cmp(&a.1[1]).then(a.0.cmp(b.0)));
        writeln!(text, "KIND {kind} ids={} zero_native={}", rows.len(), rows.iter().filter(|r| r.1[0] == 0).count()).unwrap();
        for (id, v) in rows.iter().filter(|r| r.1[0] == 0 || r.1[1] > 0).take(40) {
            writeln!(text, "HANDBACK {kind} {id}: native={} handed_back={} engine_total={}", v[0], v[1], v[2]).unwrap();
        }
    }
    std::fs::write(out, &text).expect("write --out");
    for line in text.lines().filter(|l| l.starts_with("KIND") || l.starts_with("LEDGER")) {
        println!("{line}");
    }
    println!("fast-bench --ledger-merge: wrote {out} and {out}.tsv");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--gen-props") {
        // F3.2: write the skill-property table of the fast core from the engine's own data.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ffb-fast/src/props.rs");
        std::fs::write(path, ffb_fast_bridge::props_gen::generate()).expect("write props.rs");
        println!("fast-bench: wrote {path}");
        return;
    }
    if args.get(1).map(String::as_str) == Some("--gen-data25") {
        // F12.27 (P1): the tables of the standalone start from the engine's own loader.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ffb-fast-start/src/data25.rs");
        std::fs::write(path, ffb_fast_bridge::start_gen::generate()).expect("write data25.rs");
        println!("fast-bench: wrote {path}");
        return;
    }
    if args.get(1).map(String::as_str) == Some("--standalone") {
        // F12.27: games played from the standalone start alone, by the fast core's own random
        // policy (no engine): games per second.
        ffb_fast_bridge::start_run::standalone_bench(&args[2..]);
        return;
    }
    if args.get(1).map(String::as_str) == Some("--model-probe") {
        // F17.2 W0: Game JSON sizes, snapshots per apply and (--timing) the build-cost bracket
        // and the side-file fill, on the existing engine's live games (`host::model_probe`).
        ffb_fast_bridge::host::model_probe::model_probe_main(&args[2..]);
        return;
    }
    if args.get(1).map(String::as_str) == Some("--selfplay") {
        // F13: whole games on the legal lists alone (start, legal, a random code, apply), the
        // search agent's reference loop: how games end, games/s and ns per decision.
        ffb_fast_bridge::legal_selfplay::selfplay_bench(&args[2..]);
        return;
    }
    let mut home = "lineman".to_string();
    let mut away = "lineman".to_string();
    let (mut first, mut last) = (1u64, 10u64);
    let mut agent = "random".to_string();
    let mut scale = 1.0f32;
    let mut census = false;
    let mut speed = false;
    let mut reps = 1000u32;
    let mut only: Option<String> = None;
    let mut micro = false;
    let mut verify_fastpath = false;
    let mut split = false;
    let mut split_next = false;
    let mut diff = false;
    let mut matchups = String::new();
    let mut threads = 1usize;
    let mut out_dir = String::new();
    let mut max_seconds = 0u64;
    let mut cache_dir: Option<String> = None;
    let mut cache_only = false;
    let mut cache_confirm = false;
    let mut no_cache = false;
    let mut ledger_mode = false;
    let mut ledger_merge_dirs: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        let value = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--speed" => {
                speed = true;
                i += 1;
                continue;
            }
            "--reps" => reps = value.parse().expect("--reps N"),
            "--only" => only = Some(value),
            "--micro" => {
                micro = true;
                i += 1;
                continue;
            }
            "--verify-fastpath" => {
                verify_fastpath = true;
                i += 1;
                continue;
            }
            "--split" => {
                split = true;
                i += 1;
                continue;
            }
            "--split-next" => {
                split_next = true;
                i += 1;
                continue;
            }
            "--matchup" => {
                let (h, a) = value.split_once(',').expect("--matchup HOME,AWAY");
                home = h.to_string();
                away = a.to_string();
            }
            "--census" => {
                census = true;
                i += 1;
                continue;
            }
            "--diff" => {
                diff = true;
                i += 1;
                continue;
            }
            "--cache" => cache_dir = Some(value),
            // F13: the legal lists through the existing engine every N decisions
            // (`legal_bridge.rs`, live games); the report is `bridge.txt` under `--out`.
            "--legal-bridge" => ffb_fast_bridge::legal_bridge::enable(value.parse().expect("--legal-bridge N")),
            // F13: the self-play loop through the existing engine (`legal_bridge.rs`, live
            // games); the report is `engine_selfplay.txt` under `--out`.
            "--legal-engine-selfplay" => {
                ffb_fast_bridge::legal_bridge::enable_selfplay();
                i += 1;
                continue;
            }
            // F13: the legal-action differential at every decision (`legal_probe.rs`); its
            // report is written to `legal.txt` under `--out`.
            // (m37 r17) `--legal-early`: the early-stop side check (`legal_probe::enable_early`);
            // with `--legal-oracle` on the same run the oracle's lists run whole.
            "--legal" | "--legal-oracle" | "--legal-timing" | "--legal-dialog" | "--legal-early" => {
                ffb_fast_bridge::legal_probe::enable();
                // The dialog audit (live games): off-dialog codes and answers per step.
                if args[i] == "--legal-dialog" {
                    ffb_fast_bridge::legal_probe::enable_dialog();
                }
                if args[i] == "--legal-oracle" {
                    ffb_fast_bridge::legal_probe::enable_oracle();
                }
                if args[i] == "--legal-early" {
                    ffb_fast_bridge::legal_probe::enable_early();
                }
                if args[i] == "--legal-timing" {
                    ffb_fast_bridge::legal_probe::enable_timing();
                }
                i += 1;
                continue;
            }
            // (12-29) A certification run: a decision without a list (unsupported, overflow)
            // prints a FAIL line and the run exits non-zero (`legal_probe::coverage`).
            "--cert" => {
                ffb_fast_bridge::legal_probe::enable_cert();
                i += 1;
                continue;
            }
            // (F17.1) The report comparison at every natively played decision (`reports.rs`);
            // its report is `reports.txt` under `--out`.
            "--reports" => {
                ffb_fast_bridge::reports::enable();
                i += 1;
                continue;
            }
            // (F17.1) With `--reports`: also the pregame window per job, the engine's reports
            // from the game's creation to its first decision against the fast start's records
            // (`reports::compare_pregame`; `REPORTPREGAME*` lines in reports.txt). Off by default.
            "--pregame-reports" => {
                ffb_fast_bridge::reports::enable_pregame();
                i += 1;
                continue;
            }
            "--cache-only" => {
                cache_only = true;
                i += 1;
                continue;
            }
            "--cache-confirm" => {
                cache_confirm = true;
                i += 1;
                continue;
            }
            "--no-cache" => {
                no_cache = true;
                i += 1;
                continue;
            }
            // The agents' coverage bias and the inducement cash (both engines' purchase gate):
            // environment variables the agents and the parity crate read, set before any thread.
            "--coverage-bias" => {
                value.parse::<f32>().expect("--coverage-bias F");
                std::env::set_var("FFB_COVERAGE_BIAS", &value);
            }
            "--inducement-cash" => {
                value.parse::<u64>().expect("--inducement-cash N");
                std::env::set_var("FFB_INDUCEMENT_CASH", &value);
            }
            // Both teams read the star / staff list in the home team's order (the double hire).
            "--hire-same-star" => {
                std::env::set_var("FFB_HIRE_SAME_STAR", "1");
                i += 1;
                continue;
            }
            "--ledger" => {
                ledger_mode = true;
                i += 1;
                continue;
            }
            "--ledger-merge" => ledger_merge_dirs = Some(value),
            "--matchups" => matchups = value,
            "--threads" => threads = value.parse().expect("--threads N"),
            "--out" => out_dir = value,
            "--max-seconds" => max_seconds = value.parse().expect("--max-seconds N"),
            "--home" => home = value,
            "--away" => away = value,
            "--agent" => agent = value,
            "--scale" => scale = value.parse().expect("--scale F"),
            "--seeds" => {
                let (a, b) = value.split_once('-').expect("--seeds A-B");
                first = a.parse().expect("--seeds A-B");
                last = b.parse().expect("--seeds A-B");
            }
            other => panic!("unknown argument {other}"),
        }
        i += 2;
    }
    if let Some(dirs) = ledger_merge_dirs {
        assert!(!out_dir.is_empty(), "--ledger-merge needs --out FILE");
        ledger_merge(&dirs, &out_dir);
        return;
    }
    if diff {
        assert!(!(cache_only && cache_dir.is_none()), "--cache-only needs --cache DIR");
        assert!(!(cache_confirm && cache_dir.is_none()), "--cache-confirm needs --cache DIR");
        assert!(!(cache_only && cache_confirm), "--cache-confirm plays live; --cache-only cannot");
        let cache = if no_cache { None } else { cache_dir.as_deref().map(|d| (d, cache_only, cache_confirm)) };
        diff_run(&matchups, (first, last), &agent, scale, threads, &out_dir, max_seconds, cache, ledger_mode);
        return;
    }
    assert!(!ledger_mode, "--ledger is an option of --diff");
    assert!(cache_dir.is_none() && !cache_only && !cache_confirm, "--cache is an option of --diff (--speed and the bench measure the engine)");
    let kind = match agent.as_str() {
        "random" => AgentKind::Random,
        "heuristic" => AgentKind::Heuristic { temp_scale: scale },
        other => panic!("unknown agent {other}"),
    };

    if census {
        // F5.6: step runs and waiting steps of the existing engine (the ledger's denominator).
        let mut c = ffb_fast_bridge::census::Census::default();
        for seed in first..=last {
            ffb_fast_bridge::census::census_game(seed, &home, &away, kind, &mut c);
        }
        c.print();
        return;
    }

    if speed {
        // F6.7: the fast core against the engine on the decisions the fast core answers natively.
        let mut s = ffb_fast_bridge::speed::Speed { only, micro: micro.then(Default::default), verify: verify_fastpath.then(Default::default), split, split_next, ..Default::default() };
        let wall = Instant::now();
        for seed in first..=last {
            ffb_fast_bridge::speed::speed_game(seed, &home, &away, kind, reps, &mut s);
        }
        s.print(&format!("{home} v {away} agent={agent} seeds={first}-{last}"), reps);
        println!("SPEED wall_s={:.1}", wall.elapsed().as_secs_f64());
        return;
    }

    let mut t = BenchTotals::default();
    let wall = Instant::now();
    for seed in first..=last {
        let t0 = Instant::now();
        let mut game = new_oracle_game(seed, &home, &away);
        let mut player = Player::new(kind, seed);
        t.setup_ns += t0.elapsed().as_nanos();
        bench_game(&mut game, |e| player.act(e), &mut t);
    }
    let games = t.games.max(1) as f64;
    println!(
        "FASTBENCH engine=classic {home} v {away} agent={agent} seeds={first}-{last} games={} finished={} \
         decisions={} engine_ms_per_game={:.3} engine_us_per_decision={:.2} agent_ms_per_game={:.3} \
         setup_ms_per_game={:.3} dice_per_game={:.1} events_per_game={:.1} score={}-{} wall_s={:.2}",
        t.games,
        t.finished,
        t.decisions,
        t.engine_ns as f64 / 1e6 / games,
        t.engine_ns as f64 / 1e3 / t.decisions.max(1) as f64,
        t.agent_ns as f64 / 1e6 / games,
        t.setup_ns as f64 / 1e6 / games,
        t.rng_calls as f64 / games,
        t.events as f64 / games,
        t.home_score,
        t.away_score,
        wall.elapsed().as_secs_f64(),
    );
}
