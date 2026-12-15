//! BACKLOG §P P3: what the clients see of the engine's game after a command.
//!
//! Java: `ServerCommunication.sendGameState(gameState)` (the whole game: home + spectators get
//! it as is, the away coach `transform()`ed) and `UtilServerGame.syncGameModel` ->
//! `sendModelSync` (the step's `ModelChangeList`, home + spectators as is, the away coach
//! `syncCommand.transform(rules)`). The Rust engine records no model changes, so the list is
//! derived by `model_change_diff::diff` from the game the clients last received
//! (`GameState::synced`) and proven by `self_check` before it is sent; a game the diff cannot
//! express yet goes out whole instead, so the clients always hold the engine's game.
use std::sync::Mutex;

use ffb_model::model::change::model_change_diff::{diff, list_to_json_value, self_check, transform_list};
use ffb_model::model::change::ModelChangeList;
use ffb_model::model::game::Game;
use ffb_protocol::commands::server_command_game_state::ServerCommandGameState;

use crate::game_state::GameState;
use crate::net::session_manager::SessionManager;

/// What StepEndGame's server tail needs of a game that has just finished (Java :50-65).
pub struct EndGameTail {
    pub game_id: i64,
    pub game: Game,
    pub game_state_json: Option<serde_json::Value>,
    pub testing: bool,
}

/// What Java's FumbblRequestUpdateGamestate reads from the game (:35-38), taken when StepEndTurn
/// raised `fumbbl_update_pending` (its `updateFumbblGame`).
#[derive(Debug, Clone, PartialEq)]
pub struct FumbblUpdate {
    pub game_id: i64,
    pub half: i32,
    pub turn_nr: i32,
    pub home_score: i32,
    pub away_score: i32,
}

/// Takes (and clears) StepEndTurn's request for a FUMBBL gamestate update; `None` for a test game
/// (FumbblRequestUpdateGamestate :34 `if (!game.isTesting())`). Called after every command in
/// every mode, so the flag never outlives its turn; only FUMBBL mode sends it (`queue_fumbbl_update`).
pub fn take_fumbbl_update(game_state: &mut GameState) -> Option<FumbblUpdate> {
    let game_id = game_state.get_id();
    let game = game_state.get_game_mut()?;
    if !std::mem::take(&mut game.fumbbl_update_pending) || game.testing {
        return None;
    }
    // Java `game.getTurnData()`: the turn data of the team now playing.
    let turn_nr = if game.home_playing { game.turn_data_home.turn_nr } else { game.turn_data_away.turn_nr };
    Some(FumbblUpdate {
        game_id, half: game.half, turn_nr,
        home_score: game.game_result.home.score, away_score: game.game_result.away.score,
    })
}

/// Java `GameState.updatePlayerMarkings()` (:617-630), asked by the engine (a serious injury, a
/// player-changing prayer) or by `sendAddPlayer`: for every session of the game with an
/// AutoMarkingConfig, `InternalServerCommandApplyAutomatedPlayerMarkings(config, gameId)` on the
/// command queue with that session. Takes (and clears) the game's flag.
pub fn queue_player_markings_update(
    game_state: &mut GameState,
    session_manager: &Mutex<SessionManager>,
    dispatch_tx: &tokio::sync::mpsc::UnboundedSender<crate::model::received_command::ReceivedCommand>,
) -> usize {
    let game_id = game_state.get_id();
    let Some(game) = game_state.get_game_mut() else { return 0 };
    if !std::mem::take(&mut game.player_markings_update_pending) {
        return 0;
    }
    let sm = session_manager.lock().unwrap();
    let mut queued = 0;
    for session in sm.get_sessions_for_game_id(game_id) {
        if let Some(config) = sm.get_auto_marking(session) {
            use crate::net::commands::internal_server_command_apply_automated_player_markings::InternalServerCommandApplyAutomatedPlayerMarkings;
            let _ = dispatch_tx.send(crate::model::received_command::ReceivedCommand::new_internal(
                crate::net::commands::any_internal_server_command::AnyInternalServerCommand::ApplyAutomatedPlayerMarkings(
                    InternalServerCommandApplyAutomatedPlayerMarkings::new(config.clone(), game_id)),
                session));
            queued += 1;
        }
    }
    queued
}

/// Takes (and clears) a step's `gameCache.queueDbUpdate(gameState, true)` (StepInitSelecting
/// .start with UPDATE_PERSISTENCE, StepSpectators): whether one was asked during the command.
pub fn take_db_update(game_state: &mut GameState) -> bool {
    game_state.get_game_mut().is_some_and(|game| std::mem::take(&mut game.db_update_pending))
}

/// Takes (and clears) StepInitStartGame's request for FumbblRequestCreateGamestate (Java :98);
/// the game id when it was raised.
pub fn take_fumbbl_create(game_state: &mut GameState) -> Option<i64> {
    let game_id = game_state.get_id();
    let game = game_state.get_game_mut()?;
    std::mem::take(&mut game.fumbbl_create_pending).then_some(game_id)
}

/// Takes (and clears) StepInitStartGame's `removeMappingForGameId` ask (Java :93); the game id
/// when it was raised.
pub fn take_remove_name_mapping(game_state: &mut GameState) -> Option<i64> {
    let game_id = game_state.get_id();
    let game = game_state.get_game_mut()?;
    std::mem::take(&mut game.remove_name_mapping_pending).then_some(game_id)
}

/// Carries out the ask once the caller's hold on the game cache (the guard `game_state` is
/// borrowed from) is released: a task that locks the cache and drops the mapping
/// (`GameCache::remove_mapping_after_start`).
pub fn after_start_name_mapping(game_state: &mut GameState, game_cache: &std::sync::Arc<Mutex<crate::game_cache::GameCache>>) {
    if let Some(game_id) = take_remove_name_mapping(game_state) {
        let game_cache = std::sync::Arc::clone(game_cache);
        tokio::spawn(async move {
            game_cache.lock().unwrap().remove_mapping_after_start(game_id);
        });
    }
}

/// Java StepEndTurn.updateFumbblGame (:777-785): in FUMBBL mode the FumbblRequestUpdateGamestate
/// goes onto the server's request processor (in order with the other FUMBBL requests, retried on
/// an I/O failure). Returns whether it was queued.
pub fn queue_fumbbl_update(
    update: &FumbblUpdate,
    game_cache: &std::sync::Arc<Mutex<crate::game_cache::GameCache>>,
    session_manager: &std::sync::Arc<Mutex<SessionManager>>,
) -> bool {
    let context = {
        let gc = game_cache.lock().unwrap();
        if gc.mode() != Some(ffb_engine::server_mode::ServerMode::Fumbbl) {
            return false;
        }
        gc.request_context()
    };
    // Java `server.getRequestProcessor()`; a cache without a server has none.
    let Some(context) = context else { return false };
    let queued = context.request_processor.lock().unwrap().add(Box::new(
        crate::request::fumbbl::fumbbl_request_update_gamestate::QueuedFumbblRequestUpdateGamestate::new(
            update.game_id, std::sync::Arc::clone(game_cache), context.client, std::sync::Arc::clone(session_manager))));
    queued
}

/// Java `UtilFumbblRequest.reportFumbblError(gameState, fumbblState)` (:121-134): the answer's
/// XML (or "Unknown problem accessing Fumbbl.") at ERROR, and a FUMBBL_ERROR status with its
/// description (or that text) to every session of the game.
pub fn report_fumbbl_error(
    game_id: i64,
    state: Option<&crate::request::fumbbl::fumbbl_game_state::FumbblGameState>,
    debug_log: Option<&crate::debug_log::DebugLog>,
    session_manager: &Mutex<SessionManager>,
) {
    let message = crate::request::fumbbl::util_fumbbl_request::UtilFumbblRequest::report_fumbbl_error(state);
    if let Some(log) = debug_log {
        let line = state.map(|s| s.to_xml()).unwrap_or_else(|| message.clone());
        log.log(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, game_id, &line);
    }
    let status = ffb_protocol::commands::server_command_status::ServerCommandStatus::new(
        ffb_model::enums::ServerStatus::FumbblError, message);
    // Java sendStatus(Session[], ..) -> send(sessions, command, true): logged at DEBUG, no
    // commandNr (only the GameState form numbers it).
    let sm = session_manager.lock().unwrap();
    let sessions = sm.get_sessions_for_game_id(game_id);
    send_sessions_logged(debug_log, &sm, &sessions, &status.to_json_value().to_string());
}

/// Java `UtilServerGame.closeGame(GameState)` (:215-224): every session of the game is closed.
pub fn close_game(game_id: i64, communication: &crate::net::server_communication::ServerCommunication) {
    let sessions = communication.session_manager().lock().unwrap().get_sessions_for_game_id(game_id);
    for session in sessions {
        communication.close(session);
    }
}

/// Java `UtilServerGame.handleInvalidTeam(teamId, gameState, server, throwable)` (:227-233): an
/// ERROR line, the error itself, a FUMBBL_ERROR status to every session of the game, then
/// `closeGame`.
pub fn handle_invalid_team(
    team_id: &str,
    game_id: i64,
    error: Option<&str>,
    debug_log: Option<&crate::debug_log::DebugLog>,
    communication: &crate::net::server_communication::ServerCommunication,
) {
    handle_invalid_team_in(team_id, game_id, error, debug_log, communication, None);
}

