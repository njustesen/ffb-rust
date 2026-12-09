//! 1:1 translation of com.fumbbl.ffb.server.DebugLog.
//!
//! Java's `synchronized` sections are the `write_lock` (the log writes) and the interior locks
//! of `log_files` / `force_log`, so the server shares one `Arc<DebugLog>` and every method takes
//! `&self`. The command loggers (`logClientCommand`, `logServerCommand`, `logReplayCommand`,
//! `logCurrentStep`) need the session manager and are ported with their call sites (R5.5b5).

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use ffb_engine::i_server_log_level::IServerLogLevel;

pub struct DebugLog {
    log_file: PathBuf,
    base_log_path: PathBuf,
    default_log_file: PathBuf,
    replay_log_file: PathBuf,
    log_level: AtomicI32,
    force_log: Mutex<HashSet<i64>>,
    log_files: Mutex<HashMap<i64, PathBuf>>,
    split_logs: bool,
    write_lock: Mutex<()>,
}

impl DebugLog {
    pub const COMMAND_CLIENT_HOME: &'static str = " H->";
    pub const COMMAND_SERVER_HOME: &'static str = " ->H";
    pub const COMMAND_SERVER_HOME_SPECTATORS: &'static str = "->HS";
    pub const COMMAND_CLIENT_AWAY: &'static str = " A->";
    pub const COMMAND_SERVER_AWAY: &'static str = " ->A";
    pub const COMMAND_CLIENT_SPECTATOR: &'static str = " S->";
    pub const COMMAND_CLIENT_REPLAY: &'static str = " R->";
    pub const COMMAND_CLIENT_REPLAY_CLIENTS: &'static str = " ->AR";
    pub const COMMAND_SERVER_SPECTATOR: &'static str = " ->S";
    pub const COMMAND_CLIENT_UNKNOWN: &'static str = " ?->";
    pub const COMMAND_SERVER_UNKNOWN: &'static str = " ->?";
    pub const COMMAND_SERVER_ALL_CLIENTS: &'static str = "->AC";
    pub const COMMAND_NO_COMMAND: &'static str = "----";

    pub const FUMBBL_REQUEST: &'static str = " ->F";
    pub const FUMBBL_RESPONSE: &'static str = " F->";

    const GAME_ID_MAX_LENGTH: usize = 8;
    const ZEROES: &'static str = "000000000000000000000";
    const LINES: &'static str = "---------------------";
    const GAME_LOG_PREFIX: &'static str = "game_";
    pub const GAME_LOG_SUFFIX: &'static str = ".log";
    pub const GZ_SUFFIX: &'static str = ".gz";

    /// Java constructor (:71-86): `default.log` and `replays.log` under the base path (the
    /// replay log deleted), SERVER_LOG_FILE_SPLIT as `split_logs`, the level, and the logs of a
    /// crashed run zipped.
    pub fn new(log_file: PathBuf, base_log_path: PathBuf, log_level: i32, split_logs: bool) -> Self {
        let default_log_file = Self::create_log_file_in(&base_log_path, "default.log");
        let replay_log_file = Self::create_log_file_in(&base_log_path, "replays.log");
        if replay_log_file.exists() {
            let _ = std::fs::remove_file(&replay_log_file);
        }
        let log = Self {
            log_file,
            base_log_path,
            default_log_file,
            replay_log_file,
            log_level: AtomicI32::new(0),
            force_log: Mutex::new(HashSet::new()),
            log_files: Mutex::new(HashMap::new()),
            split_logs,
            write_lock: Mutex::new(()),
        };
        log.set_log_level(log_level);
        log.clean_logs_from_crash();
        log
    }

    /// Java `logPath` (:88-93): `<base>/<gameId / 1000>`, created.
    fn log_path(&self, game_id: i64) -> PathBuf {
        let log_dir = self.base_log_path.join((game_id / 1000).to_string());
        let _ = std::fs::create_dir_all(&log_dir);
        log_dir
    }

    /// Java `getLogFolders` (:95-98): the all-digit directories of the base path (none when
    /// the base path cannot be listed; Java's `listFiles` returns null there).
    fn get_log_folders(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.base_log_path) else { return Vec::new() };
        entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .filter(|p| p.file_name().and_then(|n| n.to_str())
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
            .collect()
    }

