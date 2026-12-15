/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerJoinApproved.
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use ffb_model::enums::{GameStatus, NetCommandId, ServerStatus};
use ffb_model::model::ClientMode;
use ffb_model::model::team_list::TeamList;
use ffb_model::model::team_list_entry::TeamListEntry;
use ffb_protocol::commands::server_command_game_state::ServerCommandGameState;
use ffb_protocol::commands::server_command_status::ServerCommandStatus;
use ffb_protocol::commands::server_command_team_list::ServerCommandTeamList;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::game_cache::GameCache;
use crate::model::received_command::SessionId;
use crate::net::commands::internal_server_command::InternalServerCommand;
use crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved;
use crate::net::session_manager::SessionManager;
use crate::roster_cache::RosterCache;
use crate::team_cache::TeamCache;
use crate::util::server_start_game::{
    join_game_as_player_and_check_if_ready_to_start, send_server_join, send_user_settings, start_game,
};

/// Java: `ServerCommandHandlerJoinApproved.TEST_PREFIX`.
const TEST_PREFIX: &str = "test:";

/// Java: `ServerCommandHandlerJoinApproved extends ServerCommandHandler`.
pub struct ServerCommandHandlerJoinApproved {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    team_cache: Arc<TeamCache>,
    roster_cache: Arc<RosterCache>,
    /// Java: `for (String serverProperty : server.getPropertyKeys())` — the `client.*`
    /// server properties `UtilServerStartGame.sendUserSettings` forwards. Threaded through
    /// explicitly (this crate's convention — see `util/server_start_game.rs`'s module doc
    /// comment) rather than reached via a `getServer()` singleton.
    client_properties: Arc<Vec<(String, String)>>,
    /// Java: `getServer().getCommunication()` (closeOtherSessionWithThisCoach's `close`).
    communication: crate::net::server_communication::ServerCommunication,
    /// Java `getServer().getRequestProcessor()` and the HTTP client of the markings requests
    /// UtilServerStartGame queues (sendServerJoin :80-87, startGame :174-204).
    request_processor: Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
    markings_client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    /// Java `ServerUrlProperty.FUMBBL_PLAYER_MARKINGS.url(server.getProperties())`.
    markings_url_template: String,
}

impl ServerCommandHandlerJoinApproved {
    /// The markings context of UtilServerStartGame's loads (an empty URL, when the property is
    /// not set, fails the fetch and the empty config is applied, as Java's catch does).
    fn marker_ctx(&self) -> crate::util::server_start_game::MarkerContext<'_> {
        crate::util::server_start_game::MarkerContext {
            request_processor: &self.request_processor,
            client: Arc::clone(&self.markings_client),
            markings_url_template: &self.markings_url_template,
            dispatch_tx: self.communication.sender(),
            session_manager: Arc::clone(&self.session_manager),
            properties: self.game_cache.lock().unwrap().properties(),
            game_cache: Some(Arc::clone(&self.game_cache)),
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        db_connection_manager: Arc<Mutex<DbConnectionManager>>,
        team_cache: Arc<TeamCache>,
        roster_cache: Arc<RosterCache>,
        client_properties: Arc<Vec<(String, String)>>,
        communication: crate::net::server_communication::ServerCommunication,
        request_processor: Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
        markings_client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    ) -> Self {
        let markings_url_template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_PLAYER_MARKINGS
            .url(&game_cache.lock().unwrap().properties());
        Self {
            game_cache, session_manager, db_connection_manager, team_cache, roster_cache, client_properties,
            communication, request_processor, markings_client, markings_url_template,
        }
    }

    /// Java `getServer().getDebugLog().log(IServerLogLevel.WARN, gameId, text)`: the handler's
    /// trace lines (R5.5b5d).
    fn warn(&self, game_id: i64, text: &str) {
        let debug_log = self.game_cache.lock().unwrap().debug_log();
        if let Some(log) = debug_log {
            log.log(ffb_engine::i_server_log_level::IServerLogLevel::WARN, game_id, text);
        }
    }