/// As `handle_invalid_team`, with the game cache: the status then goes out as Java's
/// `sendStatus(gameState, ..)` (`send_game_status`).
pub fn handle_invalid_team_in(
    team_id: &str,
    game_id: i64,
    error: Option<&str>,
    debug_log: Option<&crate::debug_log::DebugLog>,
    communication: &crate::net::server_communication::ServerCommunication,
    game_cache: Option<&Mutex<crate::game_cache::GameCache>>,
) {
    if let Some(log) = debug_log {
        log.log(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, game_id,
            &format!("Error loading Team {team_id}."));
        if let Some(error) = error {
            log.log_error(game_id, &error);
        }
    }
    let status = ffb_protocol::commands::server_command_status::ServerCommandStatus::new(
        ffb_model::enums::ServerStatus::FumbblError, format!("Unable to load Team with id {team_id}."));
    send_game_status(game_cache, game_id, status, &communication.session_manager());
    close_game(game_id, communication);
}

/// Java `ServerCommunication.sendStatus(GameState, status, message)` (:445-449): the status with
/// the game's next commandNr to every session of the game (`sendAllSessions(.., true)`: logged
/// under the game id as ALL_CLIENTS, into the GameLog). Without the game's state (no cache, or
/// the game is gone) it still goes to the game's sessions.
pub fn send_game_status(
    game_cache: Option<&Mutex<crate::game_cache::GameCache>>,
    game_id: i64,
    mut status: ffb_protocol::commands::server_command_status::ServerCommandStatus,
    session_manager: &Mutex<SessionManager>,
) {
    if let Some(cache) = game_cache {
        let mut gc = cache.lock().unwrap();
        if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
            status.command_nr = gs.generate_command_nr() as i32;
            let text = status.to_json_value().to_string();
            log_server_command(gs, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
            session_manager.lock().unwrap().send_all(game_id, &text);
            log_sent(gs, &text);
            return;
        }
    }
    let text = status.to_json_value().to_string();
    let sm = session_manager.lock().unwrap();
    for session in sm.get_sessions_for_game_id(game_id) {
        sm.send_to(session, &text);
    }
}

/// Java StepEndGame :50-65 runs once, when the game first finishes: the finished game state
/// for the DB, and (not testing) the replay backup. The engine sets `finished` and the status;
/// the server takes the rest here, once per game, under the cache lock.
pub fn take_end_game_tail(game_state: &mut GameState) -> Option<EndGameTail> {
    if game_state.end_game_handled || !game_state.is_finished() {
        return None;
    }
    game_state.end_game_handled = true;
    let game = game_state.get_game()?.clone();
    Some(EndGameTail {
        game_id: game_state.get_id(),
        testing: game.testing,
        game_state_json: game_state.to_json_value(),
        game,
    })
}

/// The tail itself, after the cache lock is released: `gameCache.queueDbUpdate(gameState,
/// true)`, then for a game that is not a test game Java :59-64 adds to the server's request
/// processor FumbblRequestUploadResults (FUMBBL mode) or ServerRequestSaveReplay (standalone).
pub async fn run_end_game_tail(
    tail: EndGameTail,
    game_cache: &std::sync::Arc<Mutex<crate::game_cache::GameCache>>,
    db: &crate::db::db_connection_manager::DbConnectionManager,
    session_manager: &std::sync::Arc<Mutex<SessionManager>>,
) {
    let _ = crate::game_cache::GameCache::queue_db_update(db, &tail.game, true, tail.game_state_json.clone()).await;
    if tail.testing {
        return;
    }
    let (fumbbl, context) = {
        let cache = game_cache.lock().unwrap();
        (cache.mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl), cache.request_context())
    };
    // Java `server.getRequestProcessor()`; a cache without a server has none.
    let Some(context) = context else { return };
    let runtime = tokio::runtime::Handle::current();
    let request: Box<dyn crate::request::server_request::ServerRequest + Send + Sync> = if fumbbl {
        Box::new(QueuedFumbblRequestUploadResults {
            game_id: tail.game_id, game_cache: std::sync::Arc::clone(game_cache), db: db.clone(),
            session_manager: std::sync::Arc::clone(session_manager), client: context.client.clone(), runtime,
        })
    } else {
        Box::new(crate::request::server_request_save_replay::QueuedServerRequestSaveReplay::new(
            tail.game_id, std::sync::Arc::clone(game_cache), db.clone(), runtime))
    };
    context.request_processor.lock().unwrap().add(request);
}

/// Java `FumbblRequestUploadResults` on the request processor (StepEndGame :61).
pub struct QueuedFumbblRequestUploadResults {
    game_id: i64,
    game_cache: std::sync::Arc<Mutex<crate::game_cache::GameCache>>,
    db: crate::db::db_connection_manager::DbConnectionManager,
    session_manager: std::sync::Arc<Mutex<SessionManager>>,
    client: std::sync::Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    runtime: tokio::runtime::Handle,
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestUploadResults {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestUploadResults"
    }

    /// Java process (:53-96): the exchange, then the outcome; any exception is a
    /// FantasyFootballException, which the processor retries.
    fn process(&self) -> Result<(), String> {
        let (game, properties) = {
            let gc = self.game_cache.lock().unwrap();
            let Some(game) = gc.get_game_state_by_id(self.game_id).and_then(|gs| gs.get_game()).cloned() else {
                return Ok(());
            };
            (game, gc.properties())
        };
        let request = fumbbl_upload_exchange(self.client.as_ref(), &properties, &game)?;
        crate::request::server_request_save_replay::block_on_runtime(&self.runtime, fumbbl_upload_tail(
            &request, self.game_id, &self.game_cache, &self.db, &self.session_manager, &self.runtime));
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

/// Java FumbblRequestUploadResults.process, the exchange (:55-81): the FUMBBL user's challenge
/// response (UtilFumbblRequest :70-78 over `fumbbl.user` / `fumbbl.password`), the result XML
/// (`FumbblResult.toXml(true)`) POSTed to ServerUrlProperty.FUMBBL_RESULT, and the `<result>` /
/// `<description>` of the answer. An I/O failure is the `Err` (Java's FantasyFootballException).
pub fn fumbbl_upload_exchange(
    client: &dyn crate::request::fumbbl::util_fumbbl_request::HttpClient,
    properties: &std::collections::HashMap<String, String>,
    game: &ffb_model::model::game::Game,
) -> Result<crate::request::fumbbl::fumbbl_request_upload_results::FumbblRequestUploadResults, String> {
    use crate::request::fumbbl::util_fumbbl_request::UtilFumbblRequest;
    use crate::util::server_url_property::ServerUrlProperty;
    use ffb_engine::i_server_property::IServerProperty as P;
    let user = properties.get(P::FUMBBL_USER).cloned().unwrap_or_default();
    let password = properties.get(P::FUMBBL_PASSWORD).cloned().unwrap_or_default();
    let challenge_response = UtilFumbblRequest::get_fumbbl_auth_challenge_response_for_fumbbl_user(
        client, &ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(properties), &user, &password)?
        .unwrap_or_default();
    let mut request = crate::request::fumbbl::fumbbl_request_upload_results::FumbblRequestUploadResults::new();
    request.process(client, &ServerUrlProperty::FUMBBL_RESULT.url(properties), &challenge_response, game)?;
    Ok(request)
}

/// Java FumbblRequestUploadResults.process, after the exchange (:83-93): an accepted upload
/// marks the game UPLOADED, queues it for the DB, logs "GAME UPLOADED" and adds
/// ServerRequestSaveReplay and FumbblRequestRemoveGamestate to the processor; either way the
/// clients get ReportFumbblResultUpload in a sync.
async fn fumbbl_upload_tail(
    request: &crate::request::fumbbl::fumbbl_request_upload_results::FumbblRequestUploadResults,
    game_id: i64,
    game_cache: &std::sync::Arc<Mutex<crate::game_cache::GameCache>>,
    db: &crate::db::db_connection_manager::DbConnectionManager,
    session_manager: &std::sync::Arc<Mutex<SessionManager>>,
    runtime: &tokio::runtime::Handle,
) {
    if request.is_upload_successful() {
        let game = {
            let mut cache = game_cache.lock().unwrap();
            cache.get_game_state_by_id_mut(game_id).and_then(|gs| {
                gs.set_status(ffb_model::enums::GameStatus::Uploaded);
                if let Some(log) = &gs.debug_log {
                    log.log(ffb_engine::i_server_log_level::IServerLogLevel::WARN, game_id, "GAME UPLOADED");
                }
                gs.get_game().cloned()
            })
        };
        if let Some(game) = game {
            let _ = crate::game_cache::GameCache::queue_db_update(db, &game, false, None).await;
        }
        // Java :87-88: both onto the processor; they run after this request.
        let (context, properties, debug_log) = {
            let gc = game_cache.lock().unwrap();
            (gc.request_context(), gc.properties(), gc.debug_log())
        };
        if let Some(context) = context {
            let mut processor = context.request_processor.lock().unwrap();
            processor.add(Box::new(crate::request::server_request_save_replay::QueuedServerRequestSaveReplay::new(
                game_id, std::sync::Arc::clone(game_cache), db.clone(), runtime.clone())));
            processor.add(Box::new(crate::request::fumbbl::fumbbl_request_remove_gamestate::QueuedFumbblRequestRemoveGamestate::new(
                game_id, context.client, properties, std::sync::Arc::clone(session_manager), debug_log)));
        }
    }
    // Java :91-93 `UtilServerGame.syncGameModel(gameState, reportList, null, null)` with the
    // upload report.
    {
        let mut cache = game_cache.lock().unwrap();
        if let Some(gs) = cache.get_game_state_by_id_mut(game_id) {
            if let Some(game) = gs.get_game_mut() {
                game.report_list.add(ffb_model::report::report_fumbbl_result_upload::ReportFumbblResultUpload::new(
                    request.is_upload_successful(), request.get_upload_status().to_string()));
            }
            sync_game(gs, session_manager);
        }
    }
}

/// Java `ServerCommunication.sendAllSessions` / `sendHomeSessions` / `sendSpectatorSessions`:
/// `gameState.getGameLog().add(command)` -- the command as the home coach and the spectators got
/// it (never the away coach's transformed copy). The Rust server sends JSON text, so the log
/// gets the command decoded from that text; GameLog keeps the replayable ones, and the replay
/// (`ServerReplayer`) plays them back to a client.
pub fn log_sent(game_state: &GameState, text: &str) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { return };
    let Some(id) = value.get("netCommandId").and_then(|s| s.as_str())
        .and_then(ffb_model::enums::NetCommandId::from_name) else { return };
    // Java decodes nothing here (it logs the object it sent); the decode's factory source is the
    // game, whose edition builds the reports of a model sync.
    let rules = game_state.get_game().map(|g| g.rules);
    match ffb_protocol::commands::any_server_command::AnyServerCommand::from_json_in(rules, id, &value) {
        Some(command) => game_state.game_log.add(command),
        None => log::warn!("game {}: {} sent but not decodable for the game log", game_state.get_id(), id.name()),
    }
}

/// Java `DebugLog.logServerCommand(DEBUG, gameState.getId(), command, flag)` (:165-169), as
/// `ServerCommunication.sendAllSessions` (ALL_CLIENTS, :354-360), `sendHomeAndSpectatorSessions`
/// (HOME_SPECTATORS, :384-392) and `sendAwaySession` (AWAY, :396-403) log the command they send.
pub fn log_server_command(game_state: &GameState, flag: &str, text: &str) {
    if let Some(log) = &game_state.debug_log {
        // Java DebugLog.logServerCommand(int, long, NetCommand, String) :165-169 (level only).
        log.log_server_command(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, game_state.get_id(), text, flag);
    }
}

/// Java `ServerCommunication.send(Session, NetCommand, true)` (:300-305): the per-session
/// `logServerCommand` (DebugLog :179-200), then the send. `game_started` answers
/// `getGame().getStarted() != null` for the session's game; `started_in(&gc)` builds it from a
/// held game cache guard.
pub fn send_session_logged(
    debug_log: Option<&crate::debug_log::DebugLog>,
    session_manager: &SessionManager,
    session_id: crate::model::received_command::SessionId,
    text: &str,
    game_started: impl FnOnce(i64) -> bool,
) {
    if let Some(log) = debug_log {
        log.log_server_command_session(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, text, session_id, session_manager, game_started);
    }
    session_manager.send_to(session_id, text);
}

/// Java `ServerCommunication.send(Session[], NetCommand, true)` (:307-314): one
/// `logServerCommand` over the sessions (DebugLog :171-177, ALL_CLIENTS), then each send.
pub fn send_sessions_logged(
    debug_log: Option<&crate::debug_log::DebugLog>,
    session_manager: &SessionManager,
    sessions: &[crate::model::received_command::SessionId],
    text: &str,
) {
    if let Some(log) = debug_log {
        log.log_server_command_sessions(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, text, sessions, session_manager);
    }
    for &s in sessions {
        session_manager.send_to(s, text);
    }
}

/// `gameState.getGame().getStarted() != null` for a game id, from a held game cache.
pub fn started_in(game_cache: &crate::game_cache::GameCache) -> impl Fn(i64) -> bool + '_ {
    move |game_id| game_cache.get_game_state_by_id(game_id)
        .and_then(|gs| gs.get_game())
        .is_some_and(|g| g.started.is_some())
}

