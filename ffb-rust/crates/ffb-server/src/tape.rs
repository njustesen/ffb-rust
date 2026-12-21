//! FINISH_BACKLOG R6.1a: a game's tape -- what a real game consists of, so either engine can
//! replay it.
//!
//! A tape is a folder:
//! - `meta.json`: `{"seed": <game seed>, "diceAtInit": <dice rolled before init.json>, "home":
//!   <coach>, "away": <coach>}`;
//! - `init.json`: the server's GameState JSON (Java's `GameState.toJsonValue`) when the engine has
//!   started and waits for its first command;
//! - `commands.jsonl`: one line per client command a coach's session sent to the game,
//!   `{"n": i, "home": bool, "hash": <state hash before>, "dice": <dice rolled before>, "cmd":
//!   <the command's Java JSON>}`, and a last `{"end": true, "hash": .., "dice": ..}` line when
//!   the game finishes; a replay follower's line also carries `"shuffleSeed"`, the seed
//!   `Collections.shuffle`'s stream is reset to before that command;
//! - `dice.tape`: one `<sides> <value>` line per die the engine rolled, in call order.
//!
//! Recorded by the server (`FFB_TAPE_DIR=<folder>`: one sub-folder per game) in a game the Java
//! clients play; replayed by `tape_replay` (Rust, through the server's own command path) and by
//! the Java harness's tape replayer (a headless `GameState.handleCommand`).
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ffb_model::util::rng::{DieSource, GameRng};

/// The die stream a recording wraps: the server's Fortuna when there is one, else the seeded
/// stream the engine would have used.
struct SeededSource(GameRng);

impl DieSource for SeededSource {
    fn get_die_roll(&mut self, sides: i32) -> i32 {
        self.0.die(sides as u32)
    }
}

/// Writes every die it serves to `dice.tape`.
struct RecordingSource {
    inner: Box<dyn DieSource>,
    out: Arc<Mutex<std::io::BufWriter<std::fs::File>>>,
}

impl DieSource for RecordingSource {
    fn get_die_roll(&mut self, sides: i32) -> i32 {
        let value = self.inner.get_die_roll(sides);
        let mut out = self.out.lock().unwrap();
        let _ = writeln!(out, "{sides} {value}");
        let _ = out.flush();
        value
    }
}

/// The recorder a game holds while `FFB_TAPE_DIR` is set.
pub struct TapeRecorder {
    dir: PathBuf,
    commands: std::io::BufWriter<std::fs::File>,
    n: u64,
    ended: bool,
}

impl TapeRecorder {
    /// The tape folder for a game when `FFB_TAPE_DIR` is set.
    pub fn dir_for(game_id: i64) -> Option<PathBuf> {
        let root = std::env::var_os("FFB_TAPE_DIR")?;
        Some(Path::new(&root).join(format!("game_{game_id}")))
    }

    /// Opens the tape and wraps the engine's die source (`None`: the seeded stream) so that
    /// every die is written.
    pub fn start(dir: PathBuf, seed: u64, source: Option<Box<dyn DieSource>>)
        -> std::io::Result<(Self, Box<dyn DieSource>)> {
        std::fs::create_dir_all(&dir)?;
        let dice = Arc::new(Mutex::new(std::io::BufWriter::new(std::fs::File::create(dir.join("dice.tape"))?)));
        let inner = source.unwrap_or_else(|| Box::new(SeededSource(GameRng::new(seed))));
        let recording = RecordingSource { inner, out: dice };
        let commands = std::io::BufWriter::new(std::fs::File::create(dir.join("commands.jsonl"))?);
        Ok((Self { dir, commands, n: 0, ended: false }, Box::new(recording)))
    }

    /// `init.json` and `meta.json`, once the engine has started.
    /// §U1.3: `revision` is the game's server revision tag, so a replay runs at the same one.
    pub fn write_init(&self, seed: u64, dice_at_init: u64, home: &str, away: &str, revision: &str,
                      init: &serde_json::Value) -> std::io::Result<()> {
        std::fs::write(self.dir.join("init.json"), init.to_string())?;
        let meta = serde_json::json!({"seed": seed, "diceAtInit": dice_at_init, "home": home, "away": away,
                                      "revision": revision});
        std::fs::write(self.dir.join("meta.json"), meta.to_string())
    }

    /// One client command, with the state it met.
    pub fn record_command(&mut self, home: bool, hash: &str, dice: u64, cmd: serde_json::Value) {
        if self.ended {
            return;
        }
        let line = serde_json::json!({"n": self.n, "home": home, "hash": hash, "dice": dice, "cmd": cmd});
        let _ = writeln!(self.commands, "{line}");
        let _ = self.commands.flush();
        self.n += 1;
    }

