//! The differential cache on disk (`fast-bench --diff --cache DIR`): where the recordings of
//! `cache.rs` lie, when one is used, converted again, recorded or confirmed live, and what was
//! done, summed.
//!
//! This file is not part of the cache keys (`build.rs`): how a run uses the recordings does not
//! change what they hold. A recording names its key and its game (`Cache::identity`), so one in
//! the wrong place is a miss. A recording of this engine's side whose conversion key is not the
//! build's is converted again (`Recorder::rerun`: the engine plays the recorded actions, checked
//! against the recording, and the build converts) and kept with the build's conversion.
//!
//! A ledger game (`--ledger`) goes through the cache too: a recording keeps the engine's work of
//! every interval, and `ledger::account` counts it with the replay's native decisions.
//!
//! `confirm` (`--cache-confirm`) plays every game answered from a recording live as well and
//! compares the verdicts and the engine's answers (`cache::first_engine_difference`): a game
//! that differs is a mismatch (the live verdict is kept).

use crate::cache::{cache_key, conv_key, decode, encode, engine_work, first_engine_difference, GameRec, Recorder, Replay, IN_REPLAY};
use crate::harness::AgentKind;
#[cfg(test)]
use crate::jobs::diff_game_spec;
use crate::jobs::GameSpec;
use crate::ledger::{account, diff_game_ledger, natives_begin, natives_end, CoverageLedger};
#[cfg(test)]
use crate::runner::diff_game;
use crate::runner::{diff_game_on, Ledger};
use crate::view::Miss;
use ffb_engine::action::Action as EngineAction;
use ffb_engine::step::GameState;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Where the recordings lie and how they are used.
pub struct Cache {
    pub dir: PathBuf,
    /// A game without a usable recording fails instead of being played live, and a replay with
    /// a difference is not confirmed live.
    pub only: bool,
    /// Every game answered from a recording is played live too and compared (`--cache-confirm`).
    pub confirm: bool,
    key: String,
    conv: String,
    /// (m37 r19, `only`) The key with `FFB_STARS_DIR` the other way (set ↔ unset): the runner
    /// sets it when any job of the run hires a star or the hire gate is on, so a file's key
    /// depends on its other lines. A miss of a game that hires no star, with the gate off (the
    /// variable cannot have mattered to it), is looked up under this key too
    /// ([`CacheStats::star_dir_hits`]). Recording keeps the run's own key.
    star_dir_key: Option<String>,
}

/// `FFB_STARS_DIR` as `fast-bench` sets it (`bin/fast_bench.rs` `diff_run`).
fn stars_dir_value() -> String {
    crate::jobs::root().join("data/star_players").to_string_lossy().into_owned()
}

/// The hire gate of `fast-bench` (`diff_run`): cash and a coverage bias above 0.
fn hire_gate() -> bool {
    crate::jobs::inducement_cash().is_some()
        && std::env::var("FFB_COVERAGE_BIAS").ok().and_then(|s| s.trim().parse::<f32>().ok()).is_some_and(|b| b > 0.0)
}

/// A game `FFB_STARS_DIR` cannot matter to: no star on either side and the hire gate off.
fn star_dir_free(spec: &GameSpec) -> bool {
    spec.home.star.is_none() && spec.away.star.is_none() && !hire_gate()
}

/// A game played live and recorded (`Recorder`).
struct Played {
    rec: GameRec,
    applied: usize,
    broken: Option<String>,
    natives: BTreeSet<usize>,
    ran: std::thread::Result<Result<(), Miss>>,
}

/// Plays a job live through a [`Recorder`] (with `script`: the engine plays the script's
/// actions, `Recorder::rerun`), noting the native decisions for the coverage ledger.
fn play_live(seed: u64, spec: &GameSpec, agent: AgentKind, identity: String, script: Option<GameRec>, ledger: &mut Ledger) -> Played {
    // The job's forced actions (`forced.rs`; none for most jobs).
    let forces = crate::forced::forces(spec);
    let tweak = move |g: &GameState, _: usize, a: EngineAction| crate::forced::apply(forces, g, a);
    // Every team is built under the lock of `jobs.rs` (a plain job's game is the old one).
    let mut rec = match script {
        Some(old) => Recorder::rerun(seed, spec, agent, &tweak, old),
        None => Recorder::start(seed, spec, agent, &tweak, identity),
    };
    natives_begin();
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| diff_game_on(seed, &mut rec, ledger)));
    let natives = natives_end();
    Played { applied: rec.state, broken: rec.broken.take(), rec: std::mem::take(&mut rec.rec), natives, ran }
}

