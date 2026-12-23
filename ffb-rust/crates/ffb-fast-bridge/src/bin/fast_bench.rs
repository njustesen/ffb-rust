//! F1.1: engine time per game through the engine seam, one thread, no other process.
//!
//! `fast-bench [--home R] [--away R] [--seeds A-B] [--agent random|heuristic] [--scale F] [--census]`
//! `fast-bench --speed [--matchup HOME,AWAY] [--seeds A-B] [--reps N]` (F6.7, see `speed.rs`)
//!
//! Prints one line of totals: games, decisions, engine ms per game, engine µs per decision,
//! agent ms per game, setup ms per game, dice per game.

use ffb_fast_bridge::harness::{bench_game, new_oracle_game, AgentKind, BenchTotals, Player};
use std::time::Instant;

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
        let mut s = ffb_fast_bridge::speed::Speed::default();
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
