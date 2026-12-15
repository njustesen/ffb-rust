/// 1:1 translation of com.fumbbl.ffb.server.util.UtilServerStartGame.
///
/// Java reaches `SessionManager`/`ServerCommunication`/`DbQueryFactory`/`RequestProcessor`
/// via `gameState.getServer().getX()`; per this crate's convention (see `game_cache.rs`,
/// `server_command_handler_password_challenge.rs`) they are threaded through explicitly
/// instead as parameters.
///
/// This crate's `GameState::start_game` (see `game_state.rs`) already performs the
/// "push the `StartGame` sequence and run until the next prompt" half of Java's
/// `startGame(GameState)` as a side effect of initializing the engine `driver` — its own
/// doc comment says as much ("Java equivalent: `GameCache.addTeamToGame()` +
/// `UtilServerStartGame.startGame()`"). By the time a caller has a `GameState` with
/// `is_started() == true` to hand to this module's `start_game`, that push has already
/// happened; what remains genuinely untranslated here is the *tail* of Java's method:
/// the ownership check, the resumed-vs-fresh status/marker-loading branch, the
/// `GameStatus::Paused -> Active` transition + DB update, the turn timer, and the
/// `sendGameState` broadcast. Since this crate's `Game` has no `finished`/step-stack
/// fields to derive "resumed" from (see `game_cache.rs`'s `remove_game` doc comment for
/// the same missing-`finished`-field gap), `resumed` is threaded through explicitly by the
/// caller instead of being computed here.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use ffb_model::enums::{GameStatus, ServerStatus};
use ffb_model::marking::sort_mode::SortMode;
use ffb_model::model::game::Game;
use ffb_model::model::CommonProperty;
use ffb_model::model::ClientMode;
use ffb_protocol::commands::server_command_join::ServerCommandJoin;
use ffb_protocol::commands::server_command_status::ServerCommandStatus;
use ffb_protocol::commands::server_command_user_settings::ServerCommandUserSettings;

use crate::db::db_connection_manager::DbConnectionManager;
use crate::db::query::db_user_settings_query::DbUserSettingsQuery;
use crate::game_cache::GameCache;
use crate::game_state::GameState;
use crate::model::received_command::SessionId;
use crate::net::session_manager::SessionManager;
use crate::request::fumbbl::util_fumbbl_request::HttpClient;
use crate::request::server_request_processor::ServerRequestProcessor;
use crate::util::marker_loading_service::MarkerLoadingService;

/// Java: `CommonPropertyValue.SETTING_PLAYER_MARKING_TYPE_AUTO`. Not ported as a
/// standalone constants type in this crate (see `model/common_property_value.rs`'s
/// unrelated struct of the same Java class name), so the literal string is reproduced here.
pub const SETTING_PLAYER_MARKING_TYPE_AUTO: &str = "playerMarkingTypeAuto";
/// Java: `CommonPropertyValue.SETTING_PLAYER_MARKING_TYPE_AUTO_NO_SORT`.
pub const SETTING_PLAYER_MARKING_TYPE_AUTO_NO_SORT: &str = "playerMarkingTypeAutoNoSort";

/// Bundles the dependencies needed to enqueue automated marker loading (Java:
/// `getServer().getRequestProcessor().add(new FumbblRequestLoadPlayerMarkings(...))`),
/// shared by `send_server_join` and `start_game`.
pub struct MarkerContext<'a> {
    pub request_processor: &'a Arc<Mutex<ServerRequestProcessor>>,
    pub client: Arc<dyn HttpClient + Send + Sync>,
    pub markings_url_template: &'a str,
    /// Java `getServer().getCommunication()` / `getSessionManager()` the queued
    /// FumbblRequestLoadPlayerMarkings dispatches through and stores the auto marking on.
    pub dispatch_tx: mpsc::UnboundedSender<crate::model::received_command::ReceivedCommand>,
    pub session_manager: Arc<Mutex<SessionManager>>,
    /// Java `server.getProperties()`: the FUMBBL URLs and user of the requests `startGame` queues.
    pub properties: Arc<std::collections::HashMap<String, String>>,
    /// Java `pGameState` for head `setGameplaySettings` (§U1.5 DODGE_BLOCK_SETTING); locked
    /// briefly, never across an await.
    pub game_cache: Option<Arc<Mutex<crate::game_cache::GameCache>>>,
}