/// The coverage of a game from a recording of it (nothing when the recording lacks the work).
fn account_rec(rec: &GameRec, applied: usize, natives: &BTreeSet<usize>, spec: &GameSpec, cov: Option<&mut CoverageLedger>) -> Result<(), String> {
    if let Some(c) = cov {
        let (pre, intervals) = engine_work(rec, applied)?;
        account(&pre, &intervals, natives, spec, c);
    }
    Ok(())
}

/// What the cache did, summed over games.
#[derive(Default, Clone, Debug)]
pub struct CacheStats {
    pub games: u64,
    /// Games answered from a recording.
    pub hits: u64,
    /// Games whose recording held another conversion: the engine played the recorded actions
    /// again and the build converted (`Recorder::rerun`).
    pub reconverted: u64,
    /// Games played live and recorded (each after a miss).
    pub recorded: u64,
    /// The reasons of the misses (numbers dropped).
    pub misses: BTreeMap<String, u64>,
    /// Games failed for want of a recording (`only`).
    pub failed: u64,
    /// Games played live without the cache (`FFB_FAST_TRACE` / `FFB_FAST_OUT_DETAIL`).
    pub bypass: u64,
    /// Games from a recording played live too (a replay with a difference, or `confirm`) whose
    /// live game gave the same ledger and the same engine answers.
    pub confirmed: u64,
    /// Such games whose live game gave another ledger or other engine answers (the live verdict
    /// is kept).
    pub mismatches: u64,
    pub bytes_read: u64,
    pub bytes_written: u64,
    /// Recordings that could not be kept (`Recorder::broken`).
    pub unkept: u64,
    /// (m37 r19) Games answered from a recording found under the key with `FFB_STARS_DIR` the
    /// other way (`Cache::star_dir_key`); counted in `hits` too.
    pub star_dir_hits: u64,
}

impl CacheStats {
    pub fn add(&mut self, o: &CacheStats) {
        self.games += o.games;
        self.hits += o.hits;
        self.reconverted += o.reconverted;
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
        self.star_dir_hits += o.star_dir_hits;
    }

