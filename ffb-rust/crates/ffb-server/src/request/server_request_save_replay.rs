/// 1:1 translation of com.fumbbl.ffb.server.request.ServerRequestSaveReplay.
/// Gets the GameState from cache or DB, calls UtilBackup.save(), then queues deletion.
pub struct ServerRequestSaveReplay {
    pub game_id: i64,
    request_url: String,
}

impl ServerRequestSaveReplay {
    pub fn new(game_id: i64) -> Self {
        Self { game_id, request_url: String::new() }
    }

    pub fn get_game_id(&self) -> i64 {
        self.game_id
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Backs up `game_state` (`UtilBackup.save`: the gzip of its `toJsonValue()`) under
    /// `backup_dir`. On success, Java also flips the game's status to `BACKUPED`, queues DB
    /// updates, and enqueues a `ServerRequestLoadReplay(DELETE_GAME)` follow-up request; that
    /// cache/DB/queue plumbing does not exist here, so the caller is expected to do that with
    /// the returned `bool`.
    pub fn process(
        &self,
        game_state: &crate::game_state::GameState,
        backup_dir: &str,
        backup_extension: &str,
    ) -> Result<bool, String> {
        crate::admin::util_backup::UtilBackup::save(game_state, backup_dir, backup_extension)
    }

    /// Java `process` (:27-48) on the server: the game state from the cache, else from the DB
    /// (`queryFromDb`); none means "game already backed up". `UtilBackup.save`; on success the
    /// status BACKUPED, `queueDbUpdate(gameState, false)` and `queueDbPlayerMarkersUpdate`.
    /// Returns whether the backup was written. Java's follow-up
    /// `ServerRequestLoadReplay(DELETE_GAME)` fetches BACKUP_URL_LOAD through the request
    /// processor, which is not started yet (R5.6).
    pub async fn process_on_server(
        &self,
        game_cache: &std::sync::Mutex<crate::game_cache::GameCache>,
        db: &crate::db::db_connection_manager::DbConnectionManager,
        backup_dir: &str,
        backup_extension: &str,
    ) -> bool {
        // Under the cache lock: save and mark; the DB work runs after it is released, on the
        // backed-up JSON read back into a GameState (the cache's state cannot cross an await).
        let cached = {
            let mut gc = game_cache.lock().unwrap();
            gc.get_game_state_by_id_mut(self.game_id)
                .map(|gs| self.save_and_mark(gs, backup_dir, backup_extension))
        };
        let game_state = match cached {
            Some(None) => return false,
            Some(Some(json)) => {
                let mut gs = crate::game_state::GameState::new(self.game_id);
                if gs.init_from(&json.to_string()).is_err() {
                    self.stored(game_cache);
                    return true;
                }
                gs
            }
            None => {
                let Ok(Some(mut gs)) = crate::game_cache::GameCache::query_from_db(db, self.game_id).await else {
                    // Java :34-37: game already backed up - nothing to be done.
                    return false;
                };
                if self.save_and_mark(&mut gs, backup_dir, backup_extension).is_none() {
                    return false;
                }
                gs
            }
        };
        // Only the Game crosses the awaits (a GameState is not Sync).
        let Some(game) = game_state.get_game().cloned() else {
            self.stored(game_cache);
            return true;
        };
        drop(game_state);
        let _ = crate::game_cache::GameCache::queue_db_update(db, &game, false, None).await;
        let _ = crate::game_cache::GameCache::queue_db_player_markers_update_for_game(db, &game).await;
        self.stored(game_cache);
        true
    }

    /// Java :44-47 after a written backup: "Replay stored in file system" at WARN, then
    /// `ServerRequestLoadReplay(gameId, 0, null, DELETE_GAME, null, null)` on the request
    /// processor -- the backup is read back through BACKUP_URL_LOAD and, when it loads, the game
    /// is deleted from the database.
    fn stored(&self, game_cache: &std::sync::Mutex<crate::game_cache::GameCache>) {
        let (debug_log, context, properties) = {
            let gc = game_cache.lock().unwrap();
            (gc.debug_log(), gc.request_context(), gc.properties())
        };
        if let Some(log) = debug_log {
            log.log(ffb_engine::i_server_log_level::IServerLogLevel::WARN, self.game_id, "Replay stored in file system");
        }
        let Some(context) = context else { return };
        let Some(cache) = context.game_cache.upgrade() else { return };
        use crate::request::server_request_load_replay::{QueuedServerRequestLoadReplay, ServerRequestLoadReplay};
        let request = ServerRequestLoadReplay::new(self.game_id, 0, ServerRequestLoadReplay::DELETE_GAME, String::new(), String::new());
        context.request_processor.lock().unwrap().add(Box::new(QueuedServerRequestLoadReplay::new(
            request, context.client, crate::util::server_url_property::ServerUrlProperty::BACKUP_URL_LOAD.url(&properties),
            cache, context.dispatch_tx, 0)));
    }

    /// `UtilBackup.save(gameState)` and, when it wrote the backup, `setStatus(BACKUPED)`
    /// (Java :38-40). Returns the saved JSON on success.
    fn save_and_mark(
        &self,
        game_state: &mut crate::game_state::GameState,
        backup_dir: &str,
        backup_extension: &str,
    ) -> Option<serde_json::Value> {
        match self.process(game_state, backup_dir, backup_extension) {
            Ok(true) => {}
            Ok(false) => return None,
            Err(e) => {
                // UtilBackup.save :63-65: the failed write is logged under the game.
                if let Some(log) = &game_state.debug_log {
                    log.log_error(self.game_id, &e);
                }
                return None;
            }
        }
        game_state.set_status(ffb_model::enums::GameStatus::Backuped);
        game_state.to_json_value()
    }
}

/// Runs an async step (the DB) from a request-processor thread, where Java's requests call the
/// DB directly: on a scoped thread over the server's runtime, so it never blocks inside it.
pub(crate) fn block_on_runtime<F>(runtime: &tokio::runtime::Handle, future: F) -> F::Output
where
    F: std::future::Future + Send,
    F::Output: Send,
{
    std::thread::scope(|scope| scope.spawn(|| runtime.block_on(future)).join().expect("the runtime task"))
}

/// Java `ServerRequestSaveReplay` on the request processor (StepEndGame :62 in standalone mode,
/// FumbblRequestUploadResults :87 after an accepted upload).
pub struct QueuedServerRequestSaveReplay {
    game_id: i64,
    game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
    db: crate::db::db_connection_manager::DbConnectionManager,
    runtime: tokio::runtime::Handle,
}

impl QueuedServerRequestSaveReplay {
    pub fn new(
        game_id: i64,
        game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
        db: crate::db::db_connection_manager::DbConnectionManager,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self { game_id, game_cache, db, runtime }
    }
}

impl crate::request::server_request::ServerRequest for QueuedServerRequestSaveReplay {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.ServerRequestSaveReplay"
    }

