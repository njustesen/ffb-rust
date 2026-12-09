/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerJoin.
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use ffb_model::enums::{NetCommandId, ServerStatus};
use ffb_model::model::ClientMode;
use ffb_protocol::commands::client_command_join::ClientCommandJoin;
use ffb_protocol::commands::server_command_status::ServerCommandStatus;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::db::query::db_password_for_coach_query::DbPasswordForCoachQuery;
use crate::game_cache::GameCache;
use crate::model::received_command::{ReceivedCommand, SessionId};
use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
use crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved;
use crate::net::session_manager::SessionManager;

/// Java: `ServerCommandHandlerJoin extends ServerCommandHandler`.
pub struct ServerCommandHandlerJoin {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    /// Java: `communication.handleCommand(receivedJoinApproved)` — the redispatch sink
    /// this handler hands its `InternalServerCommandJoinApproved` follow-up to. A clone of
    /// the same `mpsc::UnboundedSender<ReceivedCommand>` that feeds
    /// `net::server_communication::dispatch_loop` (see `ServerCommunication::new`), so the
    /// redispatched command lands back on the same single-consumer dispatch queue Java's
    /// `BlockingQueue` models.
    dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    /// Java `getServer().getRequestProcessor()`, the HTTP client and the communication the
    /// FUMBBL-mode branch (:43-48) hands `FumbblRequestCheckAuthorization`. `None`: no FUMBBL
    /// requests can be made (the standalone path is unaffected).
    fumbbl: Option<FumbblParts>,
}

/// What the FUMBBL-mode join needs from the server.
pub struct FumbblParts {
    pub request_processor: Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
    pub client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    pub communication: crate::net::server_communication::ServerCommunication,
}

impl ServerCommandHandlerJoin {
    pub fn new(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        db_connection_manager: Arc<Mutex<DbConnectionManager>>,
        dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    ) -> Self {
        Self { game_cache, session_manager, db_connection_manager, dispatch_tx, fumbbl: None }
    }

    /// The server parts for the FUMBBL-mode branch.
    pub fn with_fumbbl_requests(mut self, parts: FumbblParts) -> Self {
        self.fumbbl = Some(parts);
        self
    }

    /// Java: `getId()` — returns `NetCommandId.CLIENT_JOIN`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientJoin
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    ///
    /// ```java
    /// if ((joinCommand.getGameId() > 0) || StringTool.isProvided(joinCommand.getGameName()) || joinCommand.getClientMode() == ClientMode.REPLAY) {
    ///     if (ServerMode.FUMBBL == getServer().getMode()) {
    ///         getServer().getRequestProcessor().add(new FumbblRequestCheckAuthorization(...));
    ///     } else {
    ///         DbPasswordForCoachQuery passwordQuery = ...;
    ///         String password = passwordQuery.execute(joinCommand.getCoach());
    ///         if (joinCommand.getPassword().equals(password)) {
    ///             InternalServerCommandJoinApproved joinApprovedCommand = new InternalServerCommandJoinApproved(...);
    ///             communication.handleCommand(new ReceivedCommand(joinApprovedCommand, session));
    ///         } else {
    ///             communication.sendStatus(session, ServerStatus.ERROR_WRONG_PASSWORD, null);
    ///         }
    ///     }
    /// } else {
    ///     GameList gameList = (PLAYER == mode) ? gameCache.findOpenGamesForCoach(coach) : gameCache.findActiveGames();
    ///     communication.sendGameList(session, gameList);
    /// }
    /// return true;
    /// ```
    ///
    pub async fn handle_command(&self, join_command: &ClientCommandJoin, session_id: SessionId) -> bool {
        let has_target = join_command.get_game_id() > 0
            || join_command.get_game_name().map(|n| !n.is_empty()).unwrap_or(false)
            || join_command.get_client_mode() == Some(&ClientMode::REPLAY);

        let fumbbl_mode = self.game_cache.lock().unwrap().mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl);
        if has_target && fumbbl_mode {
            // Java :43-48: FumbblRequestCheckAuthorization on the request processor.
            if let Some(parts) = &self.fumbbl {
                let template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_AUTH_RESPONSE
                    .url(&self.game_cache.lock().unwrap().properties());
                let request = crate::request::fumbbl::fumbbl_request_check_authorization::FumbblRequestCheckAuthorization::new(
                    join_command.get_coach().unwrap_or_default().to_string(),
                    join_command.get_password().unwrap_or_default().to_string(),
                    join_command.get_game_id(),
                    join_command.get_game_name().unwrap_or_default().to_string(),
                    join_command.get_team_id().unwrap_or_default().to_string(),
                );
                parts.request_processor.lock().unwrap().add(Box::new(
                    crate::request::fumbbl::fumbbl_request_check_authorization::QueuedFumbblRequestCheckAuthorization::new(
                        request,
                        join_command.get_client_mode().map(|m| m.get_name().to_string()).unwrap_or_default(),
                        Arc::clone(&parts.client), template, parts.communication.clone(), session_id)));
            } else {
                log::error!("session {session_id}: FUMBBL-mode join without the request processor");
            }
            return true;
        }