    /// The summary lines (`CACHE`, `CACHEMISS`).
    pub fn lines(&self, cache: &Cache) -> String {
        let mut s = format!(
            "CACHE dir={} key={} conv={} games={} hits={} hit_pct={:.2} reconverted={} engine_side_pct={:.2} misses={} \
             recorded={} failed={} bypass={} confirm={} confirmed={} mismatches={} unkept={} star_dir_hits={} read_mb={:.1} \
             written_mb={:.1}\n",
            cache.dir.display(),
            &cache.key[..16],
            &cache.conv[..16],
            self.games,
            self.hits,
            100.0 * self.hits as f64 / self.games.max(1) as f64,
            self.reconverted,
            100.0 * (self.hits + self.reconverted) as f64 / self.games.max(1) as f64,
            self.misses.values().sum::<u64>(),
            self.recorded,
            self.failed,
            self.bypass,
            if cache.confirm { "all" } else { "differences" },
            self.confirmed,
            self.mismatches,
            self.unkept,
            self.star_dir_hits,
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
        // (m37 r20) The keys read the engine's environment variables under the team lock:
        // `jobs::side_team_locked` points `FFB_TEAMS_DIR` and `FFB_STARS_DIR` at a side's own
        // values for a moment while it builds a team on another thread (the unit test
        // `a_recording_of_another_conversion_is_converted_again` missed its recording once,
        // its `--cache-only` cache made with another key while a parallel test built a team).
        let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
        let star_dir_key = only.then(|| {
            let other = match std::env::var_os("FFB_STARS_DIR") {
                Some(_) => None,
                None => Some(stars_dir_value()),
            };
            crate::cache::cache_key_with(Some(("FFB_STARS_DIR", other)))
        });
        Cache { dir: dir.into(), only, confirm: false, key: cache_key(), conv: conv_key(), star_dir_key }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    fn identity(&self, seed: u64, home: &str, away: &str, agent: AgentKind) -> String {
        identity_under(&self.key, seed, home, away, agent)
    }

    /// The identity of a job: a plain job's is [`Cache::identity`]'s; another adds its spec
    /// (`GameSpec::extra`). (m37 r19) Both end in the digest of the two team files the game
    /// reads (`jobs::team_files_digest`): the team directories are not in the key.
    fn spec_identity(&self, seed: u64, spec: &GameSpec, agent: AgentKind) -> String {
        spec_identity_under(&self.key, seed, spec, agent)
    }

    /// `DIR/KEY16/HOME-AWAY/AGENT-SEED.rec`.
    pub fn path(&self, seed: u64, home: &str, away: &str, agent: AgentKind) -> PathBuf {
        self.dir.join(&self.key[..16]).join(format!("{home}-{away}")).join(format!("{}-{seed}.rec", agent_tag(agent)))
    }

    /// A plain job's [`Cache::path`]; another lies in `HOME-AWAY~TAG` (`GameSpec::tag`).
    pub fn spec_path(&self, seed: u64, spec: &GameSpec, agent: AgentKind) -> PathBuf {
        spec_path_under(&self.dir, &self.key, seed, spec, agent)
    }
}

/// [`Cache::identity`] under a given key.
fn identity_under(key: &str, seed: u64, home: &str, away: &str, agent: AgentKind) -> String {
    format!("{key}|{home}|{away}|{}|{seed}", agent_tag(agent))
}

/// [`Cache::spec_path`] under a given key.
fn spec_path_under(dir: &Path, key: &str, seed: u64, spec: &GameSpec, agent: AgentKind) -> PathBuf {
    let (h, a) = (&spec.home.name, &spec.away.name);
    let place = if spec.is_plain() { format!("{h}-{a}") } else { format!("{h}-{a}~{}", spec.tag()) };
    dir.join(&key[..16]).join(place).join(format!("{}-{seed}.rec", agent_tag(agent)))
}

/// [`Cache::spec_identity`] under a given key.
fn spec_identity_under(key: &str, seed: u64, spec: &GameSpec, agent: AgentKind) -> String {
    let base = identity_under(key, seed, &spec.home.name, &spec.away.name, agent);
    // Under the team lock: a side without its own directory reads `FFB_TEAMS_DIR`, which
    // `jobs::side_team_locked` points at another side's directory for a moment while it builds
    // a team on another thread (m37 r19: guffle v elf 46031 was recorded with the digest of the
    // wrong file and then missed).
    let teams = {
        let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
        crate::jobs::team_files_digest(spec)
    };
    if spec.is_plain() {
        format!("{base}|teams {teams}")
    } else {
        format!("{base}|{}|teams {teams}", spec.extra())
    }
}

impl Cache {
    /// The recording of a game as [`Cache::load`] reads it, and when that misses on a
    /// `--cache-only` run, the same game under [`Cache::star_dir_key`] (only for a game
    /// `FFB_STARS_DIR` cannot matter to, [`star_dir_free`]). The flag says the second was used.
    fn load_game(&self, seed: u64, spec: &GameSpec, agent: AgentKind, stats: &mut CacheStats) -> Result<(GameRec, bool), String> {
        let first = self.load(&self.spec_path(seed, spec, agent), &self.spec_identity(seed, spec, agent), stats);
        let why = match first {
            Ok(rec) => return Ok((rec, false)),
            Err(why) => why,
        };
        let Some(other) = self.star_dir_key.as_deref().filter(|_| star_dir_free(spec)) else { return Err(why) };
        let path = spec_path_under(&self.dir, other, seed, spec, agent);
        match self.load(&path, &spec_identity_under(other, seed, spec, agent), stats) {
            // Another conversion would be converted again and stored under this run's key with
            // the other key's identity: left a miss.
            Ok(rec) if rec.conv == self.conv => Ok((rec, true)),
            _ => Err(why),
        }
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
    fn record(&self, seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats, cov: Option<&mut CoverageLedger>) {
        let path = self.spec_path(seed, spec, agent);
        let p = play_live(seed, spec, agent, self.spec_identity(seed, spec, agent), None, ledger);
        match p.broken {
            None => {
                self.store(&path, &p.rec, stats);
                stats.recorded += 1;
            }
            Some(_) => stats.unkept += 1,
        }
        account_rec(&p.rec, p.applied, &p.natives, spec, cov).expect("a live recording keeps the engine's work");
        match p.ran {
            Ok(Ok(())) => {}
            Ok(Err(m)) => unreachable!("the live engine answers every question: {m:?}"),
            Err(e) => std::panic::resume_unwind(e),
        }
    }

    /// The live game gives the verdict of a game answered from a recording (`answered`, which
    /// gave `cached`): the same ledger and the same engine answers confirm it, anything else is a
    /// mismatch. The live ledger and coverage are kept. A panic of the live game is passed on.
    #[allow(clippy::too_many_arguments)]
    fn confirm_live(
        &self,
        seed: u64,
        spec: &GameSpec,
        agent: AgentKind,
        ledger: &mut Ledger,
        cached: &Ledger,
        answered: &GameRec,
        stats: &mut CacheStats,
        cov: Option<&mut CoverageLedger>,
    ) -> bool {
        let p = play_live(seed, spec, agent, String::new(), None, ledger);
        let why = match &p.ran {
            Err(_) => Some("the live game panicked".to_string()),
            Ok(_) if ledger != cached => {
                Some(format!("ledger: recorded {:?}, live {:?}", cached.differences.first(), ledger.differences.first()))
            }
            Ok(_) => first_engine_difference(answered, &p.rec),
        };
        let confirmed = why.is_none();
        if let Some(why) = why {
            stats.mismatches += 1;
            eprintln!(
                "fast-bench --cache: the recording of {} v {} {} seed {seed} disagrees with the live game: {why}",
                spec.home.text(),
                spec.away.text(),
                agent_tag(agent)
            );
        } else {
            stats.confirmed += 1;
        }
        account_rec(&p.rec, p.applied, &p.natives, spec, cov).expect("a live recording keeps the engine's work");
        if let Err(e) = p.ran {
            std::panic::resume_unwind(e);
        }
        confirmed
    }

    /// A recording with this build's conversion, replayed. `Some`: why it could not answer.
    #[allow(clippy::too_many_arguments)]
    fn replay(
        &self,
        seed: u64,
        spec: &GameSpec,
        agent: AgentKind,
        rec: GameRec,
        ledger: &mut Ledger,
        stats: &mut CacheStats,
        cov: Option<&mut CoverageLedger>,
    ) -> Option<String> {
        let saved = ledger.clone();
        let mut replay = match Replay::new(rec) {
            Ok(r) => r,
            Err(why) => return Some(why),
        };
        IN_REPLAY.with(|c| c.set(false));
        natives_begin();
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| diff_game_on(seed, &mut replay, ledger)));
        let natives = natives_end();
        match ran {
            Ok(Ok(())) => {}
            Ok(Err(m)) => return Some(m.0),
            Err(p) if !IN_REPLAY.with(|c| c.get()) => {
                // The game panicked (the fast core, as it would live).
                if self.only {
                    std::panic::resume_unwind(p);
                }
                return Some("the replayed game panicked (played live for the verdict)".to_string());
            }
            Err(_) => return Some("the replay panicked".to_string()),
        }
        if (ledger.differences.is_empty() && !self.confirm) || self.only {
            if let Err(why) = account_rec(replay.rec(), replay.applied(), &natives, spec, cov) {
                return Some(why);
            }
            stats.hits += 1;
            return None;
        }
        // A difference (or `confirm`): the live game gives the verdict (and its dump). It is not
        // recorded: it stops at its first difference, and the recording that goes on beyond it
        // stays for a build that gets past it.
        let cached = std::mem::replace(ledger, saved);
        if self.confirm_live(seed, spec, agent, ledger, &cached, replay.rec(), stats, cov) {
            stats.hits += 1;
        }
        None
    }

    /// A recording of this engine's side with another conversion: the engine plays its actions
    /// again and the build converts (`Recorder::rerun`). The new recording is kept when the game
    /// ran without a difference (it then holds as much as the old one). `Some`: why the re-run
    /// could not follow the recording.
    #[allow(clippy::too_many_arguments)]
    fn reconvert(
        &self,
        seed: u64,
        spec: &GameSpec,
        agent: AgentKind,
        old: GameRec,
        ledger: &mut Ledger,
        stats: &mut CacheStats,
        cov: Option<&mut CoverageLedger>,
    ) -> Option<String> {
        let saved = ledger.clone();
        let p = play_live(seed, spec, agent, String::new(), Some(old), ledger);
        if let Ok(Err(m)) = &p.ran {
            return Some(m.0.clone());
        }
        stats.reconverted += 1;
        if p.ran.is_ok() && ledger.differences.is_empty() {
            match p.broken {
                None => self.store(&self.spec_path(seed, spec, agent), &p.rec, stats),
                Some(_) => stats.unkept += 1,
            }
        }
        if self.confirm && p.ran.is_ok() {
            let cached = std::mem::replace(ledger, saved);
            self.confirm_live(seed, spec, agent, ledger, &cached, &p.rec, stats, cov);
            return None;
        }
        account_rec(&p.rec, p.applied, &p.natives, spec, cov).expect("a re-run keeps the engine's work");
        if let Err(e) = p.ran {
            // The game panicked (the engine and the fast core play live).
            std::panic::resume_unwind(e);
        }
        None
    }

    /// The replay of a plain job's recording as [`Cache::game`] reads it: the build's conversion
    /// as it is; another conversion converted again first (`Recorder::rerun`, kept when the
    /// re-run is clean, as [`Cache::reconvert`] keeps it). With the job's seed. `Err`: why not
    /// (another key, a job with a spec, a re-run that left the recording or found a difference).
    #[cfg(test)]
    pub(crate) fn replay_of(&self, rec: GameRec) -> Result<(u64, Replay), String> {
        // `key|home|away|agent|seed|teams DIGEST` (`Cache::spec_identity`); more fields are a
        // spec.
        let parts: Vec<&str> = rec.identity.split('|').collect();
        let [key, home, away, tag, seed, teams] = parts[..] else { return Err(format!("not a plain job: {}", rec.identity)) };
        if !teams.starts_with("teams ") {
            return Err(format!("not a plain job: {}", rec.identity));
        }
        if key != self.key {
            return Err("a recording of another key".into());
        }
        let seed: u64 = seed.parse().map_err(|_| "no seed in the identity".to_string())?;
        let agent = match tag {
            "random" => AgentKind::Random,
            t => match t.strip_prefix("heuristic").and_then(|h| u32::from_str_radix(h, 16).ok()) {
                Some(bits) => AgentKind::Heuristic { temp_scale: f32::from_bits(bits) },
                None => return Err(format!("an unknown agent tag {t}")),
            },
        };
        if rec.conv == self.conv {
            return Ok((seed, Replay::new(rec)?));
        }
        let spec = GameSpec::plain(home, away);
        let mut scratch = Ledger::default();
        let p = play_live(seed, &spec, agent, String::new(), Some(rec), &mut scratch);
        match p.ran {
            Ok(Ok(())) if scratch.differences.is_empty() && p.broken.is_none() => {
                let mut stats = CacheStats::default();
                self.store(&self.spec_path(seed, &spec, agent), &p.rec, &mut stats);
                Ok((seed, Replay::new(p.rec)?))
            }
            Ok(Err(m)) => Err(m.0),
            _ => Err("the re-run did not finish clean".into()),
        }
    }

    /// F12.27: the standalone differential of a job through the cache: the engine's side from
    /// the job's recording (the same recordings as [`Cache::diff_game_spec`]: the runner asks the
    /// engine the same questions whether the fast game was entered or started), the fast side
    /// from `start` (the standalone start), compared from decision 0. A job without a usable
    /// recording is recorded first (played live as `--diff` plays it), unless `only`, which
    /// fails it. `false`: the recording could not answer (the caller plays the game live).
    pub(crate) fn standalone_game(
        &self,
        seed: u64,
        spec: &GameSpec,
        agent: AgentKind,
        start: &dyn Fn() -> crate::runner::Fast,
        ledger: &mut Ledger,
        stats: &mut CacheStats,
        mut sink: Option<&mut Vec<ffb_fast::rules::Action>>,
    ) -> bool {
        stats.games += 1;
        let path = self.spec_path(seed, spec, agent);
        let identity = self.spec_identity(seed, spec, agent);
        let saved = ledger.clone();
        let mut why = String::new();
        for attempt in 0..2 {
            match self.load(&path, &identity, stats) {
                Ok(rec) if rec.conv == self.conv => {
                    let mut replay = match Replay::new(rec) {
                        Ok(r) => r,
                        Err(w) => {
                            why = w;
                            break;
                        }
                    };
                    IN_REPLAY.with(|c| c.set(false));
                    let first = start();
                    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        crate::runner::diff_game_from(seed, &mut replay, ledger, Some(first), sink.as_deref_mut())
                    }));
                    match ran {
                        Ok(Ok(())) => {
                            stats.hits += 1;
                            return true;
                        }
                        Ok(Err(m)) => why = m.0,
                        // The fast core panicked, as it would live.
                        Err(p) if !IN_REPLAY.with(|c| c.get()) => std::panic::resume_unwind(p),
                        Err(_) => why = "the replay panicked".to_string(),
                    }
                    *ledger = saved.clone();
                    if let Some(s) = sink.as_deref_mut() {
                        s.clear();
                    }
                    break;
                }
                Ok(_) => why = "a recording of another conversion".to_string(),
                Err(w) => why = w,
            }
            if attempt > 0 || self.only {
                break;
            }
            // Record the job (its own ledger is not this game's).
            let mut scratch = Ledger::default();
            self.record(seed, spec, agent, &mut scratch, stats, None);
        }
        *stats.misses.entry(without_numbers(&why)).or_default() += 1;
        if self.only {
            stats.failed += 1;
            ledger.games += 1;
            ledger.differences.push(format!("seed {seed} decision 0: cache miss: {why}"));
            return true;
        }
        false
    }

    /// [`diff_game`] through the cache: from the recording when it answers every question,
    /// else live (and recorded).
    pub fn diff_game(&self, seed: u64, home: &str, away: &str, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats) {
        self.diff_game_spec(seed, &GameSpec::plain(home, away), agent, ledger, stats)
    }

    /// [`Cache::diff_game`] for a job (`jobs.rs`).
    pub fn diff_game_spec(&self, seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats) {
        self.game(seed, spec, agent, ledger, stats, None)
    }

    /// `ledger::diff_game_ledger` through the cache: the coverage of the engine's recorded work
    /// with the replay's native decisions.
    pub fn diff_game_ledger(
        &self,
        seed: u64,
        spec: &GameSpec,
        agent: AgentKind,
        ledger: &mut Ledger,
        cov: &mut CoverageLedger,
        stats: &mut CacheStats,
    ) {
        self.game(seed, spec, agent, ledger, stats, Some(cov))
    }

    fn game(&self, seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger, stats: &mut CacheStats, mut cov: Option<&mut CoverageLedger>) {
        stats.games += 1;
        if std::env::var_os("FFB_FAST_TRACE").is_some() || std::env::var_os("FFB_FAST_OUT_DETAIL").is_some() {
            stats.bypass += 1;
            return match cov {
                Some(c) => diff_game_ledger(seed, spec, agent, ledger, c),
                None => crate::forced::diff_game_spec(seed, spec, agent, ledger),
            };
        }
        let saved = ledger.clone();
        let miss = match self.load_game(seed, spec, agent, stats) {
            Err(why) => why,
            Ok((rec, other)) if rec.conv == self.conv => {
                let hits = stats.hits;
                match self.replay(seed, spec, agent, rec, ledger, stats, cov.as_deref_mut()) {
                    None => {
                        if other && stats.hits > hits {
                            stats.star_dir_hits += 1;
                        }
                        return;
                    }
                    Some(why) => why,
                }
            }
            Ok((rec, _)) => match self.reconvert(seed, spec, agent, rec, ledger, stats, cov.as_deref_mut()) {
                None => return,
                Some(why) => why,
            },
        };
        *ledger = saved;
        *stats.misses.entry(without_numbers(&miss)).or_default() += 1;
        if self.only {
            stats.failed += 1;
            ledger.games += 1;
            ledger.differences.push(format!("seed {seed} decision 0: cache miss: {miss}"));
            return;
        }
        self.record(seed, spec, agent, ledger, stats, cov);
    }
}

