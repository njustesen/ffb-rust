/// 1:1 translation of com.fumbbl.ffb.server.admin.UtilBackup.
/// Static utility for saving and loading game state backups (file, DB, S3).
///
/// The file holds `UtilJson.gzip(gameState.toJsonValue())` and is read back by gunzip +
/// `GameState.initFrom` (R5.4f2). `loadGameState` falls back to the DB (`queryFromDb`); the
/// S3 bucket fallback (`loadFromS3`) needs an AWS client this workspace does not have.
use crate::db::db_connection_manager::DbConnectionManager;
use crate::game_cache::GameCache;
use crate::game_state::GameState;
use crate::util::util_json_gzip;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct UtilBackup;

impl UtilBackup {
    /// Builds a hierarchical directory path from the game id digits, e.g. game id `1234567`
    /// with extension `"json"` becomes `"1/2/3/4/1234567.json"`.
    pub fn calculate_folder_path_for_game(game_id_string: &str, backup_extension: &str) -> String {
        let chars: Vec<char> = game_id_string.chars().collect();
        let mut path = String::new();
        let mut index = 0usize;
        for i in (4..=7).rev() {
            if chars.len() < i {
                path.push('0');
            } else {
                path.push(chars[index]);
                index += 1;
            }
            path.push('/');
        }
        path.push_str(game_id_string);
        path.push('.');
        path.push_str(backup_extension);
        path
    }

    fn find_backup_file(backup_dir: &str, game_id: i64, backup_extension: &str) -> Option<PathBuf> {
        if backup_dir.is_empty() || game_id <= 0 {
            return None;
        }
        let game_id_string = game_id.to_string();
        let relative = Self::calculate_folder_path_for_game(&game_id_string, backup_extension);
        Some(Path::new(backup_dir).join(relative))
    }

    /// Java `save(GameState)` (:54-69): `mkdirs` the folder and write
    /// `UtilJson.gzip(gameState.toJsonValue())`; false for no game state or a failed write.
    pub fn save(game_state: &GameState, backup_dir: &str, backup_extension: &str) -> Result<bool, String> {
        let backup_file = match Self::find_backup_file(backup_dir, game_state.get_id(), backup_extension) {
            Some(path) => path,
            None => return Ok(false),
        };
        let Some(json) = game_state.to_json_value() else { return Ok(false) };
        if let Some(parent) = backup_file.parent() {
            // Java `mkdirs()` ignores its result; a failure shows in the write below.
            let _ = std::fs::create_dir_all(parent);
        }
        // Java :61-66: an IOException (gzip or write) is logged under the game id and the save
        // answers false.
        let written = util_json_gzip::gzip(Some(&json)).and_then(|gzipped| {
            let mut file = std::fs::File::create(&backup_file).map_err(|e| e.to_string())?;
            file.write_all(&gzipped).map_err(|e| e.to_string())
        });
        match written {
            Ok(()) => Ok(true),
            Err(e) => {
                if let Some(log) = &game_state.debug_log {
                    log.log_error(game_state.get_id(), &e);
                }
                Ok(false)
            }
        }
    }

    /// Java `loadAsGzip(server, gameId)` (:71-88): the backup file's bytes, `None` when there
    /// is none.
    pub fn load_as_gzip(backup_dir: &str, backup_extension: &str, game_id: i64) -> Result<Option<Vec<u8>>, String> {
        let backup_file = match Self::find_backup_file(backup_dir, game_id, backup_extension) {
            Some(path) => path,
            None => return Ok(None),
        };
        if !backup_file.exists() {
            return Ok(None);
        }
        std::fs::read(&backup_file).map(Some).map_err(|e| e.to_string())
    }

    /// Java `load(server, gameId)` (:90-108): gunzip the file and read a new GameState from it.
    pub fn load(backup_dir: &str, backup_extension: &str, game_id: i64) -> Option<GameState> {
        let gzipped = Self::load_as_gzip(backup_dir, backup_extension, game_id).ok()??;
        GameCache::game_state_from_blob(game_id, &gzipped)
    }

    /// Java `loadGameState(gameId, server)` (:110-129): the file system, else the DB
    /// (`queryFromDb`), each found one with its WARN line; a failed read is logged (:83). The
    /// S3 fallback is not ported (no AWS client).
    pub async fn load_game_state(
        backup_dir: &str,
        backup_extension: &str,
        game_id: i64,
        db_connection_manager: &DbConnectionManager,
        debug_log: Option<&crate::debug_log::DebugLog>,
    ) -> Option<GameState> {
        use ffb_engine::i_server_log_level::IServerLogLevel;
        let from_file = match Self::load_as_gzip(backup_dir, backup_extension, game_id) {
            Ok(Some(gzipped)) => GameCache::game_state_from_blob(game_id, &gzipped),
            Ok(None) => None,
            Err(e) => {
                if let Some(log) = debug_log {
                    log.log_error(game_id, &e);
                }
                None
            }
        };
        if let Some(game_state) = from_file {
            if let Some(log) = debug_log {
                log.log(IServerLogLevel::WARN, game_id, "Replay loaded from file system.");
            }
            return Some(game_state);
        }
        let game_state = GameCache::query_from_db(db_connection_manager, game_id).await.ok().flatten();
        if game_state.is_some() {
            if let Some(log) = debug_log {
                log.log(IServerLogLevel::WARN, game_id, "Replay loaded from database.");
            }
        }
        game_state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn started_game_state(id: i64) -> GameState {
        let mut gs = GameState::new(id);
        gs.start_game(ffb_model::model::team::Team { id: "home".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        gs
    }

    #[test]
    fn calculate_folder_path_for_seven_digit_id() {
        let path = UtilBackup::calculate_folder_path_for_game("1234567", "json");
        assert_eq!(path, "1/2/3/4/1234567.json");
    }

    #[test]
    fn calculate_folder_path_pads_short_ids_with_zeros() {
        let path = UtilBackup::calculate_folder_path_for_game("42", "json");
        assert_eq!(path, "0/0/0/0/42.json");
    }

    /// Java `save` (:54-69) writes the gzip of `toJsonValue()`; `load` (:90-108) reads the same
    /// game state back.
    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("ffb_backup_test_{}", std::process::id()));
        let dir_str = dir.to_string_lossy().to_string();
        let state = started_game_state(999);

        assert!(UtilBackup::save(&state, &dir_str, "json").unwrap());
        let bytes = UtilBackup::load_as_gzip(&dir_str, "json", 999).unwrap().unwrap();
        assert_eq!(&bytes[..2], &[0x1f, 0x8b], "the file is a GZIP stream");
        let loaded = UtilBackup::load(&dir_str, "json", 999).expect("reads back");
        assert_eq!(loaded.to_json_value(), state.to_json_value());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_file_returns_none() {
        let dir = std::env::temp_dir().join("ffb_backup_test_missing");
        assert!(UtilBackup::load(&dir.to_string_lossy(), "json", 123456).is_none());
    }

    /// Java UtilBackup.save :61-66: a failed write is logged and answers false (no error).
    #[test]
    fn a_failed_write_answers_false() {
        let blocker = std::env::temp_dir().join(format!("ffb_backup_blocker_{}", std::process::id()));
        std::fs::write(&blocker, b"a file where the backup folder should be").unwrap();
        let state = started_game_state(998);
        assert_eq!(UtilBackup::save(&state, &blocker.to_string_lossy(), "json"), Ok(false));
        let _ = std::fs::remove_file(&blocker);
    }
}