    /// R9.1: one bot decision as the client commands a Java client sends for it. The first
    /// carries the state the decision met; the others `"check": false` (the folded engine has no
    /// state between them to compare). `check_first` false: the first is unchecked too (see
    /// `bot::declaration_alone`).
    pub fn record_group(&mut self, home: bool, hash: &str, dice: u64, cmds: Vec<serde_json::Value>, check_first: bool) {
        for (i, cmd) in cmds.into_iter().enumerate() {
            if self.ended {
                return;
            }
            let mut line = serde_json::json!({"n": self.n, "home": home, "hash": hash, "dice": dice, "cmd": cmd});
            if i > 0 || !check_first {
                line["check"] = serde_json::Value::Bool(false);
            }
            let _ = writeln!(self.commands, "{line}");
            let _ = self.commands.flush();
            self.n += 1;
        }
    }

    /// R9.1: a bot decision no client command stands for; the tape ends here (a replay stops
    /// with an error naming it).
    pub fn record_unencoded(&mut self, home: bool, hash: &str, dice: u64, what: &str) {
        if self.ended {
            return;
        }
        let line = serde_json::json!({"n": self.n, "home": home, "hash": hash, "dice": dice, "unencoded": what});
        let _ = writeln!(self.commands, "{line}");
        let _ = self.commands.flush();
        self.ended = true;
    }

    /// A change to the game no client command made, with the state it met: `timeoutPossible`
    /// when the server's turn timer runs out (ServerGameTimeTask :25-30). Both replays apply it
    /// as the Java replay follower's event (`apply_event`, TapeReplay.applyEvent). Without it a
    /// live game whose turn ran past the limit (cert36 s1324157: the machine slept mid-turn)
    /// carries a state no replay can reach.
    pub fn record_event(&mut self, event: &str, hash: &str, dice: u64) {
        if self.ended {
            return;
        }
        let line = serde_json::json!({"n": self.n, "event": event, "hash": hash, "dice": dice});
        let _ = writeln!(self.commands, "{line}");
        let _ = self.commands.flush();
        self.n += 1;
    }

    /// The number the next tape line gets.
    pub fn next_n(&self) -> u64 {
        self.n
    }

    /// The tape's folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn is_ended(&self) -> bool {
        self.ended
    }

    /// The game's end: the final state.
    pub fn record_end(&mut self, hash: &str, dice: u64) {
        if self.ended {
            return;
        }
        let _ = writeln!(self.commands, "{}", serde_json::json!({"end": true, "hash": hash, "dice": dice}));
        let _ = self.commands.flush();
        self.ended = true;
    }
}

/// A die source serving a recorded tape; a die of other sides, or one past the end, is a
/// divergence (the value served is then the recorded one, or 1).
pub struct TapeSource {
    dice: VecDeque<(i32, i32)>,
    served: u64,
    divergence: Arc<Mutex<Option<String>>>,
}

impl TapeSource {
    /// `dice.tape` without its first `skip` dice (those rolled before `init.json`).
    pub fn load(path: &Path, skip: u64) -> std::io::Result<(Self, Arc<Mutex<Option<String>>>)> {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        let mut dice = VecDeque::new();
        for line in file.lines() {
            let line = line?;
            let mut parts = line.split_whitespace();
            if let (Some(s), Some(v)) = (parts.next(), parts.next()) {
                if let (Ok(s), Ok(v)) = (s.parse(), v.parse()) {
                    dice.push_back((s, v));
                }
            }
        }
        for _ in 0..skip {
            dice.pop_front();
        }
        let divergence = Arc::new(Mutex::new(None));
        Ok((Self { dice, served: 0, divergence: Arc::clone(&divergence) }, divergence))
    }
}

impl DieSource for TapeSource {
    fn get_die_roll(&mut self, sides: i32) -> i32 {
        self.served += 1;
        match self.dice.pop_front() {
            Some((s, v)) if s == sides => v,
            Some((s, v)) => {
                self.divergence.lock().unwrap().get_or_insert_with(||
                    format!("die {}: the engine rolled a d{sides}, the tape has a d{s}", self.served));
                v
            }
            None => {
                self.divergence.lock().unwrap().get_or_insert_with(||
                    format!("die {}: the engine rolled a d{sides} past the end of the tape", self.served));
                1
            }
        }
    }
}

/// What a replay of a tape found.
#[derive(Debug, PartialEq)]
pub struct ReplayOutcome {
    /// Commands replayed.
    pub commands: u64,
    /// Whether the tape had its end line (the game finished) and the replay met it.
    pub ended: bool,
}

