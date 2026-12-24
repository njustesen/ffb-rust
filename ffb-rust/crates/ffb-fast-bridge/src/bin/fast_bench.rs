//! F1.1: engine time per game through the engine seam, one thread, no other process.
//!
//! `fast-bench [--home R] [--away R] [--seeds A-B] [--agent random|heuristic] [--scale F] [--census]`
//! `fast-bench --speed [--matchup HOME,AWAY] [--seeds A-B] [--reps N] [--only KIND]` (F6.7, see `speed.rs`;
//! `--only "InitSelecting <- Move"` times only the decisions whose kind contains the text; built with the
//! feature `counters` it also prints the cost picture of one apply: PICTURE, PART, STEPNS; `--micro` adds
//! loops over single functions at every `InitSelecting <- Move` decision: MICRO)
//! `fast-bench --diff --matchups FILE|H:A,H:A.. --out DIR [--seeds A-B] [--agent random|heuristic|both]`
//! `           [--scale F] [--threads N] [--max-seconds S]` (the parallel differential run, see `diff_run`)
//! `           [--cache DIR [--cache-only]] [--no-cache]` (the engine's side from recordings under DIR,
//! made on a miss, used on a hit; `--cache-only` fails a game without a recording; see `cache.rs`)
//!
//! Prints one line of totals: games, decisions, engine ms per game, engine µs per decision,
//! agent ms per game, setup ms per game, dice per game.

use ffb_fast_bridge::harness::{bench_game, new_oracle_game, AgentKind, BenchTotals, Player};
use ffb_fast_bridge::runner::{diff_game, Ledger};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

struct DiffJob {
    home: String,
    away: String,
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

/// The jobs of `--matchups`: a file with one `HOME AWAY [A-B]` per line (`#` starts a comment;
/// a line without its own seeds plays `seeds`), or a list `HOME:AWAY,HOME:AWAY`.
fn diff_jobs(matchups: &str, seeds: (u64, u64), agents: &[(&'static str, AgentKind)]) -> Vec<DiffJob> {
    let mut cells: Vec<(String, String, u64, u64)> = Vec::new();
    if std::path::Path::new(matchups).is_file() {
        let text = std::fs::read_to_string(matchups).expect("read --matchups");
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("");
            let w: Vec<&str> = line.split_whitespace().collect();
            match w.as_slice() {
                [] => {}
                [h, a] => cells.push((h.to_string(), a.to_string(), seeds.0, seeds.1)),
                [h, a, s] => {
                    let (x, y) = s.split_once('-').unwrap_or((s, s));
                    cells.push((h.to_string(), a.to_string(), x.parse().expect("seeds A-B"), y.parse().expect("seeds A-B")));
                }
                _ => panic!("--matchups line: {line}"),
            }
        }
    } else {
        for m in matchups.split(',').filter(|m| !m.is_empty()) {
            let (h, a) = m.split_once(':').expect("--matchups HOME:AWAY,..");
            cells.push((h.to_string(), a.to_string(), seeds.0, seeds.1));
        }
    }
    let mut jobs = Vec::new();
    for (home, away, a, b) in cells {
        for seed in a..=b {
            for (agent, kind) in agents {
                jobs.push(DiffJob { home: home.clone(), away: away.clone(), seed, agent, kind: *kind });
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
    cache: Option<(&str, bool)>,
) {
    assert!(!matchups.is_empty() && !out_dir.is_empty(), "--diff needs --matchups and --out");
    // The team files of this checkout, whatever the working directory (the harness would
    // otherwise look relative to it and then in the main checkout).
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    // `--cache DIR`: recordings of the engine's side (made on a miss, used on a hit); its key
    // reads the environment, so it is made after the team directory is set.
    let cache = cache.map(|(dir, only)| ffb_fast_bridge::cache::Cache::new(dir, only));
    let cache = cache.as_ref();
    let agents: Vec<(&'static str, AgentKind)> = match agent {
        "random" => vec![("random", AgentKind::Random)],
        "heuristic" => vec![("heuristic", AgentKind::Heuristic { temp_scale: scale })],
        "both" => vec![("random", AgentKind::Random), ("heuristic", AgentKind::Heuristic { temp_scale: scale })],
        other => panic!("unknown agent {other}"),
    };
    let jobs = diff_jobs(matchups, seeds, &agents);
    assert!(!jobs.is_empty(), "no games");
    // Every name is a roster the harness knows: an unknown one becomes a lineman team, which
    // has one position.
    let mut names: Vec<&str> = jobs.iter().flat_map(|j| [j.home.as_str(), j.away.as_str()]).collect();
    names.sort();
    names.dedup();
    for name in &names {
        if *name == "lineman" {
            continue;
        }
        let team = ffb_parity::harness_api::make_team(name, "home", "bb2025");
        let positions: std::collections::BTreeSet<&str> = team.players.iter().map(|p| p.position_id.as_str()).collect();
        assert!(positions.len() > 1, "{name} is not a roster the harness knows: positions {positions:?}");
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
            let before = (part.cache.hits, part.cache.recorded, part.cache.failed);
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match cache {
                Some(c) => c.diff_game(job.seed, &job.home, &job.away, job.kind, &mut l, &mut part.cache),
                None => diff_game(job.seed, &job.home, &job.away, job.kind, &mut l),
            }));
            let ms = t0.elapsed().as_millis();
            // The cache's part in the game: a hit, played live (and recorded), failed, or none.
            let cached = if cache.is_none() {
                "-"
            } else if part.cache.hits > before.0 {
                "hit"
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
    // The list of every difference is in the file; the screen gets the rest.
    for line in text.lines().filter(|l| !l.starts_with("DIFF ")) {
        println!("{line}");
    }
    println!("fast-bench --diff: wrote {games_path} and {out_dir}/summary.txt");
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
    let mut no_cache = false;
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
            "--cache-only" => {
                cache_only = true;
                i += 1;
                continue;
            }
            "--no-cache" => {
                no_cache = true;
                i += 1;
                continue;
            }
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
    if diff {
        assert!(!(cache_only && cache_dir.is_none()), "--cache-only needs --cache DIR");
        let cache = if no_cache { None } else { cache_dir.as_deref().map(|d| (d, cache_only)) };
        diff_run(&matchups, (first, last), &agent, scale, threads, &out_dir, max_seconds, cache);
        return;
    }
    assert!(cache_dir.is_none() && !cache_only, "--cache is an option of --diff (--speed and the bench measure the engine)");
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