    /// Java: `getId()` — returns `NetCommandId.INTERNAL_SERVER_JOIN_APPROVED`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerJoinApproved
    }

    /// Java: `loadGameStateById(InternalServerCommandJoinApproved)` (:226-248): the cached game,
    /// else `gameCache.queryFromDb(gameId)`; a game found in the DB is added to the cache and
    /// `queueDbUpdate(gameState, true)` persists its status (R5.4f).
    async fn load_game_state_by_id(&self, game_id: i64) -> bool {
        if self.game_cache.lock().unwrap().get_game_state_by_id(game_id).is_some() {
            self.warn(game_id, "GameState found in cache");
            return true;
        }
        self.warn(game_id, "GameState not found in cache, checking database");
        let db = self.db_connection_manager.lock().unwrap().clone();
        let Some(loaded) = GameCache::query_from_db(&db, game_id).await.ok().flatten() else {
            self.warn(game_id, "GameState not found in database returning null");
            return false;
        };
        self.warn(game_id, "GameState found in database");
        let game = loaded.get_game().cloned();
        let game_state_json = loaded.to_json_value();
        self.game_cache.lock().unwrap().add_game(loaded);
        if let Some(game) = game {
            let _ = GameCache::queue_db_update(&db, &game, true, game_state_json).await;
        }
        true
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    ///
    /// `sender` supplies the outgoing channel for `SessionManager.add_session`
    /// (Java re-uses the already-connected Jetty `Session`; the Rust
    /// `SessionManager` needs the sender explicitly since there's no `Session`
    /// object to query).
    pub async fn handle_command(
        &self,
        join_approved_command: &InternalServerCommandJoinApproved,
        session_id: SessionId,
        sender: mpsc::UnboundedSender<String>,
    ) -> bool {
        let mut game_id = 0i64;
        let mut game_found = false;

        if join_approved_command.get_game_id() > 0 {
            game_id = join_approved_command.get_game_id();
            self.warn(game_id, "Loading GameState by id");
            game_found = self.load_game_state_by_id(game_id).await;
        } else if !join_approved_command.get_game_name().is_empty() {
            let game_name = join_approved_command.get_game_name();
            self.warn(join_approved_command.get_game_id(), &format!("Loading GameState by name: {game_name}"));
            let existing_id = {
                let gc = self.game_cache.lock().unwrap();
                gc.get_game_state_by_name(game_name).map(|gs| gs.get_id())
            };
            // Java :67-75: "GameState found by name" under its id, else "not found" under 0.
            let info = if existing_id.is_none() { "not " } else { "" };
            self.warn(existing_id.unwrap_or(0), &format!("GameState {info}found by name: {game_name}"));
            match existing_id {
                Some(id) => {
                    game_id = id;
                    game_found = true;
                }
                None => {
                    // Java :77 `(gameState == null) && !getServer().isBlockingNewGames()`: no
                    // new game while `/admin/block` is in force.
                    let testing = {
                        let gc = self.game_cache.lock().unwrap();
                        // Java :78-80: a test game for a `test:` name, a standalone server or
                        // a server in test mode.
                        (!gc.is_blocking_new_games()).then(|| game_name.starts_with(TEST_PREFIX)
                            || gc.mode() == Some(ffb_engine::server_mode::ServerMode::Standalone)
                            || gc.is_in_test_mode())
                    };
                    if let Some(testing) = testing {
                        // Java :81 `gameCache.createGameState(..)`: with a database the id is the
                        // games-info row's generated key.
                        let db = self.db_connection_manager.lock().unwrap().clone();
                        let id = GameCache::create_game_state_persisted(&self.game_cache, &db, testing).await;
                        self.game_cache.lock().unwrap().map_game_name_to_id(game_name.to_string(), id);
                        game_id = id;
                        game_found = true;
                    }
                    if game_found {
                        self.warn(game_id, &format!("GameState created by name: {game_name}"));
                    }
                }
            }
        }

        if game_found {
            let client_mode = parse_client_mode(join_approved_command.get_client_mode());
            if client_mode == Some(ClientMode::PLAYER) {
                self.warn(game_id, "Joining as player");
                self.handle_player_join(join_approved_command, session_id, sender, game_id).await;
            } else {
                self.warn(game_id, "Joining as spectator");
                self.handle_spectator_join(join_approved_command, session_id, sender, game_id).await;
            }
        } else if parse_client_mode(join_approved_command.get_client_mode()) == Some(ClientMode::REPLAY) {
            // Java :136-137.
            let debug_log = self.game_cache.lock().unwrap().debug_log();
            if let Some(log) = debug_log {
                log.log_with_out_game_id(ffb_engine::i_server_log_level::IServerLogLevel::WARN,
                    &format!("Authenticating coach {} for replay", join_approved_command.get_coach()));
            }
            // Java: `UtilServerStartGame.sendUserSettings(...)`.
            let db = self.db_connection_manager.lock().unwrap().clone();
            // A replay session is in no game: Java's per-session log writes nothing for it.
            let debug_log = self.game_cache.lock().unwrap().debug_log();
            send_user_settings(
                &self.session_manager,
                session_id,
                join_approved_command.get_coach(),
                &db,
                &self.client_properties,
                debug_log.as_deref(),
                false,
            )
            .await;
        }

        true
    }

    /// Java: the `ClientMode.SPECTATOR` half of `handleCommand`.
    ///
    /// ```java
    /// closeOtherSessionWithThisCoach(gameState, joinApprovedCommand.getCoach(), session);
    /// sessionManager.addSession(session, gameState.getId(), joinApprovedCommand.getCoach(),
    ///     joinApprovedCommand.getClientMode(), false, joinApprovedCommand.getAccountProperties());
    /// UtilServerStartGame.sendServerJoin(gameState, session, joinApprovedCommand.getCoach(), false,
    ///     ClientMode.SPECTATOR, joinApprovedCommand.getAccountProperties());
    /// if (gameState.getGame().getStarted() != null) {
    ///     UtilServerTimer.syncTime(gameState, System.currentTimeMillis());
    ///     communication.sendGameState(session, gameState);
    /// }
    /// ```
    ///
    /// `send_server_join` (Phase ZX.3) already calls `SessionManager::add_session`
    /// internally (see `server_start_game.rs:125`), so the separate manual `add_session`
    /// call Java appears to make first is *not* duplicated here — a single call site
    /// matches Java's net effect (Java's own `sessionManager.addSession` is likewise not
    /// called a second time inside `sendServerJoin`), even though the call moves.
    async fn handle_spectator_join(
        &self,
        join_approved_command: &InternalServerCommandJoinApproved,
        session_id: SessionId,
        sender: mpsc::UnboundedSender<String>,
        game_id: i64,
    ) {
        let coach = join_approved_command.get_coach().to_string();
        self.close_other_session_with_this_coach(game_id, &coach, session_id);

        let db = self.db_connection_manager.lock().unwrap().clone();
        let (debug_log, game_started) = {
            let gc = self.game_cache.lock().unwrap();
            let started = crate::util::server_game_sync::started_in(&gc)(game_id);
            (gc.debug_log(), started)
        };
        let _ = send_server_join(
            game_id,
            &self.session_manager,
            session_id,
            coach,
            false,
            ClientMode::SPECTATOR,
            join_approved_command.get_account_properties().to_vec(),
            sender,
            &db,
            &self.client_properties,
            Some(self.marker_ctx()),
            debug_log.as_deref(),
            game_started,
        )
        .await;

        // Java: `gameState.getGame().getStarted() != null`.
        let started = {
            let gc = self.game_cache.lock().unwrap();
            gc.get_game_state_by_id(game_id)
                .and_then(|gs| gs.get_game())
                .is_some_and(|g| g.started.is_some())
        };
        if started {
            // Java: `UtilServerTimer.syncTime(gameState, System.currentTimeMillis())`.
            let game = {
                let mut gc = self.game_cache.lock().unwrap();
                gc.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()).map(|g| {
                    ffb_engine::util::util_server_timer::UtilServerTimer::sync_time(
                        g, ffb_engine::util::util_server_timer::now_millis());
                    g.clone()
                })
            };
            let command = ServerCommandGameState::new(game);
            let json = command.to_json_value().to_string();
            // Java sendGameState(session, gameState) -> send(session, command, true); the game
            // has started (checked above).
            let debug_log = self.game_cache.lock().unwrap().debug_log();
            crate::util::server_game_sync::send_session_logged(
                debug_log.as_deref(), &self.session_manager.lock().unwrap(), session_id, &json, |_| true);
        }
    }

    /// Java: the `ClientMode.PLAYER` half of `handleCommand`, dispatching to
    /// `joinWithoutTeam` / `joinWithTeam` / `sendTeamList`.
    async fn handle_player_join(
        &self,
        join_approved_command: &InternalServerCommandJoinApproved,
        session_id: SessionId,
        sender: mpsc::UnboundedSender<String>,
        game_id: i64,
    ) {
        let coach = join_approved_command.get_coach().to_string();
        let requested_team_id = join_approved_command.get_team_id().to_string();

        // Java: `Game game = gameState.getGame();` — Java's `GameState` always has a `Game`
        // (with possibly-blank team slots) once created; this crate's `GameState` has no
        // `Game` at all until both teams are attached via `start_game` (no empty/skeleton
        // `Game` slot exists here — see `server_command_handler_schedule_game.rs`'s doc
        // comment for the same structural gap). A freshly-created-by-name game (no
        // pre-scheduled teams) therefore has no `Game` to inspect yet; its team coach
        // fields are modeled as blank here, exactly matching what Java's own blank `Game`
        // would report — `coach.equalsIgnoreCase("")` never matches, so `is_home_coach`/
        // `is_away_coach` fall through below precisely as Java's would.
        let (home_coach, away_coach, home_team_id, testing, is_scheduled, started) = {
            let gc = self.game_cache.lock().unwrap();
            let gs = gc.get_game_state_by_id(game_id);
            let started = gs.map(|g| g.is_started()).unwrap_or(false);
            match gs.and_then(|g| g.get_game()) {
                Some(game) => (
                    game.team_home.coach.clone(),
                    game.team_away.coach.clone(),
                    game.team_home.id.clone(),
                    game.testing,
                    game.status == GameStatus::Scheduled,
                    started,
                ),
                None => (String::new(), String::new(), String::new(), false, false, started),
            }
        };

        let is_home_coach = !home_coach.is_empty() && coach.eq_ignore_ascii_case(&home_coach);
        let is_away_coach = !away_coach.is_empty() && coach.eq_ignore_ascii_case(&away_coach);

        if is_home_coach || is_away_coach {
            if is_scheduled || started {
                let home_team = is_home_coach;
                self.join_without_team(game_id, &coach, testing, home_team, join_approved_command, session_id, sender).await;
            } else if !requested_team_id.is_empty() {
                self.join_with_team(game_id, &coach, testing, &requested_team_id, &home_team_id, join_approved_command, session_id, sender).await;
            } else {
                self.send_team_list(&coach, &sender);
            }
        } else if started {
            // Java: `communication.sendStatus(session, ServerStatus.ERROR_GAME_IN_USE, null)`
            // — sent directly to the joining session's live channel, since (unlike the
            // SPECTATOR branch) no `add_session` has happened yet to register it with
            // `SessionManager`.
            let status_cmd = ServerCommandStatus::with_null_message(ServerStatus::ErrorGameInUse);
            let json = status_cmd.to_json_value().to_string();
            // Java sendStatus(Session[], ..) -> send(sessions, command, true): logged under the
            // first session's game id (0 here: the session is in no game yet).
            let debug_log = self.game_cache.lock().unwrap().debug_log();
            if let Some(log) = debug_log {
                log.log_server_command_sessions(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG,
                    &json, &[session_id], &self.session_manager.lock().unwrap());
            }
            let _ = sender.send(json);
        } else if requested_team_id.is_empty() {
            self.send_team_list(&coach, &sender);
        } else {
            self.join_with_team(game_id, &coach, testing, &requested_team_id, &home_team_id, join_approved_command, session_id, sender).await;
        }
    }

    /// Java: `private void closeOtherSessionWithThisCoach(GameState, String, Session)`.
    ///
    /// (:215-224): the first other session of this coach in the game is closed through
    /// `getServer().getCommunication().close(..)` (socket closed, SocketClosed queued).
    fn close_other_session_with_this_coach(&self, game_id: i64, coach: &str, session_id: SessionId) {
        let other = self.session_manager.lock().unwrap().find_other_session_for_coach(game_id, coach, session_id);
        if let Some(other) = other {
            self.communication.close(other);
        }
    }

    /// Java: `private void joinWithoutTeam(GameState, InternalServerCommandJoinApproved, Session)`.
    async fn join_without_team(
        &self,
        game_id: i64,
        coach: &str,
        testing: bool,
        home_team: bool,
        join_approved_command: &InternalServerCommandJoinApproved,
        session_id: SessionId,
        sender: mpsc::UnboundedSender<String>,
    ) {
        // Java :151-152, inside the coach check (the only way this method is reached here).
        self.warn(game_id, "Joining without team");
        if !testing {
            self.close_other_session_with_this_coach(game_id, coach, session_id);
        }

        let game = {
            let gc = self.game_cache.lock().unwrap();
            gc.get_game_state_by_id(game_id).and_then(|gs| gs.get_game().cloned())
        };
        let Some(game) = game else { return };

        let db = self.db_connection_manager.lock().unwrap().clone();
        let debug_log = self.game_cache.lock().unwrap().debug_log();
        let ready = join_game_as_player_and_check_if_ready_to_start(
            &game,
            game_id,
            &self.session_manager,
            session_id,
            coach.to_string(),
            home_team,
            join_approved_command.get_account_properties().to_vec(),
            sender,
            &db,
            &self.client_properties,
            Some(self.marker_ctx()),
            debug_log.as_deref(),
        )
        .await;

        if ready {
            // (`UtilSkillBehaviours.registerBehaviours` has no Rust counterpart: skill behaviour
            // is static in the engine.)
            if self.is_fumbbl_mode() {
                let started = {
                    let gc = self.game_cache.lock().unwrap();
                    gc.get_game_state_by_id(game_id).and_then(|gs| gs.get_game()).is_some_and(|g| g.started.is_some())
                };
                if started {
                    // Java :160-168: a game already initialized is kick-started.
                    self.warn(game_id, "Kick starting");
                    self.run_start_game(game_id, &db).await;
                } else {
                    // Java :170-173: a new game gets its options from FUMBBL first.
                    self.warn(game_id, "Check gamestate");
                    self.request_processor.lock().unwrap().add(Box::new(
                        crate::request::fumbbl::fumbbl_request_check_gamestate::QueuedFumbblRequestCheckGamestate::new(
                            game_id, Arc::clone(&self.game_cache), Arc::clone(&self.markings_client),
                            self.communication.clone())));
                }
            } else {
                // Java :176-178: `addDefaultGameOptions(gameState)`, then startGame.
                {
                    let mut gc = self.game_cache.lock().unwrap();
                    if let Some(game) = gc.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) {
                        ffb_engine::util::util_server_start_game::UtilServerStartGame::add_default_game_options(game);
                    }
                }
                self.run_start_game(game_id, &db).await;
            }
        }
    }

    /// Java `getServer().getMode() == ServerMode.FUMBBL`.
    fn is_fumbbl_mode(&self) -> bool {
        self.game_cache.lock().unwrap().mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl)
    }

    /// Java: `private void joinWithTeam(GameState, InternalServerCommandJoinApproved, Session)`.
    ///
    /// In this port, `handle_player_join`'s routing only reaches this method when no `Game`
    /// exists yet for `game_id` (a freshly-created-by-name game — see that method's doc
    /// comment on the structural gap this crate's driver-backed `GameState` has vs. Java's
    /// always-present blank `Game`). Team attachment below is therefore a documented no-op
    /// in that case (there is no `&mut Game` to attach into yet); it is still translated
    /// faithfully for whenever a `Game` *does* already exist (exercised directly by this
    /// file's unit tests), matching the actual Java method body 1:1.
    #[allow(clippy::too_many_arguments)]
    async fn join_with_team(
        &self,
        game_id: i64,
        coach: &str,
        testing: bool,
        team_id: &str,
        home_team_id: &str,
        join_approved_command: &InternalServerCommandJoinApproved,
        session_id: SessionId,
        sender: mpsc::UnboundedSender<String>,
    ) {
        if !testing {
            self.close_other_session_with_this_coach(game_id, coach, session_id);
        }

        if self.is_fumbbl_mode() {
            // Java :191-193: `FumbblRequestLoadTeam(gameState, coach, teamId, null, session,
            // accountProperties)` on the request processor; the loaded team comes back as
            // InternalServerCommandAddLoadedTeam with this session.
            let template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_TEAM
                .url(&self.game_cache.lock().unwrap().properties());
            let request = crate::request::fumbbl::fumbbl_request_load_team::FumbblRequestLoadTeam::new(
                game_id, coach.to_string(), team_id.to_string(), None,
                join_approved_command.get_account_properties().to_vec());
            let debug_log = self.game_cache.lock().unwrap().debug_log();
            self.request_processor.lock().unwrap().add(Box::new(
                crate::request::fumbbl::fumbbl_request_load_team::QueuedFumbblRequestLoadTeam::new(
                    request, Arc::clone(&self.markings_client), template, self.communication.sender(), session_id)
                    .with_invalid_team_handling(self.communication.clone(), debug_log)
                    .with_game_cache(Arc::clone(&self.game_cache))));
            return;
        }

        // Java: `boolean homeTeam = (!StringTool.isProvided(game.getTeamHome().getId())
        //     || teamId.equals(game.getTeamHome().getId()));`
        let home_team = home_team_id.is_empty() || team_id == home_team_id;

        // Java: `Team teamSkeleton = getServer().getGameCache().getTeamSkeleton(teamId);
        //     getServer().getGameCache().addTeamToGame(pGameState, teamSkeleton, homeTeam);`
        // — this crate's `TeamSkeleton` is a distinct lightweight struct, not a `Team`
        // subtype (see `team_cache.rs`'s module doc comment), so it can't be handed to
        // `GameCache::add_team_to_game` (which requires a full `Team`). This placeholder
        // pre-registration step is skipped; the full team resolution Java performs moments
        // later in this same branch (below) is what actually matters for game state.
        let resolved_team = GameCache::get_team_by_id(team_id, &self.team_cache, &self.roster_cache);
        let Ok(resolved_team) = resolved_team else {
            log::error!("game {}: unable to resolve team {} for JoinApproved(PLAYER)", game_id, team_id);
            return;
        };

        {
            let mut gc = self.game_cache.lock().unwrap();
            if let Some(game) = gc.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) {
                GameCache::add_team_to_game(game, resolved_team, home_team);
            }
        }

        let (game, game_state_json) = {
            let gc = self.game_cache.lock().unwrap();
            let gs = gc.get_game_state_by_id(game_id);
            (gs.and_then(|gs| gs.get_game().cloned()), gs.and_then(|gs| gs.to_json_value()))
        };
        let Some(game) = game else { return };

        let db = self.db_connection_manager.lock().unwrap().clone();
        // Java GameCache.addTeamToGame ends with `queueDbUpdate(gameState, true)` (:298): the
        // game waiting for its second coach is persisted with the team.
        let _ = GameCache::queue_db_update(&db, &game, true, game_state_json).await;
        let debug_log = self.game_cache.lock().unwrap().debug_log();
        let ready = join_game_as_player_and_check_if_ready_to_start(
            &game,
            game_id,
            &self.session_manager,
            session_id,
            coach.to_string(),
            home_team,
            join_approved_command.get_account_properties().to_vec(),
            sender,
            &db,
            &self.client_properties,
            Some(self.marker_ctx()),
            debug_log.as_deref(),
        )
        .await;

        if ready {
            // Java (STANDALONE): `UtilServerStartGame.addDefaultGameOptions(gameState)`;
            // `initRulesDependentMembers()` / `initializeRules()` pick the ruleset from the
            // `rulesVersion` option it sets (BB2025); then both teams are re-read with
            // `getTeamById(id, game)` -- parsed against that ruleset, so skills it does not
            // know are dropped -- and re-attached with `addTeamToGame` before `startGame`.
            // (`UtilSkillBehaviours.registerBehaviours` has no Rust counterpart: skill
            // behaviour is static in the engine.)
            let snapshot = {
                let mut gc = self.game_cache.lock().unwrap();
                gc.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()).map(|game| {
                    ffb_engine::util::util_server_start_game::UtilServerStartGame::add_default_game_options(game);
                    // Java `initializeRules()`: `Rules.valueOf(rulesVersion option)` (§Q4.3: was a
                    // hard-coded BB2025). Java's standalone `addDefaultGameOptions` -- just above --
                    // sets rulesVersion to BB2025 unconditionally (its BB2020 line is overwritten, the
                    // BB2016 one commented out), so a standalone game is BB2025 in both servers.
                    match game.options.rules_version() {
                        Ok(rules) => game.rules = rules,
                        Err(e) => log::error!("game {game_id}: {e}; keeping {:?}", game.rules),
                    }
                    game.clone()
                })
            };
            if let Some(snapshot) = snapshot {
                let resolved_home = GameCache::get_team_by_id_for_game(
                    &snapshot.team_home.id, Some(&snapshot), &self.team_cache, &self.roster_cache);
                let resolved_away = GameCache::get_team_by_id_for_game(
                    &snapshot.team_away.id, Some(&snapshot), &self.team_cache, &self.roster_cache);
                let mut gc = self.game_cache.lock().unwrap();
                if let Some(game) = gc.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) {
                    match (resolved_home, resolved_away) {
                        (Ok(home), Ok(away)) => {
                            GameCache::add_team_to_game(game, home, true);
                            GameCache::add_team_to_game(game, away, false);
                        }
                        (home, away) => log::error!(
                            "game {game_id}: re-resolving teams failed: home {:?} away {:?}",
                            home.err(), away.err()
                        ),
                    }
                }
            }

            self.run_start_game(game_id, &db).await;
        }
    }

    /// Java: `UtilServerStartGame.startGame(gameState)`.
    ///
    /// Takes the `GameState` out of `GameCache` for the duration of the awaited call (see
    /// `GameCache::take_game_state`'s doc comment) so the `Mutex` guard isn't held across
    /// `start_game`'s internal `.await` points — required for
    /// `net::server_communication::dispatch_loop`'s `tokio::spawn`ed future to stay `Send`.
    pub(crate) async fn run_start_game(&self, game_id: i64, db: &DbConnectionManager) {
        let mut taken = { self.game_cache.lock().unwrap().take_game_state(game_id) };
        let fumbbl_mode = self.is_fumbbl_mode();
        if let Some(gs) = taken.as_mut() {
            // Java startGame :141-150: a game with a step stack (or finished) is resumed -- no
            // StartGame push, the FUMBBL resume request, and no marker reload (:163-168).
            let resumed = gs.is_started();
            if !resumed {
                // Java: `startGame` on a fresh game pushes the `StartGame` sequence and runs
                // `startNextStep()` (the dice come from the server's own `DiceRoller`, i.e. the
                // server's Fortuna; the clock seed only matters for a cache with no server).
                // FINISH_BACKLOG R9.1: `FFB_GAME_SEED` makes a game repeatable -- the dice come
                // from the engine's seeded stream instead of the server's Fortuna.
                let fixed_seed = game_seed_from_env();
                let seed = fixed_seed.unwrap_or_else(|| std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0));
                let source = if fixed_seed.is_some() { None } else { self.game_cache.lock().unwrap().die_source() };
                // FINISH_BACKLOG R6.1a: with FFB_TAPE_DIR the game is recorded as a tape.
                let tape = match crate::tape::TapeRecorder::dir_for(game_id) {
                    Some(dir) => Some(crate::tape::TapeRecorder::start(dir, seed, source)),
                    None => {
                        gs.start_joined_game_with_source(seed, source);
                        None
                    }
                };
                match tape {
                    Some(Ok((recorder, recording))) => {
                        gs.start_joined_game_with_source(seed, Some(recording));
                        let dice = gs.driver.as_ref().map_or(0, |d| d.rng.call_count);
                        let (home, away, revision) = gs.get_game()
                            .map(|g| (g.team_home.coach.clone(), g.team_away.coach.clone(), g.server_revision.tag()))
                            .unwrap_or_default();
                        if let Some(init) = gs.to_json_value() {
                            if let Err(e) = recorder.write_init(seed, dice, &home, &away, &revision, &init) {
                                log::error!("game {game_id}: tape init: {e}");
                            }
                        }
                        gs.tape = Some(recorder);
                    }
                    Some(Err(e)) => {
                        log::error!("game {game_id}: tape not opened: {e}");
                        gs.start_joined_game_with_source(seed, self.game_cache.lock().unwrap().die_source());
                    }
                    None => {}
                }
            }
            let _ = start_game(gs, resumed, &self.session_manager, db, fumbbl_mode, Some(self.marker_ctx())).await;
        }
        if let Some(gs) = taken {
            self.game_cache.lock().unwrap().add_game(gs);
        }
    }

    /// Java: `private void sendTeamList(GameState, InternalServerCommandJoinApproved, Session)`.
    ///
    /// Java: `pGameState.initRulesDependentMembers(); pGameState.getGame().initializeRules();`
    /// — no rules-(re)initialization subsystem exists on this crate's `GameState`/`Game` to
    /// call into (a `Game`'s rules are fixed at `start_game` construction time), so there is
    /// nothing to invoke here — documented gap, not invented logic.
    ///
    /// Sent directly to `sender` (the joining session's live outgoing channel) rather than
    /// through `SessionManager::send_to`, since — unlike the SPECTATOR branch — no
    /// `add_session` call has registered this session yet at this point in the flow.
    fn send_team_list(&self, coach: &str, sender: &mpsc::UnboundedSender<String>) {
        if self.is_fumbbl_mode() {
            // Java :252-254: `FumbblRequestLoadTeamList(gameState, coach, session)`.
            let template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_TEAMS
                .url(&self.game_cache.lock().unwrap().properties());
            self.request_processor.lock().unwrap().add(Box::new(
                crate::request::fumbbl::fumbbl_request_load_team_list::QueuedFumbblRequestLoadTeamList::new(
                    crate::request::fumbbl::fumbbl_request_load_team_list::FumbblRequestLoadTeamList::new(coach.to_string()),
                    Arc::clone(&self.markings_client), template, sender.clone())));
            return;
        }
        let teams = GameCache::get_teams_for_coach(coach, &self.team_cache, &self.roster_cache).unwrap_or_default();
        // Java :256 `new TeamList()`: the coach stays unset.
        let mut team_list = TeamList::new();
        for team in teams {
            // Java :262-264 `teamEntry.init(team)`.
            let mut entry = TeamListEntry::new();
            entry.init(Some(&team));
            team_list.add(entry);
        }
        let command = ServerCommandTeamList::new(team_list);
        let json = command.to_json_value().to_string();
        let _ = sender.send(json);
    }
}