    /// Java `createLogFile(File logPath, String fileName)` (:100-102).
    fn create_log_file_in(log_path: &Path, file_name: &str) -> PathBuf {
        log_path.join(file_name)
    }

    pub fn get_log_level(&self) -> i32 {
        self.log_level.load(Ordering::SeqCst)
    }

    pub fn set_log_level(&self, log_level: i32) {
        self.log_level.store(log_level, Ordering::SeqCst);
    }

    pub fn get_log_file(&self) -> &Path {
        &self.log_file
    }

    pub fn force_log(&self, game_id: i64) {
        self.force_log.lock().unwrap().insert(game_id);
    }

    /// Java `logClientCommand(int, ReceivedCommand)` (:124-147): nothing below the level or for
    /// a CLIENT_PING; the session's game id, and once that game has started the flag of the
    /// home coach, the away coach or a spectator (` ?->` otherwise); the command's JSON.
    pub fn log_client_command(
        &self,
        log_level: i32,
        session_id: crate::model::received_command::SessionId,
        command: &ffb_protocol::commands::any_client_command::AnyClientCommand,
        session_manager: &crate::net::session_manager::SessionManager,
        game_cache: &crate::game_cache::GameCache,
    ) {
        if !self.is_logging(log_level)
            || matches!(command, ffb_protocol::commands::any_client_command::AnyClientCommand::ClientPing(_))
        {
            return;
        }
        self.log_received_command(session_id, &command.to_json_value().to_string(), session_manager, game_cache);
    }

    /// `logClientCommand` for an internal command (Java logs every received command there,
    /// `pReceivedCommand.getCommand().toJsonValue()`): the same game id and flag rules.
    pub fn log_internal_command(
        &self,
        log_level: i32,
        session_id: crate::model::received_command::SessionId,
        command: &crate::net::commands::any_internal_server_command::AnyInternalServerCommand,
        session_manager: &crate::net::session_manager::SessionManager,
        game_cache: &crate::game_cache::GameCache,
    ) {
        if self.is_logging(log_level) {
            self.log_received_command(session_id, &command.to_json_value().to_string(), session_manager, game_cache);
        }
    }

    /// Java logClientCommand (:133-146) past the guards: the session's game, the flag, the JSON.
    fn log_received_command(
        &self,
        session_id: crate::model::received_command::SessionId,
        command_json: &str,
        session_manager: &crate::net::session_manager::SessionManager,
        game_cache: &crate::game_cache::GameCache,
    ) {
        let mut command_flag = Self::COMMAND_CLIENT_UNKNOWN;
        let game_id = session_manager.get_game_id_for_session(session_id);
        if game_id > 0 {
            let started = game_cache.get_game_state_by_id(game_id)
                .and_then(|gs| gs.get_game())
                .is_some_and(|g| g.started.is_some());
            if started {
                command_flag = if session_manager.get_session_of_home_coach(game_id) == Some(session_id) {
                    Self::COMMAND_CLIENT_HOME
                } else if session_manager.get_session_of_away_coach(game_id) == Some(session_id) {
                    Self::COMMAND_CLIENT_AWAY
                } else {
                    Self::COMMAND_CLIENT_SPECTATOR
                };
            }
        }
        self.log_internal(Some(game_id), None, Some(command_flag), command_json);
    }

    /// Java `logServerCommand(int, long, NetCommand, String)` (:165-169): the level only (no
    /// forced-game check, unlike `log`), the command's JSON under the given flag.
    pub fn log_server_command(&self, log_level: i32, game_id: i64, command_json: &str, command_flag: &str) {
        if self.is_logging(log_level) {
            self.log_internal(Some(game_id), None, Some(command_flag), command_json);
        }
    }

    /// Java `logServerCommand(int, NetCommand, Session[])` (:171-177): with at least one session,
    /// the game of the first one, flag ALL_CLIENTS.
    pub fn log_server_command_sessions(
        &self,
        log_level: i32,
        command_json: &str,
        sessions: &[crate::model::received_command::SessionId],
        session_manager: &crate::net::session_manager::SessionManager,
    ) {
        if self.is_logging(log_level) && !sessions.is_empty() {
            let game_id = session_manager.get_game_id_for_session(sessions[0]);
            self.log_internal(Some(game_id), None, Some(Self::COMMAND_SERVER_ALL_CLIENTS), command_json);
        }
    }