/// Replays a tape through the server's own command path (the same factory the Java clients'
/// commands go through): the game from `init.json`, the dice from `dice.tape`, each command from
/// the coach's session. Before every command the replay's state hash and dice count must be the
/// recorded ones; the first difference is the error, named by command.
/// §U1.3: the server revision a tape is replayed at -- `force` (`tape_replay --server-revision`),
/// else the tape's `meta.json` `"revision"`, else the 3.2.0 base (every tape before §U1.3 was
/// recorded on a 3.2.0 jar). An unknown tag is an error, never a silent fallback.
pub fn tape_revision(meta: &serde_json::Value, force: Option<&str>)
                     -> Result<ffb_model::model::server_revision::ServerRevision, String> {
    use ffb_model::model::server_revision::ServerRevision;
    match force.or(meta["revision"].as_str()) {
        Some(tag) => ServerRevision::at(tag),
        None => Ok(ServerRevision::base()),
    }
}

/// A tape line's client command as the Java server at `revision` decodes it: TapeReplay runs in
/// that point's jar, so `ClientCommandPlayerChoice.initFrom` (:82) reads `playerChoiceMode` through
/// that jar's PlayerChoiceModeFactory, `ClientCommandEndTurn` its TurnMode, and so on.
pub fn decode_command(cmd: &serde_json::Value, revision: ffb_model::model::server_revision::ServerRevision)
                      -> Option<ffb_protocol::net_command_factory::AnyNetCommand> {
    let _loading_revision = ffb_model::model::server_revision::LoadingRevision::set(revision);
    ffb_protocol::net_command_factory::NetCommandFactory::new().for_json_value(cmd)
}

pub async fn replay(dir: &Path) -> Result<ReplayOutcome, String> {
    replay_at(dir, None).await
}