    fn process(&self) -> Result<(), String> {
        // Java BACKUP_DIR / BACKUP_EXTENSION from the server properties, FFB_* overriding.
        use crate::util::server_setting::setting;
        use ffb_engine::i_server_property::IServerProperty as P;
        let properties = self.game_cache.lock().unwrap().properties();
        let dir = setting(&properties, P::BACKUP_DIR, "FFB_BACKUP_DIR").unwrap_or_default();
        let ext = setting(&properties, P::BACKUP_EXTENSION, "FFB_BACKUP_EXTENSION").unwrap_or_else(|| "json".into());
        let request = ServerRequestSaveReplay::new(self.game_id);
        block_on_runtime(&self.runtime, request.process_on_server(&self.game_cache, &self.db, &dir, &ext));
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started_game_state(id: i64) -> crate::game_state::GameState {
        let mut gs = crate::game_state::GameState::new(id);
        gs.start_game(ffb_model::model::team::Team { id: "home".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        gs
    }

    #[test]
    fn process_saves_backup_file() {
        let dir = std::env::temp_dir().join(format!("ffb_save_replay_test_{}", std::process::id()));
        let dir_str = dir.to_string_lossy().to_string();
        let r = ServerRequestSaveReplay::new(42);
        let backed_up = r.process(&started_game_state(42), &dir_str, "json").unwrap();
        assert!(backed_up);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java ServerRequestSaveReplay.process (:30-40): the cached game is backed up and marked
    /// BACKUPED; a game in neither cache nor DB is "already backed up" and nothing happens.
    #[tokio::test]
    async fn process_on_server_backs_up_the_cached_game_and_marks_it_backuped() {
        let dir = std::env::temp_dir().join(format!("ffb_save_replay_server_{}", std::process::id()));
        let dir_str = dir.to_string_lossy().to_string();
        let cache = std::sync::Mutex::new(crate::game_cache::GameCache::new());
        cache.lock().unwrap().add_game(started_game_state(42));
        let db = crate::db::db_connection_manager::DbConnectionManager::new();
        assert!(ServerRequestSaveReplay::new(42).process_on_server(&cache, &db, &dir_str, "json").await);
        assert_eq!(cache.lock().unwrap().get_game_state_by_id(42).unwrap().get_status(),
            Some(ffb_model::enums::GameStatus::Backuped));
        assert!(crate::admin::util_backup::UtilBackup::load(&dir_str, "json", 42).is_some());
        assert!(!ServerRequestSaveReplay::new(7).process_on_server(&cache, &db, &dir_str, "json").await);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java :44-47: a written backup queues ServerRequestLoadReplay(DELETE_GAME) on the server's
    /// request processor (the backup read back, then the DB copy deleted).
    #[tokio::test]
    async fn a_written_backup_queues_the_delete_check() {
        use std::sync::{Arc, Mutex};
        let dir = std::env::temp_dir().join(format!("ffb_save_replay_followup_{}", std::process::id()));
        let dir_str = dir.to_string_lossy().to_string();
        let cache = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let processor = Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new()));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        cache.lock().unwrap().set_request_context(crate::game_cache::RequestContext {
            request_processor: Arc::clone(&processor),
            client: Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok(String::new()) }),
            dispatch_tx: tx,
            game_cache: Arc::downgrade(&cache),
        });
        cache.lock().unwrap().add_game(started_game_state(42));
        let db = crate::db::db_connection_manager::DbConnectionManager::new();
        assert!(ServerRequestSaveReplay::new(42).process_on_server(&cache, &db, &dir_str, "json").await);
        assert_eq!(processor.lock().unwrap().added_count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn process_with_empty_backup_dir_does_nothing() {
        let r = ServerRequestSaveReplay::new(42);
        let backed_up = r.process(&started_game_state(42), "", "json").unwrap();
        assert!(!backed_up);
    }
}