    /// Java `logServerCommand(int, NetCommand, Session)` (:179-200): only for a session that is
    /// in a game; once that game has started, the home / away flag, or the spectator flag for a
    /// session with a coach, else ` ->?`. `game_started` answers `gameState.getGame().getStarted()
    /// != null` for the game id (false when the game is not cached); it is a closure so a caller
    /// that already holds the game cache answers from its guard instead of locking it again.
    pub fn log_server_command_session(
        &self,
        log_level: i32,
        command_json: &str,
        session_id: crate::model::received_command::SessionId,
        session_manager: &crate::net::session_manager::SessionManager,
        game_started: impl FnOnce(i64) -> bool,
    ) {
        if !self.is_logging(log_level) {
            return;
        }
        let game_id = session_manager.get_game_id_for_session(session_id);
        if game_id > 0 {
            let mut command_flag = Self::COMMAND_SERVER_UNKNOWN;
            if game_started(game_id) {
                if session_manager.get_session_of_home_coach(game_id) == Some(session_id) {
                    command_flag = Self::COMMAND_SERVER_HOME;
                } else if session_manager.get_session_of_away_coach(game_id) == Some(session_id) {
                    command_flag = Self::COMMAND_SERVER_AWAY;
                } else if session_manager.get_coach_for_session(session_id).is_some() {
                    command_flag = Self::COMMAND_SERVER_SPECTATOR;
                }
            }
            self.log_internal(Some(game_id), None, Some(command_flag), command_json);
        }
    }

    /// Java `logWithOutGameId(int, String)` (:202-206).
    pub fn log_with_out_game_id(&self, log_level: i32, log_string: &str) {
        if self.is_logging(log_level) && !log_string.is_empty() {
            self.log_internal(Some(-1), None, None, log_string);
        }
    }

    /// Java `logWithOutGameId(int, String, String)` (:208-212).
    pub fn log_with_out_game_id_flag(&self, log_level: i32, command_flag: &str, log_string: &str) {
        if self.is_logging(log_level) && !log_string.is_empty() {
            self.log_internal(Some(-1), None, Some(command_flag), log_string);
        }
    }

    /// Java `log(int, long, String)` (:214-218): also for a game whose log is forced.
    pub fn log(&self, log_level: i32, game_id: i64, log_string: &str) {
        if (self.is_logging(log_level) || self.force_log.lock().unwrap().contains(&game_id)) && !log_string.is_empty() {
            self.log_internal(Some(game_id), None, None, log_string);
        }
    }

    /// Java `log(int, long, String, String)` (:220-224).
    pub fn log_flag(&self, log_level: i32, game_id: i64, command_flag: &str, log_string: &str) {
        if (self.is_logging(log_level) || self.force_log.lock().unwrap().contains(&game_id)) && !log_string.is_empty() {
            self.log_internal(Some(game_id), None, Some(command_flag), log_string);
        }
    }

    /// Java `logReplay(int, String, String, String)` (:226-230).
    pub fn log_replay(&self, log_level: i32, replay_name: &str, flag: Option<&str>, log_string: &str) {
        if self.is_logging(log_level) && !log_string.is_empty() {
            self.log_internal(None, Some(replay_name), flag, log_string);
        }
    }

    /// Java `logWithOutGameId(Throwable)` / `log(long, Throwable)` (:252-274): the error at
    /// ERROR level (Rust errors carry their message where Java prints the stack trace).
    pub fn log_error(&self, game_id: i64, error: &dyn std::fmt::Display) {
        self.log(IServerLogLevel::ERROR, game_id, &error.to_string());
    }