/// As [`replay`], at the revision `force` names (see [`tape_revision`]).
pub async fn replay_at(dir: &Path, force: Option<&str>) -> Result<ReplayOutcome, String> {
    use crate::handler::server_command_handler_factory::ServerCommandHandlerFactory;
    use crate::model::received_command::ReceivedCommand;
    use ffb_model::model::ClientMode;
    use ffb_protocol::net_command_factory::{AnyNetCommand, NetCommandFactory};

    let read = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let meta: serde_json::Value = serde_json::from_str(&read("meta.json")?).map_err(|e| e.to_string())?;
    let init_text = read("init.json")?;
    let init: serde_json::Value = serde_json::from_str(&init_text).map_err(|e| e.to_string())?;
    let seed = meta["seed"].as_u64().ok_or("meta.json: no seed")?;
    let dice_at_init = meta["diceAtInit"].as_u64().unwrap_or(0);
    let game_id = init["game"]["gameId"].as_i64().ok_or("init.json: no game.gameId")?;
    let revision = tape_revision(&meta, force)?;
    let mut gs = crate::game_state::GameState::new(game_id);
    {
        // §U1.5: the tape's init data is read (skill names, JSON keys) as of its revision. Scoped
        // to this synchronous block: the guard is thread-local.
        let _loading_revision = ffb_model::model::server_revision::LoadingRevision::set(revision);
        gs.init_from(&init_text)?;
    }
    if let Some(game) = gs.get_game_mut() {
        game.server_revision = revision;
    }
    let (source, divergence) = TapeSource::load(&dir.join("dice.tape"), dice_at_init).map_err(|e| e.to_string())?;
    if let Some(driver) = gs.driver.as_mut() {
        // The live game's shuffle stream (DriverGameState::from_game seeds it from the seed).
        driver.game.collections_rng = ffb_model::model::game::CollectionsRng::new(
            ffb_model::util::java_random::JavaRandom::new((seed as i64) ^ 0x5EED_C011_3C71_04));
    }
    gs.set_die_source(Some(Box::new(source)));

    let game_cache = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
    game_cache.lock().unwrap().add_game(gs);
    let session_manager = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
    let (home_tx, _home_rx) = tokio::sync::mpsc::unbounded_channel();
    let (away_tx, _away_rx) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut sm = session_manager.lock().unwrap();
        let coach = |key: &str| meta[key].as_str().unwrap_or(key).to_string();
        sm.add_session(1, game_id, coach("home"), ClientMode::PLAYER, true, vec![], home_tx);
        sm.add_session(2, game_id, coach("away"), ClientMode::PLAYER, false, vec![], away_tx);
    }
    let factory = ServerCommandHandlerFactory::new(Arc::clone(&game_cache), Arc::clone(&session_manager),
        Arc::new(Mutex::new(crate::db::db_connection_manager::DbConnectionManager::new())));

    let state = |gc: &Arc<Mutex<crate::game_cache::GameCache>>| -> (String, u64) {
        let gc = gc.lock().unwrap();
        let gs = gc.get_game_state_by_id(game_id);
        let hash = gs.and_then(|g| g.get_game()).map(ffb_model::util::state_hash::state_hash).unwrap_or_default();
        let dice = gs.and_then(|g| g.driver.as_ref()).map_or(0, |d| d.rng.call_count);
        (hash, dice)
    };
    let commands_text = read("commands.jsonl")?;
    // FFB_TAPE_DUMP_AT=<n>: the state string before command n, to diff with the Java replay's.
    let dump_at: Option<u64> = std::env::var("FFB_TAPE_DUMP_AT").ok().and_then(|v| v.trim().parse().ok());
    // U5.1: FFB_TAPE_STREAMS=<folder> writes this replay's streams there, for `compare_streams`.
    let mut streams = match std::env::var_os("FFB_TAPE_STREAMS") {
        Some(out) => {
            let mut gc = game_cache.lock().unwrap();
            let gs = gc.get_game_state_by_id_mut(game_id).ok_or("no game")?;
            Some(Streams::open(Path::new(&out), "rust", gs).map_err(|e| format!("FFB_TAPE_STREAMS: {e}"))?)
        }
        None => None,
    };
    let mut outcome = ReplayOutcome { commands: 0, ended: false };
    for (line_nr, line) in commands_text.lines().enumerate() {
        let entry: serde_json::Value = serde_json::from_str(line).map_err(|e| format!("line {}: {e}", line_nr + 1))?;
        let (hash, dice) = state(&game_cache);
        if let Some(s) = streams.as_mut() {
            let gc = game_cache.lock().unwrap();
            let digest = gc.get_game_state_by_id(game_id).and_then(|g| g.driver.as_ref())
                .map(|d| d.step_stack_digest()).unwrap_or_default();
            let n = if entry["end"].as_bool() == Some(true) { "end".to_string() } else { outcome.commands.to_string() };
            s.state(&n, &hash, dice, &digest);
        }
        if dump_at == Some(outcome.commands) {
            let text = game_cache.lock().unwrap().get_game_state_by_id(game_id)
                .and_then(|g| g.get_game()).map(|g| format!("{}\nadditional assists home {} away {}\n",
                    ffb_model::util::state_hash::state_string(g), g.home_additional_assists, g.away_additional_assists))
                .unwrap_or_default();
            let _ = std::fs::write(dir.join(format!("rust_state_{}.txt", outcome.commands)), text);
        }
        let expected_hash = entry["hash"].as_str().unwrap_or_default();
        let expected_dice = entry["dice"].as_u64().unwrap_or(0).saturating_sub(dice_at_init);
        let what = if entry["end"].as_bool() == Some(true) { "the end".to_string() } else { format!("command {}", outcome.commands) };
        if let Some(d) = divergence.lock().unwrap().clone() {
            return Err(format!("before {what}: {d}"));
        }
        // R9.1: a bot's decision that takes more than one client command is recorded with the
        // state before its first command only; the others carry `"check": false`.
        let checked = entry["check"].as_bool() != Some(false);
        if checked && (hash != expected_hash || dice != expected_dice) {
            return Err(format!("before {what}: state {hash} after {dice} dice, the tape has {expected_hash} after {expected_dice}"));
        }
        if entry["end"].as_bool() == Some(true) {
            outcome.ended = true;
            break;
        }
        if let Some(what) = entry["unencoded"].as_str() {
            return Err(format!("command {}: the bot's decision has no client command: {what}", outcome.commands));
        }
        // The Java follower reseeds Collections.shuffle's stream before every command (ReplayFollow
        // seedShuffle, as TapeReplay); older tapes carry no seed.
        if let Some(shuffle_seed) = entry["shuffleSeed"].as_i64() {
            let mut gc = game_cache.lock().unwrap();
            let driver = gc.get_game_state_by_id_mut(game_id).and_then(|g| g.driver.as_mut()).ok_or("no game")?;
            seed_shuffle(&mut driver.game, shuffle_seed);
        }
        if let Some(event) = entry["event"].as_str() {
            let mut gc = game_cache.lock().unwrap();
            let game = gc.get_game_state_by_id_mut(game_id).and_then(|g| g.get_game_mut()).ok_or("no game")?;
            apply_event(game, event, &entry)?;
            if let (Some(s), Some(gs)) = (streams.as_mut(), gc.get_game_state_by_id_mut(game_id)) {
                s.collect(outcome.commands, gs);
            }
            outcome.commands += 1;
            continue;
        }
        let Some(AnyNetCommand::Client(command)) = decode_command(&entry["cmd"], revision) else {
            return Err(format!("command {}: not a client command: {}", outcome.commands, entry["cmd"]));
        };
        let session = if entry["home"].as_bool() == Some(true) { 1 } else { 2 };
        // FFB_TAPE_TRACE: which step takes each command (the step waiting when it arrives).
        if std::env::var_os("FFB_TAPE_TRACE").is_some() {
            let step = game_cache.lock().unwrap().get_game_state_by_id(game_id)
                .and_then(|g| g.driver.as_ref()).and_then(|d| d.current_step_id());
            eprintln!("TAPE n={} step={step:?} cmd={}", outcome.commands, entry["cmd"]["netCommandId"]);
        }
        factory.handle_command(ReceivedCommand::new(command, session)).await;
        if let Some(s) = streams.as_mut() {
            let mut gc = game_cache.lock().unwrap();
            if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
                s.collect(outcome.commands, gs);
            }
        }
        outcome.commands += 1;
    }
    Ok(outcome)
}