impl MarkerContext<'_> {
    /// Java `new FumbblRequestLoadPlayerMarkings(gameState, session, sortMode)` on the request
    /// processor (MarkerLoadingService's auto branch).
    fn load_auto(&self, coach: String, sort_mode: SortMode, session_id: SessionId, game_id: i64) {
        MarkerLoadingService::new().load_marker_auto(
            self.request_processor,
            Arc::clone(&self.client),
            self.markings_url_template,
            coach,
            sort_mode,
            Some(crate::util::marker_loading_service::MarkerDispatch {
                dispatch_tx: self.dispatch_tx.clone(),
                session_id,
                game_id,
                session_manager: Arc::clone(&self.session_manager),
            }),
        );
    }
}

/// Java: `joinGameAsPlayerAndCheckIfReadyToStart(GameState, Session, String, boolean, List<String>)`.
#[allow(clippy::too_many_arguments)]
pub async fn join_game_as_player_and_check_if_ready_to_start(
    game: &Game,
    game_id: i64,
    session_manager: &Mutex<SessionManager>,
    session_id: SessionId,
    coach: String,
    home_team: bool,
    account_properties: Vec<String>,
    sender: mpsc::UnboundedSender<String>,
    db: &DbConnectionManager,
    client_properties: &[(String, String)],
    marker_ctx: Option<MarkerContext<'_>>,
    debug_log: Option<&crate::debug_log::DebugLog>,
) -> bool {
    let team_away_id = &game.team_away.id;
    let team_home_id = &game.team_home.id;
    let same_team = !team_away_id.is_empty() && !team_home_id.is_empty() && team_away_id == team_home_id;

    if same_team {
        let status = ServerCommandStatus::with_null_message(ServerStatus::ErrorSameTeam);
        // Java sendStatus(session, ..) -> send(Session[], command, true).
        crate::util::server_game_sync::send_sessions_logged(
            debug_log, &session_manager.lock().unwrap(), &[session_id], &status.to_json_value().to_string());
        return false;
    }

    let player_count = send_server_join(
        game_id,
        session_manager,
        session_id,
        coach,
        home_team,
        ClientMode::PLAYER,
        account_properties,
        sender,
        db,
        client_properties,
        marker_ctx,
        debug_log,
        game.started.is_some(),
    )
    .await;

    player_count > 1
}

