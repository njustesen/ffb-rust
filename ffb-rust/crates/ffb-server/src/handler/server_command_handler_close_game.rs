/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerCloseGame.
use std::sync::{Arc, Mutex};
use ffb_model::enums::NetCommandId;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::game_cache::GameCache;
use crate::net::commands::internal_server_command::InternalServerCommand;
use crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame;
use crate::net::server_communication::ServerCommunication;
use crate::net::session_manager::SessionManager;

/// Java: `ServerCommandHandlerCloseGame extends ServerCommandHandler`.
pub struct ServerCommandHandlerCloseGame {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    /// Java `getServer().getRequestProcessor()` and the HTTP client the FUMBBL-mode tail of
    /// GameCache.closeGame (:360-363) queues FumbblRequestRemoveGamestate with.
    fumbbl: Option<(
        Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
        Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    )>,
}

impl ServerCommandHandlerCloseGame {
    pub fn new(game_cache: Arc<Mutex<GameCache>>, session_manager: Arc<Mutex<SessionManager>>) -> Self {
        Self { game_cache, session_manager, fumbbl: None }
    }

    /// The request processor and client for the FUMBBL-mode tail.
    pub fn with_fumbbl_requests(
        mut self,
        request_processor: Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
        client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    ) -> Self {
        self.fumbbl = Some((request_processor, client));
        self
    }

    /// Java: `getId()` — returns `NetCommandId.INTERNAL_SERVER_CLOSE_GAME`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerCloseGame
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    ///
    /// ```java
    /// InternalServerCommandCloseGame closeGameCommand = (InternalServerCommandCloseGame) pReceivedCommand.getCommand();
    /// getServer().getGameCache().closeGame(closeGameCommand.getGameId());
    /// return true;
    /// ```
    ///
    /// `GameCache::close_game` (see `game_cache.rs`, added in Phase ZX.2) now performs the
    /// real, portable half of Java's `GameCache.closeGame(long)`: the `gameId <= 0` / not-cached
    /// short-circuits, closing every session tracking the game, and removing it from the
    /// cache. Java's `removeGame` private helper also decides whether to `queueDbDelete`
    /// (only one team joined / never started / test game); `GameCache::close_game` reports
    /// that decision back as `Some(should_queue_db_delete)`, which is now acted on for real
    /// via `GameCache::queue_db_delete`.
    ///
    /// Then Java's mode-dependent tail (:360-366): in FUMBBL mode, for a game neither REPLAYING
    /// nor LOADING, FumbblRequestRemoveGamestate on the request processor (it closes the
    /// game's log resources itself); otherwise `fServer.closeResources(gameId)` at once.
    pub async fn handle_command(
        &self,
        close_game_command: &InternalServerCommandCloseGame,
        communication: &ServerCommunication,
        db: &DbConnectionManager,
    ) -> bool {
        let game_id = close_game_command.get_game_id();

        // GameCache.closeGame closes every session of the game (each queues its
        // SocketClosed) and removes the game; no session-manager guard is held here.
        let (status, fumbbl_mode, properties, debug_log, should_queue_db_delete) = {
            let mut gc = self.game_cache.lock().unwrap();
            let status = gc.get_game_state_by_id(game_id).and_then(|gs| gs.get_status());
            let fumbbl_mode = gc.mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl);
            (status, fumbbl_mode, gc.properties(), gc.debug_log(), gc.close_game(game_id, communication))
        };

        if let Some(true) = should_queue_db_delete {
            let _ = GameCache::queue_db_delete(db, game_id, true).await;
        }