    /// Java `logInternal` (:287-337): `<timestamp> <game id, 8 digits zero-padded | replay
    /// name + "---" | "--------"> <flag | "----"> ` before each line of the text; to the game's
    /// own file when logs are split, else to the replay log (no game id) or the main log.
    fn log_internal(&self, game_id: Option<i64>, replay_name: Option<&str>, command_flag: Option<&str>, log_string: &str) {
        let mut header = String::new();
        header.push_str(&ffb_model::util::java_json::format_date_millis(
            ffb_engine::util::util_server_timer::now_millis(),
        ));
        header.push(' ');
        match game_id {
            None => {
                if let Some(name) = replay_name.filter(|n| !n.is_empty()) {
                    header.push_str(name);
                }
                header.push_str(&Self::LINES[0..3]);
            }
            Some(id) if id > 0 => {
                let game_state_id = id.to_string();
                if game_state_id.len() <= Self::GAME_ID_MAX_LENGTH {
                    header.push_str(&Self::ZEROES[0..Self::GAME_ID_MAX_LENGTH - game_state_id.len()]);
                    header.push_str(&game_state_id);
                } else {
                    header.push_str(&game_state_id[0..Self::GAME_ID_MAX_LENGTH]);
                }
            }
            Some(_) => header.push_str(&Self::LINES[0..Self::GAME_ID_MAX_LENGTH]),
        }
        header.push(' ');
        match command_flag.filter(|f| !f.is_empty()) {
            Some(flag) => header.push_str(flag),
            None => header.push_str(Self::COMMAND_NO_COMMAND),
        }
        header.push(' ');
        let _guard = self.write_lock.lock().unwrap();
        let file = match game_id {
            Some(id) if self.split_logs => self.game_log_file(id),
            None => self.replay_log_file.clone(),
            Some(_) => self.log_file.clone(),
        };
        if let Ok(mut out) = OpenOptions::new().create(true).append(true).open(&file) {
            Self::write_log_line(&header, log_string, &mut out);
        }
    }

    /// Java `writeLogLine` (:339-346): `StringTokenizer(text, "\r\n")`, so empty lines vanish.
    fn write_log_line(header: &str, log_string: &str, out: &mut impl Write) {
        for line in log_string.split(['\r', '\n']).filter(|l| !l.is_empty()) {
            let _ = writeln!(out, "{header}{line}");
        }
        let _ = out.flush();
    }

    pub fn is_logging(&self, log_level: i32) -> bool {
        self.get_log_level() >= log_level
    }

    /// Java `gameLogFile` (:352-358): the game's own file (kept per id), the default log for
    /// no game.
    fn game_log_file(&self, id: i64) -> PathBuf {
        if id > 0 {
            if let Some(file) = self.log_files.lock().unwrap().get(&id) {
                return file.clone();
            }
            let file = self.create_log_file(id);
            self.log_files.lock().unwrap().insert(id, file.clone());
            return file;
        }
        self.default_log_file.clone()
    }

    /// Java `createLogFile(Long)` (:360-363): `<base>/<id / 1000>/game_<id>.log`.
    pub fn create_log_file(&self, id: i64) -> PathBuf {
        let log_path = self.log_path(id);
        Self::create_log_file_in(&log_path, &format!("{}{}{}", Self::GAME_LOG_PREFIX, id, Self::GAME_LOG_SUFFIX))
    }

    /// Java `closeResources` (:365-370): with split logs the game's file is zipped and
    /// forgotten. (Java passes `logFiles.get(id)`, null for a game that never logged, into
    /// `zipLog`, which then throws; nothing is zipped here.)
    pub fn close_resources(&self, id: i64) {
        if self.split_logs {
            let file = self.log_files.lock().unwrap().get(&id).cloned();
            if let Some(file) = file {
                self.zip_log_file(&file);
            }
            self.log_files.lock().unwrap().remove(&id);
        }
    }