/// Java: `sendServerJoin(GameState, Session, String, boolean, ClientMode, List<String>)`.
///
/// Returns `players.length` (Java) — the number of `ClientMode.PLAYER` sessions now
/// registered for the game.
#[allow(clippy::too_many_arguments)]
pub async fn send_server_join(
    game_id: i64,
    session_manager: &Mutex<SessionManager>,
    session_id: SessionId,
    coach: String,
    home_team: bool,
    mode: ClientMode,
    account_properties: Vec<String>,
    sender: mpsc::UnboundedSender<String>,
    db: &DbConnectionManager,
    client_properties: &[(String, String)],
    marker_ctx: Option<MarkerContext<'_>>,
    // Java getServer().getDebugLog() and `gameState.getGame().getStarted() != null`, for the
    // logged sends (`send(.., true)`, DebugLog.logServerCommand).
    debug_log: Option<&crate::debug_log::DebugLog>,
    game_started: bool,
) -> usize {
    {
        let mut sm = session_manager.lock().unwrap();
        sm.add_session(session_id, game_id, coach.clone(), mode, home_team, account_properties.clone(), sender);
    }

    let (player_list, visible_spectators) = {
        let sm = session_manager.lock().unwrap();
        let home_session = sm.get_session_of_home_coach(game_id);
        let mut player_list: Vec<String> = Vec::new();
        let mut visible_spectators: Vec<String> = Vec::new();
        // Java iterates `sessionManager.getSessionsForGameId(...)` and skips closed
        // sessions (`session.isOpen()`); this crate's `SessionManager` never retains a
        // closed session, so every session it reports is implicitly "open".
        for sid in sm.get_sessions_for_game_id(game_id) {
            let session_mode = sm.get_mode_for_session(sid);
            let session_coach = sm.get_coach_for_session(sid).unwrap_or_default().to_string();
            if session_mode == Some(ClientMode::PLAYER) {
                if Some(sid) == home_session {
                    player_list.insert(0, session_coach);
                } else {
                    player_list.push(session_coach);
                }
            } else if !sm.is_session_admin(sid) {
                visible_spectators.push(session_coach);
            }
        }
        (player_list, visible_spectators)
    };

    let settings_map = send_user_settings(session_manager, session_id, &coach, db, client_properties, debug_log, game_started).await;
    // Head UtilServerStartGame :74-76 (§U1.5 DODGE_BLOCK_SETTING, n327 6a4f0c052): a joining
    // coach's settings become the side's gameplay settings.
    if mode == ClientMode::PLAYER {
        if let Some(game_cache) = marker_ctx.as_ref().and_then(|ctx| ctx.game_cache.as_ref()) {
            let mut cache = game_cache.lock().unwrap();
            if let Some(game) = cache.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) {
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::DODGE_BLOCK_SETTING) {
                    let settings: std::collections::BTreeMap<String, String> = settings_map.iter()
                        .map(|(k, v)| (k.get_key().to_string(), v.clone())).collect();
                    game.set_gameplay_settings(home_team, &settings);
                }
            }
        }
    }

    let silent_join = mode == ClientMode::SPECTATOR && account_properties.iter().any(|p| p == "ADMIN");
    if !silent_join {
        let join_command = ServerCommandJoin::new(coach.clone(), mode, player_list.clone(), visible_spectators, String::new());
        let json = join_command.to_json_value().to_string();
        let sm = session_manager.lock().unwrap();
        // Java sendJoin(Session[], ..) -> send(sessions, command, true).
        let sessions = sm.get_sessions_for_game_id(game_id);
        crate::util::server_game_sync::send_sessions_logged(debug_log, &sm, &sessions, &json);
    }

    if mode == ClientMode::SPECTATOR {
        if let Some(setting_value) = settings_map.get(&CommonProperty::SETTING_PLAYER_MARKING_TYPE) {
            let sort_mode = if setting_value.eq_ignore_ascii_case(SETTING_PLAYER_MARKING_TYPE_AUTO) {
                Some(SortMode::Default)
            } else if setting_value.eq_ignore_ascii_case(SETTING_PLAYER_MARKING_TYPE_AUTO_NO_SORT) {
                Some(SortMode::None)
            } else {
                None
            };
            // Java :80-87: the joining spectator's session.
            if let (Some(sort_mode), Some(ctx)) = (sort_mode, &marker_ctx) {
                ctx.load_auto(coach.clone(), sort_mode, session_id, game_id);
            }
        }
    }

    player_list.len()
}