/// Java `sendHomeAndSpectatorSessions` + `sendAwaySession`: both copies logged with their flags.
fn log_home_and_away(game_state: &GameState, home_text: &str, away_text: &str) {
    use crate::debug_log::DebugLog;
    log_server_command(game_state, DebugLog::COMMAND_SERVER_HOME_SPECTATORS, home_text);
    log_server_command(game_state, DebugLog::COMMAND_SERVER_AWAY, away_text);
}

/// Java: `ServerCommunication.sendGameState(GameState)`.
pub fn send_game_state(game_state: &mut GameState, session_manager: &Mutex<SessionManager>) {
    let game = game_state.get_game().cloned();
    send_game(game_state, game, session_manager);
}

/// `send_game_state` of a given game (the live one, or a step's copy -- see `sync_game`).
fn send_game(game_state: &mut GameState, game: Option<Game>, session_manager: &Mutex<SessionManager>) {
    let game_id = game_state.get_id();
    let command = ServerCommandGameState::new(game.clone());
    // §U1.7: the game JSON as the Java server of the game's revision writes it.
    let _loading = game.as_ref()
        .map(|g| ffb_model::model::server_revision::LoadingRevision::set(g.server_revision));
    let home_text = command.to_json_value().to_string();
    let away_text = command.transform().to_json_value().to_string();
    log_home_and_away(game_state, &home_text, &away_text);
    {
        let sm = session_manager.lock().unwrap();
        sm.send_home_and_spectators(game_id, &home_text);
        sm.send_away(game_id, &away_text);
    }
    log_sent(game_state, &home_text);
    game_state.synced = game;
}

/// Java: `ServerCommandModelSync.toJsonValue()` -- netCommandId, commandNr, modelChangeList,
/// reportList, (animation), sound, gameTime, turnTime.
fn model_sync_json(command_nr: i64, changes: &ModelChangeList, reports: &[serde_json::Value], game: &Game, away: bool) -> String {
    let mut o = serde_json::Map::new();
    o.insert("netCommandId".into(), "serverModelSync".into());
    o.insert("commandNr".into(), command_nr.into());
    o.insert("modelChangeList".into(), list_to_json_value(changes));
    // ReportList.toJsonValue: {"reports": [IReport.toJsonValue ...]}.
    o.insert("reportList".into(), serde_json::json!({ "reports": reports }));
    // The step's animation (Java `StepResult.getAnimation()`), only when there is one
    // (ServerCommandModelSync :93-95); the away coach's copy is `Animation.transform()`.
    if let Some(animation) = &game.step_animation {
        let animation = if away { animation.transform() } else { animation.clone() };
        o.insert("animation".into(), animation.to_json_value());
    }
    // The step's sound (Java `StepResult.getSound()`), `SoundId` by name.
    o.insert("sound".into(), game.step_sound.map_or(serde_json::Value::Null, |s| s.get_name().into()));
    o.insert("gameTime".into(), game.game_time.into());
    o.insert("turnTime".into(), game.turn_time.into());
    serde_json::Value::Object(o).to_string()
}

/// Prompts that Java answers without a dialog: the client acts from the turn mode, acting player
/// or the field's move/pushback squares. Every other prompt corresponds to a Java
/// `UtilServerDialog.showDialog`.
pub fn prompt_without_dialog(prompt: &ffb_model::prompts::AgentPrompt) -> bool {
    use ffb_model::prompts::AgentPrompt as P;
    matches!(
        prompt,
        P::ActivatePlayer { .. }
            | P::Move { .. }
            | P::TeamSetup { .. }
            | P::KickBall
            | P::Pushback { .. }
            | P::BlockTarget { .. }
            | P::ReBlockTarget { .. }
            | P::ThrowTeamMateTarget { .. }
            | P::PuntTarget { .. }
            | P::SwoopTarget { .. }
            | P::HitAndRun { .. }
            | P::FuriousOutburstSquare { .. }
            | P::PlaceCarriedPlayer { .. }
            | P::RaidingParty { .. }
            | P::BlastinTarget { .. }
            | P::TricksterMove { .. }
            | P::PlaceBallSquare { .. }
            | P::KickoffEventPlacement { .. }
            | P::BombRethrow { .. }
            | P::MultiBlockTargets { .. }
            | P::BlitzBlockSkill { .. }
            | P::BlockKind { .. }
            | P::StartGame
    )
}

/// The engine's reports added since the last sync, as Java JSON (the same `to_json` the report
/// parity compares with Java's stream; a report without a Java form is not sent -- the client's
/// ReportFactory could not decode it). Every writer the parity suites reach decodes in the Java
/// client (`ReportWireCheck`, BACKLOG §P); `FFB_SERVER_REPORTS=0` turns the game log off.
fn new_reports(game_state: &mut GameState, upto: Option<usize>) -> Vec<serde_json::Value> {
    if std::env::var_os("FFB_SERVER_REPORTS").is_some_and(|v| v == "0") {
        return Vec::new();
    }
    // The live engine game: a cloned `Game` carries an EMPTY report list (`ReportList::clone`).
    let (out, total, start) = match game_state.get_game() {
        Some(live) => {
            let reports = live.report_list.get_reports();
            let end = upto.unwrap_or(reports.len()).min(reports.len());
            let start = game_state.reports_sent.min(end);
            let out: Vec<serde_json::Value> =
                reports[start..end].iter().filter_map(|r| r.to_json()).map(client_form).collect();
            (out, end, start)
        }
        None => return Vec::new(),
    };
    if total > start {
        log::debug!("game {}: {} reports -> {} sent", game_state.get_id(), total - start, out.len());
    }
    game_state.reports_sent = total;
    out
}