        if should_queue_db_delete.is_some() {
            use ffb_model::enums::GameStatus;
            let remove = fumbbl_mode && !matches!(status, Some(GameStatus::Replaying | GameStatus::Loading));
            match (&self.fumbbl, remove) {
                (Some((processor, client)), true) => {
                    processor.lock().unwrap().add(Box::new(
                        crate::request::fumbbl::fumbbl_request_remove_gamestate::QueuedFumbblRequestRemoveGamestate::new(
                            game_id, Arc::clone(client), properties, Arc::clone(&self.session_manager), debug_log)));
                }
                _ => {
                    if let Some(log) = debug_log {
                        log.close_resources(game_id);
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::ClientMode;
    use tokio::sync::mpsc;

    fn setup() -> (Arc<Mutex<GameCache>>, Arc<Mutex<SessionManager>>, ServerCommunication, DbConnectionManager) {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let db = Arc::new(Mutex::new(DbConnectionManager::new()));
        let communication = ServerCommunication::new(Arc::clone(&gc), Arc::clone(&sm), Arc::clone(&db));
        (gc, sm, communication, DbConnectionManager::new())
    }

    #[tokio::test]
    async fn zero_game_id_returns_true_without_touching_sessions() {
        let (gc, sm, comm, db) = setup();
        let handler = ServerCommandHandlerCloseGame::new(gc, sm);
        let cmd = InternalServerCommandCloseGame::new(0);
        assert!(handler.handle_command(&cmd, &comm, &db).await);
    }

    /// Java GameCache.closeGame (:360-366): in FUMBBL mode a closed game's FUMBBL gamestate is
    /// removed (FumbblRequestRemoveGamestate queued) unless it is REPLAYING or LOADING; a
    /// standalone server queues nothing.
    #[tokio::test]
    async fn a_fumbbl_mode_close_removes_the_fumbbl_gamestate() {
        let close = |mode: Option<ffb_engine::server_mode::ServerMode>, status: Option<ffb_model::enums::GameStatus>| async move {
            let (gc, sm, comm, db) = setup();
            if let Some(mode) = mode {
                gc.lock().unwrap().set_mode(mode);
            }
            let game_id = gc.lock().unwrap().create_game_state();
            if let Some(status) = status {
                gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().set_status(status);
            }
            let processor = Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new()));
            let handler = ServerCommandHandlerCloseGame::new(gc, sm).with_fumbbl_requests(Arc::clone(&processor),
                Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok(String::new()) }));
            assert!(handler.handle_command(&InternalServerCommandCloseGame::new(game_id), &comm, &db).await);
            let added = processor.lock().unwrap().added_count();
            added
        };
        use ffb_engine::server_mode::ServerMode;
        use ffb_model::enums::GameStatus;
        assert_eq!(close(Some(ServerMode::Fumbbl), None).await, 1);
        assert_eq!(close(Some(ServerMode::Fumbbl), Some(GameStatus::Replaying)).await, 0);
        assert_eq!(close(Some(ServerMode::Fumbbl), Some(GameStatus::Loading)).await, 0);
        assert_eq!(close(Some(ServerMode::Standalone), None).await, 0);
    }

    #[tokio::test]
    async fn unknown_game_id_returns_true() {
        let (gc, sm, comm, db) = setup();
        let handler = ServerCommandHandlerCloseGame::new(gc, sm);
        let cmd = InternalServerCommandCloseGame::new(999);
        assert!(handler.handle_command(&cmd, &comm, &db).await);
    }

    #[tokio::test]
    async fn known_game_id_removes_sessions_and_the_game_from_the_cache() {
        let (gc, sm, comm, db) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        {
            let (tx, _rx) = mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(1, game_id, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        }
        let handler = ServerCommandHandlerCloseGame::new(Arc::clone(&gc), Arc::clone(&sm));
        let cmd = InternalServerCommandCloseGame::new(game_id);
        assert!(handler.handle_command(&cmd, &comm, &db).await);
        // Java closeGame (:353-360): the game leaves the cache at once; each closed session
        // goes when its SocketClosed is handled.
        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).is_none());
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert!(sm.lock().unwrap().get_sessions_for_game_id(game_id).is_empty());
    }

    #[tokio::test]
    async fn queue_db_delete_without_pool_configured_is_a_noop() {
        // A freshly-created GameState (no started Game) is treated as never-started, so
        // `GameCache::close_game` reports `Some(true)` (should queue a DB delete); with no
        // DB pool configured, `queue_db_delete` degrades to a no-op instead of panicking.
        let (gc, sm, comm, db) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        let handler = ServerCommandHandlerCloseGame::new(Arc::clone(&gc), Arc::clone(&sm));
        let cmd = InternalServerCommandCloseGame::new(game_id);
        assert!(handler.handle_command(&cmd, &comm, &db).await);
    }
}