    /// Java `cleanLogsFromCrash` (:372-394): every `game_<id>.log` left in a log folder is
    /// zipped.
    fn clean_logs_from_crash(&self) {
        let log_dirs = self.get_log_folders();
        self.log_with_out_game_id(IServerLogLevel::INFO, "Looking for unzipped log files");
        let mut files: Vec<String> = Vec::new();
        for log_path in &log_dirs {
            let Ok(entries) = std::fs::read_dir(log_path) else { continue };
            for name in entries.filter_map(|e| e.ok()).filter_map(|e| e.file_name().into_string().ok()) {
                if name.starts_with(Self::GAME_LOG_PREFIX) && name.ends_with(Self::GAME_LOG_SUFFIX) {
                    files.push(name);
                }
            }
        }
        if files.is_empty() {
            self.log_with_out_game_id(IServerLogLevel::INFO, "No files to process");
            return;
        }
        self.log_with_out_game_id(IServerLogLevel::INFO, &format!("Found {} files to process", files.len()));
        for id in files.iter().map(|name| name.replace(Self::GAME_LOG_SUFFIX, "").replace(Self::GAME_LOG_PREFIX, "")) {
            self.log_with_out_game_id(IServerLogLevel::INFO, &format!("Processing file for id '{id}'"));
            match id.parse::<i64>() {
                Ok(id) => self.zip_log(id),
                Err(e) => self.log_error(-1, &e),
            }
        }
    }

    /// Java `zipLog(long)` (:396-398).
    fn zip_log(&self, id: i64) {
        let file = self.create_log_file(id);
        self.zip_log_file(&file);
    }

    /// Java `zipLog(File)` (:400-422): the file's lines appended gzipped to `<file>.gz`, then
    /// the file deleted.
    fn zip_log_file(&self, unzipped: &Path) {
        let zipped = Self::create_zipped_file(unzipped);
        let result = (|| -> std::io::Result<()> {
            let input = BufReader::new(File::open(unzipped)?);
            let output = OpenOptions::new().create(true).append(true).open(&zipped)?;
            let mut out = flate2::write::GzEncoder::new(output, flate2::Compression::default());
            let name = unzipped.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            self.log_with_out_game_id(IServerLogLevel::INFO, &format!("Processing {name}"));
            for line in input.lines() {
                writeln!(out, "{}", line?)?;
            }
            out.finish()?;
            Ok(())
        })();
        if let Err(e) = result {
            self.log_error(-1, &e);
            return;
        }
        let name = unzipped.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if std::fs::remove_file(unzipped).is_ok() {
            self.log_with_out_game_id(IServerLogLevel::INFO, &format!("Deleted {name}"));
        } else {
            self.log_with_out_game_id(IServerLogLevel::WARN, &format!("Failed to delete {name}"));
        }
    }

    /// Java `createZippedFile` (:424-426).
    pub fn create_zipped_file(unzipped: &Path) -> PathBuf {
        let mut s = unzipped.as_os_str().to_owned();
        s.push(Self::GZ_SUFFIX);
        PathBuf::from(s)
    }