/// UPSTREAM_BACKLOG U5.1: what one replay of a tape produced, for the cross-engine verdict
/// (`compare_streams`). In `<folder>`, with `<side>` `rust` here and `java` from TapeReplay:
/// - `<side>_states.txt`: before every tape line `<n> <state hash> <dice> <step stack digest>`
///   (`n` the command index, `end` for the end line), the digest as ParityRunner.stepStackDigest /
///   `DriverGameState::step_stack_digest`. Every line is written, the tape's unchecked ones too.
/// - `<side>_reports.jsonl`: every report the command added (Java: every ReportList the server
///   synced, ReportSink), its JSON plus `"i"`, the command's index.
/// - `rust_events.jsonl`: the engine's GameEvents of each command, plus `"i"` (Rust only; Java's
///   counterpart is its report stream, `event_compare`).
pub struct Streams {
    states: std::io::BufWriter<std::fs::File>,
    reports: std::io::BufWriter<std::fs::File>,
    events: std::io::BufWriter<std::fs::File>,
    reports_seen: usize,
}

impl Streams {
    /// Opens the files; what the game reported or raised before the first command is not the
    /// replay's (Java's replay starts from init.json with an empty sync).
    pub fn open(dir: &Path, side: &str, gs: &mut crate::game_state::GameState) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let file = |name: String| std::fs::File::create(dir.join(name)).map(std::io::BufWriter::new);
        let reports_seen = gs.get_game().map_or(0, |g| g.report_list.get_reports().len());
        if let Some(d) = gs.driver.as_mut() {
            d.take_all_events();
        }
        gs.kept_events = Some(Vec::new());
        Ok(Self {
            states: file(format!("{side}_states.txt"))?,
            reports: file(format!("{side}_reports.jsonl"))?,
            events: file(format!("{side}_events.jsonl"))?,
            reports_seen,
        })
    }

    pub fn state(&mut self, n: &str, hash: &str, dice: u64, digest: &str) {
        let _ = writeln!(self.states, "{n} {hash} {dice} {digest}");
        let _ = self.states.flush();
    }

    /// The reports and events command `i` produced.
    pub fn collect(&mut self, i: u64, gs: &mut crate::game_state::GameState) {
        if let Some(g) = gs.get_game() {
            let reports = g.report_list.get_reports();
            for r in &reports[self.reports_seen.min(reports.len())..] {
                let mut v = r.to_json().unwrap_or_else(|| serde_json::json!({"reportId": r.get_id().get_name()}));
                if let Some(o) = v.as_object_mut() {
                    o.insert("i".into(), serde_json::json!(i));
                }
                let _ = writeln!(self.reports, "{v}");
            }
            self.reports_seen = reports.len();
        }
        // the events `handle_action` returned (kept for us), then any raised outside it
        let mut events = gs.kept_events.as_mut().map(std::mem::take).unwrap_or_default();
        if let Some(d) = gs.driver.as_mut() {
            events.extend(d.take_all_events());
        }
        {
            for ev in events {
                if let Ok(mut v) = serde_json::to_value(&ev) {
                    if let Some(o) = v.as_object_mut() {
                        o.insert("i".into(), serde_json::json!(i));
                    }
                    let _ = writeln!(self.events, "{v}");
                }
            }
        }
        let _ = self.reports.flush();
        let _ = self.events.flush();
    }
}