/// The report as the client receives it. A `null` report field goes out as an absent key: for
/// every Java `IJsonOption.getFrom` an absent key reads as Java null, while a JSON null is
/// rejected by several (`JsonBooleanOption` -> `asBoolean`, `UtilJson.toJsonObject`), so dropping
/// it never changes what a client decodes and keeps a writer that is not yet checked against
/// `ReportWireCheck` from dropping a whole sync.
fn client_form(v: serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(o) => {
            serde_json::Value::Object(o.into_iter().filter(|(_, v)| !v.is_null()).collect())
        }
        other => other,
    }
}

/// Java `ReportList.transform(source)` -> `IReport.transform(source)` for the away coach, on the
/// Java wire form of each report. Every non-identity Java `transform` (survey of
/// `ffb-common/.../report/**`): coordinates `FieldCoordinate.transform`, directions
/// `Direction.transform` (singly or `DirectionFactory.transform(Direction[])`), and the reports
/// whose constructor is called with the home and away values exchanged.
fn transform_report(mut v: serde_json::Value) -> serde_json::Value {
    use ffb_model::enums::Direction;
    use ffb_model::types::FieldCoordinate;
    use serde_json::Value;
    let Some(o) = v.as_object_mut() else { return v };
    let id = o.get("reportId").and_then(Value::as_str).unwrap_or("").to_string();
    let coordinate = |x: &mut Value| {
        if let Some([cx, cy]) = x.as_array().map(Vec::as_slice) {
            if let (Some(cx), Some(cy)) = (cx.as_i64(), cy.as_i64()) {
                let t = FieldCoordinate::new(cx as i32, cy as i32).transform();
                *x = serde_json::json!([t.x, t.y]);
            }
        }
    };
    let direction = |x: &mut Value| {
        if let Some(d) = x.as_str().and_then(Direction::from_name) {
            *x = Value::String(d.transform().name().to_string());
        }
    };
    let (coordinates, directions): (&[&str], &[&str]) = match id.as_str() {
        // ReportKickoffScatter / ReportPassDeviate
        "kickoffScatter" | "passDeviate" => (&["ballCoordinateEnd"], &["scatterDirection"]),
        // ReportScatterPlayer, bb2016/2020/2025 ReportSwoopPlayer (direction or directionArray)
        "scatterPlayer" | "swoopPlayer" => (&["startCoordinate", "endCoordinate"], &["directionArray", "scatterDirection", "direction"]),
        "scatterBall" => (&[], &["directionArray"]),
        // ReportThrowIn, ReportPuntDirection, ReportSwoopDirection, ReportHitAndRun,
        // ReportPlaceBallDirection, ReportRaidingParty
        "throwIn" | "puntDirection" | "swoopDirection" | "hitAndRun" | "placeBallDirection" | "raidingParty" => (&[], &["direction"]),
        _ => (&[], &[]),
    };
    for k in coordinates {
        if let Some(x) = o.get_mut(*k) {
            coordinate(x);
        }
    }
    for k in directions {
        match o.get_mut(*k) {
            Some(Value::Array(a)) => a.iter_mut().for_each(direction),
            Some(x) => direction(x),
            None => {}
        }
    }
    // The reports whose transform swaps the home and away values (bb2016 FanFactorRollPostMatch,
    // KickoffExtraReRoll, KickoffPitchInvasion, KickoffThrowARock, PenaltyShootout, Spectators,
    // WinningsRoll; bb2020/bb2025 CheeringFans; KickoffOfficiousRef, KickoffDodgySnack;
    // mixed DedicatedFans, KickoffExtraReRoll, KickoffPitchInvasion, PenaltyShootout, Winnings;
    // MostValuablePlayers): every `<x>Home` key exchanges its value with `<x>Away`.
    const SWAPS: &[&str] = &[
        "fanFactorRollPostMatch", "kickoffExtraReRoll", "kickoffPitchInvasion", "kickoffThrowARock",
        "penaltyShootout", "spectators", "winningsRoll", "cheeringFans", "kickoffOfficiousRef",
        "kickoffDodgySnack", "dedicatedFans", "winnings", "mostValuablePlayers",
    ];
    if SWAPS.contains(&id.as_str()) {
        // `<x>Home` / `<x>Away`, and the bb2016 kick-off re-roll's `homeGainsReRoll` /
        // `awayGainsReRoll` (`homeTeam` is the penalty winner flag, negated below, not swapped).
        let homes: Vec<(String, String)> = o
            .keys()
            .filter_map(|k| {
                if let Some(p) = k.strip_suffix("Home") {
                    Some((k.clone(), format!("{p}Away")))
                } else if let Some(r) = k.strip_prefix("home").filter(|r| *r != "Team" && r.starts_with(char::is_uppercase)) {
                    Some((k.clone(), format!("away{r}")))
                } else {
                    None
                }
            })
            .collect();
        for (home, away) in homes {
            let h = o.remove(&home);
            let a = o.remove(&away);
            if let Some(a) = a {
                o.insert(home.clone(), a);
            }
            if let Some(h) = h {
                o.insert(away, h);
            }
        }
    }
    // mixed ReportPenaltyShootout: `homeTeamWonPenalty == null ? null : !homeTeamWonPenalty`.
    // mixed ReportPrayerAmount: `new ReportPrayerAmount(tvAway, tvHome, amount, !homeTeam)`.
    if id == "penaltyShootout" || id == "prayerAmount" {
        if let Some(Value::Bool(b)) = o.get_mut("homeTeam") {
            *b = !*b;
        }
    }
    if id == "prayerAmount" {
        let tv = o.remove("teamValue");
        let otv = o.remove("opponentTeamValue");
        if let Some(x) = otv {
            o.insert("teamValue".into(), x);
        }
        if let Some(x) = tv {
            o.insert("opponentTeamValue".into(), x);
        }
    }
    v
}

/// A sync that only carries reports (after a whole-game send, which has none).
fn send_reports(game_state: &mut GameState, upto: Option<usize>, game: &Game, session_manager: &Mutex<SessionManager>) {
    let reports = new_reports(game_state, upto);
    // Java syncGameModel: model changes, reports, an animation OR a sound.
    if reports.is_empty() && game.step_sound.is_none() && game.step_animation.is_none() {
        return;
    }
    let away_reports: Vec<serde_json::Value> = reports.iter().cloned().map(transform_report).collect();
    let command_nr = game_state.generate_command_nr();
    let empty = ModelChangeList::default();
    let home_text = model_sync_json(command_nr, &empty, &reports, game, false);
    let away_text = model_sync_json(command_nr, &empty, &away_reports, game, true);
    log_home_and_away(game_state, &home_text, &away_text);
    {
        let sm = session_manager.lock().unwrap();
        sm.send_home_and_spectators(game_state.get_id(), &home_text);
        sm.send_away(game_state.get_id(), &away_text);
    }
    log_sent(game_state, &home_text);
}

/// After an engine command: send the model changes since the last sync, or the whole game when
/// they cannot be expressed (logged -- that log is the P3 worklist).
pub fn sync_game(game_state: &mut GameState, session_manager: &Mutex<SessionManager>) {
    // Java UtilServerGame.syncGameModel:59 `UtilServerTimer.syncTime(gameState, now)` first.
    if let Some(game) = game_state.get_game_mut() {
        ffb_engine::util::util_server_timer::UtilServerTimer::sync_time(
            game, ffb_engine::util::util_server_timer::now_millis());
    }
    if let (Some(prompt), Some(game)) = (
        game_state.driver.as_ref().and_then(|d| d.current_prompt()),
        game_state.get_game(),
    ) {
        if game.dialog_parameter.is_none() && !prompt_without_dialog(prompt) {
            log::warn!(
                "game {}: engine waits for {:?} but no Java dialog is set (P2 worklist)",
                game_state.get_id(),
                format!("{prompt:?}").chars().take(60).collect::<String>()
            );
        }
    }
    // Java syncs after every step: first the copies of the game after each step that reported
    // (`DriverGameState::begin_report_snapshots`), each with the reports up to that step, then
    // the game as the command left it.
    // Java GameState.startNextStep's `debugLog.logCurrentStep(DEBUG, this)` per started step
    // (DebugLog :276-281), collected by the driver while the command ran.
    let step_lines = game_state.driver.as_mut().map(|d| d.take_step_log()).unwrap_or_default();
    if let Some(log) = game_state.debug_log.clone() {
        let game_id = game_state.get_id();
        for (level, line) in step_lines {
            log.log(level, game_id, &line);
        }
    }
    let snapshots = game_state.driver.as_mut().map(|d| d.take_report_snapshots()).unwrap_or_default();
    for (game, reports) in snapshots {
        sync_to(game_state, game, Some(reports), session_manager);
    }
    if let Some(after) = game_state.get_game().cloned() {
        sync_to(game_state, after, None, session_manager);
    }
    // The step the engine waits in has had its sound and animation sent with this last sync.
    if let Some(game) = game_state.get_game_mut() {
        game.step_sound = None;
        game.step_animation = None;
        game.server_sounds.clear();
    }
    game_state.server_sounds_sent = 0;
}

/// Java `UtilServerInjury.sendRaisedPlayer` -> `ServerCommunication.sendAddPlayer`: a player that
/// joins a team mid-game (Raise Dead) is not a model change but its own `serverAddPlayer`, sent
/// as is to every session. `before` (the clients' game) gets what the client's
/// `ClientCommandHandlerAddPlayer` does with it -- `team.addPlayer`, `setPlayerState`,
/// `UtilBox.putPlayerIntoBox`, the send-to-box fields of its player result -- so the model sync
/// that follows only carries the rest.
fn send_added_players(game_state: &mut GameState, before: &mut Game, after: &Game, session_manager: &Mutex<SessionManager>) {
    let added = |home: bool| -> Vec<ffb_model::model::player::Player> {
        let (b, a) = if home { (&before.team_home, &after.team_home) } else { (&before.team_away, &after.team_away) };
        a.players.iter().filter(|p| !b.has_player(&p.id)).cloned().collect()
    };
    let (home_added, away_added) = (added(true), added(false));
    if home_added.is_empty() && away_added.is_empty() {
        return;
    }
    let Ok(after_json) = after.to_json_value() else { return };
    for (home, players) in [(true, home_added), (false, away_added)] {
        for player in players {
            send_one_added_player(game_state, before, after, &after_json, home, player, session_manager);
        }
    }
}