/// (12-30, tests) The engine's variables every cache key reads, set to the values the tests and
/// runs set for good (`FFB_TEAMS_DIR`, `FFB_STARS_DIR`; every such set is "when not set", with
/// these values), under `jobs::TEAMS`; the guard returned holds the lock. A test that reads a
/// key twice holds it across both reads: `jobs::side_team_locked` changes the variables for a
/// moment under the same lock, and a first set by another test between two reads made them
/// differ (`cache::tests::the_keys_cover_the_engine_side_and_the_conversion_apart`, once in a
/// full debug run). Do not build a team while holding it (the lock is not reentrant). (Here, not
/// in `jobs.rs`, whose text outside its tests is in the slow key.)
#[cfg(test)]
pub(crate) fn pinned_env() -> std::sync::MutexGuard<'static, ()> {
    let lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
    if std::env::var_os("FFB_TEAMS_DIR").is_none() {
        std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
    }
    if std::env::var_os("FFB_STARS_DIR").is_none() {
        std::env::set_var("FFB_STARS_DIR", crate::jobs::root().join("data/star_players"));
    }
    lock
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (m37 r22) The engine's variables every key reads, set under `jobs::TEAMS` to the values
    /// the other tests set for good (`start_run` and the self-play runs: `FFB_TEAMS_DIR`, and
    /// `FFB_STARS_DIR` for a star job), once, before a test reads a key. A test that set one of
    /// them between two key reads of a cache_run test made the reads differ when the tests ran
    /// together (`a_cache_only_run_knows_the_key_with_the_stars_directory_the_other_way`, once
    /// in a full debug run). Each test calls it first.
    fn pin_env() {
        drop(super::pinned_env());
    }

    /// A recording's place names the key, the game and the agent (with its scale).
    #[test]
    fn a_recording_lies_under_its_key_and_game() {
        pin_env();
        let cache = Cache::new("D:/x", false);
        let p = cache.path(12, "orc", "human", AgentKind::Heuristic { temp_scale: 1.0 });
        assert_eq!(p, PathBuf::from(format!("D:/x/{}/orc-human/heuristic3f800000-12.rec", &cache.key[..16])));
        assert_ne!(cache.identity(12, "orc", "human", AgentKind::Random), cache.identity(13, "orc", "human", AgentKind::Random));
        assert_ne!(
            cache.identity(12, "orc", "human", AgentKind::Heuristic { temp_scale: 0.0 }),
            cache.identity(12, "orc", "human", AgentKind::Heuristic { temp_scale: 1.0 })
        );
        assert_eq!(without_numbers("state 50: no view 7"), "state #: no view #");
    }

    /// (m37 r19) A `--cache-only` run also knows the key of the other `FFB_STARS_DIR` state, and
    /// uses it only for a game no star can reach; recording runs know none.
    #[test]
    fn a_cache_only_run_knows_the_key_with_the_stars_directory_the_other_way() {
        pin_env();
        {
            let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(crate::cache::cache_key_with(None), cache_key());
        }
        let only = Cache::new("D:/x", true);
        let other = only.star_dir_key.clone().expect("a --cache-only run has the other key");
        assert_ne!(other, only.key);
        assert!(Cache::new("D:/x", false).star_dir_key.is_none());
        let agent = AgentKind::Random;
        let plain = GameSpec::plain("orc", "human");
        assert_eq!(star_dir_free(&plain), !hire_gate());
        assert_ne!(spec_path_under(&only.dir, &other, 7, &plain, agent), only.spec_path(7, &plain, agent));
        assert_eq!(spec_path_under(&only.dir, &only.key, 7, &plain, agent), only.spec_path(7, &plain, agent));
        assert_eq!(spec_identity_under(&only.key, 7, &plain, agent), only.spec_identity(7, &plain, agent));
    }

    /// A plain job keeps the place and identity of the matrix's recordings; a job with a star,
    /// a directory or options lies apart and names its spec.
    #[test]
    fn a_plain_job_keeps_its_recording_and_a_spec_job_lies_apart() {
        pin_env();
        let cache = Cache::new("D:/x", false);
        let agent = AgentKind::Random;
        let plain = GameSpec::plain("orc", "human");
        assert_eq!(cache.spec_path(12, &plain, agent), cache.path(12, "orc", "human", agent));
        // (m37 r19) The identity ends in the team files' digest.
        // (12-30) The digest read under the team lock, as `spec_identity_under` reads it: a
        // parallel test's `side_team_locked` points FFB_TEAMS_DIR elsewhere for a moment (the
        // flake of the 20-run proof, run 6: digest 9fb1ac46 against cc9615e8).
        let digest = |s: &GameSpec| {
            let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
            crate::jobs::team_files_digest(s)
        };
        let teams = format!("|teams {}", digest(&plain));
        assert_eq!(cache.spec_identity(12, &plain, agent), format!("{}{teams}", cache.identity(12, "orc", "human", agent)));
        let star = GameSpec { home: crate::jobs::Side::parse("orc+star.morg_n_thorg").unwrap(), ..plain.clone() };
        let opts = GameSpec { opts: vec![("foulBonus".into(), "true".into())], ..plain.clone() };
        for s in [&star, &opts] {
            assert_ne!(cache.spec_path(12, s, agent), cache.path(12, "orc", "human", agent));
            assert!(cache.spec_identity(12, s, agent).ends_with(&format!("{}|teams {}", s.extra(), digest(s))));
        }
        assert_ne!(cache.spec_path(12, &star, agent), cache.spec_path(12, &opts, agent));
    }

    /// A miss is recorded, then answered; `only` fails a game without a recording.
    #[test]
    fn a_miss_records_and_a_hit_replays() {
        pin_env();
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

    fn test_dir(name: &str) -> PathBuf {
        // (m37 r18) `FFB_TEAMS_DIR` fixed before the cache is made, to the value the other
        // tests set (`start_run::tests::teams_dir`): `jobs::team_files_digest` reads it into
        // every recording's identity, and a test that set it for good between a recording and
        // its read made the read a miss ("a recording of another game or key") when the tests
        // ran together.
        {
            let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
            if std::env::var_os("FFB_TEAMS_DIR").is_none() {
                std::env::set_var("FFB_TEAMS_DIR", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
            }
        }
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join(format!("cache-test-{name}-{}", unique()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Rewrites a stored recording with `f`.
    fn rewrite(cache: &Cache, seed: u64, spec: &GameSpec, agent: AgentKind, f: impl FnOnce(&mut GameRec)) {
        let path = cache.spec_path(seed, spec, agent);
        let mut rec = cache.load(&path, &cache.spec_identity(seed, spec, agent), &mut CacheStats::default()).unwrap();
        f(&mut rec);
        cache.store(&path, &rec, &mut CacheStats::default());
    }

    /// A recording with another conversion key (a change of `convert.rs`, `codec.rs` or the
    /// position's types) is converted again from its engine's side, not played live: the same
    /// ledger as live, the new conversion kept, and the next run a plain hit.
    #[test]
    fn a_recording_of_another_conversion_is_converted_again() {
        pin_env();
        let dir = test_dir("conv");
        let cache = Cache::new(&dir, false);
        let spec = GameSpec::plain("skaven", "dwarf");
        let agent = AgentKind::Heuristic { temp_scale: 1.0 };
        let mut live = Ledger::default();
        diff_game_spec(7, &spec, agent, &mut live);
        let (mut l0, mut s0) = (Ledger::default(), CacheStats::default());
        cache.diff_game_spec(7, &spec, agent, &mut l0, &mut s0);
        assert_eq!((s0.recorded, l0.clone()), (1, live.clone()));
        rewrite(&cache, 7, &spec, agent, |r| r.conv = "another conversion".into());
        // `only` too: the re-run plays no agent, it uses the recording.
        let only = Cache::new(&dir, true);
        let (mut l1, mut s1) = (Ledger::default(), CacheStats::default());
        only.diff_game_spec(7, &spec, agent, &mut l1, &mut s1);
        assert_eq!((s1.reconverted, s1.hits, s1.recorded, s1.failed), (1, 0, 0, 0), "{s1:?}");
        assert_eq!(l1, live);
        let (mut l2, mut s2) = (Ledger::default(), CacheStats::default());
        only.diff_game_spec(7, &spec, agent, &mut l2, &mut s2);
        assert_eq!((s2.hits, s2.reconverted), (1, 0), "{s2:?}");
        assert_eq!(l2, live);
        // A re-run that leaves the recording (another dice count) is a miss, played live.
        rewrite(&cache, 7, &spec, agent, |r| {
            r.conv = "another conversion".into();
            crate::cache::tamper_calls(r, 40);
        });
        let (mut l3, mut s3) = (Ledger::default(), CacheStats::default());
        cache.diff_game_spec(7, &spec, agent, &mut l3, &mut s3);
        assert_eq!((s3.reconverted, s3.recorded), (0, 1), "{s3:?}");
        assert!(s3.misses.keys().any(|k| k.contains("left the recording")), "{s3:?}");
        assert_eq!(l3, live);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A ledger game from a recording counts what the live ledger game counts, and so does a
    /// ledger game that records or converts again.
    #[test]
    fn a_ledger_game_from_a_recording_counts_as_the_live_one() {
        pin_env();
        let dir = test_dir("ledger");
        let cache = Cache::new(&dir, false);
        for (seed, home, away, agent) in
            [(5u64, "lineman", "lineman", AgentKind::Random), (7, "skaven", "dwarf", AgentKind::Heuristic { temp_scale: 1.0 })]
        {
            let spec = GameSpec::plain(home, away);
            let (mut live, mut live_cov) = (Ledger::default(), CoverageLedger::default());
            diff_game_ledger(seed, &spec, agent, &mut live, &mut live_cov);
            let mut stats = CacheStats::default();
            for round in 0..3 {
                if round == 2 {
                    rewrite(&cache, seed, &spec, agent, |r| r.conv = "another conversion".into());
                }
                let (mut l, mut cov) = (Ledger::default(), CoverageLedger::default());
                cache.diff_game_ledger(seed, &spec, agent, &mut l, &mut cov, &mut stats);
                assert_eq!(l, live, "{home} v {away} round {round}");
                assert!(cov == live_cov, "{home} v {away} round {round}: the coverage differs");
            }
            assert_eq!((stats.recorded, stats.hits, stats.reconverted), (1, 1, 1), "{stats:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `confirm` plays a hit live too: a true recording is confirmed; a recording whose engine
    /// side was changed where the replay cannot see it (an interval's step count) is a mismatch.
    #[test]
    fn confirm_finds_a_recording_that_is_not_the_engine() {
        pin_env();
        let dir = test_dir("confirm");
        let mut cache = Cache::new(&dir, false);
        let spec = GameSpec::plain("lineman", "lineman");
        let agent = AgentKind::Random;
        let mut s = CacheStats::default();
        cache.diff_game_spec(5, &spec, agent, &mut Ledger::default(), &mut s);
        assert_eq!(s.recorded, 1);
        // Without `confirm` the changed work passes the replay; with it, it does not.
        rewrite(&cache, 5, &spec, agent, |r| crate::cache::tamper_work(r));
        let mut quiet = CacheStats::default();
        cache.diff_game_spec(5, &spec, agent, &mut Ledger::default(), &mut quiet);
        assert_eq!((quiet.hits, quiet.mismatches), (1, 0));
        cache.confirm = true;
        let mut bad = CacheStats::default();
        cache.diff_game_spec(5, &spec, agent, &mut Ledger::default(), &mut bad);
        assert_eq!((bad.confirmed, bad.mismatches, bad.hits), (0, 1, 0), "{bad:?}");
        // Recorded again: confirmed.
        let _ = std::fs::remove_dir_all(&dir);
        cache.diff_game_spec(5, &spec, agent, &mut Ledger::default(), &mut CacheStats::default());
        let mut good = CacheStats::default();
        let mut l = Ledger::default();
        cache.diff_game_spec(5, &spec, agent, &mut l, &mut good);
        assert_eq!((good.confirmed, good.mismatches, good.hits), (1, 0, 1), "{good:?}");
        let mut live = Ledger::default();
        diff_game(5, "lineman", "lineman", agent, &mut live);
        assert_eq!(l, live);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