/// R9.1: `FFB_GAME_SEED`, the seed of a repeatable game (none: the clock and the server's dice).
pub fn game_seed_from_env() -> Option<u64> {
    parse_game_seed(std::env::var("FFB_GAME_SEED").ok().as_deref())
}

fn parse_game_seed(raw: Option<&str>) -> Option<u64> {
    raw.and_then(|v| v.trim().parse::<u64>().ok())
}

/// Java's `ClientMode` enum constant name (`"PLAYER"`, `"SPECTATOR"`,
/// `"REPLAY"`), stored as a plain `String` on
/// `InternalServerCommandJoinApproved` pending full enum wiring there.
fn parse_client_mode(raw: &str) -> Option<ClientMode> {
    match raw.to_ascii_uppercase().as_str() {
        "PLAYER" => Some(ClientMode::PLAYER),
        "SPECTATOR" => Some(ClientMode::SPECTATOR),
        "REPLAY" => Some(ClientMode::REPLAY),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::team::Team;

    /// R9.1: a game seed is a plain number; anything else is no seed (the clock's).
    #[test]
    fn the_game_seed_is_a_number_or_none() {
        assert_eq!(parse_game_seed(Some(" 1000123 ")), Some(1_000_123));
        assert_eq!(parse_game_seed(Some("x")), None);
        assert_eq!(parse_game_seed(None), None);
    }

    fn setup() -> (
        Arc<Mutex<GameCache>>,
        Arc<Mutex<SessionManager>>,
        Arc<Mutex<DbConnectionManager>>,
        Arc<TeamCache>,
        Arc<RosterCache>,
        Arc<Vec<(String, String)>>,
    ) {
        (
            Arc::new(Mutex::new(GameCache::new())),
            Arc::new(Mutex::new(SessionManager::new())),
            Arc::new(Mutex::new(DbConnectionManager::new())),
            Arc::new(TeamCache::new()),
            Arc::new(RosterCache::new()),
            Arc::new(Vec::new()),
        )
    }

    fn handler(
        gc: Arc<Mutex<GameCache>>,
        sm: Arc<Mutex<SessionManager>>,
        db: Arc<Mutex<DbConnectionManager>>,
        tc: Arc<TeamCache>,
        rc: Arc<RosterCache>,
        cp: Arc<Vec<(String, String)>>,
    ) -> ServerCommandHandlerJoinApproved {
        // The SocketClosed commands a close queues are not dispatched in these tests.
        let (tx, rx) = mpsc::unbounded_channel();
        std::mem::forget(rx);
        let communication = crate::net::server_communication::ServerCommunication::from_parts(
            tx, Arc::clone(&sm), Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
        ServerCommandHandlerJoinApproved::new(gc, sm, db, tc, rc, cp, communication,
            Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new())),
            Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok("{}".to_string()) }))
    }

    fn team(id: &str, coach: &str) -> Team {
        Team {
            id: id.into(), name: format!("Team {}", id), race: "Human".into(), roster_id: "human".into(),
            coach: coach.into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        }
    }

    #[tokio::test]
    async fn spectator_join_creates_game_by_name_and_broadcasts_real_join() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            0, "NewGame".to_string(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![],
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 7, tx).await);

        // The game should have been created and mapped by name...
        assert!(gc.lock().unwrap().get_game_state_by_name("NewGame").is_some());
        // ...and the spectator session registered by `send_server_join` itself.
        {
            let sm = sm.lock().unwrap();
            assert_eq!(sm.get_coach_for_session(7), Some("Watcher"));
            assert_eq!(sm.get_mode_for_session(7), Some(ClientMode::SPECTATOR));
        }
        let msg = rx.try_recv().expect("expected a real serverJoin broadcast");
        assert!(msg.contains("serverJoin"));
    }

    /// Java sendTeamList :252-254 and joinWithTeam :191-193: in FUMBBL mode the team list and
    /// the team come from FUMBBL requests on the processor; the session gets nothing directly.
    #[tokio::test]
    async fn fumbbl_mode_joins_go_through_fumbbl_requests() {
        let (gc, sm, db, tc, rc, cp) = setup();
        gc.lock().unwrap().set_mode(ffb_engine::server_mode::ServerMode::Fumbbl);
        let (tx, rx) = mpsc::unbounded_channel();
        std::mem::forget(rx);
        let communication = crate::net::server_communication::ServerCommunication::from_parts(
            tx, Arc::clone(&sm), Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
        let processor = Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new()));
        let h = ServerCommandHandlerJoinApproved::new(Arc::clone(&gc), sm, db, tc, rc, cp, communication, Arc::clone(&processor),
            Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok(String::new()) }));
        let join = |team: &str| InternalServerCommandJoinApproved::new(
            0, "FumbblGame".to_string(), "Kalimar".to_string(), team.to_string(), "PLAYER".to_string(), vec![]);
        let (session, mut session_rx) = mpsc::unbounded_channel();
        assert!(h.handle_command(&join(""), 7, session.clone()).await);
        assert_eq!(processor.lock().unwrap().added_count(), 1);
        assert!(h.handle_command(&join("team12"), 7, session).await);
        assert_eq!(processor.lock().unwrap().added_count(), 2);
        assert!(session_rx.try_recv().is_err());
    }

    /// Java :78-80 + GameCache.createGameState (:217): a game created by name on a standalone
    /// server is a test game (START_TEST_GAME); without the mode, a `test:` name or test mode it
    /// is not.
    #[tokio::test]
    async fn a_game_created_by_name_on_a_standalone_server_is_a_test_game() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let join = |name: &str| InternalServerCommandJoinApproved::new(
            0, name.to_string(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![]);
        let testing = |name: &str| gc.lock().unwrap().get_game_state_by_name(name).unwrap().get_game().unwrap().testing;
        assert!(h.handle_command(&join("Plain"), 7, mpsc::unbounded_channel().0).await);
        assert!(!testing("Plain"));
        assert!(h.handle_command(&join("test:Named"), 8, mpsc::unbounded_channel().0).await);
        assert!(testing("test:Named"));
        gc.lock().unwrap().set_mode(ffb_engine::server_mode::ServerMode::Standalone);
        assert!(h.handle_command(&join("Standalone"), 9, mpsc::unbounded_channel().0).await);
        assert!(testing("Standalone"));
    }

    /// Java handleCommand :57-120 and loadGameStateById :230-232: the WARN trace lines, in order,
    /// each under the game id Java passes (0 before a game is known).
    #[tokio::test]
    async fn the_join_trace_lines_are_logged_as_java_writes_them() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let dir = std::env::temp_dir().join(format!("ffb_join_log_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        gc.lock().unwrap().set_debug_log(Some(Arc::new(crate::debug_log::DebugLog::new(
            dir.join("server.log"), dir.clone(), ffb_engine::i_server_log_level::IServerLogLevel::WARN, false))));
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let by_name = InternalServerCommandJoinApproved::new(
            0, "Traced".to_string(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![]);
        assert!(h.handle_command(&by_name, 7, mpsc::unbounded_channel().0).await);
        let id = gc.lock().unwrap().get_game_state_by_name("Traced").unwrap().get_id();
        let by_id = InternalServerCommandJoinApproved::new(
            id, String::new(), "Other".to_string(), String::new(), "SPECTATOR".to_string(), vec![]);
        assert!(h.handle_command(&by_id, 8, mpsc::unbounded_channel().0).await);
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        let tails: Vec<String> = text.lines()
            .filter_map(|l| l.split_once(" ---- ").map(|(head, t)| format!("{} {t}", &head[head.len() - 8..])))
            .collect();
        let g = format!("{id:08}");
        assert_eq!(tails, vec![
            // id 0 is written as dashes (DebugLog.logInternal's header for no game).
            "-------- Loading GameState by name: Traced".to_string(),
            "-------- GameState not found by name: Traced".to_string(),
            format!("{g} GameState created by name: Traced"),
            format!("{g} Joining as spectator"),
            format!("{g} Loading GameState by id"),
            format!("{g} GameState found in cache"),
            format!("{g} Joining as spectator"),
        ], "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java :77 `(gameState == null) && !getServer().isBlockingNewGames()`: while blocked, a
    /// join by an unknown name creates no game.
    #[tokio::test]
    async fn no_new_game_while_new_games_are_blocked() {
        let (gc, sm, db, tc, rc, cp) = setup();
        gc.lock().unwrap().set_blocking_new_games(true);
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            0, "NewGame".to_string(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![],
        );
        let (tx, _rx) = mpsc::unbounded_channel();
        h.handle_command(&cmd, 7, tx).await;
        assert!(gc.lock().unwrap().get_game_state_by_name("NewGame").is_none());
    }

    #[tokio::test]
    async fn spectator_join_closes_existing_session_for_same_coach() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().map_game_name_to_id("ExistingGame".to_string(), game_id);
        let (tx, rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Watcher".into(), ClientMode::SPECTATOR, false, vec![], tx);
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            0, "ExistingGame".to_string(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![],
        );
        let (tx2, _rx2) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 2, tx2).await);
        // Java closeOtherSessionWithThisCoach (:215-224): `communication.close(old)` -- the old
        // socket ends; its SocketClosed (not dispatched here) removes it afterwards.
        assert!(rx.is_closed(), "old session should have been closed");
        assert_eq!(sm.lock().unwrap().get_coach_for_session(2), Some("Watcher"));
    }

    #[tokio::test]
    async fn spectator_join_of_already_started_game_sends_game_state() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            team("home", "Alice"), team("away", "Bob"), Rules::Bb2025, 0,
        );
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            game_id, String::new(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![],
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 9, tx).await);

        let mut saw_game_state = false;
        while let Ok(msg) = rx.try_recv() {
            if msg.contains("serverGameState") {
                saw_game_state = true;
            }
        }
        assert!(saw_game_state, "expected a serverGameState broadcast for an already-started game");
    }

    #[tokio::test]
    async fn player_join_without_team_when_already_scheduled_registers_session() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            team("home", "Alice"), team("away", "Bob"), Rules::Bb2025, 0,
        );
        if let Some(game) = gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().get_game_mut() {
            game.testing = true;
        }
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            game_id, String::new(), "Alice".to_string(), String::new(), "PLAYER".to_string(), vec![],
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 3, tx).await);

        assert_eq!(sm.lock().unwrap().get_coach_for_session(3), Some("Alice"));
        let msg = rx.try_recv().expect("expected a serverJoin broadcast");
        assert!(msg.contains("serverJoin"));
    }

    /// `join_with_team` is only reachable via `handle_player_join`'s routing when no `Game`
    /// exists yet for the game id (see that method's + `join_with_team`'s own doc comments
    /// for the structural reason), and that case can't itself attach a team (no `&mut Game`
    /// to mutate). So team resolution + attachment is exercised directly against a
    /// `GameState` that already has a `Game` (as if pre-scheduled), calling the private
    /// method directly — still real coverage of `TeamCache`/`RosterCache` resolution and
    /// `GameCache::add_team_to_game`, just not reached through the public dispatch path in
    /// this port.
    #[tokio::test]
    async fn join_with_team_resolves_via_team_and_roster_cache() {
        use std::fs;
        let team_dir = std::env::temp_dir().join("ffb_join_approved_test_teams");
        let roster_dir = std::env::temp_dir().join("ffb_join_approved_test_rosters");
        let _ = fs::remove_dir_all(&team_dir);
        let _ = fs::remove_dir_all(&roster_dir);
        fs::create_dir_all(&team_dir).unwrap();
        fs::create_dir_all(&roster_dir).unwrap();
        fs::write(
            team_dir.join("home.xml"),
            r#"<team id="home1"><name>Home Team</name><rosterId>human</rosterId><coach>Alice</coach><reRolls>1</reRolls></team>"#,
        ).unwrap();
        fs::write(
            team_dir.join("away.xml"),
            r#"<team id="away1"><name>Away Team</name><rosterId>human</rosterId><coach>Bob</coach></team>"#,
        ).unwrap();
        fs::write(
            roster_dir.join("human.xml"),
            r#"<roster id="human"><name>Human</name><reRollCost>50000</reRollCost></roster>"#,
        ).unwrap();

        let mut tc = TeamCache::new();
        tc.init(&team_dir).unwrap();
        let mut rc = RosterCache::new();
        rc.init(&roster_dir).unwrap();

        let (gc, sm, db, _tc, _rc, cp) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            team("home1", "Alice"), team("away1", "Bob"), Rules::Bb2025, 0,
        );

        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, Arc::new(tc), Arc::new(rc), cp);
        let cmd = InternalServerCommandJoinApproved::new(
            game_id, String::new(), "Alice".to_string(), "home1".to_string(), "PLAYER".to_string(), vec![],
        );
        let (tx, _rx) = mpsc::unbounded_channel();
        h.join_with_team(game_id, "Alice", false, "home1", "home1", &cmd, 5, tx).await;

        let gc = gc.lock().unwrap();
        let game = gc.get_game_state_by_id(game_id).unwrap().get_game().unwrap();
        assert_eq!(game.team_home.name, "Home Team");
        assert_eq!(game.team_home.team_value, 50_000);

        let _ = fs::remove_dir_all(&team_dir);
        let _ = fs::remove_dir_all(&roster_dir);
    }

    /// A `PLAYER` join for a freshly-created (by-name) game — no `Game` exists yet, so
    /// `handle_player_join` treats both team-coach slots as blank (see that method's doc
    /// comment); with no team id supplied, this falls through to `sendTeamList`, matching
    /// Java's real "ad-hoc game, first player picks a team" flow.
    #[tokio::test]
    async fn player_join_no_team_id_on_fresh_game_sends_team_list() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            game_id, String::new(), "Alice".to_string(), String::new(), "PLAYER".to_string(), vec![],
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 6, tx).await);
        let msg = rx.try_recv().expect("expected a serverTeamList message");
        assert!(msg.contains("serverTeamList"));
    }

    /// A `PLAYER` join for an already-existing (started) game by a coach that matches
    /// neither team slot gets `ERROR_GAME_IN_USE` — `GameState::is_started()` (the engine
    /// driver being initialized) stands in for Java's `game.getStarted() != null` (see
    /// `handle_spectator_join`'s doc comment for the same missing-field substitution).
    #[tokio::test]
    async fn player_join_wrong_coach_with_started_game_gets_game_in_use_status() {
        let (gc, sm, db, tc, rc, cp) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            team("home", "Alice"), team("away", "Bob"), Rules::Bb2025, 0,
        );
        let h = handler(Arc::clone(&gc), Arc::clone(&sm), db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            game_id, String::new(), "Stranger".to_string(), String::new(), "PLAYER".to_string(), vec![],
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 8, tx).await);
        let msg = rx.try_recv().expect("expected a serverStatus message");
        assert!(msg.contains("Game In Use"));
    }

    #[tokio::test]
    async fn replay_mode_with_no_matching_game_sends_user_settings() {
        let (gc, sm, db, tc, rc, _cp) = setup();
        // No DB pool configured — `send_user_settings` still forwards `client.*` properties.
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(4, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        let cp = Arc::new(vec![("client.ping.interval".to_string(), "30".to_string())]);
        let h = handler(gc, sm, db, tc, rc, cp);
        let cmd = InternalServerCommandJoinApproved::new(
            0, String::new(), "Coach".to_string(), String::new(), "REPLAY".to_string(), vec![],
        );
        let (tx2, _rx2) = mpsc::unbounded_channel();
        assert!(h.handle_command(&cmd, 4, tx2).await);
        let msg = rx.try_recv().expect("expected a serverUserSettings message");
        assert!(msg.contains("serverUserSettings"));
    }

    #[test]
    fn parse_client_mode_recognizes_all_variants() {
        assert_eq!(parse_client_mode("PLAYER"), Some(ClientMode::PLAYER));
        assert_eq!(parse_client_mode("spectator"), Some(ClientMode::SPECTATOR));
        assert_eq!(parse_client_mode("Replay"), Some(ClientMode::REPLAY));
        assert_eq!(parse_client_mode("bogus"), None);
    }
}
