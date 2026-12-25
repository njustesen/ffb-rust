//! The differential cache on disk (`fast-bench --diff --cache DIR`): where the recordings of
//! `cache.rs` lie, when one is used, recorded or confirmed live, and what was done, summed.
//!
//! This file is not part of the cache key (`build.rs` hashes `cache.rs`, which makes and reads
//! the recordings): how a run uses the recordings does not change what they hold. A recording
//! names its key and its game (`Cache::identity`), so one in the wrong place is a miss.

use crate::cache::{cache_key, decode, encode, GameRec, Recorder, Replay, IN_REPLAY};
use crate::harness::AgentKind;
use crate::jobs::{diff_game_spec, live_for, GameSpec};
#[cfg(test)]
use crate::runner::diff_game;
use crate::runner::{diff_game_on, Ledger};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::step::GameState;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where the recordings lie and how they are used.
pub struct Cache {
    pub dir: PathBuf,
    /// A game without a usable recording fails instead of being played live, and a replay with
    /// a difference is not confirmed live.
    pub only: bool,
    key: String,
}

/// What the cache did, summed over games.
#[derive(Default, Clone, Debug)]
pub struct CacheStats {
    pub games: u64,
    /// Games answered from a recording.
    pub hits: u64,
    /// Games played live and recorded (each after a miss).
    pub recorded: u64,
    /// The reasons of the misses (numbers dropped).
    pub misses: BTreeMap<String, u64>,
    /// Games failed for want of a recording (`only`).
    pub failed: u64,
    /// Games played live without the cache (`FFB_FAST_TRACE` / `FFB_FAST_OUT_DETAIL`).
    pub bypass: u64,
    /// Replays with a difference whose live game gave the same ledger.
    pub confirmed: u64,
    /// Replays with a difference whose live game gave another ledger (the live one is kept).
    pub mismatches: u64,
    pub bytes_read: u64,
    pub bytes_written: u64,
    /// Recordings that could not be kept (`Recorder::broken`).
    pub unkept: u64,
}

impl CacheStats {
    pub fn add(&mut self, o: &CacheStats) {
        self.games += o.games;
        self.hits += o.hits;
        self.recorded += o.recorded;
        for (k, n) in &o.misses {
            *self.misses.entry(k.clone()).or_default() += n;
        }
        self.failed += o.failed;
        self.bypass += o.bypass;
        self.confirmed += o.confirmed;
        self.mismatches += o.mismatches;
        self.bytes_read += o.bytes_read;
        self.bytes_written += o.bytes_written;
        self.unkept += o.unkept;
    }

    /// The summary lines (`CACHE`, `CACHEMISS`).
    pub fn lines(&self, cache: &Cache) -> String {
        let mut s = format!(
            "CACHE dir={} key={} games={} hits={} hit_pct={:.2} misses={} recorded={} failed={} bypass={} confirmed={} \
             mismatches={} unkept={} read_mb={:.1} written_mb={:.1}\n",
            cache.dir.display(),
            &cache.key[..16],
            self.games,
            self.hits,
            100.0 * self.hits as f64 / self.games.max(1) as f64,
            self.misses.values().sum::<u64>(),
            self.recorded,
            self.failed,
            self.bypass,
            self.confirmed,
            self.mismatches,
            self.unkept,
            self.bytes_read as f64 / 1e6,
            self.bytes_written as f64 / 1e6,
        );
        let mut m: Vec<_> = self.misses.iter().collect();
        m.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (why, n) in m {
            s.push_str(&format!("CACHEMISS {n:>8} {why}\n"));
        }
        s
    }
}

/// The agent as it is named in a recording's path.
fn agent_tag(agent: AgentKind) -> String {
    match agent {
        AgentKind::Random => "random".into(),
        AgentKind::Heuristic { temp_scale } => format!("heuristic{:08x}", temp_scale.to_bits()),
    }
}

/// A number no other run of this program uses at the same time (the start time in
/// nanoseconds, fixed for the run): temporary files of two runs do not meet.
fn unique() -> u128 {
    static START: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    *START.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()))
}