/// Java: `sendUserSettings(FantasyFootballServer, String, Session)`.
pub async fn send_user_settings(
    session_manager: &Mutex<SessionManager>,
    session_id: SessionId,
    coach: &str,
    db: &DbConnectionManager,
    client_properties: &[(String, String)],
    debug_log: Option<&crate::debug_log::DebugLog>,
    game_started: bool,
) -> HashMap<CommonProperty, String> {
    let mut names: Vec<CommonProperty> = Vec::new();
    let mut values: Vec<String> = Vec::new();

    // Java: `for (String serverProperty : server.getPropertyKeys()) if
    // (serverProperty.startsWith("client.")) { ... }`.
    for (key, value) in client_properties {
        if key.starts_with("client.") {
            if let Some(property) = CommonProperty::for_key(key) {
                names.push(property);
                values.push(value.clone());
            }
        }
    }

    if db.pool_ready() {
        if let Ok(mut conn) = db.open_db_connection().await {
            let mut query = DbUserSettingsQuery::new();
            if query.execute(&mut conn, coach).await.is_ok() {
                for name in query.get_setting_names() {
                    if let Some(property) = CommonProperty::for_key(name) {
                        if let Some(value) = query.get_setting_value(name) {
                            names.push(property);
                            values.push(value.to_string());
                        }
                    }
                }
            }
            let _ = db.close_db_connection(conn).await;
        }
    }

    let mut settings_map: HashMap<CommonProperty, String> = HashMap::new();
    for (name, value) in names.iter().zip(values.iter()) {
        settings_map.insert(*name, value.clone());
    }

    if !names.is_empty() && !values.is_empty() {
        let mut command = ServerCommandUserSettings::default();
        for (name, value) in names.iter().zip(values.iter()) {
            command.add_user_setting(*name, value.clone());
        }
        let json = command.to_json_value().to_string();
        // Java sendUserSettings -> send(session, command, true).
        crate::util::server_game_sync::send_session_logged(
            debug_log, &session_manager.lock().unwrap(), session_id, &json, |_| game_started);
    }

    settings_map
}

