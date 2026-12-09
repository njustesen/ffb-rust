/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerDeleteGame.
use std::sync::{Arc, Mutex};
use ffb_model::enums::NetCommandId;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::net::commands::internal_server_command::InternalServerCommand;
use crate::net::commands::internal_server_command_delete_game::InternalServerCommandDeleteGame;

/// Java: `ServerCommandHandlerDeleteGame extends ServerCommandHandler`.
///
/// Java's `handleCommand` calls `getServer().getGameCache().queueDbDelete(...)` — a method on
/// `GameCache`, but one that (per its Java body) only issues DB statements and never touches
/// `GameCache`'s own in-memory maps. So unlike other handlers here, no `GameCache` reference is
/// needed to reproduce its logic.
pub struct ServerCommandHandlerDeleteGame {
    db_connection_manager: Arc<Mutex<DbConnectionManager>>,
}

impl ServerCommandHandlerDeleteGame {
    pub fn new(db_connection_manager: Arc<Mutex<DbConnectionManager>>) -> Self {
        Self { db_connection_manager }
    }

    /// Java: `getId()` — returns `NetCommandId.INTERNAL_SERVER_DELETE_GAME`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerDeleteGame
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    ///
    /// ```java
    /// InternalServerCommandDeleteGame deleteGameCommand = (InternalServerCommandDeleteGame) pReceivedCommand.getCommand();
    /// getServer().getGameCache().queueDbDelete(deleteGameCommand.getGameId(), deleteGameCommand.isWithGamesInfo());
    /// getServer().getDebugLog().log(IServerLogLevel.WARN, deleteGameCommand.getGameId(), "GameState deleted from db");
    /// return true;
    /// ```
    ///
    /// `GameCache.queueDbDelete(gameId, withGamesInfo)` builds a `DbTransaction` with
    /// (conditionally) a `DbGamesInfoDeleteParameter` plus an unconditional
    /// `DbGamesSerializedDeleteParameter` and hands it to the `DbUpdater`
    /// (`GameCache::queue_db_delete`; a no-op without a database).
    pub async fn handle_command(&self, delete_game_command: &InternalServerCommandDeleteGame) -> bool {
        self.handle_command_logged(delete_game_command, None).await
    }

    /// `handleCommand` with the server's DebugLog (Java :26 writes the WARN line there).
    pub async fn handle_command_logged(
        &self,
        delete_game_command: &InternalServerCommandDeleteGame,
        debug_log: Option<&crate::debug_log::DebugLog>,
    ) -> bool {
        let game_id = delete_game_command.get_game_id();
        let with_games_info = delete_game_command.is_with_games_info();
        let manager = self.db_connection_manager.lock().unwrap().clone();
        let _ = crate::game_cache::GameCache::queue_db_delete(&manager, game_id, with_games_info).await;
        // Java :26 `getDebugLog().log(IServerLogLevel.WARN, gameId, "GameState deleted from db")`.
        match debug_log {
            Some(log) => log.log(ffb_engine::i_server_log_level::IServerLogLevel::WARN, game_id, "GameState deleted from db"),
            None => log::warn!("game {}: GameState deleted from db", game_id),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Arc<Mutex<DbConnectionManager>> {
        Arc::new(Mutex::new(DbConnectionManager::new()))
    }

    /// Without a live DB pool configured, the DB delete step is skipped (`pool_ready()` is
    /// false) — the handler still extracts the command fields and returns `true`.
    #[tokio::test]
    async fn handle_command_without_db_pool_is_a_noop_returning_true() {
        let handler = ServerCommandHandlerDeleteGame::new(setup());
        let cmd = InternalServerCommandDeleteGame::new(42, true);
        assert!(handler.handle_command(&cmd).await);
    }

    #[tokio::test]
    async fn zero_game_id_is_a_noop_returning_true() {
        let handler = ServerCommandHandlerDeleteGame::new(setup());
        let cmd = InternalServerCommandDeleteGame::new(0, true);
        assert!(handler.handle_command(&cmd).await);
    }

    #[test]
    fn without_games_info_flag_is_read() {
        let cmd = InternalServerCommandDeleteGame::new(7, false);
        assert_eq!(cmd.get_game_id(), 7);
        assert!(!cmd.is_with_games_info());
    }
}