fn without_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>, only: bool) -> Cache {
        Cache { dir: dir.into(), only, key: cache_key() }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    fn identity(&self, seed: u64, home: &str, away: &str, agent: AgentKind) -> String {
        format!("{}|{home}|{away}|{}|{seed}", self.key, agent_tag(agent))
    }

    /// The identity of a job: a plain job's is [`Cache::identity`]'s; another adds its spec
    /// (`GameSpec::extra`).
    fn spec_identity(&self, seed: u64, spec: &GameSpec, agent: AgentKind) -> String {
        let base = self.identity(seed, &spec.home.name, &spec.away.name, agent);
        if spec.is_plain() {
            base
        } else {
            format!("{base}|{}", spec.extra())
        }
    }

    /// `DIR/KEY16/HOME-AWAY/AGENT-SEED.rec`.
    pub fn path(&self, seed: u64, home: &str, away: &str, agent: AgentKind) -> PathBuf {
        self.dir.join(&self.key[..16]).join(format!("{home}-{away}")).join(format!("{}-{seed}.rec", agent_tag(agent)))
    }

    /// A plain job's [`Cache::path`]; another lies in `HOME-AWAY~TAG` (`GameSpec::tag`).
    pub fn spec_path(&self, seed: u64, spec: &GameSpec, agent: AgentKind) -> PathBuf {
        let (h, a) = (&spec.home.name, &spec.away.name);
        if spec.is_plain() {
            return self.path(seed, h, a, agent);
        }
        self.dir.join(&self.key[..16]).join(format!("{h}-{a}~{}", spec.tag())).join(format!("{}-{seed}.rec", agent_tag(agent)))
    }

    fn load(&self, path: &Path, identity: &str, stats: &mut CacheStats) -> Result<GameRec, String> {
        let bytes = std::fs::read(path).map_err(|_| "no recording".to_string())?;
        stats.bytes_read += bytes.len() as u64;
        let raw = zstd::stream::decode_all(&bytes[..]).map_err(|e| format!("unreadable recording: {e}"))?;
        let rec = decode(&raw)?;
        if rec.identity != identity {
            return Err("a recording of another game or key".into());
        }
        Ok(rec)
    }

    /// Writes a recording whole or not at all (a temporary file, renamed).
    fn store(&self, path: &Path, rec: &GameRec, stats: &mut CacheStats) {
        let Ok(bytes) = zstd::stream::encode_all(&encode(rec)[..], 3) else { return };
        let Some(dir) = path.parent() else { return };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("tmp{}-{n}", unique()));
        if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, path).is_ok() {
            stats.bytes_written += bytes.len() as u64;
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Plays the game live and records it. A panic of the game is passed on after the
    /// recording (of the states before it) is stored.
    fn record(&self, seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats) {
        let tweak = |_: &GameState, _: usize, a: EngineAction| a;
        let path = self.spec_path(seed, spec, agent);
        let identity = self.spec_identity(seed, spec, agent);
        // Every team is built under the lock of `jobs.rs` (a plain job's game is the old one).
        let mut rec = Recorder::new(live_for(seed, spec, agent, &tweak), identity);
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| diff_game_on(seed, &mut rec, ledger)));
        match rec.broken {
            None => {
                self.store(&path, &rec.rec, stats);
                stats.recorded += 1;
            }
            Some(_) => stats.unkept += 1,
        }
        match ran {
            Ok(Ok(())) => {}
            Ok(Err(m)) => unreachable!("the live engine answers every question: {m:?}"),
            Err(p) => std::panic::resume_unwind(p),
        }
    }

    /// [`diff_game`] through the cache: from the recording when it answers every question,
    /// else live (and recorded).
    pub fn diff_game(&self, seed: u64, home: &str, away: &str, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats) {
        self.diff_game_spec(seed, &GameSpec::plain(home, away), agent, ledger, stats)
    }

    /// [`Cache::diff_game`] for a job (`jobs.rs`).
    pub fn diff_game_spec(&self, seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats) {
        let (home, away) = (spec.home.name.as_str(), spec.away.name.as_str());
        stats.games += 1;
        if std::env::var_os("FFB_FAST_TRACE").is_some() || std::env::var_os("FFB_FAST_OUT_DETAIL").is_some() {
            stats.bypass += 1;
            return diff_game_spec(seed, spec, agent, ledger);
        }
        let path = self.spec_path(seed, spec, agent);
        let identity = self.spec_identity(seed, spec, agent);
        let saved = ledger.clone();
        let miss = match self.load(&path, &identity, stats).and_then(Replay::new) {
            Err(why) => why,
            Ok(mut replay) => {
                IN_REPLAY.with(|c| c.set(false));
                let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| diff_game_on(seed, &mut replay, ledger)));
                match ran {
                    Ok(Ok(())) => {
                        if ledger.differences.is_empty() || self.only {
                            stats.hits += 1;
                            return;
                        }
                        // A difference: the live game gives the verdict (and its dump). It is
                        // not recorded: it stops at its first difference, and the recording
                        // that goes on beyond it stays for a build that gets past it.
                        let cached = std::mem::replace(ledger, saved);
                        diff_game_spec(seed, spec, agent, ledger);
                        if *ledger == cached {
                            stats.hits += 1;
                            stats.confirmed += 1;
                        } else {
                            stats.mismatches += 1;
                            eprintln!(
                                "fast-bench --cache: the replay of {home} v {away} {} seed {seed} disagrees with the live game: \
                                 replay {:?}, live {:?}",
                                agent_tag(agent),
                                cached.differences.first(),
                                ledger.differences.first()
                            );
                        }
                        return;
                    }
                    Ok(Err(m)) => m.0,
                    Err(p) if !IN_REPLAY.with(|c| c.get()) => {
                        // The game panicked (the fast core, as it would live).
                        if self.only {
                            std::panic::resume_unwind(p);
                        }
                        "the replayed game panicked (played live for the verdict)".to_string()
                    }
                    Err(_) => "the replay panicked".to_string(),
                }
            }
        };
        *ledger = saved;
        *stats.misses.entry(without_numbers(&miss)).or_default() += 1;
        if self.only {
            stats.failed += 1;
            ledger.games += 1;
            ledger.differences.push(format!("seed {seed} decision 0: cache miss: {miss}"));
            return;
        }
        self.record(seed, spec, agent, ledger, stats);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording's place names the key, the game and the agent (with its scale).
    #[test]
    fn a_recording_lies_under_its_key_and_game() {
        let cache = Cache { dir: PathBuf::from("D:/x"), only: false, key: cache_key() };
        let p = cache.path(12, "orc", "human", AgentKind::Heuristic { temp_scale: 1.0 });
        assert_eq!(p, PathBuf::from(format!("D:/x/{}/orc-human/heuristic3f800000-12.rec", &cache.key[..16])));
        assert_ne!(cache.identity(12, "orc", "human", AgentKind::Random), cache.identity(13, "orc", "human", AgentKind::Random));
        assert_ne!(
            cache.identity(12, "orc", "human", AgentKind::Heuristic { temp_scale: 0.0 }),
            cache.identity(12, "orc", "human", AgentKind::Heuristic { temp_scale: 1.0 })
        );
        assert_eq!(without_numbers("state 50: no view 7"), "state #: no view #");
    }

    /// A plain job keeps the place and identity of the matrix's recordings; a job with a star,
    /// a directory or options lies apart and names its spec.
    #[test]
    fn a_plain_job_keeps_its_recording_and_a_spec_job_lies_apart() {
        let cache = Cache { dir: PathBuf::from("D:/x"), only: false, key: cache_key() };
        let agent = AgentKind::Random;
        let plain = GameSpec::plain("orc", "human");
        assert_eq!(cache.spec_path(12, &plain, agent), cache.path(12, "orc", "human", agent));
        assert_eq!(cache.spec_identity(12, &plain, agent), cache.identity(12, "orc", "human", agent));
        let star = GameSpec { home: crate::jobs::Side::parse("orc+star.morg_n_thorg").unwrap(), ..plain.clone() };
        let opts = GameSpec { opts: vec![("foulBonus".into(), "true".into())], ..plain.clone() };
        for s in [&star, &opts] {
            assert_ne!(cache.spec_path(12, s, agent), cache.path(12, "orc", "human", agent));
            assert!(cache.spec_identity(12, s, agent).ends_with(&s.extra()));
        }
        assert_ne!(cache.spec_path(12, &star, agent), cache.spec_path(12, &opts, agent));
    }

    /// A miss is recorded, then answered; `only` fails a game without a recording.
    #[test]
    fn a_miss_records_and_a_hit_replays() {
        // In the target directory, beside the test binary.
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join(format!("cache-test-{}", unique()));
        let _ = std::fs::remove_dir_all(&dir);
        let agent = AgentKind::Random;
        let only = Cache::new(&dir, true);
        let (mut l0, mut s0) = (Ledger::default(), CacheStats::default());
        only.diff_game(5, "lineman", "lineman", agent, &mut l0, &mut s0);
        assert_eq!((s0.failed, s0.hits), (1, 0));
        assert!(l0.differences[0].contains("cache miss: no recording"), "{:?}", l0.differences);
        let cache = Cache::new(&dir, false);
        let (mut l1, mut s1) = (Ledger::default(), CacheStats::default());
        cache.diff_game(5, "lineman", "lineman", agent, &mut l1, &mut s1);
        assert_eq!((s1.recorded, s1.hits), (1, 0));
        let (mut l2, mut s2) = (Ledger::default(), CacheStats::default());
        only.diff_game(5, "lineman", "lineman", agent, &mut l2, &mut s2);
        assert_eq!((s2.hits, s2.failed), (1, 0));
        let mut live = Ledger::default();
        diff_game(5, "lineman", "lineman", agent, &mut live);
        assert_eq!(l1, live);
        assert_eq!(l2, live);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
