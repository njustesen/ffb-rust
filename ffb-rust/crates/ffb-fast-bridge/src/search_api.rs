//! A mid-game [`Game`] for a search, taken from a game of the existing engine
//! (`docs/fast/SEARCH_API.md`).
//!
//! Until the stand-alone start (`docs/fast/PREGAME_DESIGN.md`) is done, a fast game begins in
//! the existing engine: it plays the pregame and the turns before, and the fast core enters at a
//! decision the way the differential runner does (`runner::enter_view`). [`game_of`] turns the
//! runner's bundle into a [`Game`]; [`game_at`] plays a matchup with an agent to a decision and
//! enters there.
//!
//! The tests step the runner's bundle and a [`Game`] side by side over real games (live and
//! from the cache), and check the transposition hash on them: forks of one game that take the
//! same action on different dice are equal exactly when their hashes are.

use crate::harness::AgentKind;
use crate::runner::{enter_view, Fast};
use crate::view::{EngineSide, Live};
use ffb_fast::game::Game;

/// The runner's bundle as a [`Game`] (the same machine, position, path and dice).
pub(crate) fn game_of(f: Fast) -> Game {
    Game::from_ctx(f.m, f.ctx)
}

/// Plays `home` v `away` (team names as `fast-bench --matchup` takes them) on `seed` with
/// `agent` for both coaches, and enters the fast core at the first decision from `decision` on
/// (counted as the runner counts them) where it can. The game's dice are the runner's: the
/// engine's two streams at that point (`SeededDice::resume`). `Err` when the game ends first, or
/// at a stop of the engine.
pub fn game_at(seed: u64, home: &str, away: &str, agent: AgentKind, decision: usize) -> Result<(Game, usize), String> {
    let keep = |_: &ffb_engine::step::GameState, _: usize, a| a;
    let mut live = Live::new(seed, home, away, agent, &keep);
    let mut d = 0usize;
    loop {
        let (finished, waits) = live.over().map_err(|m| m.0)?;
        if finished || !waits {
            return Err(format!("the game ended at decision {d}"));
        }
        if d >= decision {
            let map = live.slot_map().map_err(|m| m.0)?.ok_or("no slot map")?;
            let view = live.view(&map).map_err(|m| m.0)?;
            if let Ok(f) = enter_view(&view, seed, &map) {
                return Ok((game_of(f), d));
            }
        }
        let (side, action) = live.act(d).map_err(|m| m.0)?;
        if let Err((e, _)) = live.apply(side, action).map_err(|m| m.0)? {
            return Err(format!("the engine refused the agent's action at decision {d}: {e}"));
        }
        d += 1;
        if d > crate::runner::DECISION_LIMIT {
            return Err("decision limit".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::SlotMap;
    use crate::runner::{action_of, compare_view, Rules};
    use crate::view::Miss;
    use ffb_engine::legal_actions::TeamSide;
    use ffb_fast::board::{Slot, NO_SLOT, SLOTS};
    use ffb_fast::dice::SeededDice;
    use ffb_fast::fastpath::{same_machine, same_position};
    use ffb_fast::game::Status;
    use ffb_fast::machine::{Fx, Halt};
    use ffb_fast::state::{td, Position};

    const HEURISTIC: AgentKind = AgentKind::Heuristic { temp_scale: 1.0 };

    /// What a walk saw.
    #[derive(Default, Debug)]
    struct Seen {
        games: usize,
        /// Decisions the runner's bundle and the game both answered, equal after.
        stepped: usize,
        /// Decisions where the fast core went in.
        entered: usize,
        /// Pairs of forks (same action, other dice) equal in every field a rule reads, and so
        /// equal in hash.
        same_pairs: usize,
        /// Of those, pairs whose dice differ: transpositions.
        same_pairs_other_dice: usize,
        /// Pairs that differ, and so differ in hash.
        other_pairs: usize,
        /// Pairs equal in hash and equal in every field but a skipped one the hash may tell
        /// apart (a false split: never a false merge).
        split_pairs: usize,
    }

    /// The board alike in what a rule reads: per slot the square and the state; on a square two
    /// players share, their order of arrival; the chomps.
    fn same_board(a: &Position, b: &Position) -> bool {
        let (x, y) = (&a.board, &b.board);
        if x.chomps() != y.chomps() {
            return false;
        }
        let rank = |p: &Position, s: Slot| {
            let c = p.board.coord(s);
            (0..SLOTS).filter(|&o| p.board.coord(o as Slot) == c && p.board.arrival(o as Slot) < p.board.arrival(s)).count()
        };
        let shared = |p: &Position, s: Slot| {
            let c = p.board.coord(s);
            c.is_some() && (0..SLOTS).any(|o| o as Slot != s && p.board.coord(o as Slot) == c)
        };
        (0..SLOTS as Slot).all(|s| {
            x.coord(s) == y.coord(s)
                && x.state(s) == y.state(s)
                && shared(a, s) == shared(b, s)
                && (!shared(a, s) || rank(a, s) == rank(b, s))
        })
    }

    /// Two games alike in every field a later rule reads: the classification of
    /// `ffb_fast::state_hash` written as a comparison (everything but the skipped fields).
    fn canonical_eq(a: &Game, b: &Game) -> bool {
        if !same_board(a.pos(), b.pos()) || a.pos().players.canon() != b.pos().players.canon() || a.path() != b.path() {
            return false;
        }
        let neutral = |p: &Position, board: &ffb_fast::board::Board| {
            let mut q = *p;
            // The used skills of a slot that holds no player (no square, no state).
            for s in 0..SLOTS {
                if p.board.coord(s as Slot).is_none() && p.board.state(s as Slot).is_none() {
                    q.used[s] = ffb_fast::state::UsedSet::EMPTY;
                }
            }
            q.board = *board;
            for t in &mut q.turn {
                t.blitzing = NO_SLOT;
                t.set_flag(td::TURN_STARTED, false);
            }
            q
        };
        let (pa, pb) = (neutral(a.pos(), &b.pos().board), neutral(b.pos(), &b.pos().board));
        let (mut ma, mut mb) = (*a.machine(), *b.machine());
        ma.bad_gotos = 0;
        mb.bad_gotos = 0;
        same_position(&pa, &pb) && same_machine(&ma, &mb)
    }

    /// Forks of `g` take `a` on `n` seeds; every pair is checked: canonical equality implies
    /// hash equality (and different games hash apart).
    fn check_forks(g: &Game, a: ffb_fast::rules::Action, n: u64, fx: &mut Fx, seen: &mut Seen) {
        let mut forks: Vec<(Game, Status)> = Vec::new();
        for k in 0..n {
            let mut f = g.clone();
            let s = f.apply_seeded(a, 0x5EED_0000 + k * 7919, fx);
            forks.push((f, s));
        }
        for i in 0..forks.len() {
            for j in i + 1..forks.len() {
                let (x, y) = (&forks[i].0, &forks[j].0);
                if !(forks[i].1.is_decision() && forks[j].1.is_decision()) {
                    continue;
                }
                let same = canonical_eq(x, y);
                let hash_same = x.hash() == y.hash();
                if same {
                    assert!(hash_same, "equal games hash apart: {:?} / {:?}", forks[i].1, forks[j].1);
                    seen.same_pairs += 1;
                    if x.dice() != y.dice() {
                        seen.same_pairs_other_dice += 1;
                    }
                } else if hash_same {
                    // Allowed only for what the hash keeps and the comparison neutralizes: none
                    // today, so a merge of different games is a defect.
                    seen.split_pairs += 1;
                    panic!("different games hash equal: {:?} / {:?}", forks[i].1, forks[j].1);
                } else {
                    seen.other_pairs += 1;
                }
            }
        }
    }

    /// The differential loop with a [`Game`] stepped beside the runner's bundle: after every
    /// command both are the same (position, machine, dice, status); the game's side is the
    /// engine's; at every `fork_every`-th native decision the forks are checked.
    fn walk(seed: u64, s: &mut impl EngineSide, fork_every: usize, seen: &mut Seen) -> Result<(), Miss> {
        let mut fx = Box::new(Fx::new());
        let mut fast: Option<(Fast, Game)> = None;
        let mut map: Option<SlotMap> = None;
        seen.games += 1;
        for d in 0..crate::runner::DECISION_LIMIT {
            let (finished, waits) = s.over()?;
            if finished || !waits {
                break;
            }
            let covered = match map.as_ref() {
                Some(m) => s.covers(m)?,
                None => false,
            };
            if !covered {
                map = s.slot_map()?;
            }
            let Some(mp) = map.as_ref() else { break };
            let view = s.view(mp)?;
            match &fast {
                Some((f, _)) => {
                    if let Err(e) = compare_view(&view, f, mp) {
                        panic!("seed {seed} decision {d}: the runner's bundle left the engine: {e}");
                    }
                }
                None => {
                    if let Ok(f) = enter_view(&view, seed, mp) {
                        let again = enter_view(&view, seed, mp).expect("enters twice");
                        fast = Some((f, game_of(again)));
                        seen.entered += 1;
                    }
                }
            }
            let (side, action) = s.act(d)?;
            if let Some((f, g)) = fast.as_mut() {
                let st = g.status();
                let dec = st.decision().unwrap_or_else(|| panic!("seed {seed} decision {d}: a game in the fast core at {st:?}"));
                assert_eq!(dec.home, side == TeamSide::Home, "seed {seed} decision {d}: the game's side is not the engine's");
                assert_eq!(Some(dec.step), f.m.current().map(|e| e.step));
                match action_of(&action, mp) {
                    None => fast = None,
                    Some(a) => {
                        if fork_every > 0 && d % fork_every == 0 {
                            check_forks(g, a, 6, &mut fx, seen);
                        }
                        let halt = f.m.apply::<Rules>(&mut f.ctx, a, &mut fx);
                        let st = g.apply(a, &mut fx);
                        assert!(same_position(&f.ctx.pos, g.pos()), "seed {seed} decision {d}: positions apart");
                        assert!(same_machine(&f.m, g.machine()), "seed {seed} decision {d}: machines apart");
                        assert_eq!(f.ctx.dice, *g.dice(), "seed {seed} decision {d}: dice apart");
                        assert_eq!(f.ctx.path, *g.path());
                        let expect = match halt {
                            Halt::Decision => st.is_decision(),
                            Halt::Unported(step) => st == Status::Unported(step),
                            Halt::Finished | Halt::Empty => matches!(st, Status::Over { .. } | Status::Stopped(_)),
                            Halt::Overflow => matches!(st, Status::Stopped(_)),
                        };
                        assert!(expect, "seed {seed} decision {d}: {halt:?} reads as {st:?}");
                        seen.stepped += 1;
                        if !st.is_decision() {
                            fast = None;
                        }
                    }
                }
            }
            if s.apply(side, action)?.is_err() {
                break;
            }
        }
        Ok(())
    }

    /// Live games of the engine (lineman v lineman, both agents).
    #[test]
    fn a_game_steps_as_the_runner_and_its_forks_hash_by_their_state() {
        let mut seen = Seen::default();
        let keep = |_: &ffb_engine::step::GameState, _: usize, a| a;
        for (seed, agent) in [(1u64, HEURISTIC), (2, AgentKind::Random)] {
            let mut live = Live::new(seed, "lineman", "lineman", agent, &keep);
            walk(seed, &mut live, 1, &mut seen).expect("the live engine answers");
        }
        eprintln!("SEARCH_API live {seen:?}");
        assert!(seen.stepped > 200 && seen.entered >= 2, "{seen:?}");
        assert!(seen.same_pairs_other_dice > 100 && seen.other_pairs > 100, "{seen:?}");
    }

    /// Games from the differential cache (`FFB_SEARCH_API_CACHE`, default `D:/ffb_fast/cache2`,
    /// the fast-core branch's cache): the plain jobs' recordings of the build's cache key, any
    /// matchup, `FFB_SEARCH_API_GAMES` of them (default 40) spread over the matchups, read as
    /// the runner reads them (`Cache::replay_of`: a recording of another conversion is converted
    /// again first). Fails when it finds no recording or plays no game.
    #[test]
    fn cached_games_step_as_the_runner_and_their_forks_hash_by_their_state() {
        let dir = std::env::var("FFB_SEARCH_API_CACHE").unwrap_or_else(|_| "D:/ffb_fast/cache2".into());
        let want: usize = std::env::var("FFB_SEARCH_API_GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
        let cache = crate::cache_run::Cache::new(&dir, false);
        // `DIR/KEY16/HOME-AWAY/AGENT-SEED.rec`; a job with a spec lies in `HOME-AWAY~TAG`.
        let root = std::path::PathBuf::from(&dir).join(&cache.key()[..16]);
        let walk_files = || {
            let mut files = Vec::new();
            let mut stack = vec![root.clone()];
            while let Some(p) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&p) else { continue };
                let mut entries: Vec<_> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
                entries.sort();
                for e in entries.into_iter().rev() {
                    if e.is_dir() {
                        if !e.file_name().is_some_and(|n| n.to_string_lossy().contains('~')) {
                            stack.push(e);
                        }
                    } else if e.extension().is_some_and(|x| x == "rec") {
                        files.push(e);
                    }
                }
            }
            files
        };
        let mut files = walk_files();
        // The cache key names the build profile, so a test build seldom finds the runs' own
        // recordings: it records the games it lacks as the runner does (fixed jobs, the same
        // every run, kept for the next run of the same key).
        if files.len() < want {
            const TEAMS: [&str; 6] = ["human", "orc", "dwarf", "skaven", "wood_elf", "chaos"];
            let mut stats = crate::cache_run::CacheStats::default();
            for i in 0..(want - files.len()) {
                let spec = crate::jobs::GameSpec::plain(TEAMS[i % 6], TEAMS[(i / 6 + i + 1) % 6]);
                let agent = if i % 2 == 0 { AgentKind::Random } else { HEURISTIC };
                cache.diff_game_spec(990_001 + i as u64, &spec, agent, &mut crate::runner::Ledger::default(), &mut stats);
            }
            files = walk_files();
        }
        assert!(!files.is_empty(), "SEARCH_API cache: no plain recordings under {}", root.display());
        // Spread over the matchups: every k-th file.
        let step = (files.len() / want).max(1);
        let mut seen = Seen::default();
        let mut misses = Vec::new();
        for path in files.iter().step_by(step).take(want) {
            let bytes = std::fs::read(path).expect("readable");
            let raw = zstd::stream::decode_all(&bytes[..]).expect("a zstd stream");
            let rec = crate::cache::decode(&raw).expect("a recording");
            let (seed, mut replay) = match cache.replay_of(rec) {
                Ok(r) => r,
                Err(why) => {
                    misses.push(format!("{}: {why}", path.display()));
                    continue;
                }
            };
            if let Err(m) = walk(seed, &mut replay, 3, &mut seen) {
                misses.push(format!("{}: {}", path.display(), m.0));
            }
        }
        eprintln!("SEARCH_API cache {} files, {} misses {misses:?}, {seen:?}", files.len(), misses.len());
        assert!(seen.games > 0 && seen.entered > 0, "SEARCH_API cache: no game played: {misses:?}");
        assert!(misses.len() * 4 <= want.min(files.len()), "too many recordings missed: {misses:?}");
        assert!(seen.stepped > 1000 && seen.same_pairs_other_dice > 100 && seen.other_pairs > 100, "{seen:?}");
    }

    /// [`game_at`] enters where the runner enters.
    #[test]
    fn game_at_gives_a_game_at_a_decision() {
        let (g, d) = game_at(3, "lineman", "lineman", HEURISTIC, 40).expect("a game");
        assert!(d >= 40);
        assert!(g.status().is_decision(), "{:?}", g.status());
        // The dice go on from the engine's streams.
        let dice: SeededDice = *g.dice();
        assert!(dice.calls > 0 || dice.java_calls > 0);
        assert_eq!(g.score(), [g.pos().g.score[0], g.pos().g.score[1]]);
    }

    /// Costs of the search API on real positions, in a release build:
    /// `cargo test --release -p ffb-fast-bridge search_api_costs -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn search_api_costs() {
        // The random agent's positions are the mix `fast-bench --speed` times.
        costs("random", AgentKind::Random);
        costs("heuristic", HEURISTIC);
    }

    fn costs(label: &str, agent: AgentKind) {
        use std::hint::black_box;
        use std::time::Instant;
        let mut games: Vec<(Game, ffb_fast::rules::Action)> = Vec::new();
        let keep = |_: &ffb_engine::step::GameState, _: usize, a| a;
        // Positions with the action the agent took, from a few live games.
        for seed in 1..=4u64 {
            let mut live = Live::new(seed, "lineman", "lineman", agent, &keep);
            let mut cur: Option<Game> = None;
            let mut map: Option<SlotMap> = None;
            for d in 0..crate::runner::DECISION_LIMIT {
                let (finished, waits) = live.over().unwrap();
                if finished || !waits {
                    break;
                }
                if map.is_none() || !live.covers(map.as_ref().unwrap()).unwrap() {
                    map = live.slot_map().unwrap();
                }
                let mp = map.as_ref().unwrap();
                if cur.is_none() {
                    cur = enter_view(&live.view(mp).unwrap(), seed, mp).ok().map(game_of);
                }
                let (side, action) = live.act(d).unwrap();
                if let Some(g) = cur.as_mut() {
                    match action_of(&action, mp) {
                        Some(a) => {
                            games.push((g.clone(), a));
                            let mut fx = Box::new(Fx::new());
                            if !g.apply(a, &mut fx).is_decision() {
                                cur = None;
                            }
                        }
                        None => cur = None,
                    }
                }
                if live.apply(side, action).unwrap().is_err() {
                    break;
                }
            }
        }
        let n = games.len();
        assert!(n > 500, "{n}");
        let mut fx = Box::new(Fx::new());
        let mut node = games[0].0.clone();
        let reps = 50;
        let t = Instant::now();
        for _ in 0..reps {
            for (g, _) in &games {
                node.copy_from(black_box(g));
                black_box(&node);
            }
        }
        let copy_ns = t.elapsed().as_nanos() as f64 / (reps * n) as f64;
        let t = Instant::now();
        for _ in 0..reps {
            for (g, _) in &games {
                let c = black_box(g).clone();
                black_box(&c);
            }
        }
        let clone_ns = t.elapsed().as_nanos() as f64 / (reps * n) as f64;
        let t = Instant::now();
        let mut acc = 0u64;
        for _ in 0..reps {
            for (g, _) in &games {
                acc ^= black_box(g).hash();
            }
        }
        black_box(acc);
        let hash_ns = t.elapsed().as_nanos() as f64 / (reps * n) as f64;
        let t = Instant::now();
        for r in 0..reps {
            for (g, a) in &games {
                node.copy_from(g);
                black_box(node.apply_seeded(*a, r as u64, &mut fx));
            }
        }
        let fork_apply_ns = t.elapsed().as_nanos() as f64 / (reps * n) as f64;
        eprintln!(
            "SEARCH_API_COSTS {label} cold (each pass walks all {n} positions, {:.1} MB) size_game={} size_position={} size_machine={} copy_from_ns={copy_ns:.1} clone_ns={clone_ns:.1} hash_ns={hash_ns:.1} copy_from_plus_apply_ns={fork_apply_ns:.1} apply_ns={:.1}",
            (n * std::mem::size_of::<Game>()) as f64 / 1e6,
            std::mem::size_of::<Game>(),
            std::mem::size_of::<Position>(),
            std::mem::size_of::<ffb_fast::machine::Machine<ffb_fast::rules::Action>>(),
            fork_apply_ns - copy_ns
        );
        // Hot: each position many times in a row (a search's node in cache; as `--speed` times).
        let inner = 50;
        let (mut copy, mut hash, mut both) = (0u128, 0u128, 0u128);
        for (g, a) in &games {
            let t = Instant::now();
            for _ in 0..inner {
                node.copy_from(black_box(g));
                black_box(&node);
            }
            copy += t.elapsed().as_nanos();
            let t = Instant::now();
            for _ in 0..inner {
                acc ^= black_box(g).hash();
            }
            hash += t.elapsed().as_nanos();
            let t = Instant::now();
            for r in 0..inner {
                node.copy_from(g);
                black_box(node.apply_seeded(*a, r as u64, &mut fx));
            }
            both += t.elapsed().as_nanos();
        }
        black_box(acc);
        let per = |x: u128| x as f64 / (inner * n) as f64;
        eprintln!(
            "SEARCH_API_COSTS {label} hot positions={n} copy_from_ns={:.1} hash_ns={:.1} copy_from_plus_apply_ns={:.1} apply_ns={:.1}",
            per(copy),
            per(hash),
            per(both),
            per(both) - per(copy)
        );
    }
}