        if has_target {
            let coach = join_command.get_coach().unwrap_or_default().to_string();
            let supplied_password = join_command.get_password().unwrap_or_default().to_string();

            // DEVIATION (§P, documented in BACKLOG §P): Java standalone always has a coach
            // database. The Rust server may run without one (`FFB_DB_URL` unset) for local play;
            // then there is no stored password to compare against and every join is approved.
            let db_configured = self.db_connection_manager.lock().unwrap().pool_ready();
            let password_ok = if db_configured {
                let stored_password = self.query_password_for_coach(&coach).await;
                stored_password.as_deref() == Some(supplied_password.as_str())
            } else {
                true
            };

            if password_ok {
                // Java: `Arrays.asList("DEV", "STATE_EDIT")`.
                let join_approved = InternalServerCommandJoinApproved::new(
                    join_command.get_game_id(),
                    join_command.get_game_name().unwrap_or_default().to_string(),
                    coach,
                    join_command.get_team_id().unwrap_or_default().to_string(),
                    join_command.get_client_mode().map(|m| m.get_name().to_string()).unwrap_or_default(),
                    vec!["DEV".to_string(), "STATE_EDIT".to_string()],
                );
                if let Err(e) = self.dispatch_tx.send(ReceivedCommand::new_internal(
                    AnyInternalServerCommand::JoinApproved(join_approved),
                    session_id,
                )) {
                    log::error!("dispatch channel closed, could not redispatch JoinApproved: {}", e);
                }
            } else {
                // Java :66 `sendStatus(session, ServerStatus.ERROR_WRONG_PASSWORD, null)`.
                // sendStatus(Session) -> send(Session[], command, true): logged at DEBUG.
                let status = ServerCommandStatus::with_null_message(ServerStatus::ErrorWrongPassword);
                let debug_log = self.game_cache.lock().unwrap().debug_log();
                let sm = self.session_manager.lock().unwrap();
                crate::util::server_game_sync::send_sessions_logged(
                    debug_log.as_deref(), &sm, &[session_id], &status.to_json_value().to_string());
            }

            return true;
        }

        // Java :73-80: a player gets the open games of the coach (database), anyone else the
        // active games of the cache; `sendGameList(session, gameList)`.
        let game_list = if join_command.get_client_mode() == Some(&ClientMode::PLAYER) {
            let db = self.db_connection_manager.lock().unwrap().clone();
            GameCache::find_open_games_for_coach(&db, join_command.get_coach().unwrap_or_default()).await
        } else {
            self.game_cache.lock().unwrap().find_active_games()
        };
        let command = ffb_protocol::commands::server_command_game_list::ServerCommandGameList::new(game_list);
        self.session_manager.lock().unwrap().send_to(session_id, &command.to_json_value().to_string());