/// UPSTREAM_BACKLOG U5.1: the tape verdict's second half -- the Rust replay against the Java
/// replay of one tape, from the streams both wrote (`Streams`, TapeReplay under
/// FFB_TAPE_STREAMS):
/// - STATES: state hash, dice and step stack before every tape line, line for line. This also
///   covers the lines the tape cannot check against the live game (`"check": false`: a group's
///   later commands, the decision after a bare declaration): both replays take the client's
///   commands, so their states between them are comparable.
/// - REPORTS: the two report streams, flattened, as the match suites compare them
///   (`report_compare::compare_sequences`).
/// - EVENTS: the Rust events of every paired kind against Java's reports of that id over the game,
///   and against the Rust reports command by command (`event_compare`).
///
/// `Ok` names the counts, `Err` the first difference.
pub fn compare_streams(dir: &Path) -> Result<String, String> {
    use ffb_parity::event_compare::{compare_counts, compare_steps};
    use ffb_parity::report_compare::compare_sequences;
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let jsonl = |name: &str| -> Result<Vec<serde_json::Value>, String> {
        read(name)?.lines().filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).map_err(|e| format!("{name}: {e}"))).collect()
    };
    let (java_states, rust_states) = (read("java_states.txt")?, read("rust_states.txt")?);
    let (java_states, rust_states): (Vec<&str>, Vec<&str>) = (java_states.lines().collect(), rust_states.lines().collect());
    if let Some(k) = (0..java_states.len().min(rust_states.len())).find(|&k| java_states[k] != rust_states[k]) {
        return Err(format!("STATES differ at line {k}: java \"{}\" rust \"{}\"", java_states[k], rust_states[k]));
    }
    if java_states.len() != rust_states.len() {
        return Err(format!("STATES: java {} lines, rust {}", java_states.len(), rust_states.len()));
    }
    let (java, rust) = (jsonl("java_reports.jsonl")?, jsonl("rust_reports.jsonl")?);
    let c = compare_sequences(&java, &rust);
    if !c.identical {
        let at = |v: &Option<serde_json::Value>| v.as_ref().map_or("-".to_string(), |v| v.to_string().chars().take(200).collect());
        return Err(format!("REPORTS differ ({}) at report {} of java {} rust {}: java {} rust {}",
            c.kind, c.divergence, c.java_count, c.rust_count, at(&c.java_line), at(&c.rust_line)));
    }
    let events = jsonl("rust_events.jsonl")?;
    let key = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let count = |vs: &[serde_json::Value], k: &str| {
        let mut m = std::collections::HashMap::new();
        for v in vs {
            if let Some(name) = key(v, k) {
                *m.entry(name).or_insert(0usize) += 1;
            }
        }
        m
    };
    let differ = compare_counts(&count(&events, "type"), &count(&java, "reportId")).differ;
    if let Some((kind, r, j)) = differ.first() {
        return Err(format!("EVENTS differ: {kind} rust events {r}, java reports {j}"));
    }
    let steps = |vs: &[serde_json::Value], k: &str| -> Vec<(u64, String)> {
        vs.iter().filter_map(|v| Some((v.get("i")?.as_u64()?, key(v, k)?))).collect()
    };
    if let Some((i, kind, e, r)) = compare_steps(&steps(&events, "type"), &steps(&rust, "reportId")) {
        return Err(format!("EVENTS differ at command {i}: {kind} rust events {e}, rust reports {r}"));
    }
    Ok(format!("states={} reports={} events={}", rust_states.len(), rust.len(), events.len()))
}

/// The shuffle stream reset as Java's TapeReplay.seedCollectionsShuffle (:216-222) and the
/// follower's seedShuffle reset `Collections.r`: `new Random(seed ^ 0x5EEDC0113C7104L)`.
pub fn seed_shuffle(game: &mut ffb_model::model::Game, seed: i64) {
    game.collections_rng = ffb_model::model::game::CollectionsRng::new(
        ffb_model::util::java_random::JavaRandom::new(seed ^ 0x5EED_C011_3C71_04));
}

/// A tape line that is no command (`{"event": ..}`, written by the Java replay follower).
/// `timeoutPossible`: the turn timer ran out -- Java ServerGameTimeTask :25-30, where
/// UtilServerTimer.syncTime :36-38 sets the timeout possible and the game model is synced with the
/// whistle (`server_game_time_task.rs` here); the sync changes nothing else in the game.
/// `setupLoad`: a coach loaded a saved setup, which the replay shows only as the squares it set;
/// the line carries it as Java `TeamSetup.toJsonValue`, applied as UtilServerSetup.loadTeamSetup
/// :40-43 (`teamSetup.applyTo(game); UtilBox.refreshBoxes(game)`).
pub fn apply_event(game: &mut ffb_model::model::Game, event: &str, entry: &serde_json::Value) -> Result<(), String> {
    match event {
        "timeoutPossible" => {
            game.timeout_possible = true;
            Ok(())
        }
        "setupLoad" => {
            let setup = team_setup_from_json(&entry["setup"])?;
            setup.apply_to(game);
            ffb_model::util::util_box::UtilBox::refresh_boxes(game);
            Ok(())
        }
        other => Err(format!("unknown tape event {other}")),
    }
}