    /// Java `getLogFiles` (:428-450): per suffix (`.log`, `.gz`), the files in the log folders
    /// named `game_<id>…<suffix>`; empty when there are no log folders.
    pub fn get_log_files(&self, id: i64) -> HashMap<String, Vec<PathBuf>> {
        let log_dirs = self.get_log_folders();
        let mut files = HashMap::new();
        if !log_dirs.is_empty() {
            let prefix = format!("{}{}", Self::GAME_LOG_PREFIX, id);
            for suffix in [Self::GAME_LOG_SUFFIX, Self::GZ_SUFFIX] {
                let mut found = Vec::new();
                for log_dir in &log_dirs {
                    let Ok(entries) = std::fs::read_dir(log_dir) else { continue };
                    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
                        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        if path.is_file() && name.starts_with(&prefix) && name.ends_with(suffix) {
                            found.push(path);
                        }
                    }
                }
                files.insert(suffix.to_string(), found);
            }
        }
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ffb_debug_log_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Java DebugLog.log (:214-218) and logInternal (:287-337): below the level nothing is
    /// written unless the game's log is forced; the header pads the game id to eight digits and
    /// writes `----` for no command flag; empty lines are dropped (StringTokenizer).
    #[test]
    fn log_writes_java_headers_and_honours_level_and_force_log() {
        let dir = temp_dir("level");
        let log = DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::WARN, false);
        log.log(IServerLogLevel::INFO, 42, "hidden");
        assert!(!dir.join("server.log").exists());
        log.force_log(42);
        log.log(IServerLogLevel::INFO, 42, "first\r\n\r\nsecond");
        log.log_with_out_game_id_flag(IServerLogLevel::ERROR, DebugLog::FUMBBL_REQUEST, "req");
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].ends_with(" 00000042 ---- first"), "{}", lines[0]);
        assert!(lines[1].ends_with(" 00000042 ---- second"), "{}", lines[1]);
        assert!(lines[2].ends_with(" --------  ->F req"), "{}", lines[2]);
        log.set_log_level(IServerLogLevel::NO_LOGGING);
        assert!(!log.is_logging(IServerLogLevel::ERROR));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java split logs: gameLogFile (:352-358) puts a game in `<base>/<id/1000>/game_<id>.log`,
    /// closeResources (:365-370) zips it to `.gz` and deletes it, getLogFiles (:428-450) finds
    /// it; a replay goes to `replays.log` (:328).
    #[test]
    fn split_logs_go_to_the_game_file_and_are_zipped_on_close() {
        let dir = temp_dir("split");
        let log = DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::INFO, true);
        log.log(IServerLogLevel::INFO, 1234, "move");
        let game_file = dir.join("1").join("game_1234.log");
        assert!(std::fs::read_to_string(&game_file).unwrap().contains(" 00001234 ---- move"));
        assert_eq!(log.get_log_files(1234)[DebugLog::GAME_LOG_SUFFIX], vec![game_file.clone()]);
        log.close_resources(1234);
        assert!(!game_file.exists());
        let zipped = dir.join("1").join("game_1234.log.gz");
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(File::open(&zipped).unwrap()), &mut text).unwrap();
        assert!(text.contains("move"));
        assert_eq!(log.get_log_files(1234)[DebugLog::GZ_SUFFIX], vec![zipped]);
        log.log_replay(IServerLogLevel::INFO, "rep", None, "seen");
        assert!(std::fs::read_to_string(dir.join("replays.log")).unwrap().contains(" rep--- ---- seen"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java logClientCommand (:124-147): the home coach of a started game logs ` H->` with the
    /// game id and the command's JSON; a ping is not logged; a session in no game logs ` ?->`.
    #[test]
    fn client_commands_are_logged_with_the_coachs_flag() {
        use ffb_protocol::commands::any_client_command::AnyClientCommand;
        let dir = temp_dir("client");
        let log = DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::DEBUG, false);
        let mut gc = crate::game_cache::GameCache::new();
        let game_id = gc.create_game_state();
        let gs = gc.get_game_state_by_id_mut(game_id).unwrap();
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() }, ffb_model::enums::Rules::Bb2025, 3);
        gs.get_game_mut().unwrap().started = Some("2026-12-07T06:00:00.000".into());
        let mut sm = crate::net::session_manager::SessionManager::new();
        sm.add_session(1, game_id, "Home".into(), ffb_model::model::ClientMode::PLAYER, true, vec![],
            tokio::sync::mpsc::unbounded_channel().0);
        use ffb_model::enums::NetCommandId;
        let end_turn = AnyClientCommand::from_json(NetCommandId::ClientEndTurn,
            &serde_json::json!({"netCommandId": "clientEndTurn"})).unwrap();
        let ping = AnyClientCommand::from_json(NetCommandId::ClientPing,
            &serde_json::json!({"netCommandId": "clientPing", "timestamp": 1})).unwrap();
        log.log_client_command(IServerLogLevel::DEBUG, 1, &end_turn, &sm, &gc);
        log.log_client_command(IServerLogLevel::DEBUG, 1, &ping, &sm, &gc);
        log.log_client_command(IServerLogLevel::DEBUG, 9, &end_turn, &sm, &gc);
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        // (at DEBUG the constructor's INFO lines are there too)
        let lines: Vec<&str> = text.lines().filter(|l| l.contains("netCommandId")).collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].contains(&format!(" {:08}  H-> ", game_id)) && lines[0].contains("clientEndTurn"), "{}", lines[0]);
        assert!(lines[1].contains(" --------  ?-> "), "{}", lines[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java logServerCommand(level, gameId, command, flag) (:165-169) as sendModelSync /
    /// sendGameState log their two copies (sendHomeAndSpectatorSessions `->HS`, sendAwaySession
    /// ` ->A`) and sendAllSessions `->AC`: a game from the cache carries the server's DebugLog.
    #[test]
    fn server_commands_sent_for_a_game_are_logged_with_their_flag() {
        let dir = temp_dir("server");
        let log = std::sync::Arc::new(DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::DEBUG, false));
        let mut gc = crate::game_cache::GameCache::new();
        gc.set_debug_log(Some(log.clone()));
        let game_id = gc.create_game_state();
        let gs = gc.get_game_state_by_id(game_id).unwrap();
        crate::util::server_game_sync::log_server_command(gs, DebugLog::COMMAND_SERVER_HOME_SPECTATORS, "{\"netCommandId\":\"serverModelSync\"}");
        crate::util::server_game_sync::log_server_command(gs, DebugLog::COMMAND_SERVER_AWAY, "{\"netCommandId\":\"serverModelSync\",\"away\":1}");
        crate::util::server_game_sync::log_server_command(gs, DebugLog::COMMAND_SERVER_ALL_CLIENTS, "{\"netCommandId\":\"serverSound\"}");
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        let lines: Vec<&str> = text.lines().filter(|l| l.contains("netCommandId")).collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].contains(&format!(" {:08} ->HS ", game_id)), "{}", lines[0]);
        assert!(lines[1].contains(&format!(" {:08}  ->A ", game_id)), "{}", lines[1]);
        assert!(lines[2].contains(&format!(" {:08} ->AC ", game_id)) && lines[2].contains("serverSound"), "{}", lines[2]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java logServerCommand(int, NetCommand, Session) (:179-200) and (.., Session[]) (:171-177):
    /// a session in no game is not logged; before the start every session is ` ->?`; once the
    /// game has started the home coach is ` ->H`, the away coach ` ->A` and a spectator with a
    /// coach ` ->S`; the sessions variant is ALL_CLIENTS under the first session's game.
    #[test]
    fn per_session_server_commands_carry_the_sessions_role() {
        use ffb_model::model::ClientMode;
        let dir = temp_dir("session");
        let log = DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::DEBUG, false);
        let mut sm = crate::net::session_manager::SessionManager::new();
        for (sid, coach, mode, home) in [(1, "Home", ClientMode::PLAYER, true), (2, "Away", ClientMode::PLAYER, false),
                                         (3, "Spec", ClientMode::SPECTATOR, false)] {
            let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
            sm.add_session(sid, 42, coach.into(), mode, home, vec![], tx);
        }
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(9, 0, "Lobby".into(), ClientMode::PLAYER, true, vec![], tx);
        log.log_server_command_session(IServerLogLevel::DEBUG, "{\"c\":\"lobby\"}", 9, &sm, |_| true);
        log.log_server_command_session(IServerLogLevel::DEBUG, "{\"c\":\"before\"}", 1, &sm, |_| false);
        for sid in [1, 2, 3] {
            log.log_server_command_session(IServerLogLevel::DEBUG, &format!("{{\"c\":\"s{sid}\"}}"), sid, &sm, |_| true);
        }
        log.log_server_command_sessions(IServerLogLevel::DEBUG, "{\"c\":\"all\"}", &[2, 1], &sm);
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        let line = |tag: &str| text.lines().find(|l| l.contains(tag)).map(str::to_string);
        assert_eq!(line("lobby"), None, "{text}");
        assert!(line("before").unwrap().contains(" 00000042  ->? "), "{text}");
        assert!(line("s1").unwrap().contains(" 00000042  ->H "), "{text}");
        assert!(line("s2").unwrap().contains(" 00000042  ->A "), "{text}");
        assert!(line("s3").unwrap().contains(" 00000042  ->S "), "{text}");
        assert!(line("all").unwrap().contains(" 00000042 ->AC "), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java cleanLogsFromCrash (:372-394): a game log left by a crashed run is zipped at start.
    #[test]
    fn logs_left_by_a_crash_are_zipped_at_start() {
        let dir = temp_dir("crash");
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(dir.join("0").join("game_7.log"), "left\n").unwrap();
        let _log = DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::INFO, true);
        assert!(!dir.join("0").join("game_7.log").exists());
        assert!(dir.join("0").join("game_7.log.gz").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