        true
    }

    /// Java: `DbQueryFactory.getStatement(DbStatementId.PASSWORD_FOR_COACH_QUERY).execute(coach)`.
    /// Degrades to "no stored password" when no DB pool is configured (e.g. in tests),
    /// matching this crate's established `pool_ready()`-gated pattern for DB-backed handlers.
    async fn query_password_for_coach(&self, coach: &str) -> Option<String> {
        let db = self.db_connection_manager.lock().unwrap().clone();
        if !db.pool_ready() {
            return None;
        }
        let mut conn = db.open_db_connection().await.ok()?;
        let result = DbPasswordForCoachQuery::new().execute(&mut conn, coach).await;
        let _ = db.close_db_connection(conn).await;
        result.ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_session() -> (
        Arc<Mutex<GameCache>>,
        Arc<Mutex<SessionManager>>,
        Arc<Mutex<DbConnectionManager>>,
        mpsc::UnboundedReceiver<String>,
    ) {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let db = Arc::new(Mutex::new(DbConnectionManager::new()));
        let (tx, rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        (gc, sm, db, rx)
    }

    fn handler_with_dispatch(
        gc: Arc<Mutex<GameCache>>,
        sm: Arc<Mutex<SessionManager>>,
        db: Arc<Mutex<DbConnectionManager>>,
    ) -> (ServerCommandHandlerJoin, mpsc::UnboundedReceiver<ReceivedCommand>) {
        let (dispatch_tx, dispatch_rx) = mpsc::unbounded_channel();
        (ServerCommandHandlerJoin::new(gc, sm, db, dispatch_tx), dispatch_rx)
    }

    /// Java :77-80 + GameCache.findActiveGames (:189-199): a non-player gets the ACTIVE games of
    /// the cache, each entry `init(game)`; a game that is not active is left out.
    #[tokio::test]
    async fn lobby_join_sends_the_active_games() {
        let (gc, sm, db, mut rx) = setup_session();
        let (active, idle) = {
            let mut gc = gc.lock().unwrap();
            (gc.create_game_state(), gc.create_game_state())
        };
        gc.lock().unwrap().get_game_state_by_id_mut(active).unwrap().set_status(ffb_model::enums::GameStatus::Active);
        let (handler, _drx) = handler_with_dispatch(gc, sm, db);
        let join = ClientCommandJoin { coach: Some("Coach".into()), client_mode: Some(ClientMode::SPECTATOR), ..Default::default() };
        assert!(handler.handle_command(&join, 1).await);
        let msg: serde_json::Value = serde_json::from_str(&rx.try_recv().expect("expected a ServerGameList message")).unwrap();
        assert_eq!(msg["netCommandId"], "serverGameList");
        let entries = msg["gameList"]["gameListEntries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_ne!(active, idle);
    }

    /// Java :41-48: in FUMBBL mode a join with a game target becomes FumbblRequestCheckAuthorization
    /// on the request processor -- no DB password check, no JoinApproved yet.
    #[tokio::test]
    async fn a_fumbbl_mode_join_is_authorized_by_fumbbl() {
        let (gc, sm, db, mut rx) = setup_session();
        gc.lock().unwrap().set_mode(ffb_engine::server_mode::ServerMode::Fumbbl);
        let processor = Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new()));
        let (dispatch_tx, mut drx) = mpsc::unbounded_channel();
        let communication = crate::net::server_communication::ServerCommunication::from_parts(
            dispatch_tx.clone(), Arc::clone(&sm),
            Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
        let handler = ServerCommandHandlerJoin::new(gc, sm, db, dispatch_tx).with_fumbbl_requests(FumbblParts {
            request_processor: Arc::clone(&processor),
            client: Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok(String::new()) }),
            communication,
        });
        let join = ClientCommandJoin {
            coach: Some("Coach".into()), password: Some("pw".into()), game_name: Some("G".into()), ..Default::default()
        };
        assert!(handler.handle_command(&join, 1).await);
        assert_eq!(processor.lock().unwrap().added_count(), 1);
        assert!(drx.try_recv().is_err());
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn lobby_join_with_no_games_sends_empty_list() {
        let (gc, sm, db, mut rx) = setup_session();
        let (handler, _drx) = handler_with_dispatch(gc, sm, db);
        let join = ClientCommandJoin::new();
        assert!(handler.handle_command(&join, 1).await);
        let msg = rx.try_recv().expect("expected a ServerGameList message");
        assert!(msg.contains("\"gameListEntries\":[]"));
    }

    /// Asserts the handler took the approved branch: nothing sent to the session, and an
    /// `InternalServerCommandJoinApproved` redispatched onto the command queue.
    fn assert_join_approved(
        rx: &mut mpsc::UnboundedReceiver<String>,
        drx: &mut mpsc::UnboundedReceiver<ReceivedCommand>,
    ) {
        assert!(rx.try_recv().is_err(), "no status/lobby message expected on approval");
        let redispatched = drx.try_recv().expect("expected a JoinApproved redispatch");
        assert!(matches!(
            redispatched.command,
            crate::model::received_command::ReceivedNetCommand::Internal(AnyInternalServerCommand::JoinApproved(_))
        ));
    }

    /// DEVIATION (BACKLOG §P): without a DB pool there is no stored password, so a targeted
    /// join is approved for any supplied password (Java standalone always has a DB).
    #[tokio::test]
    async fn targeted_join_without_db_pool_is_approved() {
        let (gc, sm, db, mut rx) = setup_session();
        let (handler, mut drx) = handler_with_dispatch(gc, sm, db);
        let join = ClientCommandJoin { game_id: 5, coach: Some("Coach".into()), password: Some("test".into()), ..Default::default() };
        assert!(handler.handle_command(&join, 1).await);
        assert_join_approved(&mut rx, &mut drx);
    }

    #[tokio::test]
    async fn targeted_join_by_game_name_is_also_treated_as_targeted() {
        let (gc, sm, db, mut rx) = setup_session();
        let (handler, mut drx) = handler_with_dispatch(gc, sm, db);
        let join = ClientCommandJoin { game_name: Some("SomeGame".into()), coach: Some("Coach".into()), password: Some(String::new()), ..Default::default() };
        assert!(handler.handle_command(&join, 1).await);
        assert_join_approved(&mut rx, &mut drx);
    }

    #[tokio::test]
    async fn targeted_join_by_replay_mode_is_also_treated_as_targeted() {
        let (gc, sm, db, mut rx) = setup_session();
        let (handler, mut drx) = handler_with_dispatch(gc, sm, db);
        let join = ClientCommandJoin { client_mode: Some(ClientMode::REPLAY), coach: Some("Coach".into()), password: Some(String::new()), ..Default::default() };
        assert!(handler.handle_command(&join, 1).await);
        assert_join_approved(&mut rx, &mut drx);
    }
}