/// Java `TeamSetup.initFrom` (:203-213): name, teamId and playerPositions, each `{playerNr,
/// coordinate: [x, y]}`.
fn team_setup_from_json(json: &serde_json::Value) -> Result<ffb_model::model::team_setup::TeamSetup, String> {
    let mut setup = ffb_model::model::team_setup::TeamSetup::new();
    setup.name = json["name"].as_str().unwrap_or_default().to_string();
    setup.team_id = json["teamId"].as_str().ok_or("setupLoad: no teamId")?.to_string();
    for position in json["playerPositions"].as_array().ok_or("setupLoad: no playerPositions")? {
        let nr = position["playerNr"].as_i64().ok_or("setupLoad: no playerNr")? as i32;
        let c = position["coordinate"].as_array().ok_or("setupLoad: no coordinate")?;
        let (x, y) = (c.first().and_then(|v| v.as_i64()), c.get(1).and_then(|v| v.as_i64()));
        let (Some(x), Some(y)) = (x, y) else { return Err("setupLoad: bad coordinate".into()) };
        setup.add_coordinate(ffb_model::types::FieldCoordinate::new(x as i32, y as i32), nr);
    }
    Ok(setup)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// U2.1 replays 1963972 / 1965996 (0909 tapes): the coach's Dwarfen Wisdom choice. The 0909
    /// jar's PlayerChoiceMode has DWARFEN_WISDOM (cddbe82fd, 06-09), so its
    /// ClientCommandPlayerChoice.initFrom (:82) reads the mode; the 3.2.0 jar's
    /// (PlayerChoiceMode.java:8-17) reads null. A tape's commands are decoded at its revision.
    #[test]
    fn a_tape_command_is_decoded_at_the_tape_revision() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::PlayerChoiceMode;
        use ffb_protocol::commands::any_client_command::AnyClientCommand;
        use ffb_protocol::net_command_factory::AnyNetCommand;
        let cmd = serde_json::json!({"netCommandId": "clientPlayerChoice", "playerChoiceMode": "dwarfenWisdom",
            "playerIds": ["p1"]});
        let mode = |rev: ServerRevision| match decode_command(&cmd, rev) {
            Some(AnyNetCommand::Client(AnyClientCommand::ClientPlayerChoice(c))) => c.player_choice_mode,
            _ => panic!("not a player choice"),
        };
        assert_eq!(mode(ServerRevision::at("0909").unwrap()), Some(PlayerChoiceMode::DWARFEN_WISDOM));
        assert_eq!(mode(ServerRevision::base()), None);
    }

    /// UtilServerTimer.syncTime :36-38: the timer's event makes a timeout possible; an event the
    /// replayer does not know is an error, never skipped.
    #[test]
    fn a_tape_names_its_revision_or_is_the_base() {
        use ffb_model::model::server_revision::ServerRevision;
        let old = serde_json::json!({"seed": 1});
        assert_eq!(tape_revision(&old, None), Ok(ServerRevision::base()));
        let named = serde_json::json!({"seed": 1, "revision": "head"});
        assert_eq!(tape_revision(&named, None), Ok(ServerRevision::newest()));
        assert_eq!(tape_revision(&named, Some("3.2.0")), Ok(ServerRevision::base()));
        assert!(tape_revision(&serde_json::json!({"revision": "2020-01-01"}), None).is_err());
    }

    #[test]
    fn the_timer_event_makes_a_timeout_possible() {
        let mut game = ffb_model::model::Game::new(ffb_model::model::team::Team::default(),
            ffb_model::model::team::Team::default(), ffb_model::enums::Rules::Bb2025);
        game.timeout_possible = false;
        apply_event(&mut game, "timeoutPossible", &serde_json::Value::Null).unwrap();
        assert!(game.timeout_possible);
        assert!(apply_event(&mut game, "somethingElse", &serde_json::Value::Null).is_err());
    }

    /// UtilServerSetup.loadTeamSetup :40-43 with the setup as TeamSetup.toJsonValue (:185-199)
    /// writes it: a player with a square stands there (the away team's mirrored, TeamSetup.applyTo
    /// :105-124), one without goes to the reserve box.
    #[test]
    fn a_setup_load_event_places_the_team_as_the_setup_says() {
        use ffb_model::model::player::Player;
        let mut home = ffb_model::model::team::Team::default();
        home.id = "home".into();
        let mut away = ffb_model::model::team::Team::default();
        away.id = "away".into();
        for (id, nr) in [("a1", 1), ("a2", 2)] {
            let mut p = Player::default();
            p.id = id.into();
            p.nr = nr;
            away.players.push(p);
        }
        let mut game = ffb_model::model::Game::new(home, away, ffb_model::enums::Rules::Bb2025);
        for id in ["a1", "a2"] {
            game.field_model.set_player_state(id, ffb_model::enums::PlayerState(ffb_model::enums::PS_RESERVE));
        }
        let entry = serde_json::json!({"event": "setupLoad", "setup": {"name": "replay", "teamId": "away",
            "playerPositions": [{"playerNr": 1, "coordinate": [7, 3]}]}});
        apply_event(&mut game, "setupLoad", &entry).unwrap();
        assert_eq!(game.field_model.player_coordinate("a1"),
            Some(ffb_model::types::FieldCoordinate::new(7, 3).transform()));
        assert_eq!(game.field_model.player_state("a1").map(|s| s.base()), Some(ffb_model::enums::PS_STANDING));
        assert_eq!(game.field_model.player_state("a2").map(|s| s.base()), Some(ffb_model::enums::PS_RESERVE));
        assert!(apply_event(&mut game, "setupLoad", &serde_json::json!({"setup": {}})).is_err());
    }

    /// TapeReplay.seedCollectionsShuffle (:216-222): a tape line's shuffle seed restarts the
    /// stream at `new Random(seed ^ 0x5EEDC0113C7104L)`, whatever it had drawn before.
    #[test]
    fn a_shuffle_seed_restarts_the_shuffle_stream() {
        let mut game = ffb_model::model::Game::new(ffb_model::model::team::Team::default(),
            ffb_model::model::team::Team::default(), ffb_model::enums::Rules::Bb2025);
        game.collections_rng.lock().next_int(1000);
        seed_shuffle(&mut game, 1_000_266);
        let mut fresh = ffb_model::util::java_random::JavaRandom::new(1_000_266 ^ 0x5EED_C011_3C71_04);
        let drawn: Vec<i32> = (0..5).map(|_| game.collections_rng.lock().next_int(11)).collect();
        let expected: Vec<i32> = (0..5).map(|_| fresh.next_int(11)).collect();
        assert_eq!(drawn, expected);
    }

    /// A recording serves the wrapped stream unchanged and writes it; the tape serves it back.
    #[test]
    fn a_recorded_stream_is_served_back() {
        let dir = std::env::temp_dir().join(format!("ffb_tape_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (recorder, mut source) = TapeRecorder::start(dir.clone(), 7, None).unwrap();
        let mut seeded = GameRng::new(7);
        let rolled: Vec<i32> = [6, 6, 8, 3, 6].iter().map(|s| source.get_die_roll(*s)).collect();
        let expected: Vec<i32> = [6u32, 6, 8, 3, 6].iter().map(|s| seeded.die(*s)).collect();
        assert_eq!(rolled, expected, "the seeded stream is served unchanged");
        drop(source);
        drop(recorder);
        let (mut tape, divergence) = TapeSource::load(&dir.join("dice.tape"), 1).unwrap();
        let replayed: Vec<i32> = [6, 8, 3, 6].iter().map(|s| tape.get_die_roll(*s)).collect();
        assert_eq!(replayed, expected[1..].to_vec());
        assert!(divergence.lock().unwrap().is_none());
        tape.get_die_roll(6);
        assert!(divergence.lock().unwrap().as_deref().unwrap().contains("past the end"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R9.1: a bot decision's commands carry the state before the first; the others are marked
    /// unchecked; an unencoded decision ends the tape.
    #[test]
    fn a_group_checks_its_first_command_only() {
        let dir = std::env::temp_dir().join(format!("ffb_tape_group_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut recorder, _source) = TapeRecorder::start(dir.clone(), 7, None).unwrap();
        recorder.record_group(true, "h", 3, vec![serde_json::json!({"a": 1}), serde_json::json!({"b": 2})], true);
        recorder.record_group(true, "h1", 3, vec![serde_json::json!({"c": 3})], false);
        recorder.record_unencoded(false, "h2", 4, "Treacherous");
        recorder.record_command(true, "h3", 5, serde_json::json!({}));
        assert!(recorder.is_ended());
        drop(recorder);
        let text = std::fs::read_to_string(dir.join("commands.jsonl")).unwrap();
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 4);
        assert_eq!((lines[0]["n"].as_u64(), lines[0].get("check")), (Some(0), None));
        assert_eq!((lines[1]["n"].as_u64(), lines[1]["check"].as_bool(), lines[1]["hash"].as_str()), (Some(1), Some(false), Some("h")));
        assert_eq!((lines[2]["n"].as_u64(), lines[2]["check"].as_bool()), (Some(2), Some(false)));
        assert_eq!(lines[3]["unencoded"], "Treacherous");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A die of other sides than the tape's is named.
    #[test]
    fn a_die_of_other_sides_is_a_divergence() {
        let dir = std::env::temp_dir().join(format!("ffb_tape_sides_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("dice.tape"), "6 4\n8 2\n").unwrap();
        let (mut tape, divergence) = TapeSource::load(&dir.join("dice.tape"), 0).unwrap();
        assert_eq!(tape.get_die_roll(6), 4);
        tape.get_die_roll(6);
        assert_eq!(divergence.lock().unwrap().as_deref(), Some("die 2: the engine rolled a d6, the tape has a d8"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