/// Java: `startGame(GameState)`.
///
/// `resumed` stands in for Java's `(game.getFinished() == null) && (gameState.getStepStack().size() == 0)`
/// negation — see module doc comment for why this crate has no equivalent fields to derive
/// it from, and why the "push a fresh `StartGame` sequence" half of Java's branch is already
/// handled by `GameState::start_game` before this function is ever reachable.
#[allow(clippy::too_many_arguments)]
pub async fn start_game(
    game_state: &mut GameState,
    resumed: bool,
    session_manager: &Mutex<SessionManager>,
    db: &DbConnectionManager,
    fumbbl_mode: bool,
    marker_ctx: Option<MarkerContext<'_>>,
) -> bool {
    let game_id = game_state.get_id();

    // Java: `UtilGameOption.isOptionEnabled(game, CHECK_OWNERSHIP)` (default true). §Q3.8: this
    // was a caller-supplied `true`, so a game that switched the option off still checked.
    let check_ownership = match game_state.get_game() {
        Some(g) => ffb_model::option::util_game_option::is_option_enabled(
            g, ffb_model::option::game_option_id::CHECK_OWNERSHIP),
        None => return false,
    };
    let (home_coach, away_coach, is_testing, waiting_for_opponent, is_paused, home_team_id, away_team_id) = {
        let game = match game_state.get_game() {
            Some(g) => g,
            None => return false,
        };
        (
            game.team_home.coach.clone(),
            game.team_away.coach.clone(),
            game.testing,
            game.waiting_for_opponent,
            game.status == GameStatus::Paused,
            game.team_home.id.clone(),
            game.team_away.id.clone(),
        )
    };
    let _ = (home_team_id, away_team_id);

    let mut ownership_ok = true;
    if !is_testing && check_ownership {
        let sm = session_manager.lock().unwrap();
        let session_home = sm.get_session_of_home_coach(game_id);
        let session_away = sm.get_session_of_away_coach(game_id);
        // Java sendStatus(session, ..) -> send(Session[], command, true).
        let debug_log = game_state.debug_log.as_deref();
        if !sm.is_home_coach(game_id, &home_coach) {
            ownership_ok = false;
            if let Some(sid) = session_home {
                let status = ServerCommandStatus::with_null_message(ServerStatus::ErrorNotYourTeam);
                crate::util::server_game_sync::send_sessions_logged(debug_log, &sm, &[sid], &status.to_json_value().to_string());
            }
        }
        if !sm.is_away_coach(game_id, &away_coach) {
            ownership_ok = false;
            if let Some(sid) = session_away {
                let status = ServerCommandStatus::with_null_message(ServerStatus::ErrorNotYourTeam);
                crate::util::server_game_sync::send_sessions_logged(debug_log, &sm, &[sid], &status.to_json_value().to_string());
            }
        }
    }

    if !ownership_ok {
        return false;
    }

    if resumed && fumbbl_mode {
        // Java :147-150: `requestProcessor.add(new FumbblRequestResumeGamestate(gameState))`.
        if let (Some(ctx), Some(game)) = (&marker_ctx, game_state.get_game()) {
            use crate::request::fumbbl::fumbbl_request_resume_gamestate as resume;
            ctx.request_processor.lock().unwrap().add(Box::new(resume::QueuedFumbblRequestResumeGamestate::new(
                resume::ResumeSnapshot::of(game_id, game), Arc::clone(&ctx.client), Arc::clone(&ctx.properties),
                Arc::clone(&ctx.session_manager), game_state.debug_log.clone())));
        }
    }

    if is_paused {
        if let Some(game) = game_state.get_game_mut() {
            game.status = GameStatus::Active;
        }
        let game_state_json = game_state.to_json_value();
        if let Some(game) = game_state.get_game() {
            let _ = GameCache::queue_db_update(db, game, true, game_state_json).await;
        }
    }

    if !waiting_for_opponent {
        // Java: `UtilServerTimer.startTurnTimer(gameState, System.currentTimeMillis())`.
        if let Some(game) = game_state.get_game_mut() {
            ffb_engine::util::util_server_timer::UtilServerTimer::start_turn_timer(
                game, ffb_engine::util::util_server_timer::now_millis());
        }
    }

    // Java: `communication.sendGameState(gameState)` -- home and spectators get the game, the
    // away coach `gameStateCommand.transform()`.
    crate::util::server_game_sync::send_game_state(game_state, session_manager);
    // Java: `gameState.fetchChanges()` clears the pending model-change list after
    // broadcasting the whole model; this crate's `GameState` has no such change-tracking
    // layer (model syncs are computed differently — see `driver.rs`), so there is nothing
    // to clear here.

    if resumed {
        return true;
    }

    if let Some(ctx) = marker_ctx {
        // Java :174-204: per coach session, its marking setting, then loadMarker.
        let (home_session, away_session) = {
            let sm = session_manager.lock().unwrap();
            (sm.get_session_of_home_coach(game_id), sm.get_session_of_away_coach(game_id))
        };
        if db.pool_ready() {
            if let Ok(mut conn) = db.open_db_connection().await {
                let mut query = DbUserSettingsQuery::new();

                let _ = query.execute(&mut conn, &home_coach).await;
                let (home_auto, home_sort) =
                    resolve_marking(query.get_setting_value(CommonProperty::SETTING_PLAYER_MARKING_TYPE.get_key()));
                dispatch_marker_load(&ctx, game_state, home_session, true, home_auto, home_sort, &home_coach, &mut conn).await;

                let _ = query.execute(&mut conn, &away_coach).await;
                let (away_auto, away_sort) =
                    resolve_marking(query.get_setting_value(CommonProperty::SETTING_PLAYER_MARKING_TYPE.get_key()));
                dispatch_marker_load(&ctx, game_state, away_session, false, away_auto, away_sort, &away_coach, &mut conn).await;

                let _ = db.close_db_connection(conn).await;
            }
        }
    }

    true
}

/// Java's per-coach `loadAuto`/`sortMode` derivation inside `startGame`, duplicated for
/// home and away.
fn resolve_marking(setting_value: Option<&str>) -> (bool, Option<SortMode>) {
    match setting_value {
        Some(v) if v.eq_ignore_ascii_case(SETTING_PLAYER_MARKING_TYPE_AUTO) => (true, Some(SortMode::Default)),
        Some(v) if v.eq_ignore_ascii_case(SETTING_PLAYER_MARKING_TYPE_AUTO_NO_SORT) => (true, Some(SortMode::None)),
        _ => (false, None),
    }
}