/// Java `ServerCommunication.sendRemovePlayer(gameState, playerId)`: a player that left a team
/// (bb2025 `StepBuyInducements.addStarPlayers`: a star the other team hires too, unless both may
/// field it) goes to every session as `serverRemovePlayer`. `before` (the clients' game) gets what
/// `ClientCommandHandlerRemovePlayer` does with it: off the field model, off its team, its player
/// result removed.
fn send_removed_players(game_state: &mut GameState, before: &mut Game, after: &Game, session_manager: &Mutex<SessionManager>) {
    for home in [true, false] {
        let (b, a) = if home { (&before.team_home, &after.team_home) } else { (&before.team_away, &after.team_away) };
        let removed: Vec<String> = b.players.iter().filter(|p| !a.has_player(&p.id)).map(|p| p.id.clone()).collect();
        for player_id in removed {
            let mut o = serde_json::Map::new();
            o.insert("netCommandId".into(), "serverRemovePlayer".into());
            o.insert("commandNr".into(), game_state.generate_command_nr().into());
            o.insert("playerId".into(), player_id.clone().into());
            let text = client_form(serde_json::Value::Object(o)).to_string();
            // Java sendRemovePlayer :580-584: sendAllSessions(gameState, command, true)
            log_server_command(game_state, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
            {
                let sm = session_manager.lock().unwrap();
                sm.send_home_and_spectators(game_state.get_id(), &text);
                sm.send_away(game_state.get_id(), &text);
            }
            log_sent(game_state, &text);
            before.field_model.remove_player(&player_id);
            let team = if home { &mut before.team_home } else { &mut before.team_away };
            team.players.retain(|p| p.id != player_id);
            before.game_result.team_result_mut(home).player_results.remove(&player_id);
        }
    }
}

/// Java `ServerCommunication.sendAddPlayer(gameState, teamId, player, playerState, playerResult)`
/// for a player of the current game (the talk commands `/stat` and `/skill` send the changed
/// player this way); the clients' copy (`synced`) gets what their handler does with it.
pub fn send_add_player(game_state: &mut GameState, home: bool, player_id: &str, session_manager: &Mutex<SessionManager>) {
    let Some(after) = game_state.get_game().cloned() else { return };
    let team = if home { &after.team_home } else { &after.team_away };
    let Some(player) = team.player(player_id).cloned() else { return };
    let Ok(after_json) = after.to_json_value() else { return };
    let mut before = game_state.synced.take();
    match before.as_mut() {
        Some(before) => send_one_added_player(game_state, before, &after, &after_json, home, player, session_manager),
        None => send_one_added_player(game_state, &mut after.clone(), &after, &after_json, home, player, session_manager),
    }
    game_state.synced = before;
}

fn send_one_added_player(
    game_state: &mut GameState,
    before: &mut Game,
    after: &Game,
    after_json: &serde_json::Value,
    home: bool,
    player: ffb_model::model::player::Player,
    session_manager: &Mutex<SessionManager>,
) {
    let team_key = if home { "teamHome" } else { "teamAway" };
    let team_id = if home { after.team_home.id.clone() } else { after.team_away.id.clone() };
    let player_json = after_json[team_key]["playerArray"].as_array()
        .and_then(|ps| ps.iter().find(|p| p["playerId"].as_str() == Some(player.id.as_str())))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let state = after.field_model.player_state(&player.id).unwrap_or_default();
    let result = after.game_result.team_result(home).player_result(&player.id).cloned().unwrap_or_default();
    let result_json = after_json["gameResult"][if home { "teamResultHome" } else { "teamResultAway" }]["playerResults"]
        .as_array()
        .and_then(|rs| rs.iter().find(|r| r["playerId"].as_str() == Some(player.id.as_str())))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let mut o = serde_json::Map::new();
    o.insert("netCommandId".into(), "serverAddPlayer".into());
    o.insert("commandNr".into(), game_state.generate_command_nr().into());
    o.insert("teamId".into(), team_id.into());
    o.insert("player".into(), player_json);
    o.insert("playerState".into(), (state.0 as i64).into());
    for k in ["sendToBoxReason", "sendToBoxTurn", "sendToBoxHalf"] {
        o.insert(k.into(), result_json.get(k).cloned().unwrap_or(serde_json::Value::Null));
    }
    let text = client_form(serde_json::Value::Object(o)).to_string();
    // Java sendAddPlayer :571-578: sendAllSessions(gameState, command, true)
    log_server_command(game_state, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
    {
        let sm = session_manager.lock().unwrap();
        sm.send_home_and_spectators(game_state.get_id(), &text);
        sm.send_away(game_state.get_id(), &text);
    }
    log_sent(game_state, &text);
    client_add_player(before, home, player, state, &result);
    // Java sendAddPlayer :577: `gameState.updatePlayerMarkings()`.
    if let Some(game) = game_state.get_game_mut() {
        game.player_markings_update_pending = true;
    }
}

/// Java `ClientCommandHandlerAddPlayer.handleNetCommand` on the clients' game: a new player is
/// added, an existing one takes the sent player's values (`oldPlayer.init(...)`).
fn client_add_player(
    game: &mut Game,
    home: bool,
    player: ffb_model::model::player::Player,
    state: ffb_model::enums::PlayerState,
    result: &ffb_model::model::game_result::PlayerResult,
) {
    let id = player.id.clone();
    let team = if home { &mut game.team_home } else { &mut game.team_away };
    match team.player_mut(&id) {
        Some(old) => *old = player,
        None => team.players.push(player),
    }
    game.field_model.set_player_state(&id, state);
    ffb_model::util::util_box::UtilBox::put_player_into_box(game, &id);
    let pr = game.game_result.team_result_mut(home).player_result_mut(&id);
    pr.send_to_box_reason = result.send_to_box_reason;
    pr.send_to_box_turn = result.send_to_box_turn;
    pr.send_to_box_half = result.send_to_box_half;
}

/// Java `ServerCommunication.sendZapPlayer` / `sendUnzapPlayer` (:601-610), sent by
/// StepSpecialEffect (Zap!) and StepEndTurn (the unzap) during the step, before its model sync:
/// `serverZapPlayer` / `serverUnzapPlayer` (team id, player id) to every session
/// (`sendAllSessions(.., true)`: logged, into the GameLog). The client's handler makes the player a
/// ZappedPlayer or the roster player again, so the clients' copy (`before`) takes the engine's
/// player as it now is.
fn send_zap_changes(game_state: &mut GameState, before: &mut Game, after: &Game, session_manager: &Mutex<SessionManager>) {
    for home in [true, false] {
        let after_team = if home { &after.team_home } else { &after.team_away };
        for player in &after_team.players {
            let before_team = if home { &mut before.team_home } else { &mut before.team_away };
            let Some(old) = before_team.player_mut(&player.id) else { continue };
            if old.zapped == player.zapped {
                continue;
            }
            *old = player.clone();
            // The client's handler puts the ZappedPlayer into (or takes it out of) the team
            // (ClientCommandHandlerZapPlayer / UnzapPlayer: `team.addPlayer`); Rust keeps the
            // ZappedPlayer beside the team (`Game::zapped_players`, what the team JSON writes as
            // `playerKind: zappedPlayer`), so the clients' copy takes that entry too. Without it
            // every zap and unzap read as a playerArray change no model change covers, and the
            // whole game was sent (FUMBBL bb2020 1875186, 1875006).
            before.zapped_players.retain(|z| z.original_player.id != player.id);
            if let Some(z) = after.zapped_players.iter().find(|z| z.original_player.id == player.id) {
                before.zapped_players.push(z.clone());
            }
            let text = if player.zapped {
                ffb_protocol::commands::server_command_zap_player::ServerCommandZapPlayer::new(
                    after_team.id.clone(), player.id.clone()).to_json_value().to_string()
            } else {
                ffb_protocol::commands::server_command_unzap_player::ServerCommandUnzapPlayer::new(
                    after_team.id.clone(), player.id.clone()).to_json_value().to_string()
            };
            log_server_command(game_state, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
            {
                let sm = session_manager.lock().unwrap();
                sm.send_home_and_spectators(game_state.get_id(), &text);
                sm.send_away(game_state.get_id(), &text);
            }
            log_sent(game_state, &text);
        }
    }
}

/// One `serverModelSync` from the game the clients hold to `after`, with the engine's reports up
/// to `upto` (all of them when `None`).
fn sync_to(game_state: &mut GameState, after: Game, upto: Option<usize>, session_manager: &Mutex<SessionManager>) {
    // Java `sendSound(gameState, sound)` from inside the step (bb2025 StepEndTurn :389): a
    // `serverSound` with its own commandNr to every session (:586-590), before the step's sync.
    // The step copies carry the sounds so far; those not yet sent go now.
    let pending: Vec<ffb_model::model::SoundId> =
        after.server_sounds.iter().skip(game_state.server_sounds_sent).copied().collect();
    game_state.server_sounds_sent = after.server_sounds.len();
    for sound in pending {
        let mut command = ffb_protocol::commands::server_command_sound::ServerCommandSound::new(sound);
        command.command_nr = game_state.generate_command_nr() as i32;
        let text = command.to_json_value().to_string();
        log_server_command(game_state, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
        session_manager.lock().unwrap().send_all(game_state.get_id(), &text);
        log_sent(game_state, &text);
    }
    let Some(mut before) = game_state.synced.clone() else {
        send_game(game_state, Some(after), session_manager);
        return;
    };
    // Java StepBuyInducements.addStarPlayers sends the removals before the additions.
    send_removed_players(game_state, &mut before, &after, session_manager);
    send_added_players(game_state, &mut before, &after, session_manager);
    send_zap_changes(game_state, &mut before, &after, session_manager);
    // §U1.7: the diff reads both games' JSON as of the game's revision too, like the self-check
    // below: a key upstream added (turnDataX.cheeringFansBlockAssist) is diffed, not dropped.
    let list = match {
        let _loading = ffb_model::model::server_revision::LoadingRevision::set(before.server_revision);
        diff(&before, &after)
    } {
        Ok(list) => list,
        Err(paths) => {
            log::warn!("game {}: no model change for {:?} -- sending the whole game", game_state.get_id(), paths);
            send_game(game_state, Some(after.clone()), session_manager);
            send_reports(game_state, upto, &after, session_manager);
            return;
        }
    };
    log::debug!("game {}: diff -> {} changes", game_state.get_id(), list.len());
    if list.is_empty() {
        send_reports(game_state, upto, &after, session_manager);
        return;
    }
    // The list is read back as of the game's revision: a value upstream added after 3.2.0 (a
    // bb2025 "Broken Shoulder (-ST)") is known from its switch on.
    let checked = {
        let _loading = ffb_model::model::server_revision::LoadingRevision::set(before.server_revision);
        self_check(&before, &after, &list)
            .and_then(|_| transform_list(&before, &list).map(|away| (list, away)))
    };
    let (home, away) = match checked {
        Ok(lists) => lists,
        Err(e) => {
            log::warn!("game {}: model change self-check failed ({e}) -- sending the whole game", game_state.get_id());
            send_game(game_state, Some(after.clone()), session_manager);
            send_reports(game_state, upto, &after, session_manager);
            return;
        }
    };
    let reports = new_reports(game_state, upto);
    // Java: the away coach gets `syncCommand.transform(rules)` -- its ReportList transformed too.
    let away_reports: Vec<serde_json::Value> = reports.iter().cloned().map(transform_report).collect();
    let command_nr = game_state.generate_command_nr();
    let game_id = game_state.get_id();
    let home_text = model_sync_json(command_nr, &home, &reports, &after, false);
    let away_text = model_sync_json(command_nr, &away, &away_reports, &after, true);
    // Java sendModelSync :592-599: sendHomeAndSpectatorSessions + sendAwaySession(transform)
    log_home_and_away(game_state, &home_text, &away_text);
    {
        let sm = session_manager.lock().unwrap();
        sm.send_home_and_spectators(game_id, &home_text);
        sm.send_away(game_id, &away_text);
    }
    log_sent(game_state, &home_text);
    game_state.synced = Some(after);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Java StepInitBlocking (bb2025 :186-243) waits for a re-block with no dialog shown: the
    /// client picks the target from the dice decorations or deselects.
    #[test]
    fn a_re_block_target_wait_has_no_java_dialog() {
        let p = ffb_model::prompts::AgentPrompt::ReBlockTarget { attacker_id: "a".into() };
        assert!(prompt_without_dialog(&p));
    }

    /// Java StepEndGame :50-65: the server tail runs once, when the game first finishes, and
    /// carries the game's test flag (a test game is not backed up).
    #[tokio::test]
    async fn the_end_game_tail_is_taken_once_when_the_game_finishes() {
        let mut gs = GameState::new(5);
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        assert!(take_end_game_tail(&mut gs).is_none(), "not finished yet");
        gs.get_game_mut().unwrap().testing = true;
        gs.set_status(ffb_model::enums::GameStatus::Finished);
        let tail = take_end_game_tail(&mut gs).expect("first finish");
        assert!(tail.testing && tail.game_id == 5 && tail.game_state_json.is_some());
        assert!(take_end_game_tail(&mut gs).is_none(), "only once");
        // A finished game read back from its JSON (DB, backup) has had its end already.
        let mut loaded = GameState::new(5);
        loaded.init_from(&gs.to_json_value().unwrap().to_string()).unwrap();
        assert!(take_end_game_tail(&mut loaded).is_none(), "loaded after its end");
        // A test game: the DB update only (no DB here), no backup.
        let cache = std::sync::Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        run_end_game_tail(tail, &cache, &crate::db::db_connection_manager::DbConnectionManager::new(),
            &std::sync::Arc::new(Mutex::new(SessionManager::new()))).await;
    }

    /// Java ServerCommandModelSync :93-95 writes the step's animation only when there is one, and
    /// UtilServerGame.syncGameModel sends the away coach `animation.transform()`.
    #[test]
    fn the_model_sync_writes_the_animation_mirrored_for_away() {
        use ffb_model::model::animation::Animation;
        use ffb_model::model::animation_type::AnimationType;
        use ffb_model::types::FieldCoordinate;
        let mut game = Game::new(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() }, ffb_model::enums::Rules::Bb2025);
        let changes = ModelChangeList::default();
        let none: serde_json::Value = serde_json::from_str(&model_sync_json(1, &changes, &[], &game, false)).unwrap();
        assert!(none.get("animation").is_none(), "no animation key without one");
        let kick = Animation::between(AnimationType::KICK, Some(FieldCoordinate::new(2, 8)), Some(FieldCoordinate::new(18, 6)));
        game.step_animation = Some(kick.clone());
        let home: serde_json::Value = serde_json::from_str(&model_sync_json(1, &changes, &[], &game, false)).unwrap();
        let away: serde_json::Value = serde_json::from_str(&model_sync_json(1, &changes, &[], &game, true)).unwrap();
        assert_eq!(home["animation"], kick.to_json_value());
        assert_eq!(away["animation"], kick.transform().to_json_value());
        assert_eq!(home["animation"]["animationType"], json!("kick"));
    }

    /// StepInitStartGame's FumbblRequestCreateGamestate ask (Java :98) is taken once.
    #[test]
    fn the_fumbbl_create_request_is_taken_once() {
        let mut gs = GameState::new(4);
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        assert_eq!(take_fumbbl_create(&mut gs), None);
        gs.get_game_mut().unwrap().fumbbl_create_pending = true;
        assert_eq!(take_fumbbl_create(&mut gs), Some(4));
        assert_eq!(take_fumbbl_create(&mut gs), None);
    }

    /// R5.6d. Java FumbblRequestUpdateGamestate (:31-46): the flag StepEndTurn raised is taken
    /// once with the half, the playing team's turn and the score; a `<result>ok` answer is fine,
    /// anything else is a FUMBBL error with the answer's description (UtilFumbblRequest :121-134).
    /// A step's `gameCache.queueDbUpdate(gameState, true)` (StepInitSelecting.start, StepSpectators)
    /// is taken once after the command; then the game's DB transaction goes to the DbUpdater.
    #[test]
    fn a_step_s_db_update_is_taken_once_and_queued() {
        let mut gs = GameState::new(4);
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        gs.get_game_mut().unwrap().db_update_pending = true;
        assert!(take_db_update(&mut gs));
        assert!(!take_db_update(&mut gs), "taken once");
        // With a database configured the update is one transaction on the updater.
        let mut db = crate::db::db_connection_manager::DbConnectionManager::new();
        db.set_db_url("jdbc:mysql://127.0.0.1:3307/ffblive".into());
        db.init_pool().unwrap();
        let updater = std::sync::Arc::new(crate::db_updater::DbUpdater::new());
        db.db_updater = Some(updater.clone());
        crate::game_cache::GameCache::queue_db_update_now(&db, gs.get_game().unwrap(), true, gs.to_json_value());
        assert_eq!(updater.queue_size(), 1);
    }

    #[test]
    fn the_fumbbl_gamestate_update_is_taken_once_and_reads_the_answer() {
        use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;
        let mut gs = GameState::new(9);
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        gs.get_game_mut().unwrap().fumbbl_update_pending = false;
        assert_eq!(take_fumbbl_update(&mut gs), None, "nothing asked");
        {
            let game = gs.get_game_mut().unwrap();
            game.fumbbl_update_pending = true;
            game.half = 2;
            game.home_playing = false;
            game.turn_data_away.turn_nr = 5;
            game.game_result.home.score = 1;
            game.game_result.away.score = 2;
        }
        let update = take_fumbbl_update(&mut gs).expect("asked");
        assert_eq!(update, FumbblUpdate { game_id: 9, half: 2, turn_nr: 5, home_score: 1, away_score: 2 });
        assert_eq!(take_fumbbl_update(&mut gs), None, "taken once");
        // The request on the processor (:31-46): an ok answer sends nothing; any other is
        // reportFumbblError (:121-134), the status message its description; an I/O failure throws
        // (the processor retries it).
        use crate::request::server_request::ServerRequest;
        use std::sync::Arc;
        let mut gc = crate::game_cache::GameCache::new();
        gc.set_properties(Arc::new(std::collections::HashMap::from([
            ("fumbbl.gamestate.update".to_string(), "/update/$1/$2/$3/$4/$5/$6/$7".to_string())])));
        gc.add_game(gs);
        let gc = Arc::new(Mutex::new(gc));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 9, "c".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], tx);
        let run = |answer: Result<String, String>| {
            let client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync> =
                Arc::new(MockHttpClient { response: answer });
            crate::request::fumbbl::fumbbl_request_update_gamestate::QueuedFumbblRequestUpdateGamestate::new(
                9, Arc::clone(&gc), client, Arc::clone(&sm)).process()
        };
        assert!(run(Ok("<gamestate><result>ok</result></gamestate>".into())).is_ok());
        assert!(rx.try_recv().is_err(), "ok: nothing sent");
        assert!(run(Ok("<gamestate><result>error</result><description>no such game</description></gamestate>".into())).is_ok());
        let status: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(status["message"], "no such game");
        assert!(run(Err("connection refused".into())).is_err(), "an I/O failure is retried");
    }

    /// R5.6d. Java FumbblRequestUploadResults.process (:55-81): the challenge is fetched for the
    /// FUMBBL user, the result XML is POSTed to fumbbl.result, and `<result>success</result>` /
    /// `<description>` decide the outcome.
    #[test]
    fn the_fumbbl_upload_posts_the_result_and_reads_the_answer() {
        use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;
        let mut props = std::collections::HashMap::new();
        props.insert("fumbbl.user".to_string(), "server".to_string());
        props.insert("fumbbl.result".to_string(), "/result".to_string());
        let game = ffb_model::model::game::Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025);
        let ok = MockHttpClient { response: Ok("<response><result>success</result><description>uploaded</description></response>".into()) };
        let request = fumbbl_upload_exchange(&ok, &props, &game).unwrap();
        assert!(request.is_upload_successful());
        assert_eq!(request.get_upload_status(), "uploaded");
        // Java :95-97: any exception is a FantasyFootballException -- the processor retries it.
        let down = MockHttpClient { response: Err("connection refused".into()) };
        assert!(fumbbl_upload_exchange(&down, &props, &game).is_err(), "a failed POST is retried");
    }

    /// Java StepEndGame :59-64: a non-test game's end adds ServerRequestSaveReplay (standalone)
    /// to the request processor; a test game adds nothing.
    #[tokio::test]
    async fn the_end_game_tail_queues_the_save_replay_on_the_processor() {
        use std::sync::Arc;
        let make_tail = |testing: bool| {
            let mut gs = GameState::new(6);
            gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
                ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
                ffb_model::enums::Rules::Bb2025, 3);
            gs.get_game_mut().unwrap().testing = testing;
            gs.set_status(ffb_model::enums::GameStatus::Finished);
            take_end_game_tail(&mut gs).unwrap()
        };
        let cache = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let processor = Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new()));
        let (dispatch_tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        cache.lock().unwrap().set_request_context(crate::game_cache::RequestContext {
            request_processor: Arc::clone(&processor),
            client: Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok(String::new()) }),
            dispatch_tx,
            game_cache: Arc::downgrade(&cache),
        });
        let db = crate::db::db_connection_manager::DbConnectionManager::new();
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        run_end_game_tail(make_tail(true), &cache, &db, &sm).await;
        assert_eq!(processor.lock().unwrap().added_count(), 0, "a test game is not backed up");
        run_end_game_tail(make_tail(false), &cache, &db, &sm).await;
        assert_eq!(processor.lock().unwrap().added_count(), 1);
    }

    #[test]
    fn away_reports_mirror_coordinates_and_directions() {
        let r = transform_report(json!({"reportId": "kickoffScatter", "ballCoordinateEnd": [4, 9],
            "scatterDirection": "Southwest", "rollScatterDirection": 6, "rollScatterDistance": 2}));
        assert_eq!(r["ballCoordinateEnd"], json!([21, 9]));
        assert_eq!(r["scatterDirection"], json!("Southeast"));
        let r = transform_report(json!({"reportId": "scatterBall", "directionArray": ["West", "North"]}));
        assert_eq!(r["directionArray"], json!(["East", "North"]));
        // a report Java does not transform is unchanged
        let r = json!({"reportId": "goForItRoll", "playerId": "p", "roll": 2});
        assert_eq!(transform_report(r.clone()), r);
    }

    #[test]
    fn away_reports_swap_home_and_away() {
        let r = transform_report(json!({"reportId": "kickoffExtraReRoll", "rollHome": 5, "homeGainsReRoll": true,
            "rollAway": 2, "awayGainsReRoll": false}));
        assert_eq!(r, json!({"reportId": "kickoffExtraReRoll", "rollHome": 2, "homeGainsReRoll": false,
            "rollAway": 5, "awayGainsReRoll": true}));
        let r = transform_report(json!({"reportId": "penaltyShootout", "rollHome": 3, "rollAway": 4,
            "homeTeam": true, "penaltyScoreHome": 1, "penaltyScoreAway": 2}));
        assert_eq!(r["homeTeam"], json!(false));
        assert_eq!(r["penaltyScoreHome"], json!(2));
        let r = transform_report(json!({"reportId": "prayerAmount", "teamValue": 1, "opponentTeamValue": 2,
            "homeTeam": false, "number": 3}));
        assert_eq!(r, json!({"reportId": "prayerAmount", "teamValue": 2, "opponentTeamValue": 1,
            "homeTeam": true, "number": 3}));
    }

    /// A raised player (Raise Dead) reaches the clients as `serverAddPlayer`, not as a model
    /// change: after the client's handling of that command the rest of the step diffs and passes
    /// the self-check, where the bare diff could not express the new player at all.
    #[test]
    fn a_raised_player_travels_as_add_player_then_diffs() {
        use ffb_model::enums::{PlayerState, Rules, PS_RESERVE};
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        let mut home = Team::default();
        home.id = "h".into();
        home.players.push(Player { id: "h1".into(), nr: 1, ..Default::default() });
        let mut away = Team::default();
        away.id = "a".into();
        away.players.push(Player { id: "a1".into(), nr: 1, ..Default::default() });
        let mut before = Game::new(home, away, Rules::Bb2025);
        before.options.init_from(&json!({"gameOptionArray": [
            {"gameOptionId": "rulesVersion", "gameOptionValue": "BB2025"}]})).unwrap();

        // The engine raises a1 onto the home team.
        let mut after = before.clone();
        let raised = Player { id: "a1R1".into(), nr: 2, ..Default::default() };
        after.team_home.players.push(raised.clone());
        after.field_model.set_player_state("a1R1", PlayerState::new(PS_RESERVE));
        ffb_model::util::util_box::UtilBox::put_player_into_box(&mut after, "a1R1");
        after.game_result.team_result_mut(true).raised_dead = 1;
        after.game_result.team_result_mut(true).player_result_mut("a1R1");

        assert!(diff(&before, &after).is_err(), "the bare diff cannot add a player");
        let result = after.game_result.team_result(true).player_result("a1R1").cloned().unwrap();
        client_add_player(&mut before, true, raised, PlayerState::new(PS_RESERVE), &result);
        let list = diff(&before, &after).expect("the rest diffs");
        self_check(&before, &after, &list).expect("and reproduces the game");
    }

    /// bb2025 StepBuyInducements.addStarPlayers :476-481: a star the other team hires too leaves
    /// its team; `sendRemovePlayer` reaches every session and the clients' copy drops it as
    /// ClientCommandHandlerRemovePlayer does (field model, team, player result), so the rest
    /// diffs.
    #[test]
    fn a_zapped_player_travels_as_zap_player_and_back_as_unzap() {
        // Java sendZapPlayer / sendUnzapPlayer (:601-610): serverZapPlayer(teamId, playerId) to
        // every session; the clients' copy then holds the player as the engine has it.
        use ffb_model::enums::Rules;
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        use ffb_model::model::ClientMode;
        let mut home = Team::default();
        home.id = "h".into();
        home.players.push(Player { id: "h1".into(), nr: 1, ..Default::default() });
        let mut before = Game::new(home, Team { id: "a".into(), ..Default::default() }, Rules::Bb2025);
        let mut after = before.clone();
        after.team_home.players[0].zapped = true;
        let mut sm = SessionManager::new();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(1, 9, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
        let sm = Mutex::new(sm);
        let mut gs = GameState::new(9);
        send_zap_changes(&mut gs, &mut before, &after, &sm);
        let sent: serde_json::Value = serde_json::from_str(&rx.try_recv().expect("sent")).unwrap();
        assert_eq!(sent["netCommandId"], json!("serverZapPlayer"));
        assert_eq!((sent["teamId"].clone(), sent["playerId"].clone()), (json!("h"), json!("h1")));
        assert!(before.team_home.players[0].zapped);
        let mut back = after.clone();
        back.team_home.players[0].zapped = false;
        send_zap_changes(&mut gs, &mut before, &back, &sm);
        let sent: serde_json::Value = serde_json::from_str(&rx.try_recv().expect("sent")).unwrap();
        assert_eq!(sent["netCommandId"], json!("serverUnzapPlayer"));
    }

    /// Client ClientCommandHandlerZapPlayer / UnzapPlayer (`team.addPlayer(zappedPlayer)` /
    /// `team.addPlayer(originalPlayer)`): after the command the clients' team holds the
    /// ZappedPlayer (and then the roster player again), so the step's model sync has nothing left
    /// on the team to cover. The clients' copy only took the player and kept the old ZappedPlayer
    /// list, so every zap and unzap read as `playerArray (order)` and the whole game was sent
    /// (FUMBBL bb2020 1875186 cmd 493, 1875006).
    #[test]
    fn after_a_zap_and_an_unzap_the_team_diffs_without_the_whole_game() {
        use ffb_model::enums::Rules;
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        use ffb_model::model::zapped_player::ZappedPlayer;
        use ffb_model::model::zapped_position::ZappedPosition;
        use ffb_model::model::ClientMode;
        let mut home = Team::default();
        home.id = "h".into();
        home.players.push(Player { id: "h1".into(), nr: 1, strength: 3, ..Default::default() });
        home.players.push(Player { id: "h2".into(), nr: 2, strength: 3, ..Default::default() });
        let mut before = Game::new(home, Team { id: "a".into(), ..Default::default() }, Rules::Bb2020);
        before.options.init_from(&json!({"gameOptionArray": [
            {"gameOptionId": "rulesVersion", "gameOptionValue": "BB2020"}]})).unwrap();
        let mut after = before.clone();
        let original = after.team_home.players[0].clone();
        after.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020("pos".into(), "frog".into())));
        let mut sm = SessionManager::new();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(1, 9, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
        let sm = Mutex::new(sm);
        let mut gs = GameState::new(9);
        send_zap_changes(&mut gs, &mut before, &after, &sm);
        assert!(diff(&before, &after).is_ok(), "the zap is covered by serverZapPlayer");
        let mut back = after.clone();
        assert!(back.unzap_player("h1"));
        send_zap_changes(&mut gs, &mut before, &back, &sm);
        assert!(diff(&before, &back).is_ok(), "the unzap is covered by serverUnzapPlayer");
    }

    /// §U1.7 (gui_check on the head pair fell back to the whole game twice a game): upstream
    /// TurnData.setCheeringFansBlockAssist notifies TURN_DATA_SET_CHEERING_FANS_BLOCK_ASSIST
    /// (n36 5d6d29003, TurnData.java), so a head game's Cheering Fans assist travels as that model
    /// change. The diff read the games as 3.2.0 JSON (no such key) and the self-check as the head.
    #[test]
    fn a_head_game_s_cheering_fans_assist_travels_as_a_model_change() {
        use ffb_model::enums::Rules;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::team::Team;
        use ffb_model::model::ClientMode;
        let mut before = Game::new(Team { id: "h".into(), ..Default::default() },
                                   Team { id: "a".into(), ..Default::default() }, Rules::Bb2025);
        before.options.init_from(&json!({"gameOptionArray": [
            {"gameOptionId": "rulesVersion", "gameOptionValue": "BB2025"}]})).unwrap();
        for (revision, sent_as) in [(ServerRevision::at("u14head").unwrap(), "serverModelSync"),
                                    (ServerRevision::base(), "")] {
            before.server_revision = revision;
            let mut after = before.clone();
            after.turn_data_away.cheering_fans_block_assist = 1;
            let mut sm = SessionManager::new();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            sm.add_session(1, 9, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
            let sm = Mutex::new(sm);
            let mut gs = GameState::new(9);
            gs.synced = Some(before.clone());
            sync_to(&mut gs, after, None, &sm);
            match rx.try_recv() {
                Ok(text) => {
                    let sent: serde_json::Value = serde_json::from_str(&text).unwrap();
                    assert_eq!(sent["netCommandId"], json!(sent_as), "{text}");
                    let change = &sent["modelChangeList"]["modelChangeArray"][0];
                    assert_eq!(change["modelChangeId"], json!("turnDataSetCheeringFansBlockAssist"));
                    assert_eq!((change["modelChangeKey"].clone(), change["modelChangeValue"].clone()), (json!("away"), json!(1)));
                }
                // 3.2.0 has no such field on the wire: nothing to send.
                Err(_) => assert_eq!(sent_as, "", "the head game sent nothing"),
            }
        }
    }

    #[test]
    fn player_markings_update_queues_apply_for_sessions_with_auto_marking() {
        // Java GameState.updatePlayerMarkings (:617-630): ApplyAutomatedPlayerMarkings for each
        // session of the game that has an AutoMarkingConfig, none for the others; asked once.
        use ffb_model::model::ClientMode;
        let mut gs = GameState::new(9);
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        let mut sm = SessionManager::new();
        let (tx1, _rx1) = tokio::sync::mpsc::unbounded_channel();
        let (tx2, _rx2) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(1, 9, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
        sm.add_session(2, 9, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
        sm.add_auto_marking(1, ffb_engine::marking::auto_marking_config::AutoMarkingConfig::new());
        let sm = Mutex::new(sm);
        let (dispatch_tx, mut dispatch_rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(queue_player_markings_update(&mut gs, &sm, &dispatch_tx), 0, "not asked");
        gs.get_game_mut().unwrap().player_markings_update_pending = true;
        assert_eq!(queue_player_markings_update(&mut gs, &sm, &dispatch_tx), 1);
        let queued = dispatch_rx.try_recv().unwrap();
        assert_eq!(queued.session_id, 1);
        assert_eq!(queue_player_markings_update(&mut gs, &sm, &dispatch_tx), 0, "taken once");
    }

    #[test]
    fn a_step_server_sound_is_sent_once_before_the_sync() {
        // Java bb2025 StepEndTurn :389 sendSound(TOUCHDOWN) -> ServerCommunication.sendSound
        // (:586-590): its own serverSound with a commandNr, to every session, once.
        use ffb_model::model::ClientMode;
        let mut gs = GameState::new(9);
        gs.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        let mut sm = SessionManager::new();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(1, 9, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
        let sm = Mutex::new(sm);
        sync_game(&mut gs, &sm);
        while rx.try_recv().is_ok() {}
        gs.get_game_mut().unwrap().server_sounds.push(ffb_model::model::SoundId::TOUCHDOWN);
        sync_game(&mut gs, &sm);
        let mut sounds = 0;
        while let Ok(text) = rx.try_recv() {
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            if v["netCommandId"] == json!("serverSound") {
                sounds += 1;
                assert!(v["commandNr"].as_i64().unwrap_or(0) > 0);
            }
        }
        assert_eq!(sounds, 1);
        assert!(gs.get_game().unwrap().server_sounds.is_empty());
    }

    #[test]
    fn a_removed_player_travels_as_remove_player() {
        use ffb_model::enums::Rules;
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        use ffb_model::model::ClientMode;
        let mut home = Team::default();
        home.id = "h".into();
        home.players.push(Player { id: "h1".into(), nr: 1, ..Default::default() });
        let mut away = Team::default();
        away.id = "a".into();
        away.players.push(Player { id: "aS1".into(), nr: 12, ..Default::default() });
        let mut before = Game::new(home, away, Rules::Bb2025);
        before.game_result.team_result_mut(false).player_result_mut("aS1");
        let mut after = before.clone();
        after.team_away.players.retain(|p| p.id != "aS1");
        after.game_result.team_result_mut(false).player_results.remove("aS1");

        let mut sm = SessionManager::new();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(1, 9, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
        let sm = Mutex::new(sm);
        let mut gs = GameState::new(9);
        send_removed_players(&mut gs, &mut before, &after, &sm);

        let sent: serde_json::Value = serde_json::from_str(&rx.try_recv().expect("sent")).unwrap();
        assert_eq!(sent["netCommandId"], json!("serverRemovePlayer"));
        assert_eq!(sent["playerId"], json!("aS1"));
        assert!(!before.team_away.has_player("aS1"));
        assert!(before.game_result.team_result(false).player_result("aS1").is_none());
        diff(&before, &after).expect("the rest diffs");
        // Java sendRemovePlayer -> sendAllSessions -> gameState.getGameLog().add(command).
        assert_eq!(gs.game_log.size(), 1);
    }

    /// Java ServerCommunication.sendAllSessions / sendHomeSessions add the sent command to the
    /// game log; GameLog.add keeps only replayable ones (ServerCommandGameTime is not).
    #[test]
    fn sent_commands_go_to_the_game_log() {
        let gs = GameState::new(4);
        let game = Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025);
        log_sent(&gs, &model_sync_json(7, &ModelChangeList::default(), &[], &game, false));
        log_sent(&gs, &json!({"netCommandId": "serverGameTime", "gameTime": 1, "turnTime": 2}).to_string());
        assert_eq!(gs.game_log.size(), 1);
        assert_eq!(gs.game_log.get_server_commands()[0].get_command_nr(), 7);
    }

    /// ServerCommunication.sendAllSessions logs the sync with its ReportList, and a replay sends
    /// it again with `toJsonValue`: the reports survive the log, built by the game's edition.
    #[test]
    fn logged_model_syncs_keep_their_reports() {
        let mut gs = GameState::new(4);
        gs.get_game_mut().unwrap().rules = ffb_model::enums::Rules::Bb2025;
        let game = Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025);
        let reports = [
            json!({"reportId": "weather", "weather": "Nice Weather", "weatherRoll": [3, 4]}),
            json!({"reportId": "injury", "defenderId": "p1", "injuryType": "block", "armorBroken": false,
                   "armorRoll": [2, 2], "armorModifiers": [], "injuryModifiers": [], "casualtyModifiers": [],
                   "skipInjuryParts": "NONE"}),
        ];
        log_sent(&gs, &model_sync_json(3, &ModelChangeList::default(), &reports, &game, false));
        let logged = gs.game_log.get_server_commands()[0].to_json_value();
        assert_eq!(logged["reportList"]["reports"], json!(reports));
    }

    #[test]
    fn client_form_drops_null_fields() {
        let r = client_form(json!({"reportId": "scatterPlayer", "isScatter": null, "rolls": [1]}));
        assert_eq!(r, json!({"reportId": "scatterPlayer", "rolls": [1]}));
    }
}