/// Java: `loadingService.loadMarker(gameState, session, homeTeam, loadAuto, sortMode)`
/// (MarkerLoadingService :13-23): auto queues the markings request for that session; else
/// `DbPlayerMarkersQuery.execute(gameState, homeTeam)` puts the team's stored markers on the
/// game.
#[allow(clippy::too_many_arguments)]
async fn dispatch_marker_load(
    ctx: &MarkerContext<'_>,
    game_state: &mut GameState,
    session: Option<SessionId>,
    home_team: bool,
    auto: bool,
    sort_mode: Option<SortMode>,
    coach: &str,
    conn: &mut mysql_async::Conn,
) {
    if auto {
        if let (Some(sort_mode), Some(session)) = (sort_mode, session) {
            ctx.load_auto(coach.to_string(), sort_mode, session, game_state.get_id());
        }
        return;
    }
    let team_id = game_state.get_game()
        .map(|g| if home_team { g.team_home.id.clone() } else { g.team_away.id.clone() })
        .unwrap_or_default();
    if team_id.is_empty() {
        return;
    }
    if let Ok(rows) = MarkerLoadingService::new().load_marker_from_db(conn, &team_id).await {
        if let Some(game) = game_state.get_game_mut() {
            crate::handler::server_command_handler_update_player_markings::apply_player_markers(game, home_team, rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::team::Team;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    fn team(id: &str, coach: &str) -> Team {
        Team {
            id: id.into(),
            name: format!("Team {}", id),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: coach.into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0,
            bloodweiser_kegs: 0,
            riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn setup_session_manager() -> (Mutex<SessionManager>, mpsc::UnboundedReceiver<String>) {
        let sm = SessionManager::new();
        let (_tx, rx) = mpsc::unbounded_channel();
        (Mutex::new(sm), rx)
    }

    #[tokio::test]
    async fn join_game_as_player_rejects_same_team() {
        let game = Game::new(team("t1", "Home"), team("t1", "Away"), Rules::Bb2025);
        let sm = Mutex::new(SessionManager::new());
        let db = DbConnectionManager::new();
        // Java: the session already exists (it connected over the WebSocket) before this
        // method is invoked; the same-team branch never calls `addSession` itself, it only
        // sends a status to the already-connected session.
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 0, "Home".into(), ClientMode::PLAYER, true, vec![], tx.clone());
        let ready = join_game_as_player_and_check_if_ready_to_start(
            &game, 1, &sm, 1, "Home".to_string(), true, vec![], tx, &db, &[], None, None,
        )
        .await;
        assert!(!ready);
        let msg = rx.try_recv().expect("expected ERROR_SAME_TEAM status");
        assert!(msg.contains("Same Team") || msg.contains("errorSameTeam") || msg.contains("cannot play a team against itself"));
        // Java UtilServerStartGame :38 `sendStatus(session, ERROR_SAME_TEAM, null)`: no message.
        let status: serde_json::Value = serde_json::from_str(&msg).unwrap();
        assert_eq!(status["message"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn join_game_as_player_with_distinct_teams_registers_session() {
        let game = Game::new(team("home", "Home"), team("away", "Away"), Rules::Bb2025);
        let sm = Mutex::new(SessionManager::new());
        let db = DbConnectionManager::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let ready = join_game_as_player_and_check_if_ready_to_start(
            &game, 42, &sm, 1, "Home".to_string(), true, vec![], tx, &db, &[], None, None,
        )
        .await;
        // Only one player session registered so far -> not ready to start yet.
        assert!(!ready);
        // A join broadcast should still have been sent to the (single) registered session.
        let msg = rx.try_recv().expect("expected a join broadcast");
        assert!(msg.contains("serverJoin"));
        assert_eq!(sm.lock().unwrap().get_coach_for_session(1), Some("Home"));
    }

    #[tokio::test]
    async fn send_server_join_orders_home_coach_first() {
        let (sm, _rx) = setup_session_manager();
        let db = DbConnectionManager::new();
        {
            let (tx_away, _rx_away) = mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(2, 100, "Away".into(), ClientMode::PLAYER, false, vec![], tx_away);
        }
        let (tx_home, mut rx_home) = mpsc::unbounded_channel();
        let count = send_server_join(
            100, &sm, 1, "Home".to_string(), true, ClientMode::PLAYER, vec![], tx_home, &db, &[], None, None, false,
        )
        .await;
        assert_eq!(count, 2);
        let msg = rx_home.try_recv().expect("expected a join broadcast to the home session");
        assert!(msg.contains("\"playerNames\":[\"Home\",\"Away\"]"));
    }

    #[tokio::test]
    async fn send_server_join_admin_spectator_join_is_silent() {
        let (sm, _rx) = setup_session_manager();
        let db = DbConnectionManager::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let count = send_server_join(
            100,
            &sm,
            1,
            "Watcher".to_string(),
            false,
            ClientMode::SPECTATOR,
            vec!["ADMIN".to_string()],
            tx,
            &db,
            &[],
            None,
            None,
            false,
        )
        .await;
        assert_eq!(count, 0);
        assert!(rx.try_recv().is_err(), "admin spectator join must not broadcast");
    }

    #[tokio::test]
    async fn send_user_settings_forwards_client_dot_properties() {
        let sm = Mutex::new(SessionManager::new());
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 100, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        let db = DbConnectionManager::new();
        let client_properties = vec![("client.ping.interval".to_string(), "30".to_string())];
        let settings = send_user_settings(&sm, 1, "Coach", &db, &client_properties, None, false).await;
        assert_eq!(settings.get(&CommonProperty::CLIENT_PING_INTERVAL).map(String::as_str), Some("30"));
        let msg = rx.try_recv().expect("expected a ServerCommandUserSettings message");
        assert!(msg.contains("serverUserSettings"));
    }

    #[tokio::test]
    async fn send_user_settings_ignores_non_client_properties() {
        let (sm, mut rx) = setup_session_manager();
        {
            let (tx, _rx2) = mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(1, 100, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        }
        let db = DbConnectionManager::new();
        let client_properties = vec![("db.url".to_string(), "jdbc:...".to_string())];
        let settings = send_user_settings(&sm, 1, "Coach", &db, &client_properties, None, false).await;
        assert!(settings.is_empty());
        assert!(rx.try_recv().is_err(), "no settings means no broadcast");
    }

    #[tokio::test]
    async fn start_game_missing_game_returns_false() {
        let mut gs = GameState::new(1);
        let (sm, _rx) = setup_session_manager();
        let db = DbConnectionManager::new();
        let started = start_game(&mut gs, false, &sm, &db, false, None).await;
        assert!(!started);
    }

    #[tokio::test]
    async fn start_game_sends_status_error_when_ownership_check_fails() {
        let mut gs = GameState::new(1);
        gs.start_game(team("home", "RealHome"), team("away", "RealAway"), Rules::Bb2025, 0);
        let (sm, _rx) = setup_session_manager();
        let db = DbConnectionManager::new();
        {
            // Register a session where the connected coach does NOT match the home team's coach.
            let (tx, _rx2) = mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(1, 1, "Impostor".into(), ClientMode::PLAYER, true, vec![], tx);
        }
        let started = start_game(&mut gs, false, &sm, &db, false, None).await;
        assert!(!started);
    }

    /// §Q3.8 Java: CHECK_OWNERSHIP switched off skips the check, as `testing` does.
    #[tokio::test]
    async fn start_game_skips_ownership_check_when_the_option_is_off() {
        let mut gs = GameState::new(1);
        gs.start_game(team("home", "RealHome"), team("away", "RealAway"), Rules::Bb2025, 0);
        if let Some(game) = gs.get_game_mut() {
            game.options.set(ffb_model::option::game_option_id::CHECK_OWNERSHIP, "false");
        }
        let sm = Mutex::new(SessionManager::new());
        let db = DbConnectionManager::new();
        let (tx, _rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 1, "Impostor".into(), ClientMode::PLAYER, true, vec![], tx);
        assert!(start_game(&mut gs, false, &sm, &db, false, None).await);
    }

    #[tokio::test]
    async fn start_game_skips_ownership_check_when_testing() {
        let mut gs = GameState::new(1);
        gs.start_game(team("home", "RealHome"), team("away", "RealAway"), Rules::Bb2025, 0);
        if let Some(game) = gs.get_game_mut() {
            game.testing = true;
        }
        let sm = Mutex::new(SessionManager::new());
        let db = DbConnectionManager::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 1, "Impostor".into(), ClientMode::PLAYER, true, vec![], tx);

        let started = start_game(&mut gs, false, &sm, &db, false, None).await;
        assert!(started);
        let msg = rx.try_recv().expect("expected a ServerCommandGameState broadcast");
        assert!(msg.contains("serverGameState"));
    }

    #[tokio::test]
    async fn start_game_transitions_paused_to_active() {
        let mut gs = GameState::new(1);
        gs.start_game(team("home", "RealHome"), team("away", "RealAway"), Rules::Bb2025, 0);
        if let Some(game) = gs.get_game_mut() {
            game.testing = true;
            game.status = GameStatus::Paused;
        }
        let (sm, mut rx) = setup_session_manager();
        let db = DbConnectionManager::new();

        let started = start_game(&mut gs, false, &sm, &db, false, None).await;
        assert!(started);
        assert_eq!(gs.get_game().unwrap().status, GameStatus::Active);
        let _ = rx.try_recv();
    }

    #[tokio::test]
    async fn start_game_resumed_returns_before_marker_loading() {
        let mut gs = GameState::new(1);
        gs.start_game(team("home", "RealHome"), team("away", "RealAway"), Rules::Bb2025, 0);
        if let Some(game) = gs.get_game_mut() {
            game.testing = true;
        }
        let (sm, mut rx) = setup_session_manager();
        let db = DbConnectionManager::new();

        let started = start_game(&mut gs, true, &sm, &db, false, None).await;
        assert!(started);
        let _ = rx.try_recv();
    }

    #[test]
    fn resolve_marking_recognizes_auto_and_auto_no_sort() {
        assert_eq!(resolve_marking(Some("playerMarkingTypeAuto")), (true, Some(SortMode::Default)));
        assert_eq!(resolve_marking(Some("PLAYERMARKINGTYPEAUTONOSORT")), (true, Some(SortMode::None)));
        assert_eq!(resolve_marking(Some("manual")), (false, None));
        assert_eq!(resolve_marking(None), (false, None));
    }

    /// Java sendServerJoin :80-87 / startGame :189, :203 -> MarkerLoadingService :14-15 ->
    /// FumbblRequestLoadPlayerMarkings :25-37: the request queued for a session stores that
    /// session's auto marking and dispatches ApplyAutomatedPlayerMarkings for the game, from it.
    #[test]
    fn a_join_markings_load_is_applied_for_its_session() {
        let processor = Arc::new(Mutex::new(ServerRequestProcessor::new()));
        let client: Arc<dyn HttpClient + Send + Sync> = Arc::new(MockHttpClient { response: Ok("{}".to_string()) });
        let (dispatch_tx, mut dispatch_rx) = mpsc::unbounded_channel();
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let ctx = MarkerContext {
            request_processor: &processor,
            client,
            markings_url_template: "http://fumbbl/markings/$1",
            dispatch_tx,
            session_manager: Arc::clone(&sm),
            properties: Arc::new(std::collections::HashMap::new()),
            game_cache: None,
        };
        ctx.load_auto("Watcher".into(), SortMode::None, 7, 42);
        processor.lock().unwrap().run().unwrap();
        assert_eq!(sm.lock().unwrap().get_auto_marking(7).unwrap().get_sort_mode(), SortMode::None);
        let received = dispatch_rx.try_recv().expect("ApplyAutomatedPlayerMarkings dispatched");
        assert_eq!(received.session_id, 7);
    }
}
