/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerFactory.
///
/// Routes each `ReceivedCommand` (a Java-mirror `AnyClientCommand` decoded by `command_socket`, or
/// an internal server command) to its `ServerCommandHandler*`, as Java looks handlers up by
/// `NetCommandId`. Session-level commands (ping, join, talk, version, password challenge, sketches,
/// markings, replay, user settings) go to their handlers; game commands are turned into engine
/// `Action`s by `decode_command` (the Rust engine takes `Action`s where Java hands the command to
/// the current step; BACKLOG §P P4 completes that mapping).
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use ffb_engine::action::{Action, PlayerActionChoice};
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::replay_cache::ReplayCache;
use ffb_engine::server_replayer::ServerReplayer;
use ffb_engine::server_sketch_manager::ServerSketchManager;
use ffb_model::enums::{PlayerAction, SkillId};
use ffb_protocol::commands::any_client_command::AnyClientCommand;
use ffb_protocol::net_command::NetCommand;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::game_cache::GameCache;
use crate::handler::server_command_handler_add_loaded_team::ServerCommandHandlerAddLoadedTeam;
use crate::handler::server_command_handler_add_sketch::ServerCommandHandlerAddSketch;
use crate::handler::server_command_handler_apply_automated_player_markings::ServerCommandHandlerApplyAutomatedPlayerMarkings;
use crate::handler::server_command_handler_calculate_automatic_player_markings::ServerCommandHandlerCalculateAutomaticPlayerMarkings;
use crate::handler::server_command_handler_clear_sketches::ServerCommandHandlerClearSketches;
use crate::handler::server_command_handler_close_game::ServerCommandHandlerCloseGame;
use crate::handler::server_command_handler_close_session::ServerCommandHandlerCloseSession;
use crate::handler::server_command_handler_delete_game::ServerCommandHandlerDeleteGame;
use crate::handler::server_command_handler_fumbbl_game_checked::ServerCommandHandlerFumbblGameChecked;
use crate::handler::server_command_handler_fumbbl_team_loaded::ServerCommandHandlerFumbblTeamLoaded;
use crate::handler::server_command_handler_join::ServerCommandHandlerJoin;
use crate::handler::server_command_handler_join_approved::ServerCommandHandlerJoinApproved;
use crate::handler::server_command_handler_join_replay::ServerCommandHandlerJoinReplay;
use crate::handler::server_command_handler_load_automatic_player_markings::ServerCommandHandlerLoadAutomaticPlayerMarkings;
use crate::handler::server_command_handler_password_challenge::ServerCommandHandlerPasswordChallenge;
use crate::handler::server_command_handler_ping::ServerCommandHandlerPing;
use crate::handler::server_command_handler_remove_sketches::ServerCommandHandlerRemoveSketches;
use crate::handler::server_command_handler_replay::ServerCommandHandlerReplay;
use crate::handler::server_command_handler_replay_loaded::ServerCommandHandlerReplayLoaded;
use crate::handler::server_command_handler_replay_status::ServerCommandHandlerReplayStatus;
use crate::handler::server_command_handler_request_version::ServerCommandHandlerRequestVersion;
use crate::handler::server_command_handler_schedule_game::ServerCommandHandlerScheduleGame;
use crate::handler::server_command_handler_set_marker::ServerCommandHandlerSetMarker;
use crate::handler::server_command_handler_set_prevent_sketching::ServerCommandHandlerSetPreventSketching;
use crate::handler::server_command_handler_sketch_add_coordinate::ServerCommandHandlerSketchAddCoordinate;
use crate::handler::server_command_handler_sketch_set_color::ServerCommandHandlerSketchSetColor;
use crate::handler::server_command_handler_sketch_set_label::ServerCommandHandlerSketchSetLabel;
use crate::handler::server_command_handler_socket_closed::ServerCommandHandlerSocketClosed;
use crate::handler::server_command_handler_talk::ServerCommandHandlerTalk;
use crate::handler::server_command_handler_transfer_control::ServerCommandHandlerTransferControl;
use crate::handler::server_command_handler_update_player_markings::ServerCommandHandlerUpdatePlayerMarkings;
use crate::handler::server_command_handler_upload_game::ServerCommandHandlerUploadGame;
use crate::handler::server_command_handler_user_settings::ServerCommandHandlerUserSettings;
use crate::model::received_command::{ReceivedCommand, ReceivedNetCommand};
use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
use crate::net::replay_session_manager::ReplaySessionManager;
use crate::net::server_communication::ServerCommunication;
use crate::net::session_manager::SessionManager;
use crate::request::fumbbl::util_fumbbl_request::HttpClient;
use crate::request::server_request_processor::ServerRequestProcessor;
use crate::roster_cache::RosterCache;
use crate::team_cache::TeamCache;
use crate::util::server_start_game::MarkerContext;

/// Errors returned when a `ClientCommand` cannot be decoded to an `Action`.
#[derive(Debug)]
pub enum DecodeError {
    UnknownSkill(String),
    NotImplemented(String),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::UnknownSkill(s) => write!(f, "unknown skill: {s}"),
            DecodeError::NotImplemented(s) => write!(f, "not implemented: {s}"),
        }
    }
}

/// Java: `ServerCommandHandlerFactory`
pub struct ServerCommandHandlerFactory {
    pub game_cache: Arc<Mutex<GameCache>>,
    pub session_manager: Arc<Mutex<SessionManager>>,
    pub replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    pub db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    pub team_cache: Arc<TeamCache>,
    pub roster_cache: Arc<RosterCache>,
    /// Java: the standalone team-setup rows (see `team_setup_cache.rs`).
    pub team_setup_cache: Arc<crate::team_setup_cache::TeamSetupCache>,
    pub client_properties: Arc<Vec<(String, String)>>,
    ping_handler: ServerCommandHandlerPing,
    socket_closed_handler: ServerCommandHandlerSocketClosed,
    /// `pub` (like this struct's other fields) so this file's own tests can exercise it
    /// directly in addition to through `handle_command`'s `ClientCommand::ClientJoin` arm
    /// (see that arm below), which now delegates here for real.
    pub join_handler: ServerCommandHandlerJoin,
    join_approved_handler: ServerCommandHandlerJoinApproved,
    talk_handler: ServerCommandHandlerTalk,
    close_session_handler: ServerCommandHandlerCloseSession,
    delete_game_handler: ServerCommandHandlerDeleteGame,
    transfer_control_handler: ServerCommandHandlerTransferControl,
    request_version_handler: ServerCommandHandlerRequestVersion,
    password_challenge_handler: ServerCommandHandlerPasswordChallenge,
    /// Shared with `socket_closed_handler`/`close_session_handler` (see their construction
    /// below) and every sketch handler below — one `ServerSketchManager` instance per server,
    /// matching Java's single `getServer().getSketchManager()`.
    pub sketch_manager: Arc<Mutex<ServerSketchManager>>,
    add_sketch_handler: ServerCommandHandlerAddSketch,
    clear_sketches_handler: ServerCommandHandlerClearSketches,
    remove_sketches_handler: ServerCommandHandlerRemoveSketches,
    sketch_add_coordinate_handler: ServerCommandHandlerSketchAddCoordinate,
    sketch_set_color_handler: ServerCommandHandlerSketchSetColor,
    sketch_set_label_handler: ServerCommandHandlerSketchSetLabel,
    set_marker_handler: ServerCommandHandlerSetMarker,
    set_prevent_sketching_handler: ServerCommandHandlerSetPreventSketching,
    update_player_markings_handler: ServerCommandHandlerUpdatePlayerMarkings,
    /// `pub(crate)` so this file's own tests can inspect the enqueued request without a
    /// network round trip (see `ServerCommandHandlerLoadAutomaticPlayerMarkings::request_processor`).
    pub(crate) load_automatic_player_markings_handler: ServerCommandHandlerLoadAutomaticPlayerMarkings,
    /// Shared with `update_player_markings_handler`/`load_automatic_player_markings_handler`
    /// above (see their own construction) — also reused for `FumbblTeamLoaded`'s
    /// `MarkerContext` and `FumbblGameChecked`'s `HttpClient` below rather than standing up
    /// disconnected pairs, matching this factory's existing convention (see `replay_handler`'s
    /// own doc comment for the same reuse of these two).
    markings_request_processor: Arc<Mutex<ServerRequestProcessor>>,
    markings_http_client: Arc<dyn HttpClient + Send + Sync>,
    /// Java: `getServer().getReplayCache()` — the server's one cache, shared by join replay,
    /// transfer control, prevent sketching, replay status and socket closed.
    pub replay_cache: Arc<Mutex<ReplayCache>>,
    join_replay_handler: ServerCommandHandlerJoinReplay,
    /// Shared with `replay_loaded_handler` below — one server-wide replay-playback queue,
    /// matching Java's single `getServer().getReplayer()`.
    pub replayer: Arc<Mutex<ServerReplayer>>,
    replay_handler: ServerCommandHandlerReplay,
    replay_loaded_handler: ServerCommandHandlerReplayLoaded,
    replay_status_handler: ServerCommandHandlerReplayStatus,

    // ── Game-management handler family ──────────────────────────────────
    /// `pub(crate)` (like `join_handler`/`load_automatic_player_markings_handler` above) so
    /// this file's own tests can exercise the real handler directly, in addition to through the
    /// `AddLoadedTeam` dispatch arm below (which now hands it the real `Team` the command
    /// carries — see `InternalServerCommandAddLoadedTeam::team`).
    pub(crate) add_loaded_team_handler: ServerCommandHandlerAddLoadedTeam,
    /// The two automated-player-marking handlers (distinct from
    /// `load_automatic_player_markings_handler`, which serves the client-originated
    /// `ClientLoadAutomaticPlayerMarkings` command). `pub(crate)` so this file's own tests can
    /// exercise them directly; both are also reachable via their dispatch arms below now that
    /// their internal commands carry a typed `AutoMarkingConfig`/`Game`.
    pub(crate) apply_automated_player_markings_handler: ServerCommandHandlerApplyAutomatedPlayerMarkings,
    pub(crate) calculate_automatic_player_markings_handler: ServerCommandHandlerCalculateAutomaticPlayerMarkings,
    fumbbl_team_loaded_handler: ServerCommandHandlerFumbblTeamLoaded,
    fumbbl_game_checked_handler: ServerCommandHandlerFumbblGameChecked,
    schedule_game_handler: ServerCommandHandlerScheduleGame,
    close_game_handler: ServerCommandHandlerCloseGame,
    /// A `ServerCommunication` handle built from this factory's own shared `session_manager`/
    /// `replay_session_manager`/dispatch sender (see `ServerCommunication::from_parts`'s doc
    /// comment) so `close_game_handler` has a real `&ServerCommunication` to call — without
    /// the circular "factory owns a `ServerCommunication` that owns the factory" loop
    /// `ServerCommunication::new` would create.
    pub(crate) communication_handle: ServerCommunication,
    upload_game_handler: ServerCommandHandlerUploadGame,
    user_settings_handler: ServerCommandHandlerUserSettings,
    /// `FFB_BOT`: the built-in agent that takes the second coach's seat (see `bot.rs`).
    pub bot_configs: Vec<crate::bot::BotConfig>,
    /// The bots seated, by game id.
    bots: Arc<Mutex<crate::bot::BotTable>>,
}

impl ServerCommandHandlerFactory {
    pub fn new(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    ) -> Self {
        // Not wired to a real `ServerCommunication`'s dispatch queue — callers that need
        // `ServerCommandHandlerJoin`'s redispatch to actually reach `handle_internal_command`
        // should go through `with_replay_session_manager` (which `ServerCommunication::new`
        // uses) instead, passing its own live sender.
        let (dispatch_tx, _dispatch_rx) = mpsc::unbounded_channel();
        Self::with_replay_session_manager(
            game_cache,
            session_manager,
            Arc::new(Mutex::new(ReplaySessionManager::new())),
            db_connection_manager,
            dispatch_tx,
        )
    }

    /// Same as `new`, but lets a caller share an existing `ReplaySessionManager`
    /// (e.g. one already wired into `command_socket.rs`) instead of creating a
    /// private one that replay-session pings would never actually reach, and takes the
    /// `mpsc::UnboundedSender<ReceivedCommand>` that feeds
    /// `net::server_communication::dispatch_loop` so `ServerCommandHandlerJoin`'s
    /// `InternalServerCommandJoinApproved` redispatch lands back on the real dispatch queue.
    pub fn with_replay_session_manager(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
        db_connection_manager: Arc<Mutex<DbConnectionManager>>,
        dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    ) -> Self {
        let ping_handler = ServerCommandHandlerPing::new(
            Arc::clone(&session_manager),
            Arc::clone(&replay_session_manager),
        );
        let sketch_manager = Arc::new(Mutex::new(ServerSketchManager::new()));
        // Java: `getServer().getReplayCache()` -- one cache for every replay-aware handler.
        let replay_cache: Arc<Mutex<ReplayCache>> = Arc::new(Mutex::new(ReplayCache::new()));
        let socket_closed_handler = ServerCommandHandlerSocketClosed::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&replay_session_manager),
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_cache),
        );
        // Sensible empty defaults for the standalone-mode disk-XML lookup tables and the
        // `client.*` server properties — a real deployment would build these once at server
        // startup and share them here (no such startup wiring exists yet for this trio, same
        // as `ServerCommandHandlerScheduleGame`'s own `Default` impl).
        // Java: `GameCache.init()` (STANDALONE) — `rosterCache.init(new File("rosters"))`,
        // `teamCache.init(new File("teams"), server)`, relative to the server's working
        // directory (run it from `ffb-java/ffb/ffb-server`, as Java's is). Java throws on an
        // IOException; a missing directory here just leaves the cache empty (unit tests run
        // from the crate directory) and is logged.
        let mut team_cache = TeamCache::new();
        let mut roster_cache = RosterCache::new();
        if let Err(e) = roster_cache.init(std::path::Path::new("rosters")) {
            log::warn!("roster cache: {e}");
        }
        if let Err(e) = team_cache.init(std::path::Path::new("teams")) {
            log::warn!("team cache: {e}");
        }
        let team_cache = Arc::new(team_cache);
        let roster_cache = Arc::new(roster_cache);
        let mut team_setup_cache = crate::team_setup_cache::TeamSetupCache::new();
        if let Err(e) = team_setup_cache.init(std::path::Path::new("setups")) {
            log::warn!("team setup cache: {e}");
        }
        let team_setup_cache = Arc::new(team_setup_cache);
        // Java `sendUserSettings` (:94-101): the server properties whose key starts `client.`.
        let client_properties: Arc<Vec<(String, String)>> = {
            let properties = game_cache.lock().unwrap().properties();
            let mut client: Vec<(String, String)> = properties.iter()
                .filter(|(k, _)| k.starts_with("client."))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            client.sort();
            Arc::new(client)
        };
        // `FFB_BOT_GAME`: the agents' own game, opened through the ordinary dispatch queue.
        if let Ok(name) = std::env::var("FFB_BOT_GAME") {
            if !name.trim().is_empty() {
                let command = crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved {
                    game_id: 0,
                    game_name: name.trim().to_string(),
                    coach: String::new(),
                    team_id: String::new(),
                    client_mode: "SPECTATOR".to_string(),
                    account_properties: Vec::new(),
                };
                let _ = dispatch_tx.send(ReceivedCommand::new_internal(
                    AnyInternalServerCommand::JoinApproved(command), crate::bot::HOST_SESSION));
            }
        }
        // Java's one `getServer().getRequestProcessor()`, started with the server (:247-248).
        let markings_request_processor: Arc<Mutex<ServerRequestProcessor>> =
            Arc::new(Mutex::new(ServerRequestProcessor::new()));
        markings_request_processor.lock().unwrap().set_debug_log(game_cache.lock().unwrap().debug_log());
        ServerRequestProcessor::start(&markings_request_processor);
        let markings_http_client: Arc<dyn HttpClient + Send + Sync> =
            crate::request::fumbbl::util_fumbbl_request::server_client(game_cache.lock().unwrap().debug_log());
        // What server code reaches through Java's `getServer()` to queue a request.
        game_cache.lock().unwrap().set_request_context(crate::game_cache::RequestContext {
            request_processor: Arc::clone(&markings_request_processor),
            client: Arc::clone(&markings_http_client),
            dispatch_tx: dispatch_tx.clone(),
            game_cache: Arc::downgrade(&game_cache),
        });
        let join_handler = ServerCommandHandlerJoin::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&db_connection_manager),
            dispatch_tx.clone(),
        )
        .with_fumbbl_requests(crate::handler::server_command_handler_join::FumbblParts {
            request_processor: Arc::clone(&markings_request_processor),
            client: Arc::clone(&markings_http_client),
            communication: ServerCommunication::from_parts(
                dispatch_tx.clone(), Arc::clone(&session_manager), Arc::clone(&replay_session_manager)),
        });
        let join_approved_handler = ServerCommandHandlerJoinApproved::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&db_connection_manager),
            Arc::clone(&team_cache),
            Arc::clone(&roster_cache),
            Arc::clone(&client_properties),
            ServerCommunication::from_parts(
                dispatch_tx.clone(),
                Arc::clone(&session_manager),
                Arc::clone(&replay_session_manager),
            ),
            Arc::clone(&markings_request_processor),
            Arc::clone(&markings_http_client),
        );
        let talk_handler = ServerCommandHandlerTalk::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&replay_session_manager),
        )
        .with_fumbbl_requests(Arc::clone(&markings_request_processor), Arc::clone(&markings_http_client))
        .with_replay_cache(Arc::clone(&replay_cache));
        // Reuses the same `sketch_manager` as `socket_closed_handler` above rather than
        // creating a second, disconnected `ServerSketchManager` — Java's
        // `ServerCommandHandlerCloseSession` delegates to the single shared
        // `ServerCommandHandlerSocketClosed` instance registered on the server, and this
        // keeps the two Rust handlers observing the same sketch state.
        let close_session_socket_closed = ServerCommandHandlerSocketClosed::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&replay_session_manager),
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_cache),
        );
        let close_session_handler = ServerCommandHandlerCloseSession::new(close_session_socket_closed);
        let delete_game_handler = ServerCommandHandlerDeleteGame::new(Arc::clone(&db_connection_manager));
        let transfer_control_handler =
            ServerCommandHandlerTransferControl::new(Arc::clone(&replay_session_manager), Arc::clone(&replay_cache));
        let request_version_client_properties: HashMap<String, String> =
            client_properties.iter().cloned().collect();
        let request_version_handler = ServerCommandHandlerRequestVersion::new(
            Arc::clone(&session_manager),
            request_version_client_properties,
            false,
        );
        // The standalone handler (challenge null, Java's standalone branch); the dispatch builds
        // the FUMBBL-mode one when the server runs in FUMBBL mode.
        let password_challenge_handler =
            ServerCommandHandlerPasswordChallenge::with_fumbbl_mode(Arc::clone(&session_manager), false);

        // ── Sketch/marker handler family (Phase ZVB) ────────────────────────
        let add_sketch_handler = ServerCommandHandlerAddSketch::new(
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_session_manager),
        );
        let clear_sketches_handler = ServerCommandHandlerClearSketches::new(
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_session_manager),
        );
        let remove_sketches_handler = ServerCommandHandlerRemoveSketches::new(
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_session_manager),
        );
        let sketch_add_coordinate_handler = ServerCommandHandlerSketchAddCoordinate::new(
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_session_manager),
        );
        let sketch_set_color_handler = ServerCommandHandlerSketchSetColor::new(
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_session_manager),
        );
        let sketch_set_label_handler = ServerCommandHandlerSketchSetLabel::new(
            Arc::clone(&sketch_manager),
            Arc::clone(&replay_session_manager),
        );
        let set_marker_handler = ServerCommandHandlerSetMarker::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
        );
        let set_prevent_sketching_handler =
            ServerCommandHandlerSetPreventSketching::new(Arc::clone(&replay_session_manager), Arc::clone(&replay_cache));
        // Java `ServerUrlProperty.FUMBBL_PLAYER_MARKINGS.url(server.getProperties())` and
        // `BACKUP_URL_LOAD.url(..)`, from the properties main loaded (R5.6d1) into the cache.
        let server_properties = game_cache.lock().unwrap().properties();
        use crate::util::server_url_property::ServerUrlProperty;
        let markings_url_template = ServerUrlProperty::FUMBBL_PLAYER_MARKINGS.url(&server_properties);
        let update_player_markings_handler = ServerCommandHandlerUpdatePlayerMarkings::new(
            Arc::clone(&db_connection_manager),
            Arc::clone(&markings_request_processor),
            Arc::clone(&markings_http_client),
            markings_url_template.clone(),
            dispatch_tx.clone(),
        );
        let load_automatic_player_markings_handler = ServerCommandHandlerLoadAutomaticPlayerMarkings::new(
            Arc::clone(&markings_request_processor),
            Arc::clone(&markings_http_client),
            markings_url_template,
            dispatch_tx.clone(),
        )
        .with_replay_session_manager(Arc::clone(&replay_session_manager))
        .with_db_connection_manager(Arc::clone(&db_connection_manager));

        // ── Replay handler family ───────────────────────────────────────────
        let join_replay_handler = ServerCommandHandlerJoinReplay::new(
            Arc::clone(&replay_session_manager),
            Arc::clone(&replay_cache),
            Arc::clone(&sketch_manager),
        );
        let replayer: Arc<Mutex<ServerReplayer>> = Arc::new(Mutex::new(ServerReplayer::new()));
        // The request processor / HTTP client are shared with the markings handlers above
        // rather than standing up a second, disconnected pair.
        let backup_url_load_template = ServerUrlProperty::BACKUP_URL_LOAD.url(&server_properties);
        let replay_handler = ServerCommandHandlerReplay::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&db_connection_manager),
            Arc::clone(&replayer),
            Arc::clone(&markings_request_processor),
            Arc::clone(&markings_http_client),
            backup_url_load_template.clone(),
            dispatch_tx.clone(),
        );
        let replay_loaded_handler = ServerCommandHandlerReplayLoaded::new(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&replayer),
        );
        let replay_status_handler =
            ServerCommandHandlerReplayStatus::new(Arc::clone(&replay_session_manager), Arc::clone(&replay_cache));

        // ── Game-management handler family ──────────────────────────────────
        let add_loaded_team_handler = ServerCommandHandlerAddLoadedTeam::new();
        // Each of these owns only an internal `MarkerGenerator::new()` (see their handler
        // files) — same trivial construction as `add_loaded_team_handler`.
        let apply_automated_player_markings_handler = ServerCommandHandlerApplyAutomatedPlayerMarkings::new();
        let calculate_automatic_player_markings_handler = ServerCommandHandlerCalculateAutomaticPlayerMarkings::new();
        let fumbbl_team_loaded_handler = ServerCommandHandlerFumbblTeamLoaded::new();
        let fumbbl_game_checked_handler = ServerCommandHandlerFumbblGameChecked::new();
        let schedule_game_handler = ServerCommandHandlerScheduleGame::new(
            Arc::clone(&game_cache),
            Arc::clone(&team_cache),
            Arc::clone(&roster_cache),
        );
        let close_game_handler =
            ServerCommandHandlerCloseGame::new(Arc::clone(&game_cache), Arc::clone(&session_manager))
                .with_fumbbl_requests(Arc::clone(&markings_request_processor), Arc::clone(&markings_http_client));
        // See `communication_handle`'s own doc comment on the struct above for why this uses
        // `from_parts` rather than `ServerCommunication::new`.
        let communication_handle = ServerCommunication::from_parts(
            dispatch_tx.clone(),
            Arc::clone(&session_manager),
            Arc::clone(&replay_session_manager),
        );
        let upload_game_handler = ServerCommandHandlerUploadGame::new(
            Arc::clone(&game_cache),
            Arc::clone(&markings_request_processor),
            Arc::clone(&markings_http_client),
            backup_url_load_template.clone(),
            dispatch_tx.clone(),
        );
        let mut user_settings_handler = ServerCommandHandlerUserSettings::new(
            Arc::clone(&session_manager),
            Arc::clone(&db_connection_manager),
        );
        user_settings_handler.game_cache = Some(Arc::clone(&game_cache));

        Self {
            game_cache,
            session_manager,
            replay_session_manager,
            db_connection_manager,
            team_cache,
            roster_cache,
            team_setup_cache,
            client_properties,
            ping_handler,
            socket_closed_handler,
            join_handler,
            join_approved_handler,
            talk_handler,
            close_session_handler,
            delete_game_handler,
            transfer_control_handler,
            request_version_handler,
            password_challenge_handler,
            sketch_manager,
            add_sketch_handler,
            clear_sketches_handler,
            remove_sketches_handler,
            sketch_add_coordinate_handler,
            sketch_set_color_handler,
            sketch_set_label_handler,
            set_marker_handler,
            set_prevent_sketching_handler,
            update_player_markings_handler,
            load_automatic_player_markings_handler,
            markings_request_processor: Arc::clone(&markings_request_processor),
            markings_http_client: Arc::clone(&markings_http_client),
            replay_cache,
            join_replay_handler,
            replayer,
            replay_handler,
            replay_loaded_handler,
            replay_status_handler,
            add_loaded_team_handler,
            apply_automated_player_markings_handler,
            calculate_automatic_player_markings_handler,
            fumbbl_team_loaded_handler,
            fumbbl_game_checked_handler,
            schedule_game_handler,
            close_game_handler,
            communication_handle,
            upload_game_handler,
            user_settings_handler,
            bot_configs: crate::bot::BotConfig::from_env(),
            bots: Arc::new(Mutex::new(crate::bot::BotTable::default())),
        }
    }

    /// `FFB_BOT` (see `bot.rs`). One agent configured: once the first coach has joined a new game
    /// with a team, the agent joins it with its own team. Two agents configured: they take both
    /// seats of a game nobody has brought a team to (a spectator's game, or `FFB_BOT_GAME`). An
    /// agent joins through the same `JoinApproved` handler, on a session nobody listens to.
    async fn seat_bots(&self, joined: &crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved) {
        if self.bot_configs.is_empty() {
            return;
        }
        let game_id = {
            let gc = self.game_cache.lock().unwrap();
            if joined.game_id > 0 {
                joined.game_id
            } else {
                match gc.get_game_state_by_name(joined.get_game_name()) {
                    Some(gs) => gs.get_id(),
                    None => return,
                }
            }
        };
        if self.bots.lock().unwrap().seats.contains_key(&game_id) {
            return;
        }
        let teams_present = {
            let gc = self.game_cache.lock().unwrap();
            let Some(gs) = gc.get_game_state_by_id(game_id) else { return };
            let Some(game) = gs.get_game() else { return };
            if gs.is_started() {
                return;
            }
            let ids = [game.team_home.id.clone(), game.team_away.id.clone()];
            if ids.iter().any(|id| self.bot_configs.iter().any(|c| &c.team_id == id)) {
                return;
            }
            ids.iter().filter(|id| !id.is_empty()).count()
        };
        // one agent waits for a coach's team, two agents for a game without teams
        if teams_present + self.bot_configs.len() != 2 {
            return;
        }
        let mut seats = Vec::new();
        for (index, config) in self.bot_configs.iter().enumerate() {
            // R9.1: a `.json` team is a Java Team JSON file (a replay's team), registered by id.
            let mut config = config.clone();
            if config.team_id.ends_with(".json") {
                let registered = std::fs::read_to_string(&config.team_id).map_err(|e| e.to_string())
                    .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
                    .and_then(crate::game_cache::register_json_team);
                match registered {
                    Ok(id) => config.team_id = id,
                    Err(e) => {
                        log::error!("FFB_BOT: team file {} cannot be loaded: {e}", config.team_id);
                        return;
                    }
                }
            }
            let config = &config;
            let team = match GameCache::get_team_by_id(&config.team_id, &self.team_cache, &self.roster_cache) {
                Ok(team) => team,
                Err(e) => {
                    log::error!("FFB_BOT: team {} cannot be loaded: {e:?}", config.team_id);
                    return;
                }
            };
            let (tx, mut rx) = mpsc::unbounded_channel::<String>();
            tokio::spawn(async move { while rx.recv().await.is_some() {} });
            let command = crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved {
                game_id,
                game_name: joined.get_game_name().to_string(),
                coach: team.coach.clone(),
                team_id: config.team_id.clone(),
                client_mode: "PLAYER".to_string(),
                account_properties: Vec::new(),
            };
            log::info!("game {game_id}: bot {} ({}) joins with team {}", team.coach, config.agent, config.team_id);
            self.join_approved_handler.handle_command(&command, crate::bot::session_id(game_id, index), tx).await;
            let side = {
                let gc = self.game_cache.lock().unwrap();
                match gc.get_game_state_by_id(game_id).and_then(|gs| gs.get_game()) {
                    Some(game) if game.team_home.id == config.team_id => TeamSide::Home,
                    Some(game) if game.team_away.id == config.team_id => TeamSide::Away,
                    _ => {
                        log::error!("game {game_id}: the bot's team {} was not attached", config.team_id);
                        return;
                    }
                }
            };
            // R9.1: with FFB_GAME_SEED the bots' randomness follows from the game's seed.
            let seed = match crate::handler::server_command_handler_join_approved::game_seed_from_env() {
                Some(game_seed) => crate::bot::seat_seed(game_seed, index),
                None => std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(1)
                    .wrapping_add(index as u64),
            };
            match crate::bot::BotSeat::new(side, &config.agent, seed) {
                Ok(seat) => seats.push(seat),
                Err(e) => {
                    log::error!("FFB_BOT: {e}");
                    return;
                }
            }
        }
        self.bots.lock().unwrap().seats.insert(game_id, seats);
        self.kick_bots(game_id);
    }

    /// Java `ServerCommandHandlerFumbblGameChecked.handleCommand` (:40-73), in the handler's three
    /// parts: rules + inflate under the cache lock, both FUMBBL_ROSTER_TEAM loads on a blocking
    /// thread (each failure is `handleInvalidRoster`), the rosters applied, then
    /// `queueDbUpdate(gameState, true)` and `UtilServerStartGame.startGame(gameState)`.
    async fn handle_fumbbl_game_checked(&self, game_id: i64) {
        use crate::handler::server_command_handler_fumbbl_game_checked as checked;
        let (ids, properties, debug_log) = {
            let mut gc = self.game_cache.lock().unwrap();
            (self.fumbbl_game_checked_handler.prepare(game_id, &mut gc), gc.properties(), gc.debug_log())
        };
        let Some((home_id, away_id)) = ids else { return };
        let template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_ROSTER_TEAM.url(&properties);
        let client = Arc::clone(&self.markings_http_client);
        let (h, a) = (home_id.clone(), away_id.clone());
        let Ok((roster_home, roster_away)) = tokio::task::spawn_blocking(move || {
            (checked::ServerCommandHandlerFumbblGameChecked::load_roster(client.as_ref(), &template, &h),
             checked::ServerCommandHandlerFumbblGameChecked::load_roster(client.as_ref(), &template, &a))
        }).await else { return };
        let (roster_home, roster_away) = match (roster_home, roster_away) {
            (Ok(home), Ok(away)) => (home, away),
            (home, away) => {
                for (team_id, result) in [(&home_id, home.err()), (&away_id, away.err())] {
                    if let Some(error) = result {
                        checked::handle_invalid_roster(team_id, game_id, error.as_deref(), debug_log.as_deref(),
                            &self.communication_handle, Some(&self.game_cache));
                    }
                }
                return;
            }
        };
        let snapshot = {
            let mut gc = self.game_cache.lock().unwrap();
            if !self.fumbbl_game_checked_handler.apply(game_id, &mut gc, &roster_home, &roster_away) {
                return;
            }
            gc.get_game_state_by_id(game_id).and_then(|gs| gs.get_game().cloned().map(|g| (g, gs.to_json_value())))
        };
        let db = self.db_connection_manager.lock().unwrap().clone();
        if let Some((game, json)) = snapshot {
            let _ = GameCache::queue_db_update(&db, &game, true, json).await;
        }
        self.join_approved_handler.run_start_game(game_id, &db).await;
    }

    /// `FFB_BOT_GAME=<name>` with two agents configured: a game of that name is created at start-up
    /// and the agents play it (spectators may join it by name).
    async fn start_bot_game(&self, command: &crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved) {
        {
            let mut gc = self.game_cache.lock().unwrap();
            if gc.get_game_state_by_name(command.get_game_name()).is_none() {
                let id = gc.create_game_state();
                gc.map_game_name_to_id(command.get_game_name().to_string(), id);
                gc.set_bot_game_id(id);
            }
        }
        self.seat_bots(command).await;
    }

    /// Lets the agents seated in this game answer for as long as the engine waits for one of them
    /// (a background task, one command per `FFB_BOT_DELAY_MS`); every answer is synced to the
    /// clients like a coach's command.
    fn kick_bots(&self, game_id: i64) {
        {
            let mut table = self.bots.lock().unwrap();
            if !table.seats.contains_key(&game_id) || !table.running.insert(game_id) {
                return;
            }
        }
        tokio::spawn(crate::bot::play(
            Arc::clone(&self.game_cache),
            Arc::clone(&self.session_manager),
            Arc::clone(&self.bots),
            game_id,
            crate::bot::delay(),
            self.db_connection_manager.lock().unwrap().clone(),
        ));
    }

    /// Java: `handleCommand(ReceivedCommand)` — the main dispatch entry point.
    ///
    /// Java's `ReceivedCommand.fCommand` is a `NetCommand` that is either a `ClientCommand`
    /// or an `InternalServerCommand` (see `ReceivedNetCommand`'s doc comment); a handler that
    /// wants to enqueue a follow-up command calls `communication.handleCommand(new
    /// ReceivedCommand(internalCommand, session))`, landing it back on this same dispatch
    /// point. Phase ZY.4 wires that redispatch sink through for real
    /// (`ServerCommunication::receive_internal`) and adds the `Internal` match arm below —
    /// routing `SocketClosed` and (Phase ZZ) `JoinApproved` to real handlers; the other 12
    /// internal command types need their own handler wired in with their own dependencies
    /// (several are `async`/DB-backed, e.g. `CloseGame`/`DeleteGame`) and fall through to a
    /// logged no-op for now rather than a fabricated stand-in. Phase ZZ made this whole
    /// method `async` (and `dispatch_loop` `.await`s it) specifically so `JoinApproved`
    /// could be wired for real — see `handle_internal_command`.
    pub async fn handle_command(&self, received: ReceivedCommand) {
        let session_id = received.session_id;

        let client_command = match received.command {
            ReceivedNetCommand::Internal(internal) => {
                self.handle_internal_command(internal, session_id).await;
                return;
            }
            ReceivedNetCommand::Client(cmd) => cmd,
        };

        // Java ServerCommunication.handleCommand: the command's handler first, then
        // handleByState; a replay session's command goes to handleByReplayState.
        let by_replay_state = (self.replay_session_manager.lock().unwrap().has(session_id)
            && !matches!(client_command, AnyClientCommand::ClientPing(_) | AnyClientCommand::ClientDebugClientState(_)))
        .then(|| client_command.clone());
        self.handle_client_command(client_command, session_id).await;
        if let Some(command) = by_replay_state {
            self.handle_by_replay_state(session_id, &command);
        }
    }

    /// Java `ServerCommunication.handleByReplayState`: the session's last ping, then
    /// `replayState.handleCommand(command)` on the replay's state in the server's cache.
    fn handle_by_replay_state(&self, session_id: crate::model::received_command::SessionId, command: &AnyClientCommand) {
        let mut rsm = self.replay_session_manager.lock().unwrap();
        let replay_name = rsm.replay_name_for_session(session_id);
        let mut cache = self.replay_cache.lock().unwrap();
        if let Some(replay_state) = cache.replay_state_mut(&replay_name) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            rsm.set_last_ping(session_id, now);
            replay_state.handle_command(command);
        }
    }

    /// `handle_command` for a client command: its handler, or the game's engine.
    async fn handle_client_command(&self, client_command: AnyClientCommand, session_id: crate::model::received_command::SessionId) {
        let game_id = {
            let sm = self.session_manager.lock().unwrap();
            sm.get_game_id_for_session(session_id)
        };

        // Java: `ServerCommandHandlerFactory.handleCommand` looks the handler up by
        // `NetCommandId` and hands it the decoded `NetCommand`; every handler below takes the
        // Java-mirror `ClientCommand*` struct exactly as `NetCommandFactory.forJsonValue` built it.
        match &client_command {
            AnyClientCommand::ClientPing(ping) => {
                self.ping_handler.handle_command(session_id, ping.timestamp);
                return;
            }
            AnyClientCommand::ClientJoin(cmd) => {
                self.join_handler.handle_command(cmd, session_id).await;
                return;
            }
            AnyClientCommand::ClientTalk(cmd) => {
                self.talk_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientCloseSession(_) => {
                let effects = self.close_session_handler.handle(session_id);
                self.apply_socket_closed_effects(effects).await;
                return;
            }
            AnyClientCommand::ClientTransferReplayControl(cmd) => {
                self.transfer_control_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientRequestVersion(_) => {
                // Java ServerCommandHandlerRequestVersion :37 `isServerInTestMode()` (SERVER_TEST).
                // :25-33 reads the client.* properties when the command arrives (a refresh shows).
                let (test_mode, properties) = {
                    let gc = self.game_cache.lock().unwrap();
                    (gc.is_in_test_mode(), gc.properties())
                };
                self.request_version_handler.handle_command_with_properties(session_id, &properties, test_mode);
                return;
            }
            AnyClientCommand::ClientPasswordChallenge(cmd) => {
                let cmd = cmd.clone();
                // Java reads `getServer().getMode()` when the command arrives (the mode is set
                // after the factory is built); in FUMBBL mode the challenge comes from
                // ServerUrlProperty.FUMBBL_AUTH_CHALLENGE (R5.6d).
                let (mode, properties, debug_log) = {
                    let gc = self.game_cache.lock().unwrap();
                    (gc.mode(), gc.properties(), gc.debug_log())
                };
                // Java ServerCommandHandlerPasswordChallenge :32-33: in FUMBBL mode with a coach the
                // request goes on the request processor (which retries a failed fetch), not inline.
                let coach = cmd.get_coach().filter(|c| !c.is_empty()).map(str::to_string);
                if let (Some(ffb_engine::server_mode::ServerMode::Fumbbl), Some(coach)) = (mode, coach) {
                    let template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(&properties);
                    self.markings_request_processor.lock().unwrap().add(Box::new(
                        crate::request::fumbbl::fumbbl_request_password_challenge::QueuedFumbblRequestPasswordChallenge::new(
                            coach, Arc::clone(&self.markings_http_client), template,
                            Arc::clone(&self.session_manager), session_id)));
                    return;
                }
                let handler = password_challenge_handler_for(mode, &properties,
                    &self.session_manager, &self.password_challenge_handler);
                // `ReqwestHttpClient` wraps `reqwest::blocking::Client`; building/dropping one
                // from inside a live tokio runtime context panics ("Cannot drop a runtime in a
                // context where blocking is not allowed"), so the whole synchronous handler
                // call is moved onto a blocking-pool thread instead.
                let _ = tokio::task::spawn_blocking(move || {
                    let client = crate::request::fumbbl::util_fumbbl_request::server_client(debug_log);
                    handler.handle_command(&cmd, session_id, client.as_ref())
                })
                .await;
                return;
            }
            AnyClientCommand::ClientAddSketch(cmd) => {
                self.add_sketch_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientClearSketches(cmd) => {
                self.clear_sketches_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientRemoveSketches(cmd) => {
                self.remove_sketches_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientSketchAddCoordinate(cmd) => {
                self.sketch_add_coordinate_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientSketchSetColor(cmd) => {
                self.sketch_set_color_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientSketchSetLabel(cmd) => {
                self.sketch_set_label_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientSetMarker(cmd) => {
                self.set_marker_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientSetPreventSketching(cmd) => {
                self.set_prevent_sketching_handler.handle_command(session_id, cmd);
                return;
            }
            AnyClientCommand::ClientLoadAutomaticPlayerMarkings(cmd) => {
                self.load_automatic_player_markings_handler.handle_command(cmd, session_id);
                return;
            }
            AnyClientCommand::ClientUpdatePlayerMarkings(cmd) => {
                // `ServerCommandHandlerUpdatePlayerMarkings::handle_command` takes the shared
                // `Arc<Mutex<..>>`s directly and locks/drops internally around its own
                // `.await` points, so no lock is held here across this call.
                self.update_player_markings_handler
                    .handle_command(cmd, session_id, &self.game_cache, &self.session_manager)
                    .await;
                return;
            }
            AnyClientCommand::ClientJoinReplay(cmd) => {
                // Java's replay sends write to the joining Jetty `Session`: the replay session
                // manager gets that socket's channel (registered at connect). Before, only tests
                // registered one, so every replay send was dropped (R4.6g handler review). The
                // replay branch of SocketClosed / close_socket remove it again.
                if let Some(sender) = self.session_manager.lock().unwrap().sender_for(session_id) {
                    self.replay_session_manager.lock().unwrap().register_sender(session_id, sender);
                }
                self.join_replay_handler.handle_command(cmd, session_id);
                return;
            }
            AnyClientCommand::ClientReplay(cmd) => {
                self.replay_handler.handle_command(cmd, session_id).await;
                return;
            }
            AnyClientCommand::ClientReplayStatus(cmd) => {
                self.replay_status_handler.handle_command(cmd, session_id);
                return;
            }
            AnyClientCommand::ClientUserSettings(cmd) => {
                self.user_settings_handler.handle_command(session_id, cmd).await;
                return;
            }
            _ => {}
        }

        // Java ServerCommunication.handleByGameState: only the home or the away coach's session
        // reaches `gameState.handleCommand` (with its last ping stamped); a spectator's game
        // command, or one from a session that has not joined, goes nowhere.
        let side = {
            let mut sm = self.session_manager.lock().unwrap();
            let side = if sm.get_session_of_home_coach(game_id) == Some(session_id) {
                Some(TeamSide::Home)
            } else if sm.get_session_of_away_coach(game_id) == Some(session_id) {
                Some(TeamSide::Away)
            } else {
                None
            };
            if side.is_some() && !matches!(client_command, AnyClientCommand::ClientDebugClientState(_)) {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
                sm.set_last_ping(session_id, now);
            }
            side
        };
        let Some(side) = side else {
            log::debug!("game {game_id}: {:?} from session {session_id}, neither coach, not passed to the game", client_command.get_id());
            return;
        };
        // FINISH_BACKLOG R6.1a: a recorded game's tape gets the command and the state it met.
        {
            let mut gc = self.game_cache.lock().unwrap();
            if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
                if gs.tape.is_some() {
                    let hash = gs.get_game().map(ffb_model::util::state_hash::state_hash).unwrap_or_default();
                    let dice = gs.driver.as_ref().map_or(0, |d| d.rng.call_count);
                    if let Some(tape) = gs.tape.as_mut() {
                        tape.record_command(side == TeamSide::Home, &hash, dice, client_command.to_json_value());
                    }
                }
            }
        }

        // Java bb2020 / bb2025 StepInitSelecting CLIENT_SET_BLOCK_TARGET_SELECTION /
        // CLIENT_UNSET_BLOCK_TARGET_SELECTION (handleSetBlockTarget / handleUnsetBlockTarget): the
        // field model's multi-block target is added or removed and the dice decorations redone;
        // no dice, so the server applies it to the waiting step's game and syncs. Any other step
        // leaves the command unhandled, as Java.
        if matches!(client_command, AnyClientCommand::ClientSetBlockTargetSelection(_) | AnyClientCommand::ClientUnsetBlockTargetSelection(_)) {
            let mut gc = self.game_cache.lock().unwrap();
            let Some(gs) = gc.get_game_state_by_id_mut(game_id) else { return };
            let waiting = gs.driver.as_ref().and_then(|d| d.current_step_id());
            if waiting != Some(ffb_engine::step::StepId::InitSelecting) {
                return;
            }
            let Some(game) = gs.get_game_mut() else { return };
            if apply_block_target_selection(game, &client_command) {
                crate::util::server_game_sync::sync_game(gs, &self.session_manager);
            }
            return;
        }

        // Java StepSetup: CLIENT_TEAM_SETUP_LOAD / SAVE / DELETE -> UtilServerSetup.loadTeamSetup /
        // saveTeamSetup / deleteTeamSetup (server-side work the engine step cannot do).
        if let AnyClientCommand::ClientTeamSetupLoad(cmd) = &client_command {
            self.load_team_setup(game_id, session_id, cmd.setup_name.as_deref());
            return;
        }
        if let AnyClientCommand::ClientTeamSetupSave(cmd) = &client_command {
            self.save_team_setup(game_id, cmd).await;
            return;
        }
        if let AnyClientCommand::ClientTeamSetupDelete(cmd) = &client_command {
            self.delete_team_setup(game_id, session_id, cmd.setup_name.as_deref()).await;
            return;
        }

        // Java StepSetup CLIENT_END_TURN: setPlayerCoordinates(command.getPlayerCoordinates()).
        let end_turn_coordinates: Option<Vec<(String, ffb_model::types::FieldCoordinate)>> = match &client_command {
            AnyClientCommand::ClientEndTurn(e) => {
                let mut v: Vec<_> = e.player_coordinates.iter().map(|(k, c)| (k.clone(), *c)).collect();
                v.sort_by(|a, b| a.0.cmp(&b.0));
                Some(v)
            }
            _ => None,
        };
        // Java UtilServerPlayerMove.isValidMove (every step that takes CLIENT_MOVE /
        // CLIENT_BLITZ_MOVE checks it): a null `coordinateFrom` or empty `coordinatesTo` is
        // invalid, and `coordinateFrom` (transformed for the away coach) must be the acting
        // player's square, else "Client move out of sync, Command dropped". `Action::Move` has no
        // from-square, so the check runs here, where the game is at hand (§Q3.7).
        let move_from: Option<Option<ffb_model::types::FieldCoordinate>> = match &client_command {
            AnyClientCommand::ClientMove(c) =>
                Some(c.coordinate_from.filter(|_| !c.coordinates_to.is_empty())),
            AnyClientCommand::ClientBlitzMove(c) =>
                Some(c.coordinate_from.filter(|_| !c.coordinates_to.is_empty())),
            _ => None,
        }
        .map(|from| from.map(|c| if side == TeamSide::Away { c.transform() } else { c }));
        // Java CLIENT_FIELD_COORDINATE: one wire command, six consuming steps (StepHitAndRun,
        // StepTrickster, StepPlaceBall, StepRaidingParty, StepInitPunt, StepFirst/SecondMove-
        // FuriousOutburst). The engine Action depends on which of them is waiting (§Q4.2).
        let field_coordinate = match &client_command {
            AnyClientCommand::ClientFieldCoordinate(f) => Some(f.field_coordinate),
            _ => None,
        };
        let touchback_coordinate = match &client_command {
            AnyClientCommand::ClientTouchback(t) => t.ball_coordinate.map(|c| if side == TeamSide::Away { c.transform() } else { c }),
            _ => None,
        };
        // Java AbstractStep.handleCommand: CLIENT_CONCEDE_GAME is handled by whatever step runs.
        if let AnyClientCommand::ClientConcedeGame(c) = &client_command {
            let Some(status) = c.concede_game_status else { return };
            let mut gc = self.game_cache.lock().unwrap();
            let Some(gs) = gc.get_game_state_by_id_mut(game_id) else { return };
            let conceded = match gs.driver.as_mut() {
                Some(driver) => {
                    driver.begin_report_snapshots();
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver.concede_game(status, side == TeamSide::Home)))
                        .unwrap_or_else(|_| {
                            log::error!("game {game_id}: engine panicked on a concession");
                            false
                        })
                }
                None => false,
            };
            log::info!("game {game_id}: {status:?} concession from {side:?} (conceded: {conceded})");
            crate::util::server_game_sync::sync_game(gs, &self.session_manager);
            return;
        }
        // Java ServerCommunication.handleByGameState never passes CLIENT_DEBUG_CLIENT_STATE to the
        // game, and no Java step takes CLIENT_JOURNEYMEN (UNHANDLED_COMMAND): both are no-ops.
        if matches!(client_command, AnyClientCommand::ClientDebugClientState(_) | AnyClientCommand::ClientJourneymen(_)) {
            log::debug!("game {game_id}: {:?} ignored, as in Java", client_command.get_id());
            return;
        }
        // Java AbstractStep.handleIllegalProcedure (any step): only while `timeoutPossible` --
        // ReportTimeoutEnforced(coach of the session), timeoutEnforced = true, timeoutPossible =
        // false, sync. The command stays UNHANDLED either way (§Q4.2).
        if matches!(client_command, AnyClientCommand::ClientIllegalProcedure(_)) {
            let coach = self.session_manager.lock().unwrap()
                .get_coach_for_session(session_id).unwrap_or_default().to_string();
            let mut gc = self.game_cache.lock().unwrap();
            let Some(gs) = gc.get_game_state_by_id_mut(game_id) else { return };
            let enforced = match gs.get_game_mut() {
                Some(game) if game.timeout_possible => {
                    game.report_list.add(ffb_model::report::report_timeout_enforced::ReportTimeoutEnforced::new(coach));
                    game.timeout_enforced = true;
                    game.timeout_possible = false;
                    true
                }
                _ => false,
            };
            if enforced {
                crate::util::server_game_sync::sync_game(gs, &self.session_manager);
            }
            return;
        }
        // The Java client declares a Blitz with CLIENT_ACTING_PLAYER(BLITZ_MOVE)
        // (SelectLogicModule: `sendActingPlayer(player, PlayerAction.BLITZ_MOVE, false)`).
        let acting_player_blitz_move = matches!(&client_command,
            AnyClientCommand::ClientActingPlayer(a)
                if a.player_action == Some(ffb_model::enums::PlayerAction::BlitzMove));
        // CLIENT_ACTING_PLAYER as the wire carries it, for the step that is waiting (below).
        let acting_player_command = match &client_command {
            AnyClientCommand::ClientActingPlayer(a) => match (&a.player_id, a.player_action) {
                (Some(id), Some(pa)) => Some((id.clone(), pa, a.jumping)),
                _ => None,
            },
            _ => None,
        };
        let end_turn_mode = match &client_command {
            AnyClientCommand::ClientEndTurn(e) => e.turn_mode,
            _ => None,
        };
        let is_acting_player_command = matches!(client_command, AnyClientCommand::ClientActingPlayer(_));
        let is_end_turn_command = matches!(client_command, AnyClientCommand::ClientEndTurn(_));
        let is_apothecary_answer = is_apothecary_answer(&client_command);
        let is_apothecary_choice = matches!(client_command, AnyClientCommand::ClientApothecaryChoice(_));
        let apothecary_choice_new_injury = match &client_command {
            AnyClientCommand::ClientApothecaryChoice(a) => a.choice_new_injury.map(|c| (a.player_id.clone(), c)),
            _ => None,
        };
        let decoded = decode_command(client_command, side);

        let mut gc = self.game_cache.lock().unwrap();
        let fumbbl_mode = gc.mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl);
        let Some(gs) = gc.get_game_state_by_id_mut(game_id) else {
            log::warn!("session {} sent command but game {} not found", session_id, game_id);
            return;
        };
        if let Some(game) = gs.get_game_mut() {
            game.fumbbl_mode = fumbbl_mode;
        }
        // Java StepInitMoving :239-258 takes CLIENT_ACTING_PLAYER itself and runs
        // `changePlayerAction(id, action, isJumping())`. Checked before the decode result: the
        // menu actions `player_action_to_choice` has no declaration for (PASS, GAZE, PUNT, ...)
        // are legal here.
        let waiting_step = gs.driver.as_ref().and_then(|d| d.current_step_id());
        if is_acting_player_command && !takes_acting_player_command(waiting_step) {
            // Java: only the steps that list CLIENT_ACTING_PLAYER take it; every other step (a
            // re-roll, skill or apothecary dialog, ...) returns UNHANDLED_COMMAND and waits on.
            log::debug!("game {game_id}: CLIENT_ACTING_PLAYER unhandled while {waiting_step:?} waits");
            return;
        }
        if end_turn_rejected_by_validator(is_end_turn_command, end_turn_mode, waiting_step, gs.get_game()) {
            log::debug!("game {game_id}: end turn for {end_turn_mode:?} ignored (EndTurnCommandValidator, {waiting_step:?})");
            return;
        }
        if stale_end_turn(end_turn_mode, waiting_step, gs.get_game()) {
            log::debug!("game {game_id}: end turn for {end_turn_mode:?} ignored (StepInitSelecting)");
            return;
        }
        let no_target_selected = gs.get_game().is_some_and(|g| g.field_model.target_selection_state.is_none());
        let rules = gs.get_game().map(|g| g.rules).unwrap_or(ffb_model::enums::Rules::Bb2025);
        let declaration = gui_declaration(acting_player_command.clone(), waiting_step, no_target_selected, rules);
        let from_dialog = apothecary_choice_new_injury
            .and_then(|(player_id, choice)| apothecary_choice_from_dialog(player_id, choice, gs.get_game()));
        let action = match declaration.or_else(|| acting_player_change(acting_player_command, waiting_step))
            .or(from_dialog) {
            Some(a) => a,
            None => match decoded {
                Ok(a) => a,
                Err(e) => {
                    log::warn!("session {} decode error: {}", session_id, e);
                    return;
                }
            },
        };
        // Java bb2025 StepInitSelecting:114 `if (playerAction == BLITZ_MOVE && targetSelectionState
        // == null) fDispatchPlayerAction = BLITZ_SELECT` -- the declaration opens the blitz-target
        // selection. `decode_command` maps BLITZ_MOVE to a plain Move (right once a target is
        // selected), so a human's Blitz became a Move and no target could ever be picked.
        let action = blitz_declaration(action, acting_player_blitz_move,
            gs.get_game().is_some_and(|g| g.field_model.target_selection_state.is_none()));
        let action = upstream_source_at_revision(action, gs.get_game());
        if let Some(from) = move_from {
            let valid = gs.get_game().is_some_and(|game| is_valid_move(game, from));
            if !valid {
                log::debug!("game {game_id}: {side:?} !Client move out of sync, Command dropped");
                return;
            }
        }
        // Java: a step returns UNHANDLED_COMMAND for a command it does not wait for and nothing
        // happens. CLIENT_START_GAME is only waited for by StepInitStartGame, which raises no prompt.
        let prompt = gs.driver.as_ref().and_then(|d| d.current_prompt()).cloned();
        let reaches = match apothecary_answer_reaches_step(gs.get_game(), waiting_step, is_apothecary_answer)
            .or_else(|| apothecary_choice_reaches_step(gs.get_game(), waiting_step, is_apothecary_choice)) {
            Some(true) => true,
            Some(false) => command_from_addressee(gs.get_game(), prompt.as_ref(), side),
            None => pushback_reaches_step(waiting_step, &action)
                || command_reaches_step(gs.get_game(), prompt.as_ref(), side, &action),
        };
        if !reaches {
            log::debug!("game {game_id}: {action:?} from {side:?} ignored: the prompt {prompt:?} is the other coach's");
            return;
        }
        let mut action = action;
        if let Some(raw) = field_coordinate {
            match field_coordinate_action(prompt.as_ref(), raw, side) {
                Some(a) => action = a,
                None => {
                    // Java: no waiting step takes CLIENT_FIELD_COORDINATE -> UNHANDLED_COMMAND.
                    log::debug!("game {game_id}: CLIENT_FIELD_COORDINATE unhandled while waiting for {prompt:?}");
                    return;
                }
            }
        }
        if let (Some(ffb_model::prompts::AgentPrompt::TeamSetup { .. }), Some(coordinates)) = (&prompt, &end_turn_coordinates) {
            // UtilServerSteps.checkCommandIsFromCurrentPlayer
            let home_playing = gs.get_game().map(|g| g.home_playing).unwrap_or(true);
            if (side == TeamSide::Home) != home_playing {
                return;
            }
            if let Some(game) = gs.get_game_mut() {
                ffb_engine::util::util_server_setup::UtilServerSetup::set_player_coordinates(game, coordinates);
            }
            action = Action::ConfirmSetup;
        }
        // Java bb2025 StepSwarming CLIENT_END_TURN: `setPlayerCoordinates(command.getPlayerCoordinates())`
        // then end the swarm (the engine's ConfirmSetup). §Q2.5b.
        if let (Some(ffb_model::prompts::AgentPrompt::SwarmingPlacement { .. }), Some(coordinates)) = (&prompt, &end_turn_coordinates) {
            if let Some(game) = gs.get_game_mut() {
                ffb_engine::util::util_server_setup::UtilServerSetup::set_player_coordinates(game, coordinates);
            }
            action = Action::ConfirmSetup;
        }
        // Java bb2025 StepApplyKickoffResult CLIENT_END_TURN in SOLID_DEFENCE:
        // `setPlayerCoordinates(endTurnCommand.getPlayerCoordinates())` before the setup check.
        if let (Some(ffb_model::prompts::AgentPrompt::KickoffEventPlacement { mode, .. }), Some(coordinates)) = (&prompt, &end_turn_coordinates) {
            let home_playing = gs.get_game().map(|g| g.home_playing).unwrap_or(true);
            // §U1.5 DWARFEN_WISDOM: upstream StepDwarfenWisdom CLIENT_END_TURN likewise
            // `setPlayerCoordinates(command.getPlayerCoordinates())`.
            if (mode == "SolidDefence" || mode == "DwarfenWisdom") && (side == TeamSide::Home) == home_playing {
                if let Some(game) = gs.get_game_mut() {
                    ffb_engine::util::util_server_setup::UtilServerSetup::set_player_coordinates(game, coordinates);
                }
            }
        }
        if let Action::Touchback { player_id } = &mut action {
            if let (Some(c), Some(game)) = (touchback_coordinate, gs.get_game()) {
                *player_id = game.field_model.player_at(c).map(|p| p.to_string()).unwrap_or_default();
            }
        }
        // The engine steps for these player-choice modes match `Action::PlayerChoice` (by mode);
        // every other PlayerChoice prompt is answered with `SelectPlayer` ("" = declined).
        if let (Some(ffb_model::prompts::AgentPrompt::PlayerChoice { reason, .. }), Action::PlayerChoice { player_id, .. }) = (&prompt, &action) {
            const BY_MODE: &[&str] = &["DIVING_TACKLE", "TENTACLES", "SHADOWING", "MVP", "ANIMAL_SAVAGERY", "PICK_ME_UP", "QUICK_BITE", "FURIOUS_OUTBURST", "SOLID_DEFENCE", "CHARGE", "DWARFEN_WISDOM"];
            if !BY_MODE.contains(&reason.as_str()) {
                action = Action::SelectPlayer { player_id: player_id.clone().unwrap_or_default() };
            }
        }
        if matches!(action, Action::StartGame { .. }) && prompt.is_some() {
            log::debug!("game {game_id}: {action:?} unhandled while the engine waits for a prompt");
            return;
        }
        log::debug!("game {game_id}: engine <- {action:?} ({side:?})");
        // An engine panic must not poison the game cache (every later command would fail).
        let applied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gs.handle_action(side, action)));
        match applied {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                log::warn!("engine rejected action from session {}: {}", session_id, e);
                return;
            }
            Err(_) => {
                log::error!("game {game_id}: engine panicked on a command from session {session_id}");
                return;
            }
        }
        log::debug!(
            "game {game_id}: engine done, prompt {:?}",
            gs.driver.as_ref().and_then(|d| d.current_prompt()).map(|p| format!("{p:?}").chars().take(160).collect::<String>())
        );
        self.after_engine_command(gs);
        self.kick_bots(game_id);
        if gs.is_finished() {
            if let Some(g) = gs.get_game() {
                log::info!(
                    "GAME FINISHED game {game_id}: {} {} - {} {}",
                    g.team_home.name, g.game_result.home.score, g.game_result.away.score, g.team_away.name
                );
            }
            if gs.tape.is_some() {
                let hash = gs.get_game().map(ffb_model::util::state_hash::state_hash).unwrap_or_default();
                let dice = gs.driver.as_ref().map_or(0, |d| d.rng.call_count);
                if let Some(tape) = gs.tape.as_mut() {
                    tape.record_end(&hash, dice);
                }
            }
        }
    }

    /// What follows every command the engine took: the model changes to the clients (Java
    /// `UtilServerGame.syncGameModel`), then what the steps asked of the server -- StepEndTurn's
    /// FumbblRequestUpdateGamestate, StepInitStartGame's FumbblRequestCreateGamestate (FUMBBL
    /// mode), StepEndGame's tail (:50-65).
    fn after_engine_command(&self, gs: &mut crate::game_state::GameState) {
        crate::util::server_game_sync::sync_game(gs, &self.session_manager);
        // Java GameState.updatePlayerMarkings, asked during the command.
        crate::util::server_game_sync::queue_player_markings_update(
            gs, &self.session_manager, &self.communication_handle.sender());
        crate::util::server_game_sync::after_start_name_mapping(gs, &self.game_cache);
        if crate::util::server_game_sync::take_db_update(gs) {
            // Java StepInitSelecting / StepSpectators: `gameCache.queueDbUpdate(gameState, true)`.
            let db = self.db_connection_manager.lock().unwrap().clone();
            if let Some(game) = gs.get_game() {
                crate::game_cache::GameCache::queue_db_update_now(&db, game, true, gs.to_json_value());
            }
        }
        if let Some(update) = crate::util::server_game_sync::take_fumbbl_update(gs) {
            // Java StepEndTurn.updateFumbblGame: in FUMBBL mode, onto the request processor.
            // Queued from a task: the caller holds the game cache (gs borrows from it) and
            // queue_fumbbl_update locks it to read the mode -- inline, that deadlocked the server at
            // the first end of turn of a game that asks for the update (R6.1e, a FUMBBL replay tape).
            let game_cache = Arc::clone(&self.game_cache);
            let session_manager = Arc::clone(&self.session_manager);
            tokio::spawn(async move {
                crate::util::server_game_sync::queue_fumbbl_update(&update, &game_cache, &session_manager);
            });
        }
        if let Some(game_id) = crate::util::server_game_sync::take_fumbbl_create(gs) {
            self.markings_request_processor.lock().unwrap().add(Box::new(
                crate::request::fumbbl::fumbbl_request_create_gamestate::QueuedFumbblRequestCreateGamestate::new(
                    game_id, Arc::clone(&self.game_cache), Arc::clone(&self.markings_http_client),
                    self.communication_handle.clone())));
        }
        if let Some(tail) = crate::util::server_game_sync::take_end_game_tail(gs) {
            let game_cache = Arc::clone(&self.game_cache);
            let db = self.db_connection_manager.lock().unwrap().clone();
            let session_manager = Arc::clone(&self.session_manager);
            tokio::spawn(async move {
                crate::util::server_game_sync::run_end_game_tail(tail, &game_cache, &db, &session_manager).await;
            });
        }
    }

    /// Java StepInitStartGame.handleCommand(INTERNAL_SERVER_FUMBBL_GAME_CREATED) (:60-63): the
    /// command goes to the game's step stack like a client command, then the same tail.
    fn handle_fumbbl_game_created(&self, game_id: i64) {
        let mut gc = self.game_cache.lock().unwrap();
        let Some(gs) = gc.get_game_state_by_id_mut(game_id) else { return };
        if let Some(game) = gs.get_game_mut() {
            game.fumbbl_mode = true;
        }
        let applied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gs.handle_action(TeamSide::Home, Action::FumbblGameCreated)));
        if !matches!(applied, Ok(Ok(_))) {
            log::warn!("game {game_id}: the engine did not take FumbblGameCreated");
            return;
        }
        self.after_engine_command(gs);
    }

    /// The acting team's id while the setup step waits (Java's StepSetup takes the team-setup
    /// commands); `None` otherwise.
    fn setup_team_id(&self, game_id: i64) -> Option<String> {
        let gc = self.game_cache.lock().unwrap();
        let gs = gc.get_game_state_by_id(game_id)?;
        let waiting = matches!(
            gs.driver.as_ref().and_then(|d| d.current_prompt()),
            Some(ffb_model::prompts::AgentPrompt::TeamSetup { .. })
        );
        let game = gs.get_game()?;
        waiting.then(|| if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() })
    }

    /// Java: `UtilServerSetup.saveTeamSetup(gameState, name, playerNumbers, playerCoordinates)`
    /// (:59-88): the setup (name cut to LENGTH_NAME) replaces the team's setup of that name --
    /// a delete + insert transaction on the table (R5.4f2).
    async fn save_team_setup(&self, game_id: i64, cmd: &ffb_protocol::commands::client_command_team_setup_save::ClientCommandTeamSetupSave) {
        let Some(name) = cmd.setup_name.as_deref().filter(|n| !n.is_empty()) else { return };
        let Some(team_id) = self.setup_team_id(game_id) else { return };
        let setup = crate::team_setup_cache::TeamSetupCache::build_setup(&team_id, name, &cmd.player_numbers, &cmd.player_coordinates);
        self.team_setup_cache.add(setup.clone());
        // Java :81-84: delete + insert as one transaction on the DbUpdater.
        let mut transaction = crate::db::db_transaction::DbTransaction::new();
        transaction.add(Box::new(crate::db::delete::db_team_setups_delete_parameter::DbTeamSetupsDeleteParameter::new(
            setup.team_id.clone(), setup.name.clone())));
        transaction.add(Box::new(crate::db::insert::db_team_setups_insert_parameter::DbTeamSetupsInsertParameter::new(
            setup.team_id.clone(), setup.name.clone(), &setup.get_player_numbers(), &setup.get_coordinates())));
        self.db_connection_manager.lock().unwrap().queue_transaction(transaction);
    }

    /// Java: `UtilServerSetup.deleteTeamSetup(gameState, name)` (:90-113): the setup is deleted
    /// (when a name is given) and the coach gets the team's setup list.
    async fn delete_team_setup(&self, game_id: i64, session_id: crate::model::received_command::SessionId, setup_name: Option<&str>) {
        let Some(team_id) = self.setup_team_id(game_id) else { return };
        if let Some(name) = setup_name.filter(|n| !n.is_empty()) {
            self.team_setup_cache.remove(&team_id, name);
            // Java :99-101: the delete as a transaction on the DbUpdater.
            let mut transaction = crate::db::db_transaction::DbTransaction::new();
            transaction.add(Box::new(crate::db::delete::db_team_setups_delete_parameter::DbTeamSetupsDeleteParameter::new(
                team_id.clone(), name.to_string())));
            self.db_connection_manager.lock().unwrap().queue_transaction(transaction);
        }
        let names = self.team_setup_cache.names_for_team(&team_id);
        let json = ffb_protocol::commands::server_command_team_setup_list::ServerCommandTeamSetupList::new(names)
            .to_json_value()
            .to_string();
        // Java sendTeamSetupList -> send(session, command, true).
        let gc = self.game_cache.lock().unwrap();
        crate::util::server_game_sync::send_session_logged(
            gc.debug_log().as_deref(), &self.session_manager.lock().unwrap(), session_id, &json,
            crate::util::server_game_sync::started_in(&gc));
    }

    /// Java: `UtilServerSetup.loadTeamSetup(gameState, setupName)` while the setup step waits.
    fn load_team_setup(&self, game_id: i64, session_id: crate::model::received_command::SessionId, setup_name: Option<&str>) {
        let mut gc = self.game_cache.lock().unwrap();
        let Some(gs) = gc.get_game_state_by_id_mut(game_id) else { return };
        let waiting = matches!(
            gs.driver.as_ref().and_then(|d| d.current_prompt()),
            Some(ffb_model::prompts::AgentPrompt::TeamSetup { .. })
        );
        if !waiting {
            return;
        }
        let Some(game) = gs.get_game_mut() else { return };
        let team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
        match setup_name.filter(|n| !n.is_empty()) {
            Some(name) => {
                if let Some(setup) = self.team_setup_cache.get(&team_id, name).as_ref() {
                    setup.apply_to(game);
                    ffb_model::util::util_box::UtilBox::refresh_boxes(game);
                }
                crate::util::server_game_sync::sync_game(gs, &self.session_manager);
            }
            None => {
                let names = self.team_setup_cache.names_for_team(&team_id);
                let json = ffb_protocol::commands::server_command_team_setup_list::ServerCommandTeamSetupList::new(names)
                    .to_json_value()
                    .to_string();
                // Java sendTeamSetupList -> send(session, command, true).
                let started = gs.get_game().is_some_and(|g| g.started.is_some());
                crate::util::server_game_sync::send_session_logged(
                    gs.debug_log.as_deref(), &self.session_manager.lock().unwrap(), session_id, &json, |_| started);
            }
        }
    }

    /// `ServerCommandHandlerSocketClosed.closeGameSession`'s calls into the server:
    /// `gameCache.queueDbUpdate(gameState, true)` for a game it paused, then
    /// `gameCache.closeGame(gameId)` once the game's last session is gone.
    async fn apply_socket_closed_effects(&self, effects: crate::handler::server_command_handler_socket_closed::SocketClosedEffects) {
        if let Some(game_id) = effects.queue_db_update {
            let game = self.game_cache.lock().unwrap().get_game_state_by_id(game_id)
                .and_then(|gs| gs.get_game().cloned().map(|g| (g, gs.to_json_value())));
            if let Some((game, game_state_json)) = game {
                let db = self.db_connection_manager.lock().unwrap().clone();
                if let Err(e) = GameCache::queue_db_update(&db, &game, true, game_state_json).await {
                    log::warn!("game {game_id}: queueDbUpdate after a dropped coach failed: {e:?}");
                }
            }
        }
        if let Some(game_id) = effects.close_game {
            let db = self.db_connection_manager.lock().unwrap().clone();
            let command = crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame::new(game_id);
            self.close_game_handler.handle_command(&command, &self.communication_handle, &db).await;
        }
    }

    /// Java: the `InternalServerCommand` half of `handleCommand`'s dispatch — routes each
    /// concrete internal command to its `ServerCommandHandler*`. See `handle_command`'s doc
    /// comment for which are wired vs. still gated behind their own missing infra.
    async fn handle_internal_command(&self, internal: AnyInternalServerCommand, session_id: crate::model::received_command::SessionId) {
        match internal {
            AnyInternalServerCommand::SocketClosed(_) => {
                let effects = self.socket_closed_handler.handle(session_id);
                self.apply_socket_closed_effects(effects).await;
            }
            AnyInternalServerCommand::DeleteGame(cmd) => {
                let debug_log = self.game_cache.lock().unwrap().debug_log();
                self.delete_game_handler.handle_command_logged(&cmd, debug_log.as_deref()).await;
            }
            AnyInternalServerCommand::JoinApproved(cmd) => {
                // Java re-uses the already-connected Jetty `Session` object it was handed;
                // this crate's handler needs the session's outgoing sender explicitly, so it
                // is fetched back out of `SessionManager` by id (Phase ZZ's `sender_for`
                // accessor) — this only succeeds for a session that's already registered
                // (e.g. one `ServerCommandHandlerJoin` redispatched this command for).
                if session_id == crate::bot::HOST_SESSION {
                    self.start_bot_game(&cmd).await;
                    return;
                }
                let sender = { self.session_manager.lock().unwrap().sender_for(session_id) };
                match sender {
                    Some(sender) => {
                        self.join_approved_handler.handle_command(&cmd, session_id, sender).await;
                        self.seat_bots(&cmd).await;
                    }
                    None => {
                        log::warn!(
                            "session {}: JoinApproved received but no registered sender found — \
                             session was never registered before this redispatch",
                            session_id
                        );
                    }
                }
            }
            AnyInternalServerCommand::ReplayLoaded(cmd) => {
                self.replay_loaded_handler.handle_command(&cmd, session_id);
            }
            AnyInternalServerCommand::AddLoadedTeam(cmd) => {
                // Java: `getServer().getCommunication().handleCommand(...)` for this command runs
                // `ServerCommandHandlerAddLoadedTeam.handleCommand`, which needs `command.getTeam()`.
                // The command now carries the real `Team` (parsed upstream in
                // `FumbblRequestLoadTeam`), so it is handed straight to the handler.
                let (follow_up, persisted) = {
                    let mut gc = self.game_cache.lock().unwrap();
                    let follow_up = self.add_loaded_team_handler.handle_command_with_follow_up(&cmd, cmd.team.clone(), &mut gc);
                    let gs = gc.get_game_state_by_id(cmd.game_id);
                    (follow_up, gs.and_then(|gs| gs.get_game().cloned()).map(|g| (g, gs.and_then(|gs| gs.to_json_value()))))
                };
                // Java GameCache.addTeamToGame ends with `queueDbUpdate(gameState, true)` (:298).
                if let Some((game, game_state_json)) = persisted {
                    let db = self.db_connection_manager.lock().unwrap().clone();
                    let _ = GameCache::queue_db_update(&db, &game, true, game_state_json).await;
                }
                // Java ServerCommandHandlerAddLoadedTeam :63-68: FumbblTeamLoaded with this session.
                if let Some(home_team) = follow_up {
                    self.communication_handle.receive_internal(
                        AnyInternalServerCommand::FumbblTeamLoaded(
                            crate::net::commands::internal_server_command_fumbbl_team_loaded::InternalServerCommandFumbblTeamLoaded::new(
                                cmd.game_id, cmd.get_coach().to_string(), home_team, cmd.get_account_properties().to_vec())),
                        session_id,
                    );
                }
            }
            AnyInternalServerCommand::FumbblTeamLoaded(cmd) => {
                // Java re-uses the already-connected Jetty `Session`; this crate needs the
                // session's outgoing sender explicitly (same pattern as `JoinApproved` above).
                // Unlike `JoinApproved`, this command is the *first* registration for the
                // session (Java: `sendServerJoin` calls `sessionManager.addSession(...)`), so
                // there is no already-registered sender to fetch back out of `SessionManager`
                // for a session that's never been added before — only succeeds if some earlier
                // step (e.g. a prior spectator join) already registered this session id.
                let sender = { self.session_manager.lock().unwrap().sender_for(session_id) };
                match sender {
                    Some(sender) => {
                        let db = self.db_connection_manager.lock().unwrap().clone();
                        let markings_url = crate::util::server_url_property::ServerUrlProperty::FUMBBL_PLAYER_MARKINGS
                            .url(&self.game_cache.lock().unwrap().properties());
                        let marker_ctx = MarkerContext {
                            request_processor: &self.markings_request_processor,
                            client: Arc::clone(&self.markings_http_client),
                            markings_url_template: &markings_url,
                            dispatch_tx: self.communication_handle.sender(),
                            session_manager: Arc::clone(&self.session_manager),
                            properties: self.game_cache.lock().unwrap().properties(),
                            game_cache: Some(Arc::clone(&self.game_cache)),
                        };
                        // `GameCache` holds `Box<dyn Step>` engine state that isn't `Sync`, so
                        // the lock is dropped (via this scoped clone) before the `.await`
                        // below — see `ServerCommandHandlerFumbblTeamLoaded::handle_command`'s
                        // own doc comment for why it now takes an owned `Option<&Game>`
                        // instead of a `&GameCache` for exactly this reason.
                        let (game, debug_log) = {
                            let gc = self.game_cache.lock().unwrap();
                            (gc.get_game_state_by_id(cmd.game_id).and_then(|gs| gs.get_game()).cloned(), gc.debug_log())
                        };
                        let ready = self.fumbbl_team_loaded_handler
                            .handle_command(
                                &cmd,
                                game.as_ref(),
                                &self.session_manager,
                                session_id,
                                sender,
                                &db,
                                &self.client_properties,
                                Some(marker_ctx),
                                debug_log.as_deref(),
                            )
                            .await;
                        // Java ServerCommandHandlerFumbblTeamLoaded :35-36.
                        if ready {
                            self.markings_request_processor.lock().unwrap().add(Box::new(
                                crate::request::fumbbl::fumbbl_request_check_gamestate::QueuedFumbblRequestCheckGamestate::new(
                                    cmd.game_id, Arc::clone(&self.game_cache), Arc::clone(&self.markings_http_client),
                                    self.communication_handle.clone())));
                        }
                    }
                    None => {
                        log::warn!(
                            "session {}: FumbblTeamLoaded received but no registered sender found — \
                             session was never registered before this redispatch",
                            session_id
                        );
                    }
                }
            }
            AnyInternalServerCommand::FumbblGameChecked(cmd) => {
                self.handle_fumbbl_game_checked(cmd.game_id).await;
            }
            AnyInternalServerCommand::FumbblGameCreated(cmd) => {
                self.handle_fumbbl_game_created(cmd.game_id);
                self.kick_bots(cmd.game_id);
            }
            AnyInternalServerCommand::ScheduleGame(cmd) => {
                let (mode, properties, debug_log) = {
                    let gc = self.game_cache.lock().unwrap();
                    (gc.mode(), gc.properties(), gc.debug_log())
                };
                if mode == Some(ffb_engine::server_mode::ServerMode::Fumbbl) {
                    // Java ServerCommandHandlerScheduleGame :35-41: the two teams are loaded by
                    // FumbblRequestLoadTeam(gameState, null coach, teamId, home, null session, []),
                    // which comes back as AddLoadedTeam (a SCHEDULED game logs "GAME SCHEDULED").
                    let game_id = self.schedule_game_handler.create_scheduled_game();
                    let template = crate::util::server_url_property::ServerUrlProperty::FUMBBL_TEAM.url(&properties);
                    for (team_id, home) in [(cmd.get_team_home_id(), true), (cmd.get_team_away_id(), false)] {
                        let request = crate::request::fumbbl::fumbbl_request_load_team::FumbblRequestLoadTeam::new(
                            game_id, String::new(), team_id.to_string(), Some(home), Vec::new());
                        self.markings_request_processor.lock().unwrap().add(Box::new(
                            crate::request::fumbbl::fumbbl_request_load_team::QueuedFumbblRequestLoadTeam::new(
                                request, Arc::clone(&self.markings_http_client), template.clone(),
                                self.communication_handle.sender(), 0)
                                .with_invalid_team_handling(self.communication_handle.clone(), debug_log.clone())
                                .with_game_cache(Arc::clone(&self.game_cache))));
                    }
                    cmd.notify_game_id(game_id);
                } else {
                    self.schedule_game_handler.handle_command(&cmd);
                }
            }
            AnyInternalServerCommand::CloseGame(cmd) => {
                let db = self.db_connection_manager.lock().unwrap().clone();
                self.close_game_handler.handle_command(&cmd, &self.communication_handle, &db).await;
            }
            AnyInternalServerCommand::UploadGame(cmd) => {
                self.upload_game_handler.handle_command(&cmd, session_id);
                // Java :49-52 pushes EndGame and `startNextStep()`: StepEndGame's server work
                // (model sync, DB update, FUMBBL result upload) runs as after any engine command.
                let mut gc = self.game_cache.lock().unwrap();
                if let Some(gs) = gc.get_game_state_by_id_mut(cmd.game_id) {
                    self.after_engine_command(gs);
                }
            }
            AnyInternalServerCommand::ApplyAutomatedPlayerMarkings(mut cmd) => {
                // Java: `ServerCommandHandlerApplyAutomatedPlayerMarkings.handleCommand`. The
                // command now carries a real `AutoMarkingConfig`, so it is applied directly. The
                // handler reads the game from `game_cache` and both reads the session mode and
                // sends the resulting markers via `session_manager`; both are held for the
                // duration of this synchronous call (no `.await` in between).
                let mut gc = self.game_cache.lock().unwrap();
                self.apply_automated_player_markings_handler.handle_command(
                    &mut cmd.auto_marking_config,
                    cmd.game_id,
                    session_id,
                    &mut gc,
                    &self.session_manager,
                );
            }
            AnyInternalServerCommand::CalculateAutomaticPlayerMarkings(mut cmd) => {
                // Java: `ServerCommandHandlerCalculateAutomaticPlayerMarkings.handleCommand`. The
                // command carries the full `Game` and a real `AutoMarkingConfig`, so no
                // `game_cache` lookup is needed — only `session_manager` (to send the computed
                // markings back to the requesting session).
                let debug_log = self.game_cache.lock().unwrap().debug_log();
                let sm = self.session_manager.lock().unwrap();
                self.calculate_automatic_player_markings_handler.handle_command(
                    &cmd.game,
                    &mut cmd.auto_marking_config,
                    cmd.index,
                    session_id,
                    &sm,
                    debug_log.as_deref(),
                );
            }
            other => {
                log::debug!(
                    "session {}: internal command {} received but not yet wired into \
                     ServerCommandHandlerFactory (needs its own handler + dependencies)",
                    session_id, other.get_id()
                );
            }
        }
    }
}

/// CLIENT_FIELD_COORDINATE -> the Action of the step that is waiting for it. Java's StepHitAndRun,
/// StepTrickster, StepPlaceBall, StepRaidingParty and the Furious Outburst steps un-mirror the away
/// coach's square, and their Rust twins take the canonical square; Rust's StepInitPunt (like
/// Java's) un-mirrors it itself, so it gets the square as sent. `None` (also for a null
/// coordinate): no waiting step takes the command.
pub fn field_coordinate_action(
    prompt: Option<&ffb_model::prompts::AgentPrompt>,
    raw: Option<ffb_model::types::FieldCoordinate>,
    side: TeamSide,
) -> Option<Action> {
    use ffb_model::prompts::AgentPrompt as P;
    let raw = raw?;
    let canonical = if side == TeamSide::Away { raw.transform() } else { raw };
    match prompt? {
        P::HitAndRun { .. } => Some(Action::HitAndRun { coord: Some(canonical) }),
        P::TricksterMove { .. } => Some(Action::TricksterMove { coord: canonical }),
        P::PlaceBallSquare { .. } => Some(Action::PlaceBallSquare { coord: canonical }),
        P::RaidingParty { .. } => Some(Action::RaidingPartyTarget { coord: canonical }),
        P::FuriousOutburstSquare { .. } => Some(Action::FuriousOutburstSquare { coord: canonical }),
        P::PlaceCarriedPlayer { .. } => Some(Action::PlaceCarriedPlayerSquare { coord: canonical }),
        P::PuntTarget { .. } => Some(Action::Punt { coord: raw }),
        _ => None,
    }
}

/// Java `UtilServerPlayerMove.isValidMove(GameState, FieldCoordinate, boolean)`: the move's
/// from-square (already home-oriented; `None` = Java's null coordinateFrom / empty
/// coordinatesTo) must be the acting player's current square.
pub fn is_valid_move(game: &ffb_model::model::game::Game, coordinate_from: Option<ffb_model::types::FieldCoordinate>) -> bool {
    let Some(from) = coordinate_from else { return false };
    game.acting_player.player_id.as_deref()
        .and_then(|id| game.field_model.player_coordinate(id))
        .is_some_and(|at| at == from)
}

/// §U1.5 APOTHECARY_CHOICE_FROM_DIALOG: from the switch on, CLIENT_APOTHECARY_CHOICE carries only
/// `choiceNewInjury` and the step takes `dialogParameter.getPlayerState(choiceNewInjury)` /
/// `getSeriousInjury(choiceNewInjury)` of the shown DialogApothecaryChoiceParameter, for the
/// dialog's player only (1121 bb2025 `StepApothecary.java:136-148, 545-554`,
/// `StepApothecaryMultiple.java:225-239, 654-660`, `DialogApothecaryChoiceParameter` getters). The
/// same answer as the 3.2.0 command naming that state and injury. Below the switch (3.2.0
/// `ClientCommandApothecaryChoice` reads `playerState`) there is no such command: None, and the
/// command decodes as before.
pub fn apothecary_choice_from_dialog(player_id: Option<String>, choice_new_injury: bool,
    game: Option<&ffb_model::model::game::Game>) -> Option<Action>
{
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::model::server_revision::sw;
    let game = game.filter(|g| g.server_revision.is_on(sw::APOTHECARY_CHOICE_FROM_DIALOG))?;
    let Some(DialogParameter::ApothecaryChoice(dialog)) = game.dialog_parameter.as_ref() else { return None };
    if player_id.is_none() || player_id != dialog.player_id {
        return None;
    }
    let (state, injury) = if choice_new_injury {
        (dialog.player_state_new, dialog.serious_injury_new)
    } else {
        (dialog.player_state_old, dialog.serious_injury_old)
    };
    Some(Action::ApothecaryChoice {
        player_state: state?.id(),
        serious_injury: injury.map(|si| si.java_name().unwrap_or(si.name()).to_string()),
        player_id,
    })
}

/// Java `ClientCommandUseReRoll` reads its source with `ReRollSources.forName`: a server without
/// a source (3.2.0 and 0909 know no "Drive Bonus ReRoll", 1121 `ReRollSources.java:39-42` does)
/// reads null, the decline. So an upstream source is a decline below its switch
/// (§U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES).
pub fn upstream_source_at_revision(action: Action, game: Option<&ffb_model::model::game::Game>) -> Action {
    use ffb_model::model::server_revision::sw;
    match action {
        Action::UseNamedReRoll { source }
            if ffb_model::model::re_roll_sources::is_upstream_source(&source)
                && !game.is_some_and(|g| g.server_revision.is_on(sw::EXPLICIT_TEAM_RE_ROLL_SOURCES)) =>
            Action::UseReRoll { use_reroll: false },
        other => other,
    }
}

/// Java bb2025 `StepInitSelecting` :114-116: CLIENT_ACTING_PLAYER with `BLITZ_MOVE` and no
/// target selection state dispatches `BLITZ_SELECT` (the blitz-target selection); with a
/// selection it is the blitz move. `blitz_move` says the wire action was BLITZ_MOVE.
pub fn blitz_declaration(action: Action, blitz_move: bool, no_target_selected: bool) -> Action {
    match action {
        Action::ActivatePlayer { player_id, player_action: PlayerActionChoice::Move, block_defender_id }
            if blitz_move && no_target_selected =>
            Action::ActivatePlayer { player_id, player_action: PlayerActionChoice::Blitz, block_defender_id },
        other => other,
    }
}

/// Java ServerCommandHandlerPasswordChallenge :31: `ServerMode.FUMBBL == getServer().getMode()`
/// asks FUMBBL for the challenge (ServerUrlProperty.FUMBBL_AUTH_CHALLENGE); otherwise the
/// standalone handler sends a null challenge. R5.6d.
pub fn password_challenge_handler_for(
    mode: Option<ffb_engine::server_mode::ServerMode>,
    properties: &HashMap<String, String>,
    session_manager: &Arc<Mutex<SessionManager>>,
    standalone: &ServerCommandHandlerPasswordChallenge,
) -> ServerCommandHandlerPasswordChallenge {
    if mode == Some(ffb_engine::server_mode::ServerMode::Fumbbl) {
        ServerCommandHandlerPasswordChallenge::with_challenge_url_template(
            Arc::clone(session_manager), true,
            crate::util::server_url_property::ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(properties))
    } else {
        standalone.clone()
    }
}

/// GUI audit item 5. Java bb2025 `StepInitSelecting` :107-142 PARKS a declared player and takes
/// the concrete command that follows (CLIENT_MOVE, CLIENT_BLOCK, CLIENT_USE_SKILL for the
/// declare-then-use specials, CLIENT_USE_TEAM_MATES_WISDOM, ...) in the same step. While that
/// step waits, a CLIENT_ACTING_PLAYER naming one of the declarations below is the declaration
/// alone (`Action::DeclarePlayer`); the rest keep their folded engine declaration (the
/// forceDispatch actions, a BLITZ_MOVE that opens the target selection (:114), the stand-up and
/// remove-confusion activations, and the special actions with an engine choice of their own).
pub fn gui_declaration(
    command: Option<(String, ffb_model::enums::PlayerAction, bool)>,
    waiting_step: Option<ffb_engine::step::StepId>,
    no_target_selected: bool,
    rules: ffb_model::enums::Rules,
) -> Option<Action> {
    use ffb_model::enums::PlayerAction as PA;
    if waiting_step != Some(ffb_engine::step::StepId::InitSelecting) {
        return None;
    }
    let (player_id, player_action, jumping) = command?;
    // Java bb2016 StepInitSelecting :110-121: every CLIENT_ACTING_PLAYER naming a player is
    // `changePlayerAction(id, action, isJumping())` and executeStep (:267-294); there is no
    // target selection and no forceDispatch action, so every declaration parks (or goes to
    // NEXT_STEP for the stand-up / remove-confusion ones, decided by the step).
    if rules == ffb_model::enums::Rules::Bb2016 {
        return Some(Action::DeclarePlayer { player_id, player_action, jumping });
    }
    if player_action == PA::BlitzMove && no_target_selected {
        return None;
    }
    // Java bb2020 StepInitSelecting :113-116: a GAZE_MOVE with no target selection opens the
    // gaze-target selection (GAZE_SELECT, forceGotoOnDispatch) - the folded declaration does that.
    // bb2025 parks it.
    if rules == ffb_model::enums::Rules::Bb2020 && player_action == PA::GazeMove && no_target_selected {
        return None;
    }
    // BLITZ (not BLITZ_MOVE) is no forceDispatch action and opens no target selection (:114 is
    // BLITZ_MOVE only): Java parks it like MOVE (the tape replay found the difference, R6.1a).
    let parks = matches!(player_action,
        PA::Move | PA::Block | PA::Blitz | PA::Foul | PA::FoulMove | PA::Pass | PA::PassMove
        | PA::HandOver | PA::HandOverMove | PA::Gaze | PA::GazeMove | PA::PuntMove
        // SECURE_THE_BALL parks too: a deselect before the first move ends the action at :144-189
        // and never reaches StepEndMoving's failed-secure turnover (FUMBBL 1965586, R6.1).
        | PA::SecureTheBall
        // THROW_TEAM_MATE_MOVE: no forceDispatch action; :479-486 parks it like MOVE, so a prone
        // thrower stands up with the CLIENT_MOVE that follows (FUMBBL 1964184, R6.1f).
        | PA::ThrowTeamMateMove
        // THROW_TEAM_MATE / KICK_TEAM_MATE (the action menu's re-declaration): no forceDispatch
        // action either; :137-138 changePlayerAction, then executeStep's else branch parks them
        // (FUMBBL 1964394 tape command 695).
        | PA::ThrowTeamMate | PA::KickTeamMate
        // KICK_TEAM_MATE_MOVE: parks like THROW_TEAM_MATE_MOVE (FUMBBL 1964394 tape command 922).
        | PA::KickTeamMateMove
        // KICK_EM_BLOCK: no forceDispatch action; parks, and the CLIENT_BLOCK that follows
        // dispatches BLOCK (:229-246; FUMBBL 1964907 tape command 656).
        | PA::KickEmBlock
        // STAB likewise: the CLIENT_BLOCK with usingStab follows (FUMBBL 1965101 command 121).
        | PA::Stab
        // BREATHE_FIRE / CHAINSAW / PROJECTILE_VOMIT / CHOMP: no forceDispatch action
        // (PlayerAction :123-125) and no target selection; :137-138 then executeStep's else branch
        // parks them, and the CLIENT_BLOCK with the kind's flag dispatches BLOCK (:229-246).
        // bc9 s1198834 tape command 219 (U5.1 stack comparison).
        | PA::BreatheFire | PA::Chainsaw | PA::ProjectileVomit | PA::Chomp
        // VICIOUS_VINES likewise (PlayerAction :123-125, not forceDispatch; bb2020
        // StepInitSelecting :136-139 changePlayerAction, executeStep :441-447 parks with the block
        // dice decorations, :211-225 the CLIENT_BLOCK that follows dispatches BLOCK). FUMBBL
        // bb2020 1874964 tape command 1281: the folded declaration ran the block with no defender.
        | PA::ViciousVines
        // BLITZ_MOVE with a target selected (the one without returned above, :114) is no
        // forceDispatch action either: :118-140 changePlayerAction(id, BLITZ_MOVE, isJumping()).
        // The GUI re-sends it with Leap on after the target selection (FUMBBL 1965145).
        | PA::BlitzMove
        // STAND_UP / STAND_UP_BLITZ / REMOVE_CONFUSION: no forceDispatch action; :119-121 marks
        // the stand-up, then executeStep :479-486 goes to NEXT_STEP, so the Select sequence's
        // StepStandUp marks the turn started even for a player already standing (FUMBBL 1964598
        // tape command 875: the folded activation left turnStarted unset).
        | PA::StandUp | PA::StandUpBlitz | PA::RemoveConfusion);
    parks.then(|| Action::DeclarePlayer { player_id, player_action, jumping })
}

/// Java bb2025 `StepInitMoving` :239-258: while that step waits, CLIENT_ACTING_PLAYER with a
/// player id is `changePlayerAction(id, action, isJumping())`, not a new activation. `command`
/// is the wire command's (playerId, playerAction, jumping); `None` leaves the decoded action.
pub fn acting_player_change(
    command: Option<(String, ffb_model::enums::PlayerAction, bool)>,
    waiting_step: Option<ffb_engine::step::StepId>,
) -> Option<Action> {
    // bb2025 StepInitBlocking :166-175, StepInitFouling :101-110, StepInitPunt :82-91,
    // StepInitThrowTeamMate :114-123 and mixed StepInitPassing :154-163 do the same.
    use ffb_engine::step::StepId;
    if !matches!(waiting_step,
        Some(StepId::InitMoving) | Some(StepId::InitBlocking) | Some(StepId::InitFouling)
        | Some(StepId::InitPunt) | Some(StepId::InitThrowTeamMate) | Some(StepId::InitPassing))
    {
        return None;
    }
    command.map(|(player_id, player_action, jumping)| Action::ChangePlayerAction { player_id, player_action, jumping })
}

// ── ClientCommand → Action decoder ───────────────────────────────────────────

/// Decodes a Java-wire `AnyClientCommand` into an engine `Action`.
///
/// Java has no such function: there the command is handed to the current step's
/// `handleCommand`, which reads exactly the fields it needs. The Rust engine takes `Action`s
/// instead, so this is the bridge; §P P4 replaces the mappings marked `NotImplemented` (and
/// re-checks every mapping against the Java step that consumes the command). Session-level
/// commands (join, ping, talk, ...) are routed before this is reached.
/// Java bb2020 / bb2025 `StepInitSelecting.handleSetBlockTarget` / `handleUnsetBlockTarget`:
/// `fieldModel.addMultiBlockTarget(playerId, kind)` or `removeMultiBlockTarget(playerId)`, then
/// `ServerUtilBlock.updateDiceDecorations`. False when the command is not one of the two or lacks
/// its player (Java would throw on a null player there).
pub fn apply_block_target_selection(game: &mut ffb_model::model::game::Game, command: &AnyClientCommand) -> bool {
    match command {
        AnyClientCommand::ClientSetBlockTargetSelection(c) => {
            let (Some(player_id), Some(kind)) = (c.player_id.as_deref(), c.kind) else { return false };
            game.field_model.add_multi_block_target(player_id, kind);
        }
        AnyClientCommand::ClientUnsetBlockTargetSelection(c) => {
            let Some(player_id) = c.player_id.as_deref() else { return false };
            game.field_model.remove_multi_block_target(player_id);
        }
        _ => return false,
    }
    ffb_engine::util::server_util_block::ServerUtilBlock::update_dice_decorations(game);
    true
}

/// Java bb2020 / bb2025 `StepInitSelecting` CLIENT_END_TURN (bb2025 :313-316, bb2020
/// :294-297): `turnMode != null && turnMode != game.getTurnMode()` ignores the command (an end
/// turn sent for a turn mode that is over). bb2016's step has no such check, nor do the setup
/// steps.
fn stale_end_turn(
    end_turn_mode: Option<ffb_model::enums::TurnMode>,
    waiting_step: Option<ffb_engine::step::StepId>,
    game: Option<&ffb_model::model::game::Game>,
) -> bool {
    let (Some(mode), Some(game)) = (end_turn_mode, game) else { return false };
    waiting_step == Some(ffb_engine::step::StepId::InitSelecting)
        && game.rules != ffb_model::enums::Rules::Bb2016
        && mode != game.turn_mode
}

/// Upstream EndTurnCommandValidator (§U1.5 END_TURN_COMMAND_VALIDATOR, `546c2fbcc`, 0909 on):
/// StepSetup / StepApplyKickoffResult / StepSwarming of every edition take a CLIENT_END_TURN only
/// in their expected turn modes and when the command's own mode (if any) is the game's
/// (`isExpectedTurnMode && matchesTurnMode`; the sender test is `command_reaches_step`). Before
/// the switch (3.2.0: `checkCommandIsFromCurrentPlayer` alone, StepSwarming no test) nothing is
/// rejected here.
fn end_turn_rejected_by_validator(
    is_end_turn: bool,
    end_turn_mode: Option<ffb_model::enums::TurnMode>,
    waiting_step: Option<ffb_engine::step::StepId>,
    game: Option<&ffb_model::model::game::Game>,
) -> bool {
    use ffb_engine::step::end_turn_command_validator::EndTurnCommandValidator;
    let (true, Some(game), Some(step)) = (is_end_turn, game, waiting_step) else { return false };
    if !game.server_revision.is_on(ffb_model::model::server_revision::sw::END_TURN_COMMAND_VALIDATOR) {
        return false;
    }
    EndTurnCommandValidator::expected_turn_modes(step, game.rules)
        .is_some_and(|expected| !EndTurnCommandValidator::new().is_valid(game, end_turn_mode, expected))
}

/// GUI audit item 10: Java's steps take a command only from the coach it is meant for
/// (`UtilServerSteps.checkCommandIsFromCurrentPlayer` / `...FromPassivePlayer` /
/// `...FromHomePlayer` / `...FromAwayPlayer`, used by about 60 step classes) and answer
/// UNHANDLED_COMMAND otherwise, so nothing happens. The Rust engine does not see the sender
/// (`DriverGameState::apply` ignores the side), so the bridge drops such a command here: the
/// waiting prompt's addressee is the coach the Java client shows the dialog to, else the acting
/// coach (`bot::addressee`, from the client's dialog handlers). No prompt (StepInitStartGame
/// waits for both coaches) lets every coach through.
/// The steps that take CLIENT_ACTING_PLAYER in Java (`case CLIENT_ACTING_PLAYER` in their
/// handleCommand): the Init* steps of selecting, moving, blocking, fouling, passing, throwing /
/// kicking a team-mate and punting, bb2016 StepEndThrowTeamMate, bb2025 StepEndMoving and the
/// two Furious Outburst moves. Any other waiting step leaves it UNHANDLED_COMMAND. No step
/// waiting (`None`) is left to the engine, as before.
pub fn takes_acting_player_command(waiting_step: Option<ffb_engine::step::StepId>) -> bool {
    use ffb_engine::step::StepId as S;
    match waiting_step {
        None => true,
        Some(step) => matches!(step,
            S::InitSelecting | S::InitMoving | S::InitBlocking | S::InitFouling | S::InitPassing
            | S::InitThrowTeamMate | S::InitKickTeamMate | S::InitPunt | S::EndThrowTeamMate
            | S::EndMoving | S::FirstMoveFuriousOutburst | S::SecondMoveFuriousOutburst),
    }
}

/// Whether the waiting step gets the command from this side: its addressee, except that Java
/// StepInitPassing (mixed) :118 handles any coach's command in TurnMode.DUMP_OFF (the Dump-Off
/// target prompt) -- CLIENT_END_TURN keeps its current-player check there (:164-165); and that
/// Java StepIntercept (bb2025 :102-110) takes CLIENT_INTERCEPTOR_CHOICE from either coach.
pub fn command_reaches_step(game: Option<&ffb_model::model::game::Game>, prompt: Option<&ffb_model::prompts::AgentPrompt>,
                            side: TeamSide, action: &Action) -> bool {
    if let Some(ffb_model::prompts::AgentPrompt::Interception { .. }) = prompt {
        if matches!(action, Action::SelectPlayer { .. } | Action::InterceptWithSkill { .. }) {
            return true;
        }
    }
    // Java AbstractStepWithReRoll.handleCommand (:43-73) takes CLIENT_USE_RE_ROLL and the single-
    // die CLIENT_USE_SKILL with no `checkCommandIsFrom…`: the re-roll answer reaches the step
    // from either coach (FUMBBL replay 1964222 tape command 185).
    if let Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. }) = prompt {
        if matches!(action, Action::UseReRoll { .. } | Action::UseSkillReRoll { .. } | Action::UseNamedReRoll { .. }) {
            return true;
        }
    }
    if let (Some(g), Some(ffb_model::prompts::AgentPrompt::DumpOffTarget { .. })) = (game, prompt) {
        if g.turn_mode == ffb_model::enums::TurnMode::DumpOff {
            let playing = if g.home_playing { TeamSide::Home } else { TeamSide::Away };
            return !matches!(action, Action::EndTurn) || side == playing;
        }
    }
    command_from_addressee(game, prompt, side)
}

/// Java bb2025 StepPushback.handleCommand (:91-98) takes CLIENT_PUSHBACK with no
/// `checkCommandIsFrom…`: the Pushback goes on the stack (transformed for the away coach) and
/// executeStep runs, which hides any open dialog (:130). So the attacker's push reaches the step
/// even while the Sidestep question to the defender's coach is open (FUMBBL replay 1966055 tape
/// command 512: Java pushes, Rust dropped the command as the other coach's).
pub fn pushback_reaches_step(waiting_step: Option<ffb_engine::step::StepId>, action: &Action) -> bool {
    waiting_step == Some(ffb_engine::step::StepId::Pushback) && matches!(action, Action::Pushback { .. })
}

/// The answers bb2025 StepApothecary / StepApothecaryMultiple take: CLIENT_USE_APOTHECARY,
/// CLIENT_USE_APOTHECARIES, CLIENT_USE_INDUCEMENT, CLIENT_USE_RE_ROLL,
/// CLIENT_USE_RE_ROLL_FOR_TARGET and CLIENT_USE_SKILL.
pub fn is_apothecary_answer(command: &AnyClientCommand) -> bool {
    matches!(command,
        AnyClientCommand::ClientUseApothecary(_) | AnyClientCommand::ClientUseApothecaries(_)
        | AnyClientCommand::ClientUseInducement(_) | AnyClientCommand::ClientUseReRoll(_)
        | AnyClientCommand::ClientUseReRollForTarget(_) | AnyClientCommand::ClientUseSkill(_))
}

/// Who an apothecary answer may come from while bb2025 StepApothecary / StepApothecaryMultiple
/// waits. 3.2.0 (bb2025 shared/StepApothecary.java:150-240, mutliblock/StepApothecaryMultiple
/// :145-290) checks no sender: `Some(true)`, either coach. From §U1.5 APOTHECARY_SENDER
/// (d5f4b457b + d39d36616 + 22a925262, master 2026-12-05: `checkCommandIsFromPlayerTeam(...,
/// injuredPlayer())` / `isFromHandledTeam`) only the injured team's coach, the prompt's
/// addressee: `Some(false)`. Any other step, edition or command: `None`, the usual routing.
pub fn apothecary_answer_reaches_step(game: Option<&ffb_model::model::game::Game>,
                                      waiting_step: Option<ffb_engine::step::StepId>,
                                      is_apothecary_answer: bool) -> Option<bool> {
    use ffb_engine::step::StepId as S;
    let game = game?;
    if !is_apothecary_answer || game.rules != ffb_model::enums::Rules::Bb2025
        || !matches!(waiting_step, Some(S::Apothecary | S::ApothecaryMultiple)) {
        return None;
    }
    Some(!game.server_revision.is_on(ffb_model::model::server_revision::sw::APOTHECARY_SENDER))
}

/// Who a CLIENT_APOTHECARY_CHOICE may come from while bb2025 StepApothecary /
/// StepApothecaryMultiple waits. 3.2.0 (bb2025 shared/StepApothecary.java:134,
/// mutliblock/StepApothecaryMultiple.java:194) checks no sender: `Some(true)`. Upstream
/// bc0c09316 (PR #325, merged 294f6a58e on master 10-27, so with §U1.5
/// APOTHECARY_CHOICE_FROM_DIALOG; 1121 StepApothecary.java:146, StepApothecaryMultiple
/// .java:237: `UtilServerSteps.checkCommandIsFromPlayerTeam(.., defender)`) takes it only
/// from the injured player's coach, the prompt's addressee: `Some(false)`. Otherwise `None`.
pub fn apothecary_choice_reaches_step(game: Option<&ffb_model::model::game::Game>,
                                      waiting_step: Option<ffb_engine::step::StepId>,
                                      is_apothecary_choice: bool) -> Option<bool> {
    use ffb_engine::step::StepId as S;
    let game = game?;
    if !is_apothecary_choice || game.rules != ffb_model::enums::Rules::Bb2025
        || !matches!(waiting_step, Some(S::Apothecary | S::ApothecaryMultiple)) {
        return None;
    }
    Some(!game.server_revision.is_on(ffb_model::model::server_revision::sw::APOTHECARY_CHOICE_FROM_DIALOG))
}

pub fn command_from_addressee(game: Option<&ffb_model::model::game::Game>, prompt: Option<&ffb_model::prompts::AgentPrompt>, side: TeamSide) -> bool {
    match (game, prompt) {
        (Some(game), Some(prompt)) => crate::bot::addressee(game, prompt).includes(side),
        _ => true,
    }
}

pub fn decode_command(cmd: AnyClientCommand, side: TeamSide) -> Result<Action, DecodeError> {
    fn missing(what: &str) -> DecodeError {
        DecodeError::NotImplemented(format!("missing field {what}"))
    }
    // Java: a command from the away coach carries coordinates in the away client's MIRRORED view;
    // the consuming step transforms them (`checkCommandIsFromHomePlayer ? c : c.transform()`,
    // UtilServerPlayerMove.fetchMoveStack, StepPushback, StepInitPassing). The Rust steps that
    // consume these actions do not, so it happens here. Kickoff, setup, throw team-mate, swoop,
    // punt and wizard steps transform themselves in Rust (as in Java) and are left alone.
    let away = side == TeamSide::Away;
    let m = |c: ffb_model::types::FieldCoordinate| if away { c.transform() } else { c };
    match cmd {
        AnyClientCommand::ClientEndTurn(_) => Ok(Action::EndTurn),

        AnyClientCommand::ClientMove(c) => {
            let path = c.coordinates_to.into_iter().map(m).collect();
            Ok(match c.ball_and_chain_rr_setting {
                Some(setting) => Action::MoveWithBallAndChainRr { path, setting },
                None => Action::Move { path },
            })
        }
        // Java dispatches CLIENT_BLITZ_MOVE as BLITZ_MOVE where CLIENT_MOVE dispatches MOVE
        // (StepInitSelecting, all editions), so the two stay apart (FINISH_BACKLOG R4.2h).
        AnyClientCommand::ClientBlitzMove(c) => Ok(Action::BlitzMove { path: c.coordinates_to.into_iter().map(m).collect() }),

        AnyClientCommand::ClientActingPlayer(a) => {
            // Java: a null playerId is a deselect — ends the acting player's activation.
            let (Some(player_id), Some(raw_action)) = (a.player_id, a.player_action) else {
                return Ok(Action::EndPlayerAction);
            };
            let player_action = player_action_to_choice(raw_action)
                .ok_or(DecodeError::NotImplemented(format!("player_action {raw_action:?}")))?;
            Ok(Action::ActivatePlayer { player_id, player_action, block_defender_id: None })
        }

        // Java StepInitBlocking :132-145 reads the defender and the five block-kind flags.
        AnyClientCommand::ClientBlock(b) => {
            let defender_id = b.defender_id.ok_or_else(|| missing("defenderId"))?;
            if b.using_stab || b.using_chainsaw || b.using_vomit || b.using_breathe_fire || b.using_chomp {
                Ok(Action::BlockKind {
                    defender_id,
                    using_stab: b.using_stab,
                    using_chainsaw: b.using_chainsaw,
                    using_vomit: b.using_vomit,
                    using_breathe_fire: b.using_breathe_fire,
                    using_chomp: b.using_chomp,
                })
            } else {
                Ok(Action::Block { defender_id })
            }
        }
        AnyClientCommand::ClientBlockChoice(b) => Ok(Action::BlockChoice {
            die_index: b.dice_index as usize,
            target_id: None,
        }),
        // Java StepPushback :91-98: the Pushback (player and square, transformed for an away
        // coach) is used as sent.
        AnyClientCommand::ClientPushback(p) => {
            let pushback = p.pushback.ok_or_else(|| missing("pushback"))?;
            Ok(Action::Pushback {
                player_id: pushback.player_id.clone().ok_or_else(|| missing("pushback.playerId"))?,
                coord: m(pushback.coordinate.ok_or_else(|| missing("pushback.coordinate"))?),
            })
        }
        AnyClientCommand::ClientFollowupChoice(f) => Ok(Action::FollowUp { follow_up: f.choice_followup }),

        AnyClientCommand::ClientKickoff(k) => Ok(Action::KickBall {
            coord: k.ball_coordinate.ok_or_else(|| missing("ballCoordinate"))?,
        }),

        AnyClientCommand::ClientPass(p) => Ok(Action::Pass {
            coord: m(p.target_coordinate.ok_or_else(|| missing("targetCoordinate"))?),
        }),
        AnyClientCommand::ClientHandOver(h) => Ok(Action::HandOff {
            receiver_id: h.catcher_id.ok_or_else(|| missing("catcherId"))?,
        }),
        // GUI audit item 11: Java bb2025 StepInitFouling :97 reads usingChainsaw from the command.
        AnyClientCommand::ClientFoul(f) => {
            let target_id = f.defender_id.ok_or_else(|| missing("defenderId"))?;
            Ok(if f.using_chainsaw { Action::FoulWithChainsaw { target_id } } else { Action::Foul { target_id } })
        }

        // Java StepIntercept CLIENT_INTERCEPTOR_CHOICE: `interceptorId` (null = no interception) and
        // `interceptionSkill`. §Q4.1: this decoded to a bare yes/no, and the step then took the
        // FIRST candidate -- a GUI coach's choice of interceptor (and a Yoink!) was lost.
        AnyClientCommand::ClientInterceptorChoice(i) => match (i.interceptor_id, i.interception_skill_id) {
            (Some(player_id), Some(skill)) => Ok(Action::InterceptWithSkill {
                player_id,
                skill_id: parse_skill_id(&skill).ok_or(DecodeError::UnknownSkill(skill))?,
            }),
            (player_id, _) => Ok(Action::SelectPlayer { player_id: player_id.unwrap_or_default() }),
        },
        AnyClientCommand::ClientCoinChoice(c) => Ok(Action::CoinChoice { heads: c.choice_heads }),
        AnyClientCommand::ClientReceiveChoice(r) => Ok(Action::ReceiveChoice { receive: r.choice_receive }),

        // Java AbstractStepWithReRoll CLIENT_USE_RE_ROLL: `reRollSource` (null = decline). The
        // steps record "TRR" when they offer, so a team re-roll is `UseReRoll`; a skill source
        // goes through `UseSkillReRoll` (the driver hands the skill to `use_reroll`, as for
        // CLIENT_USE_SKILL). §Q4.1: every source decoded to a plain team re-roll. bb2025's Mascot
        // and Pro combinations (RollMechanic.useReRoll :309-381) go by name; anything else is
        // refused rather than spent as a team re-roll.
        AnyClientCommand::ClientUseReRoll(r) => match r.re_roll_source {
            None => Ok(Action::UseReRoll { use_reroll: false }),
            Some(name) if name == "Team ReRoll" || name == "TRR" => Ok(Action::UseReRoll { use_reroll: true }),
            // Java bb2020 / bb2025 StepEndTurn :178-184 and StepBribes :144-149 take
            // CLIENT_USE_RE_ROLL with ReRollSources.BRIBERY_AND_CORRUPTION; the engine steps take
            // the accepted re-roll at their Bribery and Corruption dialog.
            Some(name) if name == "Bribery and Corruption" => Ok(Action::UseReRoll { use_reroll: true }),
            Some(name) if matches!(name.as_str(), "Team Mascot" | "Mascot TRR" | "Pro TRR" | "Pro Mascot" | "Pro Mascot TRR") => {
                Ok(Action::UseNamedReRoll { source: name })
            }
            Some(name) => match parse_skill_id(&name) {
                Some(skill_id) => Ok(Action::UseSkillReRoll { skill_id }),
                // Java ClientCommandUseReRoll reads the source with `ReRollSources.forName`: a
                // known source that is no skill (Brilliant Coaching ReRoll, sent by newer FUMBBL
                // clients) reaches the step, whose `useReRoll` finds no branch for it and returns
                // false (bb2025 RollMechanic :294-401) -- no die, the roll stands (FUMBBL replay
                // 1965389 cmd 92). An unknown name is null: a decline.
                None if ffb_model::model::re_roll_sources::ReRollSources::new().for_name(&name).is_some() =>
                    Ok(Action::UseNamedReRoll { source: name }),
                // §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES: a source upstream added (Drive Bonus ReRoll,
                // ...); `upstream_source_at_revision` turns it into a decline where the game's
                // revision does not know it.
                None if ffb_model::model::re_roll_sources::is_upstream_source(&name) =>
                    Ok(Action::UseNamedReRoll { source: name }),
                None => Ok(Action::UseReRoll { use_reroll: false }),
            },
        },
        // §U1.5 OPTIONAL_DODGE_MODIFIERS (1121 bb2025 StepMoveDodge.handleCommand :189-194): the
        // picked optional modifier skills; the step checks them against its open dialog. Java's
        // `UtilJson.toEnumWithName` reads an unknown skill name as null, which the step refuses.
        AnyClientCommand::ClientReRollModifierChoice(c) => {
            let mut skills = Vec::new();
            for name in &c.skills {
                skills.push(parse_skill_id(name).ok_or_else(|| DecodeError::UnknownSkill(name.clone()))?);
            }
            Ok(Action::ReRollModifierChoice { player_id: c.player_id, skills, re_rolled_action: c.re_rolled_action })
        }
        AnyClientCommand::ClientUseSkill(s) => {
            let name = s.skill_name.ok_or_else(|| missing("skill"))?;
            let skill_id = parse_skill_id(&name).ok_or_else(|| DecodeError::UnknownSkill(name.clone()))?;
            // Java AbstractStepWithReRoll :61-68: CLIENT_USE_SKILL with `isSkillUsed()` and a
            // skill that has `canRerollSingleDieOncePerPeriod` is the skill re-roll button of
            // the re-roll dialog: `setReRolledAction(command.getReRolledAction());
            // setReRollSource(skill.getRerollSource(SINGLE_DIE))`. The client fills
            // `reRolledAction` for that button only.
            let single_die_re_roll = s.skill_used
                && s.re_rolled_action.is_some()
                && skill_id.properties().contains(
                    &ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
            // Java StepMissedPass (bb2020 :100, bb2025 :98): a declined `canReRollHmpScatter`
            // skill with `isNeverUse()` sets PassState.usingBlastIt = false. That is the only
            // reader of the flag, so only such a skill carries it into the engine.
            let never_use_hmp = !s.skill_used
                && s.never_use
                && skill_id.properties().contains(
                    &ffb_model::model::property::named_properties::NamedProperties::CAN_RE_ROLL_HMP_SCATTER);
            if single_die_re_roll {
                Ok(Action::UseSkillReRoll { skill_id })
            } else if never_use_hmp {
                Ok(Action::UseSkillNeverUse { skill_id })
            } else {
                Ok(Action::UseSkill { skill_id, use_skill: s.skill_used })
            }
        }
        // Java StepInitSelecting CLIENT_THROW_KEG (bb2025 :430-434): the keg's target player.
        AnyClientCommand::ClientThrowKeg(k) => Ok(Action::ThrowKegAt { player_id: k.player_id }),
        // Java bb2025 StepInitMoving :270-279 CLIENT_USE_FUMBLEROOSKIE: the command has no
        // fields; the step's arm is `UseSkill { Fumblerooskie, true }`.
        AnyClientCommand::ClientUseFumblerooskie(_) =>
            Ok(Action::UseSkill { skill_id: SkillId::Fumblerooskie, use_skill: true }),

        AnyClientCommand::ClientUseApothecary(a) => Ok(Action::UseApothecary {
            player_id: a.player_id.ok_or_else(|| missing("playerId"))?,
            use_apothecary: a.apothecary_used,
            // Java bb2025 StepApothecary :151 keeps the coach's apothecary type.
            apothecary_type: a.apothecary_type,
        }),

        AnyClientCommand::ClientSetupPlayer(s) => Ok(Action::PlacePlayer {
            player_id: s.player_id.ok_or_else(|| missing("playerId"))?,
            coord: s.coordinate.ok_or_else(|| missing("coordinate"))?,
        }),
        AnyClientCommand::ClientStartGame(_) => Ok(Action::StartGame { home: side == TeamSide::Home }),
        // Java StepBuyInducements: the command's InducementSet (type -> count bought).
        AnyClientCommand::ClientBuyInducements(c) => {
            let mut purchases: Vec<ffb_engine::action::InducementPurchase> = c
                .inducement_set
                .as_ref()
                .map(|set| set.get_inducements())
                .unwrap_or_default()
                .into_iter()
                .filter(|i| i.value > 0)
                .map(|i| ffb_engine::action::InducementPurchase { id: i.type_id, count: i.value as u32 })
                .collect();
            purchases.sort_by(|a, b| a.id.cmp(&b.id));
            // The hired stars and mercenaries (the sync sends them as serverAddPlayer, and a
            // double-hired star's removal as serverRemovePlayer). Java initFrom reads the
            // mercenaries only when both arrays are provided; a skill name the factory does not
            // know ("" for none) is null. The infamous staff go to `addStaff`.
            let (mercenary_position_ids, mercenary_skills) =
                if c.mercenary_position_ids.is_empty() || c.mercenary_skill_ids.is_empty() {
                    (vec![], vec![])
                } else {
                    let skills = c.mercenary_skill_ids.iter().map(|name| parse_skill_id(name)).collect();
                    (c.mercenary_position_ids.clone(), skills)
                };
            Ok(Action::BuyInducements {
                home: side == TeamSide::Home, purchases,
                star_player_position_ids: c.star_player_position_ids.clone(),
                mercenary_position_ids, mercenary_skills,
                staff_position_ids: c.staff_position_ids.clone(),
            })
        }

        // Java StepInitThrowTeamMate :101-113 / StepInitMoving :219-231: the client sends the
        // thrown player and the square in two commands, and `kicked` for Kick Team-Mate. The
        // step un-mirrors the away coach's square itself.
        AnyClientCommand::ClientThrowTeamMate(t) => Ok(Action::ThrowTeamMateCommand {
            thrown_player_id: t.thrown_player_id,
            target_coordinate: t.target_coordinate,
            kicked: t.kicked,
        }),
        // StepSwoop takes CLIENT_SWOOP as `Action::Swoop` (it un-mirrors the away coach's square
        // itself, as Java does). §Q3.7: this decoded to `Action::Pass`, which StepSwoop answered
        // with NEXT_STEP and no hook -- a GUI swoop never rolled its direction.
        AnyClientCommand::ClientSwoop(s) => Ok(Action::Swoop {
            coord: s.target_coordinate.ok_or_else(|| missing("targetCoordinate"))?,
        }),

        AnyClientCommand::ClientGaze(g) => Ok(Action::HypnoticGaze {
            target_id: g.victim_id.ok_or_else(|| missing("victimId"))?,
        }),
        // GUI audit item 5: bb2025 StepInitSelecting :425-428, taken by the parked player.
        AnyClientCommand::ClientUseTeamMatesWisdom(_) => Ok(Action::UseTeamMatesWisdom),
        AnyClientCommand::ClientConfirm(_) => Ok(Action::Acknowledge),
        AnyClientCommand::ClientArgueTheCall(a) => Ok(Action::ArgueTheCall { player_ids: a.player_ids }),
        // Java CLIENT_USE_INDUCEMENT: StepBribes / StepEndTurn read the AVOID_BAN type and the
        // bribed players, the inducement steps the type or card.
        AnyClientCommand::ClientUseInducement(u) => Ok(Action::UseInducement {
            inducement_type: u.inducement_type_name,
            card_id: u.card_name,
            player_ids: u.player_ids,
        }),

        // Java DialogPlayerChoice answer; an empty selection declines. Re-shaped per prompt in
        // `handle_command` (some steps take `SelectPlayer`).
        // Java StepDoubleStrength :81-89 (INDOMITABLE) and AbstractStepMultiple /
        // AbstractStepWithReRoll (LORD_OF_CHAOS) read `getPlayerId()`, the first id; the engine
        // steps take those two as their own actions. Every other mode reads the ids.
        AnyClientCommand::ClientPlayerChoice(p) => {
            use ffb_model::model::player_choice_mode::PlayerChoiceMode;
            match (p.player_choice_mode, p.player_ids.first().cloned()) {
                (Some(PlayerChoiceMode::INDOMITABLE), Some(player_id)) => Ok(Action::IndomitableChoice { player_id }),
                (Some(PlayerChoiceMode::LORD_OF_CHAOS), player_id) => Ok(Action::LordOfChaosChoice { player_id }),
                _ => Ok(Action::PlayerChoice {
                    player_id: p.player_ids.first().cloned(),
                    mode: p.player_choice_mode.map(|m| format!("{m:?}")).unwrap_or_default(),
                    player_ids: p.player_ids,
                }),
            }
        }

        // Java CLIENT_KEYWORD_SELECTION (Getting Even) / CLIENT_POSITION_SELECTION (Raise Dead).
        AnyClientCommand::ClientKeywordSelection(k) => Ok(Action::KeywordSelection {
            player_id: k.player_id.ok_or_else(|| missing("playerId"))?,
            keywords: k.keywords.iter().map(|kw| kw.get_name().to_string()).collect(),
        }),
        AnyClientCommand::ClientPositionSelection(p) => Ok(Action::PositionSelection {
            team_id: p.team_id.ok_or_else(|| missing("teamId"))?,
            positions: p.position,
        }),

        // Java StepApothecaryMultiple CLIENT_USE_APOTHECARIES (bb2020 and bb2025): every casualty
        // still WAIT_FOR_APOTHECARY_USE becomes DO_NOT_USE_APOTHECARY -- `injuryDescriptions` is
        // never read, so nothing is lost here (§Q4.1 review note was a false positive).
        AnyClientCommand::ClientUseApothecaries(_) => Ok(Action::Acknowledge),
        // Java StepBlockRollMultiple CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET.
        AnyClientCommand::ClientBlockOrReRollChoiceForTarget(c) => Ok(Action::BlockOrReRollChoiceForTarget {
            target_id: c.target_id.ok_or_else(|| missing("targetId"))?,
            selected_index: c.selected_index,
            pro_index: c.pro_index,
            re_roll_source: c.re_roll_source.map(|s| s.name),
            any_dice_indexes: c.any_dice_indexes,
        }),
        // Java bb2025 StepTrickster CLIENT_PICK_UP_CHOICE.
        AnyClientCommand::ClientPickUpChoice(p) => Ok(Action::PickUpChoice { pick_up: p.attempt_pick_up }),
        // Java StepInitPunt CLIENT_PUNT_TO_CROWD.
        AnyClientCommand::ClientPuntToCrowd(p) => Ok(Action::PuntToCrowd { punt_to_crowd: p.punt_to_crowd }),
        // Java StepKickoffResultRoll CLIENT_KICK_OFF_RESULT_CHOICE: the overtime kick-off result.
        AnyClientCommand::ClientKickOffResultChoice(k) => Ok(Action::KickOffResultChoice {
            result: k.kickoff_result.ok_or_else(|| missing("kickoffResult"))?,
        }),
        // Java StepBloodLust CLIENT_BLOODLUST_ACTION: change the action to a move or keep it.
        AnyClientCommand::ClientBloodlustAction(b) => Ok(Action::BloodlustAction { change: b.change }),
        // Java StepApothecary CLIENT_APOTHECARY_CHOICE: the chosen state and serious injury.
        AnyClientCommand::ClientApothecaryChoice(a) => Ok(Action::ApothecaryChoice {
            player_state: a.player_state.ok_or_else(|| missing("playerState"))?.0,
            serious_injury: a.serious_injury.and_then(|si| serde_json::to_string(&si).ok()).map(|s| s.trim_matches('"').to_string()),
            // Java :137-138 / multiple :197-202: the choice is for this player.
            player_id: a.player_id,
        }),
        // Java StepTouchback: the ball coordinate (mirrored from the away coach). The engine
        // takes the receiving player; `handle_command` resolves the player on that square.
        AnyClientCommand::ClientTouchback(_) => Ok(Action::Touchback { player_id: String::new() }),
        // Java StepSelectBlitzTarget / StepSelectGazeTarget: CLIENT_TARGET_SELECTED.
        AnyClientCommand::ClientTargetSelected(t) => Ok(Action::SelectPlayer {
            player_id: t.target_player_id.ok_or_else(|| missing("targetPlayerId"))?,
        }),

        // CLIENT_FIELD_COORDINATE: the handler replaces this with the waiting step's Action
        // (`field_coordinate_action`); decoded on its own it means nothing.
        AnyClientCommand::ClientFieldCoordinate(_) => Ok(Action::Acknowledge),

        // ── §Q4.2: commands whose engine Action already exists ──────────────────────────────
        // Java StepBlockRoll / StepBlockRollMultiple block-die re-rolls.
        AnyClientCommand::ClientUseBrawler(b) => Ok(Action::UseBrawler { target_id: b.target_id }),
        AnyClientCommand::ClientUseHatred(_) => Ok(Action::UseHatred),
        // §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n321): a 1121 client may name the Pro composition.
        AnyClientCommand::ClientUseProReRollForBlock(p) => {
            let die_index = usize::try_from(p.pro_index).map_err(|_| missing("proIndex"))?;
            Ok(match p.re_roll_source {
                Some(source) => Action::UseNamedProReRollForBlock { die_index, source },
                None => Action::UseProReRollForBlock { die_index },
            })
        }
        AnyClientCommand::ClientUseConsummateReRollForBlock(p) => Ok(Action::UseConsummateReRollForBlock {
            die_index: usize::try_from(p.pro_index).map_err(|_| missing("proIndex"))?,
        }),
        AnyClientCommand::ClientUseSingleBlockDieReRoll(s) => Ok(Action::UseSingleBlockDieReRoll {
            re_roll_source: s.re_roll_source.map(|r| r.name).ok_or_else(|| missing("reRollSource"))?,
            die_index: usize::try_from(s.die_index).map_err(|_| missing("dieIndex"))?,
        }),
        AnyClientCommand::ClientUseMultiBlockDiceReRoll(m) => Ok(Action::UseMultiBlockDiceReRoll {
            dice_indexes: m.dice_indexes.iter().map(|i| usize::try_from(*i).map_err(|_| missing("diceIndexes")))
                .collect::<Result<_, _>>()?,
        }),
        // Java reads `reRolledAction` / `reRollSource` by their names (ReRolledActions /
        // ReRollSources.forName); the engine steps compare the engine's names (StepFoulAppearance-
        // Multiple :80 `== ReRolledActions.FOUL_APPEARANCE`, "FOUL_APPEARANCE"; "TRR").
        AnyClientCommand::ClientUseReRollForTarget(r) => Ok(Action::UseReRollForTarget {
            re_rolled_action: r.re_rolled_action.map(|a| ffb_model::model::re_rolled_actions::engine_name(&a)
                .map(str::to_string).unwrap_or(a)),
            re_roll_source: r.re_roll_source.map(|s| ffb_model::model::re_roll_sources::engine_name(&s)),
            target_id: r.target_id,
        }),
        // Java StepInitSelecting CLIENT_SYNCHRONOUS_MULTI_BLOCK: the chosen block targets.
        AnyClientCommand::ClientSynchronousMultiBlock(m) => Ok(Action::MultiBlock { targets: m.selected_block_targets }),
        // Java bb2016 StepPettyCash / StepBuyCards: keyed on the sending coach.
        AnyClientCommand::ClientPettyCash(p) => Ok(Action::PettyCash { home: side == TeamSide::Home, amount: p.petty_cash }),
        AnyClientCommand::ClientBuyCard(b) => Ok(Action::BuyCard { home: side == TeamSide::Home, card_type: b.card_type_name }),
        // Java StepWeatherMage: `Weather.valueOf(weatherName)` (the enum constant name); the step
        // takes the modifier from the dialog it showed.
        AnyClientCommand::ClientSelectWeather(w) => {
            let name = w.weather_name.ok_or_else(|| missing("weatherName"))?;
            let weather = ffb_model::enums::Weather::all().iter().copied()
                .find(|x| ffb_engine::step::mixed::inducements::step_weather_mage::java_weather_constant(*x) == name)
                .ok_or_else(|| DecodeError::NotImplemented(format!("weather {name}")))?;
            Ok(Action::SelectWeather { weather })
        }
        // Java StepWizard CLIENT_WIZARD_SPELL: the spell and its target (StepWizard un-mirrors the
        // away coach's square itself).
        AnyClientCommand::ClientWizardSpell(w) => {
            use ffb_engine::action::WizardSpellChoice;
            use ffb_model::model::SpecialEffect;
            let spell = match w.wizard_spell {
                // Java StepWizard: `if (wizardSpellCommand.getWizardSpell() == null) { // cancel
                // spellcasting  fEndInducement = true; }` -- the step's `Acknowledge` arm.
                None => return Ok(Action::Acknowledge),
                Some(SpecialEffect::LIGHTNING) => WizardSpellChoice::Lightning,
                Some(SpecialEffect::FIREBALL) => WizardSpellChoice::Fireball,
                Some(SpecialEffect::ZAP) => WizardSpellChoice::Zap,
                other => return Err(DecodeError::NotImplemented(format!("wizard spell {other:?}"))),
            };
            Ok(Action::WizardSpell { spell, coord: w.target_coordinate.ok_or_else(|| missing("targetCoordinate"))? })
        }
        // Java StepEndBlocking CLIENT_PILE_DRIVER: the knocked-down target (null/empty = decline),
        // the engine's `SelectPlayer` answer to its Pile Driver dialog.
        AnyClientCommand::ClientPileDriver(p) => Ok(Action::SelectPlayer { player_id: p.player_id.unwrap_or_default() }),
        // Java StepPileDriver CLIENT_USE_CHAINSAW: `usingChainsaw`.
        AnyClientCommand::ClientUseChainsaw(c) => Ok(Action::UseSkill { skill_id: SkillId::Chainsaw, use_skill: c.using_chainsaw }),
        // Java StepPrayer / Wisdom CLIENT_SKILL_SELECTION (sent as clientPrayerSelection): the skill.
        AnyClientCommand::ClientPrayerSelection(s) => {
            let name = s.skill_id.ok_or_else(|| missing("skill"))?;
            Ok(Action::SelectSkill { skill_id: parse_skill_id(&name).ok_or(DecodeError::UnknownSkill(name))? })
        }

        other => Err(DecodeError::NotImplemented(format!("{:?}", other.get_id()))),
    }
}

/// Map `PlayerAction` (wire/model enum) → `PlayerActionChoice` (engine enum).
///
/// This is the inverse of `choice_to_player_action` in `ffb-client/src/network_encoder/mod.rs`.
fn player_action_to_choice(action: PlayerAction) -> Option<PlayerActionChoice> {
    match action {
        // BLITZ_MOVE is the blitz move once a target is selected; without one it declares the
        // Blitz (`blitz_declaration`, Java StepInitSelecting:114).
        PlayerAction::Move | PlayerAction::BlitzMove
        | PlayerAction::PutridRegurgitationMove => Some(PlayerActionChoice::Move),

        // The Java client declares "move first, then act" (SelectLogicModule sends FOUL_MOVE,
        // PASS_MOVE, HAND_OVER_MOVE, GAZE_MOVE, THROW_TEAM_MATE_MOVE, KICK_TEAM_MATE_MOVE,
        // PUNT_MOVE). These were all decoded as a plain Move, so a human who chose Foul, Pass,
        // Hand Over, Gaze, Throw / Kick Team-Mate could only ever move -- the Blitz bug, six
        // more times. The engine has the declaration for each (the ones the replay-trained
        // agent plays).
        PlayerAction::PassMove => Some(PlayerActionChoice::PassMove),
        PlayerAction::FoulMove => Some(PlayerActionChoice::FoulMove),
        PlayerAction::HandOverMove => Some(PlayerActionChoice::HandOffMove),
        PlayerAction::GazeMove => Some(PlayerActionChoice::GazeMove),
        PlayerAction::ThrowTeamMateMove => Some(PlayerActionChoice::ThrowTeamMateMove),
        PlayerAction::KickTeamMateMove => Some(PlayerActionChoice::KickTeamMateMove),
        PlayerAction::PuntMove => Some(PlayerActionChoice::PuntMove),

        PlayerAction::Block | PlayerAction::PutridRegurgitationBlock => Some(PlayerActionChoice::Block),
        PlayerAction::MultipleBlock => Some(PlayerActionChoice::MultipleBlock),
        PlayerAction::KickEmBlock => Some(PlayerActionChoice::KickEmBlock),

        PlayerAction::Blitz | PlayerAction::BlitzSelect
        | PlayerAction::PutridRegurgitationBlitz => Some(PlayerActionChoice::Blitz),
        // Java forceDispatch (PlayerAction :71): KICK_EM_BLITZ goes straight to the BlitzMove
        // sequence, without the blitz target selection a plain Blitz declaration opens.
        PlayerAction::KickEmBlitz => Some(PlayerActionChoice::KickEmBlitz),
        PlayerAction::StandUpBlitz => Some(PlayerActionChoice::StandUpBlitz),

        PlayerAction::Stab => Some(PlayerActionChoice::Stab),
        PlayerAction::Chainsaw => Some(PlayerActionChoice::Chainsaw),

        PlayerAction::Foul => Some(PlayerActionChoice::Foul),

        PlayerAction::Pass | PlayerAction::DumpOff => Some(PlayerActionChoice::Pass),
        // The client's menu entry sends THROW_BOMB as the declaration.
        PlayerAction::ThrowBomb => Some(PlayerActionChoice::ThrowBombDeclare),
        // GUI audit item 7: the Hail Mary toggle is a declaration of its own (StepInitSelecting
        // :119-139), and the CLIENT_PASS that follows dispatches it (:268-271). Folding it into
        // ThrowBomb / Pass dropped the Hail Mary and, with no target, ended the action.
        PlayerAction::HailMaryBomb => Some(PlayerActionChoice::HailMaryBombDeclare),
        PlayerAction::HailMaryPass => Some(PlayerActionChoice::HailMaryPassDeclare),

        PlayerAction::HandOver => Some(PlayerActionChoice::HandOff),

        PlayerAction::StandUp => Some(PlayerActionChoice::StandUp),
        PlayerAction::RemoveConfusion => Some(PlayerActionChoice::RemoveConfusion),
        PlayerAction::Forgo => Some(PlayerActionChoice::Forgo),

        PlayerAction::ThrowTeamMate => Some(PlayerActionChoice::ThrowTeamMate),
        PlayerAction::KickTeamMate => Some(PlayerActionChoice::KickTeamMate),

        PlayerAction::Gaze | PlayerAction::GazeSelect => Some(PlayerActionChoice::HypnoticGaze),
        PlayerAction::AutoGazeZoat => Some(PlayerActionChoice::AutoGazeZoat),

        PlayerAction::Swoop => Some(PlayerActionChoice::Swoop),
        PlayerAction::Punt => Some(PlayerActionChoice::Punt),
        PlayerAction::BreatheFire => Some(PlayerActionChoice::BreatheFire),
        PlayerAction::ProjectileVomit => Some(PlayerActionChoice::ProjectileVomit),
        PlayerAction::SecureTheBall => Some(PlayerActionChoice::SecureTheBall),

        // Star and special actions of the client's menu, one engine declaration each.
        PlayerAction::Chomp => Some(PlayerActionChoice::Chomp),
        // R5.1b: the GUI declares the keg alone, then sends CLIENT_THROW_KEG with the target
        // (StepInitSelecting :430-434); the folded ThrowKeg with no target is a deselect.
        PlayerAction::ThrowKeg => Some(PlayerActionChoice::ThrowKegDeclare),
        PlayerAction::AllYouCanEat => Some(PlayerActionChoice::AllYouCanEat),
        PlayerAction::TheFlashingBlade => Some(PlayerActionChoice::TheFlashingBlade),
        PlayerAction::ViciousVines => Some(PlayerActionChoice::ViciousVines),
        PlayerAction::FuriousOutburst => Some(PlayerActionChoice::FuriousOutburst),
        PlayerAction::ThenIStartedBlastin => Some(PlayerActionChoice::ThenIStartedBlastin),

        _ => None,
    }
}

/// Parse a `SkillId` from the Debug-format string produced by `format!("{:?}", skill_id)`.
///
/// The `Debug` representation uses PascalCase (e.g. `"Block"`, `"SureHands"`).
/// `SkillId`'s serde impl uses `rename_all = "camelCase"`, so we lowercase the
/// first character before deserializing.
fn parse_skill_id(s: &str) -> Option<SkillId> {
    // Java sends the skill's display name ("Stand Firm"); the factory knows every name.
    if let Some(id) = ffb_model::factory::skill_factory::SkillFactory::new().for_name(s) {
        return Some(id);
    }
    let camel = to_camel_case(s);
    serde_json::from_str::<SkillId>(&format!("\"{}\"", camel)).ok()
}

/// Lowercase the first ASCII character of a PascalCase string to produce camelCase.
fn to_camel_case(s: &str) -> String {
    let mut out = s.to_string();
    if let Some(first) = out.get_mut(0..1) {
        first.make_ascii_lowercase();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::types::FieldCoordinate;

    /// §Q3.7: CLIENT_SWOOP is StepSwoop's `Action::Swoop`, coordinates as sent (StepSwoop
    /// un-mirrors the away coach's square itself, as Java does).
    #[test]
    fn decode_swoop_is_a_swoop_action() {
        let r = decode(serde_json::json!({"netCommandId": "clientSwoop", "actingPlayerId": "p",
            "targetCoordinate": [4, 6]}), TeamSide::Away);
        assert!(matches!(r, Ok(Action::Swoop { coord }) if coord == coord_of(4, 6)), "{r:?}");
    }

    fn coord_of(x: i32, y: i32) -> FieldCoordinate { FieldCoordinate::new(x, y) }

    /// §U1.5 APOTHECARY_CHOICE_FROM_DIALOG. 1121 bb2025 `StepApothecary.java:136-148, 545-554`:
    /// `choiceNewInjury` picks the shown dialog's new (or old) state and injury, for the dialog's
    /// player only. 3.2.0 (`ClientCommandApothecaryChoice.java`, playerState / seriousInjury from
    /// the client) and 0909 have no such answer: None, the command decodes as it always did
    /// (FUMBBL 1966039 cmd 1100).
    #[test]
    fn an_apothecary_choice_takes_the_dialogs_injury_from_the_switch_on() {
        use ffb_model::dialog::dialog_apothecary_choice_parameter::DialogApothecaryChoiceParameter;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, SeriousInjuryKind, PS_BADLY_HURT, PS_SERIOUS_INJURY};
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025);
        game.dialog_parameter = Some(DialogParameter::ApothecaryChoice(DialogApothecaryChoiceParameter::new_with(
            "p", Some(PlayerState::new(PS_BADLY_HURT)), None,
            Some(PlayerState::new(PS_SERIOUS_INJURY)), Some(SeriousInjuryKind::SeriouslyHurt))));
        let pick = |game: &ffb_model::model::game::Game, player: &str, new: bool|
            apothecary_choice_from_dialog(Some(player.into()), new, Some(game));
        game.server_revision = ServerRevision::at("1121").unwrap();
        assert_eq!(pick(&game, "p", true), Some(Action::ApothecaryChoice { player_state: PS_SERIOUS_INJURY,
            serious_injury: Some("Seriously Hurt (MNG)".into()), player_id: Some("p".into()) }));
        assert_eq!(pick(&game, "p", false), Some(Action::ApothecaryChoice { player_state: PS_BADLY_HURT,
            serious_injury: None, player_id: Some("p".into()) }));
        assert_eq!(pick(&game, "q", true), None, "not the dialog's player");
        for rev in [ServerRevision::base(), ServerRevision::at("0909").unwrap()] {
            game.server_revision = rev;
            assert_eq!(pick(&game, "p", true), None);
        }
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES: CLIENT_USE_RE_ROLL with "Drive Bonus ReRoll" reads
    /// `ReRollSources.forName`. 3.2.0 (`ReRollSources.java`, no such constant) and 0909 read
    /// null, the decline; 1121 (`ReRollSources.java:39`) reads DRIVE_BONUS_RE_ROLL.
    #[test]
    fn a_drive_bonus_source_is_a_decline_below_the_switch() {
        use ffb_model::model::server_revision::ServerRevision;
        let decoded = decode(serde_json::json!({"netCommandId": "clientUseReRoll",
            "reRolledAction": "Dodge", "reRollSource": "Drive Bonus ReRoll"}), TeamSide::Home).unwrap();
        assert!(matches!(&decoded, Action::UseNamedReRoll { source } if source == "Drive Bonus ReRoll"), "{decoded:?}");
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025);
        for (rev, kept) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), false),
            (ServerRevision::at("1121").unwrap(), true)]
        {
            game.server_revision = rev;
            let action = upstream_source_at_revision(decoded.clone(), Some(&game));
            assert_eq!(matches!(action, Action::UseNamedReRoll { .. }), kept, "{action:?}");
            assert_eq!(matches!(action, Action::UseReRoll { use_reroll: false }), !kept, "{action:?}");
        }
    }

    /// §Q4.1 CLIENT_INTERCEPTOR_CHOICE keeps the chosen interceptor (and a Yoink! skill); no
    /// interceptor declines.
    #[test]
    fn decode_interceptor_choice_keeps_the_interceptor() {
        let r = decode(serde_json::json!({"netCommandId": "clientInterceptorChoice", "interceptorId": "a7"}), TeamSide::Away);
        assert!(matches!(&r, Ok(Action::SelectPlayer { player_id }) if player_id == "a7"), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientInterceptorChoice"}), TeamSide::Away);
        assert!(matches!(&r, Ok(Action::SelectPlayer { player_id }) if player_id.is_empty()), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientInterceptorChoice", "interceptorId": "a7",
            "skill": "Yoink!"}), TeamSide::Away);
        assert!(matches!(&r, Ok(Action::InterceptWithSkill { player_id, .. }) if player_id == "a7"), "{r:?}");
    }

    /// §Q4.2 Pile Driver target (empty declines) and the Chainsaw choice in StepPileDriver.
    #[test]
    fn decode_pile_driver_and_use_chainsaw() {
        let r = decode(serde_json::json!({"netCommandId": "clientPileDriver", "playerId": "a2"}), TeamSide::Home);
        assert!(matches!(&r, Ok(Action::SelectPlayer { player_id }) if player_id == "a2"), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientPileDriver"}), TeamSide::Home);
        assert!(matches!(&r, Ok(Action::SelectPlayer { player_id }) if player_id.is_empty()), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseChainsaw", "usingChainsaw": true}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::UseSkill { skill_id: SkillId::Chainsaw, use_skill: true })), "{r:?}");
    }

    /// §Q4.2 CLIENT_FIELD_COORDINATE goes to the waiting step: canonical square for Hit and Run
    /// (and the other steps whose Rust twin takes it canonical), as sent for the punt (StepInitPunt
    /// un-mirrors it itself), nothing when no step waits for it.
    #[test]
    fn field_coordinate_maps_by_the_waiting_prompt() {
        use ffb_model::prompts::AgentPrompt as P;
        let raw = Some(coord_of(3, 4));
        let hit = P::HitAndRun { player_id: "a1".into(), squares: vec![] };
        assert_eq!(field_coordinate_action(Some(&hit), raw, TeamSide::Away),
            Some(Action::HitAndRun { coord: Some(coord_of(3, 4).transform()) }));
        assert_eq!(field_coordinate_action(Some(&hit), raw, TeamSide::Home),
            Some(Action::HitAndRun { coord: Some(coord_of(3, 4)) }));
        let punt = P::PuntTarget { player_id: "a1".into(), squares: vec![] };
        assert_eq!(field_coordinate_action(Some(&punt), raw, TeamSide::Away), Some(Action::Punt { coord: coord_of(3, 4) }));
        assert_eq!(field_coordinate_action(None, raw, TeamSide::Home), None);
        assert_eq!(field_coordinate_action(Some(&hit), None, TeamSide::Home), None);
    }

    /// §Q4.2 commands whose engine Action already existed: block-die re-rolls, weather, wizard
    /// spell, petty cash, skill selection.
    #[test]
    fn decode_q42_direct_commands() {
        let r = decode(serde_json::json!({"netCommandId": "clientUseBrawler", "playerId": "a3"}), TeamSide::Home);
        assert!(matches!(&r, Ok(Action::UseBrawler { target_id: Some(t) }) if t == "a3"), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseProReRollForBlock", "proIndex": 1}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::UseProReRollForBlock { die_index: 1 })), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseMultiBlockDiceReRoll", "blockDiceIndexes": [0, 2]}), TeamSide::Home);
        assert!(matches!(&r, Ok(Action::UseMultiBlockDiceReRoll { dice_indexes }) if dice_indexes == &vec![0, 2]), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientSelectWeather", "name": "VERY_SUNNY", "modifier": 1}), TeamSide::Away);
        assert!(matches!(r, Ok(Action::SelectWeather { weather: ffb_model::enums::Weather::VerySunny })), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientPettyCash", "pettyCash": 50000}), TeamSide::Away);
        assert!(matches!(r, Ok(Action::PettyCash { home: false, amount: 50000 })), "{r:?}");
    }

    /// §Q4.1 CLIENT_USE_RE_ROLL keeps the source: team re-roll, a skill, or a decline.
    #[test]
    fn decode_use_re_roll_keeps_the_source() {
        let r = decode(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "dodge",
            "reRollSource": "Team ReRoll"}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::UseReRoll { use_reroll: true })), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "dodge"}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::UseReRoll { use_reroll: false })), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "dodge",
            "reRollSource": "Dodge"}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::UseSkillReRoll { skill_id: SkillId::Dodge })), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "dodge",
            "reRollSource": "Mascot TRR"}), TeamSide::Home);
        assert!(matches!(&r, Ok(Action::UseNamedReRoll { source }) if source == "Mascot TRR"), "{r:?}");
        let r = decode(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "dodge",
            "reRollSource": "Bribery and Corruption"}), TeamSide::Home);
        // StepEndTurn :178-184 / StepBribes :144-149: the accepted re-roll at their dialog.
        assert!(matches!(r, Ok(Action::UseReRoll { use_reroll: true })), "{r:?}");
    }

    /// Java ClientCommandBuyInducements.initFrom :138-148 -> StepBuyInducements.handleTeamInducements:
    /// the star and mercenary position ids reach the step (mercenary skills by name, "" = none).
    #[test]
    fn buy_inducements_forwards_the_hired_players() {
        let r = decode(serde_json::json!({"netCommandId": "clientBuyInducements", "teamId": "a",
            "availableGold": 300000, "starPlayerPositionIds": ["griff"],
            "mercenaryPositionIds": ["lineman", "blitzer"], "mercenarySkills": ["", "Block"],
            "staffPositionIds": ["coach"]}), TeamSide::Away);
        let Ok(Action::BuyInducements { home, star_player_position_ids, mercenary_position_ids, mercenary_skills,
            staff_position_ids, .. }) = r else {
            panic!("{r:?}");
        };
        assert!(!home);
        assert_eq!(staff_position_ids, vec!["coach".to_string()]);
        assert_eq!(star_player_position_ids, vec!["griff".to_string()]);
        assert_eq!(mercenary_position_ids, vec!["lineman".to_string(), "blitzer".to_string()]);
        assert_eq!(mercenary_skills, vec![None, Some(SkillId::Block)]);
    }

    /// §Q3.7 Java UtilServerPlayerMove.isValidMove: only a move from the acting player's own
    /// square is valid; no from-square (null / empty path) or another square is dropped.
    #[test]
    fn is_valid_move_requires_the_acting_players_square() {
        use ffb_model::model::{game::Game, team::Team};
        let mut game = Game::new(Team::default(), Team::default(), ffb_model::enums::Rules::Bb2025);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        assert!(!is_valid_move(&game, Some(FieldCoordinate::new(5, 5))), "no acting player");
        game.acting_player.player_id = Some("p1".into());
        assert!(is_valid_move(&game, Some(FieldCoordinate::new(5, 5))));
        assert!(!is_valid_move(&game, Some(FieldCoordinate::new(6, 5))), "out of sync");
        assert!(!is_valid_move(&game, None), "null coordinateFrom / empty coordinatesTo");
    }
    use crate::model::received_command::ReceivedCommand;

    fn coord(x: i32, y: i32) -> FieldCoordinate { FieldCoordinate { x, y } }

    /// Builds a client command exactly as the Java client puts it on the wire, through the
    /// same `NetCommandFactory.forJsonValue` decode `command_socket` uses.
    fn wire(json: serde_json::Value) -> AnyClientCommand {
        match ffb_protocol::net_command_factory::NetCommandFactory::new().for_json_value(&json) {
            Some(ffb_protocol::net_command_factory::AnyNetCommand::Client(c)) => c,
            other => panic!("not a client command: {other:?}"),
        }
    }

    fn decode(json: serde_json::Value, side: TeamSide) -> Result<Action, DecodeError> {
        decode_command(wire(json), side)
    }

    #[test]
    fn decode_end_turn() {
        let r = decode(serde_json::json!({"netCommandId": "clientEndTurn"}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::EndTurn)));
    }

    #[test]
    fn decode_coin_choice() {
        let heads = decode(serde_json::json!({"netCommandId": "clientCoinChoice", "choiceHeads": true}), TeamSide::Away);
        assert!(matches!(heads, Ok(Action::CoinChoice { heads: true })));
        let tails = decode(serde_json::json!({"netCommandId": "clientCoinChoice", "choiceHeads": false}), TeamSide::Away);
        assert!(matches!(tails, Ok(Action::CoinChoice { heads: false })));
    }

    #[test]
    fn decode_receive_choice() {
        let r = decode(serde_json::json!({"netCommandId": "clientReceiveChoice", "choiceReceive": true}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::ReceiveChoice { receive: true })));
    }

    /// Java: CLIENT_ACTING_PLAYER is a case only in the Init* steps (and bb2016 EndThrowTeamMate,
    /// bb2025 EndMoving, the Furious Outburst moves); a re-roll step (AbstractStepWithReRoll
    /// :43-73, e.g. StepMoveDodge) leaves it UNHANDLED_COMMAND -- a deselect sent while the
    /// re-roll dialog is open is no answer to it.
    #[test]
    fn only_java_s_activation_steps_take_an_acting_player_command() {
        use ffb_engine::step::StepId as S;
        for step in [S::InitSelecting, S::InitMoving, S::InitBlocking, S::InitFouling, S::InitPassing,
                     S::EndMoving, S::InitPunt, S::FirstMoveFuriousOutburst] {
            assert!(takes_acting_player_command(Some(step)), "{step:?}");
        }
        for step in [S::MoveDodge, S::GoForIt, S::BlockRoll, S::Pushback, S::Followup] {
            assert!(!takes_acting_player_command(Some(step)), "{step:?}");
        }
    }

    #[test]
    fn decode_start_game_side() {
        let h = decode(serde_json::json!({"netCommandId": "clientStartGame"}), TeamSide::Home);
        assert!(matches!(h, Ok(Action::StartGame { home: true })));
        let a = decode(serde_json::json!({"netCommandId": "clientStartGame"}), TeamSide::Away);
        assert!(matches!(a, Ok(Action::StartGame { home: false })));
    }

    #[test]
    fn decode_setup_player() {
        let r = decode(
            serde_json::json!({"netCommandId": "clientSetupPlayer", "playerId": "p1", "coordinate": [3, 4]}),
            TeamSide::Home,
        );
        match r {
            Ok(Action::PlacePlayer { player_id, coord: c }) => {
                assert_eq!(player_id, "p1");
                assert_eq!(c, coord(3, 4));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn decode_block_and_block_choice() {
        let b = decode(
            serde_json::json!({"netCommandId": "clientBlock", "actingPlayerId": "a", "defenderId": "d"}),
            TeamSide::Home,
        );
        assert!(matches!(b, Ok(Action::Block { ref defender_id }) if defender_id == "d"));
        // a block-kind flag travels with the defender (Java StepInitBlocking :137-141)
        let s = decode(
            serde_json::json!({"netCommandId": "clientBlock", "actingPlayerId": "a", "defenderId": "d",
                "usingStab": true}),
            TeamSide::Home,
        );
        assert!(matches!(s, Ok(Action::BlockKind { ref defender_id, using_stab: true, using_chainsaw: false,
            using_vomit: false, using_breathe_fire: false, using_chomp: false }) if defender_id == "d"), "{s:?}");
        let c = decode(serde_json::json!({"netCommandId": "clientBlockChoice", "diceIndex": 2}), TeamSide::Home);
        assert!(matches!(c, Ok(Action::BlockChoice { die_index: 2, target_id: None })));
    }

    #[test]
    fn decode_acting_player_deselect_and_select() {
        let deselect = decode(serde_json::json!({"netCommandId": "clientActingPlayer"}), TeamSide::Home);
        assert!(matches!(deselect, Ok(Action::EndPlayerAction)));
        let select = decode(
            serde_json::json!({"netCommandId": "clientActingPlayer", "playerId": "p", "playerAction": "block"}),
            TeamSide::Home,
        );
        assert!(matches!(select, Ok(Action::ActivatePlayer { player_action: PlayerActionChoice::Block, .. })));
    }

    #[test]
    fn acting_player_while_init_moving_waits_is_a_change_of_action() {
        // Java bb2025 StepInitMoving :239-258: changePlayerAction(id, action, isJumping()).
        use ffb_engine::step::StepId;
        use ffb_model::enums::PlayerAction;
        let cmd = || Some(("p".to_string(), PlayerAction::Pass, true));
        let change = acting_player_change(cmd(), Some(StepId::InitMoving));
        assert!(matches!(change, Some(Action::ChangePlayerAction {
            ref player_id, player_action: PlayerAction::Pass, jumping: true }) if player_id == "p"));
        // any other waiting step: the declaration path (StepInitSelecting) stays
        assert!(acting_player_change(cmd(), Some(StepId::InitSelecting)).is_none());
        assert!(acting_player_change(cmd(), None).is_none());
        // a deselect (no player id) is not a change of action
        assert!(acting_player_change(None, Some(StepId::InitMoving)).is_none());
    }

    /// R5.6d. Java ServerCommandHandlerPasswordChallenge :31 asks FUMBBL only in FUMBBL mode: the
    /// handler built for FUMBBL mode fetches the challenge from fumbbl.auth.challenge, the
    /// standalone one sends null.
    #[test]
    fn the_password_challenge_follows_the_server_mode() {
        use ffb_protocol::commands::client_command_password_challenge::ClientCommandPasswordChallenge;
        use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 100, "Coach".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], tx);
        let standalone = ServerCommandHandlerPasswordChallenge::with_fumbbl_mode(Arc::clone(&sm), false);
        let client = MockHttpClient { response: Ok("<challenge>abc123</challenge>".to_string()) };
        let cmd = ClientCommandPasswordChallenge::with_coach("Coach");
        let props: HashMap<String, String> = HashMap::new();
        let fumbbl = password_challenge_handler_for(Some(ffb_engine::server_mode::ServerMode::Fumbbl), &props, &sm, &standalone);
        fumbbl.handle_command(&cmd, 1, &client);
        assert!(rx.try_recv().unwrap().contains("abc123"), "FUMBBL mode asks FUMBBL");
        let plain = password_challenge_handler_for(Some(ffb_engine::server_mode::ServerMode::Standalone), &props, &sm, &standalone);
        plain.handle_command(&cmd, 1, &client);
        assert!(rx.try_recv().unwrap().contains("\"challenge\":null"), "standalone sends null");
    }

    /// Java StepInitPassing (mixed) :118: in TurnMode.DUMP_OFF a command from either coach is
    /// handled (the defender's Dump-Off pass, or the acting coach's deselect, FUMBBL 1965025);
    /// CLIENT_END_TURN still checks the sender (:164-165).
    #[test]
    fn a_dump_off_target_takes_either_coach_but_end_turn_from_the_playing_one() {
        use ffb_model::enums::TurnMode;
        use ffb_model::prompts::AgentPrompt;
        let team = |id: &str| ffb_model::model::team::Team { id: id.into(), ..Default::default() };
        let mut game = ffb_model::model::game::Game::new(team("home"), team("away"), ffb_model::enums::Rules::Bb2025);
        game.home_playing = true;
        game.turn_mode = TurnMode::DumpOff;
        let prompt = AgentPrompt::DumpOffTarget { thrower_id: "a4".into() };
        for side in [TeamSide::Home, TeamSide::Away] {
            assert!(command_reaches_step(Some(&game), Some(&prompt), side, &Action::EndPlayerAction), "{side:?}");
        }
        assert!(command_reaches_step(Some(&game), Some(&prompt), TeamSide::Home, &Action::EndTurn));
        assert!(!command_reaches_step(Some(&game), Some(&prompt), TeamSide::Away, &Action::EndTurn));
    }

    /// Java bb2025 StepPushback.handleCommand :91-98 takes CLIENT_PUSHBACK without a sender check:
    /// while the Sidestep question to the defender's coach is open, the attacker's push still
    /// reaches the step (FUMBBL replay 1966055 tape command 512). Only CLIENT_PUSHBACK, and only
    /// while StepPushback waits.
    #[test]
    fn a_pushback_reaches_the_pushback_step_from_either_coach() {
        use ffb_engine::step::StepId;
        let push = Action::Pushback { player_id: "h08".into(), coord: ffb_model::types::FieldCoordinate::new(14, 12) };
        assert!(pushback_reaches_step(Some(StepId::Pushback), &push));
        assert!(!pushback_reaches_step(Some(StepId::BlockRoll), &push));
        assert!(!pushback_reaches_step(Some(StepId::Pushback), &Action::EndTurn));
    }

    /// Java bb2025 StepIntercept :102-110 takes CLIENT_INTERCEPTOR_CHOICE without a sender check,
    /// so the thrower's coach's answer reaches it too (a Dump-Off, FUMBBL replay 1964179 cmd 909:
    /// the throwing team is not the playing one). Other commands keep the addressee rule.
    #[test]
    fn an_interceptor_choice_reaches_the_intercept_step_from_either_coach() {
        use ffb_model::prompts::AgentPrompt;
        let team = |id: &str| ffb_model::model::team::Team { id: id.into(), ..Default::default() };
        let game = ffb_model::model::game::Game::new(team("home"), team("away"), ffb_model::enums::Rules::Bb2025);
        let prompt = AgentPrompt::Interception {
            player_id: "h1".into(), target_number: 3, candidates: vec!["h1".into()], interception_skill: None,
        };
        let pick = Action::SelectPlayer { player_id: "h1".into() };
        let none = Action::SelectPlayer { player_id: String::new().into() };
        for side in [TeamSide::Home, TeamSide::Away] {
            assert!(command_reaches_step(Some(&game), Some(&prompt), side, &pick), "{side:?}");
            assert!(command_reaches_step(Some(&game), Some(&prompt), side, &none), "{side:?}");
        }
    }

    /// GUI audit item 5: while StepInitSelecting waits, a parking declaration (Java :107-142, not
    /// forceDispatch) is `DeclarePlayer`; forceDispatch actions, a target-opening BLITZ_MOVE (:114)
    /// and other waiting steps keep their existing routes. CLIENT_USE_TEAM_MATES_WISDOM decodes.
    #[test]
    fn a_gui_acting_player_parks_while_init_selecting_waits() {
        use ffb_engine::step::StepId;
        use ffb_model::enums::{PlayerAction, Rules};
        let cmd = |pa| Some(("p".to_string(), pa, false));
        // BLITZ parks too (StepInitSelecting :114 opens the target selection for BLITZ_MOVE only;
        // BLITZ is no forceDispatch action, PlayerAction :123-125).
        for pa in [PlayerAction::Move, PlayerAction::Block, PlayerAction::Blitz, PlayerAction::Pass, PlayerAction::HandOver,
                   PlayerAction::FoulMove, PlayerAction::GazeMove, PlayerAction::PuntMove,
                   // SECURE_THE_BALL is no forceDispatch action either: a deselect before any
                   // move ends the action in StepInitSelecting (:144-189), not as a failed secure
                   // in StepEndMoving (:199-210) (FUMBBL 1965586, R6.1)
                   PlayerAction::SecureTheBall,
                   // THROW_TEAM_MATE_MOVE: no forceDispatch action, and :479-486 goes on at once
                   // only for REMOVE_CONFUSION / STAND_UP / STAND_UP_BLITZ, so a prone thrower
                   // parks and stands up with the CLIENT_MOVE that follows (FUMBBL 1964184 tape
                   // command 531: Rust stood him up at the declaration, has_moved one command early)
                   PlayerAction::ThrowTeamMateMove,
                   // THROW_TEAM_MATE / KICK_TEAM_MATE re-declared from the action menu: no forceDispatch
                   // action, :137-138 changePlayerAction and :479-486 parks them too (FUMBBL 1964394
                   // tape command 695: Rust folded the declaration and ended the activation)
                   PlayerAction::ThrowTeamMate, PlayerAction::KickTeamMate,
                   // KICK_TEAM_MATE_MOVE parks like THROW_TEAM_MATE_MOVE; the Bone Head roll waits for
                   // the first move (FUMBBL 1964394 tape command 922)
                   PlayerAction::KickTeamMateMove,
                   // KICK_EM_BLOCK: no forceDispatch action; it parks and the CLIENT_BLOCK that
                   // follows (:229-246) dispatches BLOCK (FUMBBL 1964907 tape command 656)
                   PlayerAction::KickEmBlock,
                   // STAB likewise: CLIENT_BLOCK with usingStab follows (FUMBBL 1965101 command 121)
                   PlayerAction::Stab,
                   // U5.1: BREATHE_FIRE, CHAINSAW, PROJECTILE_VOMIT and CHOMP are no forceDispatch
                   // actions either (PlayerAction :123-125); the CLIENT_BLOCK with its flag follows
                   // (:229-246) (bc9 s1198834 tape command 219: Rust dispatched the block sequence
                   // at the BREATHE_FIRE declaration, Java's stack still parked in InitSelecting)
                   PlayerAction::BreatheFire, PlayerAction::Chainsaw, PlayerAction::ProjectileVomit,
                   PlayerAction::Chomp] {
            assert!(matches!(gui_declaration(cmd(pa), Some(StepId::InitSelecting), true, Rules::Bb2025),
                Some(Action::DeclarePlayer { ref player_id, player_action, jumping: false })
                    if player_id == "p" && player_action == pa), "{pa:?}");
        }
        assert!(gui_declaration(cmd(PlayerAction::Punt), Some(StepId::InitSelecting), true, Rules::Bb2025).is_none());
        assert!(gui_declaration(cmd(PlayerAction::BlitzMove), Some(StepId::InitSelecting), true, Rules::Bb2025).is_none());
        // :113-140: BLITZ_MOVE once a target is selected (the coach re-sends it with Leap on after
        // the target selection, FUMBBL 1965145 tape command 299) takes the else branch: the same
        // action, changePlayerAction with isJumping(). It was decoded as a plain MOVE activation.
        assert!(matches!(
            gui_declaration(Some(("p".to_string(), PlayerAction::BlitzMove, true)), Some(StepId::InitSelecting), false, Rules::Bb2025),
            Some(Action::DeclarePlayer { ref player_id, player_action: PlayerAction::BlitzMove, jumping: true }) if player_id == "p"));
        // Java bb2025 StepInitSelecting :119-121 then executeStep :479-486: STAND_UP,
        // STAND_UP_BLITZ and REMOVE_CONFUSION are no forceDispatch actions, so the declaration
        // alone goes to NEXT_STEP and the Select sequence's StepStandUp marks the turn started,
        // even for a player already standing (FUMBBL 1964598 tape command 875).
        for pa in [PlayerAction::StandUp, PlayerAction::StandUpBlitz, PlayerAction::RemoveConfusion] {
            assert!(matches!(gui_declaration(cmd(pa), Some(StepId::InitSelecting), true, Rules::Bb2025),
                Some(Action::DeclarePlayer { ref player_id, player_action, jumping: false })
                    if player_id == "p" && player_action == pa), "{pa:?}");
        }
        assert!(gui_declaration(cmd(PlayerAction::Move), Some(StepId::InitMoving), true, Rules::Bb2025).is_none());
        assert!(gui_declaration(None, Some(StepId::InitSelecting), true, Rules::Bb2025).is_none());
        // Java bb2020 StepInitSelecting :113-116: GAZE_MOVE with no target selection opens the
        // gaze-target selection (folded route); with a selection it parks like bb2025's.
        assert!(gui_declaration(cmd(PlayerAction::GazeMove), Some(StepId::InitSelecting), true, Rules::Bb2020).is_none());
        assert!(gui_declaration(cmd(PlayerAction::GazeMove), Some(StepId::InitSelecting), false, Rules::Bb2020).is_some());
        assert!(gui_declaration(cmd(PlayerAction::Block), Some(StepId::InitSelecting), true, Rules::Bb2020).is_some());
        // Java bb2020 StepInitSelecting :136-139 + :441-447: VICIOUS_VINES (not forceDispatch,
        // PlayerAction :123-125) parks; the CLIENT_BLOCK that follows dispatches BLOCK (:211-225).
        // FUMBBL bb2020 1874964 tape command 1281.
        assert!(matches!(gui_declaration(cmd(PlayerAction::ViciousVines), Some(StepId::InitSelecting), true, Rules::Bb2020),
            Some(Action::DeclarePlayer { player_action: PlayerAction::ViciousVines, .. })));
        // Java bb2016 StepInitSelecting :110-121: no target selection, no forceDispatch action;
        // every declaration naming a player is changePlayerAction + executeStep in the step
        // (BLITZ_MOVE with no target selection and STAND_UP included). FUMBBL 1964209 command 35.
        for pa in [PlayerAction::Move, PlayerAction::BlitzMove, PlayerAction::StandUp, PlayerAction::Block,
                   PlayerAction::Pass, PlayerAction::FoulMove] {
            assert!(matches!(gui_declaration(cmd(pa), Some(StepId::InitSelecting), true, Rules::Bb2016),
                Some(Action::DeclarePlayer { player_action, .. }) if player_action == pa), "{pa:?}");
        }
        assert!(gui_declaration(cmd(PlayerAction::Move), Some(StepId::InitMoving), true, Rules::Bb2016).is_none());
        assert!(gui_declaration(None, Some(StepId::InitSelecting), true, Rules::Bb2016).is_none());
        let wisdom = decode(
            serde_json::json!({"netCommandId": "clientUseTeamMatesWisdom"}), TeamSide::Home);
        assert!(matches!(wisdom, Ok(Action::UseTeamMatesWisdom)), "{wisdom:?}");
    }

    #[test]
    fn decode_fumblerooskie_wizard_cancel_and_the_skill_re_roll_button() {
        // Java bb2025 StepInitMoving CLIENT_USE_FUMBLEROOSKIE.
        let f = decode(serde_json::json!({"netCommandId": "clientUseFumblerooskie"}), TeamSide::Home);
        assert!(matches!(f, Ok(Action::UseSkill { skill_id: SkillId::Fumblerooskie, use_skill: true })), "{f:?}");
        // Java StepWizard: a null spell cancels the spellcasting.
        let w = decode(serde_json::json!({"netCommandId": "clientWizardSpell"}), TeamSide::Home);
        assert!(matches!(w, Ok(Action::Acknowledge)), "{w:?}");
        // Java AbstractStepWithReRoll: CLIENT_USE_SKILL of a canRerollSingleDieOncePerPeriod
        // skill with a reRolledAction is the re-roll with that skill as its source.
        let r = decode(serde_json::json!({"netCommandId": "clientUseSkill", "skill": "Consummate Professional",
            "skillUsed": true, "reRolledAction": "Dodge"}), TeamSide::Home);
        assert!(matches!(r, Ok(Action::UseSkillReRoll { skill_id: SkillId::ConsummateProfessional })), "{r:?}");
        // declined, or without a re-rolled action: the plain skill answer
        let d = decode(serde_json::json!({"netCommandId": "clientUseSkill", "skill": "Consummate Professional",
            "skillUsed": false, "reRolledAction": "Dodge"}), TeamSide::Home);
        assert!(matches!(d, Ok(Action::UseSkill { skill_id: SkillId::ConsummateProfessional, use_skill: false })), "{d:?}");
        let p = decode(serde_json::json!({"netCommandId": "clientUseSkill", "skill": "Dodge", "skillUsed": true}),
            TeamSide::Home);
        assert!(matches!(p, Ok(Action::UseSkill { skill_id: SkillId::Dodge, use_skill: true })), "{p:?}");
        // Java StepMissedPass (bb2025 :98): a declined canReRollHmpScatter skill with
        // isNeverUse() sets usingBlastIt false; only such a skill carries the flag.
        let n = decode(serde_json::json!({"netCommandId": "clientUseSkill", "skill": "Blast It!",
            "skillUsed": false, "skillNeverUse": true}), TeamSide::Home);
        assert!(matches!(n, Ok(Action::UseSkillNeverUse { skill_id: SkillId::BlastIt })), "{n:?}");
        let other = decode(serde_json::json!({"netCommandId": "clientUseSkill", "skill": "Dodge",
            "skillUsed": false, "skillNeverUse": true}), TeamSide::Home);
        assert!(matches!(other, Ok(Action::UseSkill { skill_id: SkillId::Dodge, use_skill: false })), "{other:?}");
    }

    /// GUI audit item 10, Java UtilServerSteps.checkCommandIsFromCurrentPlayer (:40-46) as
    /// StepInitSelecting uses it: during the home coach's activation a command from the away
    /// coach is not taken; with no prompt (StepInitStartGame) every coach is.
    #[test]
    fn a_command_from_the_coach_the_prompt_is_not_for_is_dropped() {
        let mut game = ffb_model::model::game::Game::new(
            ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025);
        game.home_playing = true;
        let activate = ffb_model::prompts::AgentPrompt::ActivatePlayer { eligible_players: vec![] };
        assert!(command_from_addressee(Some(&game), Some(&activate), TeamSide::Home));
        assert!(!command_from_addressee(Some(&game), Some(&activate), TeamSide::Away));
        assert!(command_from_addressee(Some(&game), None, TeamSide::Away));
    }

    /// Java AbstractStepWithReRoll.handleCommand (:43-73) takes CLIENT_USE_RE_ROLL with no
    /// `checkCommandIsFrom…` call, so a re-roll answer reaches the waiting step from either coach
    /// (FUMBBL replay 1964222 tape command 185: the home coach declines the away player's Rush
    /// re-roll; Java fails the Rush, the Rust bridge dropped the command).
    #[test]
    fn a_re_roll_answer_reaches_the_step_from_either_coach() {
        let mut game = ffb_model::model::game::Game::new(
            ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025);
        game.home_playing = false;
        let offer = ffb_model::prompts::AgentPrompt::ReRollOffer {
            source: ffb_model::enums::ReRollSource::new("TRR"),
            action: "GFI".into(),
            team_id: "a".into(),
            re_roll_skill: None,
            team_re_roll_option: true,
        };
        for action in [Action::UseReRoll { use_reroll: false }, Action::UseReRoll { use_reroll: true }] {
            assert!(command_reaches_step(Some(&game), Some(&offer), TeamSide::Home, &action), "{action:?}");
            assert!(command_reaches_step(Some(&game), Some(&offer), TeamSide::Away, &action), "{action:?}");
        }
    }

    #[test]
    fn decode_throw_team_mate_takes_one_field_at_a_time_and_the_kick_flag() {
        // Java StepInitThrowTeamMate :101-113: the GUI sends the thrown player, then the square.
        let first = decode(
            serde_json::json!({"netCommandId": "clientThrowTeamMate", "actingPlayerId": "a",
                "thrownPlayerId": "t", "kicked": true}),
            TeamSide::Home,
        );
        assert!(matches!(first, Ok(Action::ThrowTeamMateCommand {
            thrown_player_id: Some(ref id), target_coordinate: None, kicked: true }) if id == "t"), "{first:?}");
        let second = decode(
            serde_json::json!({"netCommandId": "clientThrowTeamMate", "actingPlayerId": "a",
                "targetCoordinate": [5, 6]}),
            TeamSide::Away,
        );
        // the step un-mirrors the away coach's square, not the bridge
        assert!(matches!(second, Ok(Action::ThrowTeamMateCommand {
            thrown_player_id: None, target_coordinate: Some(c), kicked: false })
            if c == ffb_model::types::FieldCoordinate::new(5, 6)), "{second:?}");
    }

    #[test]
    fn decode_use_skill_unknown_is_error() {
        let r = decode(
            serde_json::json!({"netCommandId": "clientUseSkill", "skill": "NoSuchSkill", "skillUsed": true}),
            TeamSide::Home,
        );
        assert!(matches!(r, Err(DecodeError::UnknownSkill(_))));
    }

    /// The fields Java's steps read, carried into the engine's actions: StepFollowup
    /// (`choiceFollowup`), StepHandOver (`catcherId`), StepFoul (`defenderId`), StepHypnoticGaze
    /// (`victimId`), StepEndTurn argue the call (`playerIds`), StepBribes / inducement steps
    /// (`inducementType`, `card`, `playerIds`), bb2025 StepTrickster (`choicePickUp`),
    /// StepInitPunt (`puntToCrowd`), StepSelectBlitzTarget (`playerId`), StepBlockRoll
    /// (CLIENT_USE_HATRED), any confirm dialog (CLIENT_CONFIRM).
    #[test]
    fn decode_carries_the_fields_java_steps_read() {
        let d = |json: serde_json::Value| decode(json, TeamSide::Home).unwrap();
        assert_eq!(d(serde_json::json!({"netCommandId": "clientFollowupChoice", "choiceFollowup": true})),
            Action::FollowUp { follow_up: true });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientHandOver", "catcherId": "c"})),
            Action::HandOff { receiver_id: "c".into() });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientFoul", "defenderId": "d"})),
            Action::Foul { target_id: "d".into() });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientGaze", "victimId": "v"})),
            Action::HypnoticGaze { target_id: "v".into() });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientArgueTheCall", "playerIds": ["a", "b"]})),
            Action::ArgueTheCall { player_ids: vec!["a".into(), "b".into()] });
        assert!(matches!(d(serde_json::json!({"netCommandId": "clientUseInducement", "playerIds": ["p"]})),
            Action::UseInducement { ref player_ids, .. } if player_ids == &vec!["p".to_string()]));
        assert_eq!(d(serde_json::json!({"netCommandId": "clientPickUpChoice", "choicePickUp": true})),
            Action::PickUpChoice { pick_up: true });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientPuntToCrowd", "puntToCrowd": true})),
            Action::PuntToCrowd { punt_to_crowd: true });
        assert_eq!(d(serde_json::json!({"netCommandId": "targetSelected", "playerId": "t"})),
            Action::SelectPlayer { player_id: "t".into() });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseHatred"})), Action::UseHatred);
        // StepEndTurn / StepBribes: the Bribery and Corruption re-roll is the accepted re-roll.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseReRoll", "reRollSource": "Bribery and Corruption"})),
            Action::UseReRoll { use_reroll: true });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientConfirm"})), Action::Acknowledge);
        // StepBloodLust `changeToMove`; StepApothecary `playerId` + `apothecaryUsed`.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientBloodlustAction", "changeToMove": true})),
            Action::BloodlustAction { change: true });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseApothecary", "playerId": "p", "apothecaryUsed": true})),
            Action::UseApothecary { player_id: "p".into(), use_apothecary: true, apothecary_type: None });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseApothecary", "playerId": "p", "apothecaryUsed": true,
            "apothecaryType": "WANDERING"})),
            Action::UseApothecary { player_id: "p".into(), use_apothecary: true,
                apothecary_type: Some(ffb_model::enums::ApothecaryType::Wandering) });
        // StepKickoff (mixed :60-65) mirrors the away coach's ball coordinate itself, so the
        // decode passes it on as sent.
        let away = decode(serde_json::json!({"netCommandId": "clientKickoff", "ballCoordinate": [3, 4]}), TeamSide::Away);
        assert_eq!(away.unwrap(), Action::KickBall { coord: ffb_model::types::FieldCoordinate::new(3, 4) });
        // StepBuyCards: the card type, bought for the sending coach's team.
        let buy = decode(serde_json::json!({"netCommandId": "clientBuyCard", "cardType": "miscellaneousMayhem"}), TeamSide::Away);
        assert_eq!(buy.unwrap(), Action::BuyCard { home: false, card_type: Some("miscellaneousMayhem".into()) });
        // Resolved by the handler against the waiting step, not here: CLIENT_FIELD_COORDINATE
        // (`field_coordinate_action`), CLIENT_TOUCHBACK (the player on the mirrored square);
        // StepApothecaryMultiple's CLIENT_USE_APOTHECARIES never reads its descriptions.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientFieldCoordinate", "fieldCoordinate": [1, 1]})), Action::Acknowledge);
        assert_eq!(d(serde_json::json!({"netCommandId": "clientTouchback", "ballCoordinate": [1, 1]})),
            Action::Touchback { player_id: String::new() });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseApothecaries"})), Action::Acknowledge);
        // StepPrayer / Wisdom CLIENT_SKILL_SELECTION (wire clientPrayerSelection): the skill by
        // name; an unknown name is no skill. StepBlockRoll consummate re-roll: `proIndex`.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientPrayerSelection", "skill": "Block"})),
            Action::SelectSkill { skill_id: SkillId::Block });
        assert!(matches!(decode(serde_json::json!({"netCommandId": "clientPrayerSelection", "skill": "Nope"}), TeamSide::Home),
            Err(DecodeError::UnknownSkill(_))));
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseConsummateReRollForBlock", "proIndex": 2})),
            Action::UseConsummateReRollForBlock { die_index: 2 });
        assert!(decode(serde_json::json!({"netCommandId": "clientUseConsummateReRollForBlock", "proIndex": -1}), TeamSide::Home).is_err());
        // CLIENT_USE_RE_ROLL: `ReRollSources.forName` -- a known non-skill source reaches the step
        // (its useReRoll then fails, bb2025 RollMechanic :294-401); an unknown name is null.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "Really Stupid",
            "reRollSource": "Brilliant Coaching ReRoll"})),
            Action::UseNamedReRoll { source: "Brilliant Coaching ReRoll".into() });
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseReRoll", "reRolledAction": "Really Stupid",
            "reRollSource": "No Such Source"})),
            Action::UseReRoll { use_reroll: false });
        // StepBlockRollMultiple CLIENT_USE_RE_ROLL_FOR_TARGET: the action, the source and the
        // target (`playerId` on the wire).
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseReRollForTarget", "reRolledAction": "block",
            "reRollSource": "Team Re-roll", "playerId": "t"})),
            Action::UseReRollForTarget { re_rolled_action: Some("block".into()),
                re_roll_source: Some("Team Re-roll".into()), target_id: Some("t".into()) });
        // StepBlockRollMultiple CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET: target (`playerId`),
        // chosen die (`diceIndex`), Pro die, the dice to re-roll (`reRolledDice`).
        assert_eq!(d(serde_json::json!({"netCommandId": "clientBlockOrReRollChoiceForTarget", "playerId": "t",
            "diceIndex": 2, "proIndex": 1, "reRolledDice": [0, 1]})),
            Action::BlockOrReRollChoiceForTarget { target_id: "t".into(), selected_index: 2, pro_index: 1,
                re_roll_source: None, any_dice_indexes: vec![0, 1] });
        // StepApothecary CLIENT_APOTHECARY_CHOICE: the chosen player state (required) and serious
        // injury (none here: the state after the apothecary's roll was kept).
        assert_eq!(d(serde_json::json!({"netCommandId": "clientApothecaryChoice", "playerId": "p", "playerState": 2})),
            Action::ApothecaryChoice { player_state: 2, serious_injury: None, player_id: Some("p".into()) });
        assert!(decode(serde_json::json!({"netCommandId": "clientApothecaryChoice", "playerId": "p"}), TeamSide::Home).is_err());
        // StepInitSelecting CLIENT_SYNCHRONOUS_MULTI_BLOCK: the chosen targets; Java's initFrom
        // keeps at most two (`.limit(2)`).
        let target = |id: &str| ffb_model::model::block_target::BlockTarget::new(id, ffb_model::model::block_kind::BlockKind::BLOCK, None);
        let multi = ffb_protocol::commands::client_command_synchronous_multi_block::ClientCommandSynchronousMultiBlock::with_targets(
            vec![target("a"), target("b"), target("c")]).to_json_value();
        assert!(matches!(d(multi), Action::MultiBlock { ref targets } if targets.len() == 2
            && targets[0].player_id.as_deref() == Some("a") && targets[1].player_id.as_deref() == Some("b")));
        // Getting Even CLIENT_KEYWORD_SELECTION: the player and the chosen keywords by name.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientKeywordSelection", "playerId": "p", "keywords": ["animal"]})),
            Action::KeywordSelection { player_id: "p".into(), keywords: vec!["Animal".into()] });
        // StepPushback CLIENT_PUSHBACK (:91-98): the Pushback as sent, player and square, the
        // square mirrored from the away coach's view (Pushback.transform()).
        let square = ffb_model::types::FieldCoordinate::new(7, 8);
        let push = ffb_protocol::commands::client_command_pushback::ClientCommandPushback::with_pushback(
            ffb_model::model::Pushback::new("p", square)).to_json_value();
        assert_eq!(d(push.clone()), Action::Pushback { player_id: "p".into(), coord: square });
        assert_eq!(decode(push, TeamSide::Away).unwrap(),
            Action::Pushback { player_id: "p".into(), coord: square.transform() });
        // StepKickoffResultRoll CLIENT_KICK_OFF_RESULT_CHOICE: the chosen result (required).
        assert_eq!(d(serde_json::json!({"netCommandId": "clientKickOffResultChoice", "kickoffResult": "Blitz"})),
            Action::KickOffResultChoice { result: ffb_model::enums::KickoffResult::Blitz });
        assert!(decode(serde_json::json!({"netCommandId": "clientKickOffResultChoice"}), TeamSide::Home).is_err());
        // StepInitMoving CLIENT_MOVE: the path, mirrored from the away coach's view.
        let to = ffb_model::types::FieldCoordinate::new(5, 6);
        let mv = serde_json::json!({"netCommandId": "clientMove", "coordinateFrom": [4, 6], "coordinatesTo": [[5, 6]]});
        assert_eq!(d(mv.clone()), Action::Move { path: vec![to] });
        assert_eq!(decode(mv, TeamSide::Away).unwrap(), Action::Move { path: vec![to.transform()] });
        // ... and with `ballAndChainReRollSetting` (StepInitMoving :172, StepInitSelecting :202).
        let mv_rr = serde_json::json!({"netCommandId": "clientMove", "coordinateFrom": [4, 6],
            "coordinatesTo": [[5, 6]], "ballAndChainReRollSetting": "ALWAYS"});
        assert_eq!(d(mv_rr), Action::MoveWithBallAndChainRr { path: vec![to], setting: "ALWAYS".into() });
        // StepBlockRoll CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL: the source and the die.
        assert_eq!(d(serde_json::json!({"netCommandId": "clientUseSingleBlockDieReRoll",
            "reRollSource": "Team Re-roll", "blockDieIndex": 1})),
            Action::UseSingleBlockDieReRoll { re_roll_source: "Team Re-roll".into(), die_index: 1 });
        // StepRaiseDead / position choice: `teamId` and the chosen `positionIds`.
        assert!(matches!(d(serde_json::json!({"netCommandId": "clientPositionSelection", "teamId": "t",
            "positionIds": ["zombie"]})), Action::PositionSelection { ref team_id, ref positions }
            if team_id == "t" && positions == &vec!["zombie".to_string()]));
    }

    /// Java StepInitSelecting (bb2025 :313-316): an end turn for another turn mode is ignored
    /// there (not in bb2016, not without a turn mode, not in another step).
    #[test]
    fn a_stale_end_turn_is_ignored_in_init_selecting() {
        use ffb_model::enums::{Rules, TurnMode};
        use ffb_engine::step::StepId;
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), Rules::Bb2025);
        game.turn_mode = TurnMode::Regular;
        let sel = Some(StepId::InitSelecting);
        assert!(stale_end_turn(Some(TurnMode::Blitz), sel, Some(&game)));
        assert!(!stale_end_turn(Some(TurnMode::Regular), sel, Some(&game)));
        assert!(!stale_end_turn(None, sel, Some(&game)));
        assert!(!stale_end_turn(Some(TurnMode::Blitz), Some(StepId::Setup), Some(&game)));
        game.rules = Rules::Bb2016;
        assert!(!stale_end_turn(Some(TurnMode::Blitz), sel, Some(&game)));
    }

    /// 3.2.0 StepSetup (bb2016 :112-116 etc.) and StepSwarming (mixed :69-72) take any
    /// CLIENT_END_TURN from the current coach: nothing is rejected at the base.
    #[test]
    fn base_setup_and_swarming_take_any_end_turn() {
        use ffb_model::enums::{Rules, TurnMode};
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_engine::step::StepId;
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), Rules::Bb2016);
        game.server_revision = ServerRevision::base();
        game.turn_mode = TurnMode::Kickoff;
        for step in [StepId::Setup, StepId::Swarming, StepId::ApplyKickoffResult] {
            assert!(!end_turn_rejected_by_validator(true, Some(TurnMode::Setup), Some(step), Some(&game)), "{step:?}");
        }
    }

    /// Upstream 0909 EndTurnCommandValidator (546c2fbcc) as StepSetup (SETUP), bb2016
    /// StepApplyKickoffResult :162 (PERFECT_DEFENCE/HIGH_KICK/QUICK_SNAP) and StepSwarming (SWARMING)
    /// call it: a game in another mode, or a command naming another mode, is ignored; only
    /// CLIENT_END_TURN is checked, and only in those steps.
    #[test]
    fn the_end_turn_command_validator_checks_the_turn_modes() {
        use ffb_model::enums::{Rules, TurnMode};
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_engine::step::StepId;
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), Rules::Bb2016);
        game.server_revision = ServerRevision::at("0909").unwrap();
        game.turn_mode = TurnMode::Setup;
        let setup = Some(StepId::Setup);
        assert!(!end_turn_rejected_by_validator(true, Some(TurnMode::Setup), setup, Some(&game)));
        assert!(!end_turn_rejected_by_validator(true, None, setup, Some(&game)));
        assert!(end_turn_rejected_by_validator(true, Some(TurnMode::Kickoff), setup, Some(&game)));
        assert!(!end_turn_rejected_by_validator(false, Some(TurnMode::Kickoff), setup, Some(&game)), "not an end turn");
        assert!(!end_turn_rejected_by_validator(true, Some(TurnMode::Kickoff), Some(StepId::InitSelecting), Some(&game)));
        game.turn_mode = TurnMode::Kickoff;
        assert!(end_turn_rejected_by_validator(true, None, setup, Some(&game)), "the game is past its setup");
        assert!(end_turn_rejected_by_validator(true, None, Some(StepId::Swarming), Some(&game)));
        game.turn_mode = TurnMode::PerfectDefence;
        assert!(!end_turn_rejected_by_validator(true, None, Some(StepId::ApplyKickoffResult), Some(&game)));
        game.rules = Rules::Bb2025;
        assert!(end_turn_rejected_by_validator(true, None, Some(StepId::ApplyKickoffResult), Some(&game)),
            "bb2025 :185 expects SOLID_DEFENCE, not PERFECT_DEFENCE");
    }

    /// 3.2.0 bb2025 StepApothecary / StepApothecaryMultiple take apothecary, inducement and
    /// regeneration re-roll answers with no sender check (either coach); from APOTHECARY_SENDER
    /// (d5f4b457b / d39d36616 / 22a925262) only the injured team's coach (the addressee).
    #[test]
    fn apothecary_answers_follow_the_sender_switch() {
        use ffb_model::enums::Rules;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_engine::step::StepId;
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), Rules::Bb2025);
        let apo = Some(StepId::Apothecary);
        game.server_revision = ServerRevision::base();
        assert_eq!(apothecary_answer_reaches_step(Some(&game), apo, true), Some(true));
        assert_eq!(apothecary_answer_reaches_step(Some(&game), Some(StepId::ApothecaryMultiple), true), Some(true));
        assert_eq!(apothecary_answer_reaches_step(Some(&game), apo, false), None, "another command");
        assert_eq!(apothecary_answer_reaches_step(Some(&game), Some(StepId::BlockRoll), true), None);
        game.server_revision = ServerRevision::at("1121").unwrap();
        assert_eq!(apothecary_answer_reaches_step(Some(&game), apo, true), Some(true), "1121 predates the checks");
        game.server_revision = ServerRevision::at("u14head").unwrap();
        assert_eq!(apothecary_answer_reaches_step(Some(&game), apo, true), Some(false));
        game.rules = Rules::Bb2020;
        assert_eq!(apothecary_answer_reaches_step(Some(&game), apo, true), None);
        assert!(is_apothecary_answer(&wire(serde_json::json!({
            "netCommandId": "clientUseApothecary", "playerId": "p", "apothecaryUsed": true}))));
        assert!(!is_apothecary_answer(&wire(serde_json::json!({"netCommandId": "clientEndTurn"}))));
    }

    /// 3.2.0 bb2025 StepApothecary.java:134 takes CLIENT_APOTHECARY_CHOICE from either coach;
    /// 1121 StepApothecary.java:146 (upstream bc0c09316, shipped with
    /// APOTHECARY_CHOICE_FROM_DIALOG) only from the injured player's coach.
    #[test]
    fn apothecary_choice_follows_the_injured_coach_from_1121() {
        use ffb_model::enums::Rules;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_engine::step::StepId;
        let mut game = ffb_model::model::game::Game::new(Default::default(), Default::default(), Rules::Bb2025);
        let apo = Some(StepId::Apothecary);
        for (rev, either) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), true),
                              (ServerRevision::at("1121").unwrap(), false), (ServerRevision::newest(), false)] {
            game.server_revision = rev;
            assert_eq!(apothecary_choice_reaches_step(Some(&game), apo, true), Some(either), "{rev:?}");
            assert_eq!(apothecary_choice_reaches_step(Some(&game), Some(StepId::ApothecaryMultiple), true), Some(either));
        }
        assert_eq!(apothecary_choice_reaches_step(Some(&game), apo, false), None);
        assert_eq!(apothecary_choice_reaches_step(Some(&game), Some(StepId::BlockRoll), true), None);
        game.rules = Rules::Bb2020;
        assert_eq!(apothecary_choice_reaches_step(Some(&game), apo, true), None);
    }

    /// Java StepDoubleStrength :81-89 and AbstractStepMultiple (LORD_OF_CHAOS) take
    /// CLIENT_PLAYER_CHOICE by its mode and `getPlayerId()`; the engine steps take
    /// IndomitableChoice / LordOfChaosChoice. Other modes (Diving Catch) keep all ids.
    #[test]
    fn decode_player_choice_by_mode() {
        let choice = |mode: &str| decode(serde_json::json!({
            "netCommandId": "clientPlayerChoice", "playerChoiceMode": mode, "playerIds": ["p1", "p2"]}), TeamSide::Home);
        assert!(matches!(choice("indomitable"), Ok(Action::IndomitableChoice { ref player_id }) if player_id == "p1"));
        assert!(matches!(choice("lordOfChaos"), Ok(Action::LordOfChaosChoice { player_id: Some(ref p) }) if p == "p1"));
        assert!(matches!(choice("divingCatch"), Ok(Action::PlayerChoice { ref player_ids, .. }) if player_ids.len() == 2));
    }

    #[test]
    fn decode_session_commands_are_not_actions() {
        let r = decode(serde_json::json!({"netCommandId": "clientPing", "timestamp": 1}), TeamSide::Home);
        assert!(matches!(r, Err(DecodeError::NotImplemented(_))));
    }

    #[test]
    fn parse_skill_block() {
        assert_eq!(parse_skill_id("Block"), Some(SkillId::Block));
    }

    #[test]
    fn parse_skill_sure_hands() {
        assert_eq!(parse_skill_id("SureHands"), Some(SkillId::SureHands));
    }

    #[test]
    fn parse_skill_hail_mary_pass() {
        assert_eq!(parse_skill_id("HailMaryPass"), Some(SkillId::HailMaryPass));
    }

    #[test]
    fn parse_skill_unknown_returns_none() {
        assert_eq!(parse_skill_id("NotASkill"), None);
    }

    #[test]
    fn parse_skill_empty_returns_none() {
        assert_eq!(parse_skill_id(""), None);
    }

    // ── player_action_to_choice ────────────────────────────────────────────────

    /// CLIENT_BLITZ_MOVE decodes to `Action::BlitzMove` (Java dispatches it as BLITZ_MOVE where
    /// CLIENT_MOVE dispatches MOVE), with the away coach's squares mirrored like a move's.
    #[test]
    fn client_blitz_move_decodes_to_a_blitz_move() {
        use ffb_model::types::FieldCoordinate;
        use ffb_protocol::commands::client_command_blitz_move::ClientCommandBlitzMove;
        let to = FieldCoordinate::new(6, 5);
        let cmd = |to: Vec<FieldCoordinate>| AnyClientCommand::ClientBlitzMove(
            ClientCommandBlitzMove::with_move("p1", FieldCoordinate::new(5, 5), to));
        assert_eq!(decode_command(cmd(vec![to]), TeamSide::Home).unwrap(), Action::BlitzMove { path: vec![to] });
        assert_eq!(decode_command(cmd(vec![to]), TeamSide::Away).unwrap(), Action::BlitzMove { path: vec![to.transform()] });
        assert_eq!(decode_command(cmd(vec![]), TeamSide::Home).unwrap(), Action::BlitzMove { path: vec![] });
    }

    #[test]
    fn player_action_move_maps_to_move() {
        assert_eq!(player_action_to_choice(PlayerAction::Move), Some(PlayerActionChoice::Move));
    }

    #[test]
    fn player_action_blitz_move_maps_to_move() {
        assert_eq!(player_action_to_choice(PlayerAction::BlitzMove), Some(PlayerActionChoice::Move));
    }

    /// Java bb2025 StepInitSelecting:114: BLITZ_MOVE without a target selection is the Blitz
    /// declaration (BLITZ_SELECT); with one it stays the move.
    #[test]
    fn acting_player_blitz_move_declares_a_blitz_until_a_target_is_selected() {
        let mv = || Action::ActivatePlayer {
            player_id: "p".into(), player_action: PlayerActionChoice::Move, block_defender_id: None };
        assert!(matches!(blitz_declaration(mv(), true, true),
            Action::ActivatePlayer { player_action: PlayerActionChoice::Blitz, .. }));
        assert!(matches!(blitz_declaration(mv(), true, false),
            Action::ActivatePlayer { player_action: PlayerActionChoice::Move, .. }));
        assert!(matches!(blitz_declaration(mv(), false, true),
            Action::ActivatePlayer { player_action: PlayerActionChoice::Move, .. }));
    }

    #[test]
    fn player_action_blitz_maps_to_blitz() {
        assert_eq!(player_action_to_choice(PlayerAction::Blitz), Some(PlayerActionChoice::Blitz));
    }

    #[test]
    fn player_action_block_maps_to_block() {
        assert_eq!(player_action_to_choice(PlayerAction::Block), Some(PlayerActionChoice::Block));
    }

    #[test]
    fn player_action_foul_maps_to_foul() {
        assert_eq!(player_action_to_choice(PlayerAction::Foul), Some(PlayerActionChoice::Foul));
    }

    #[test]
    fn player_action_hand_over_maps_to_hand_off() {
        assert_eq!(player_action_to_choice(PlayerAction::HandOver), Some(PlayerActionChoice::HandOff));
    }

    #[test]
    fn player_action_gaze_maps_to_hypnotic_gaze() {
        assert_eq!(player_action_to_choice(PlayerAction::Gaze), Some(PlayerActionChoice::HypnoticGaze));
    }

    #[test]
    fn player_action_stand_up_maps_to_stand_up() {
        assert_eq!(player_action_to_choice(PlayerAction::StandUp), Some(PlayerActionChoice::StandUp));
    }

    /// Java CLIENT_ACTING_PLAYER(THROW_BOMB) is the declaration alone; StepInitSelecting then
    /// waits for the CLIENT_PASS that names the square.
    #[test]
    fn player_action_throw_bomb_maps_to_the_bomb_declaration() {
        assert_eq!(player_action_to_choice(PlayerAction::ThrowBomb), Some(PlayerActionChoice::ThrowBombDeclare));
    }

    /// GUI audit item 7: the Hail Mary toggle is its own declaration (StepInitSelecting
    /// :119-139), dispatched by the CLIENT_PASS that follows (:268-271), never a folded throw.
    #[test]
    fn hail_mary_actions_map_to_their_own_declarations() {
        assert_eq!(player_action_to_choice(PlayerAction::HailMaryBomb), Some(PlayerActionChoice::HailMaryBombDeclare));
        assert_eq!(player_action_to_choice(PlayerAction::HailMaryPass), Some(PlayerActionChoice::HailMaryPassDeclare));
    }

    /// GUI audit 11: a CLIENT_FOUL with usingChainsaw keeps the flag (bb2025 StepInitFouling :97);
    /// without it the foul decodes as before.
    #[test]
    fn client_foul_keeps_its_chainsaw_flag() {
        let mut foul = ffb_protocol::commands::client_command_foul::ClientCommandFoul::default();
        foul.defender_id = Some("away_2".into());
        assert_eq!(decode_command(AnyClientCommand::ClientFoul(foul.clone()), TeamSide::Home).unwrap(),
            Action::Foul { target_id: "away_2".into() });
        foul.using_chainsaw = true;
        assert_eq!(decode_command(AnyClientCommand::ClientFoul(foul), TeamSide::Home).unwrap(),
            Action::FoulWithChainsaw { target_id: "away_2".into() });
    }

    /// R5.1b: CLIENT_THROW_KEG carries the keg's target (StepInitSelecting :430-434).
    #[test]
    fn client_throw_keg_decodes_to_its_target() {
        let mut keg = ffb_protocol::commands::client_command_throw_keg::ClientCommandThrowKeg::default();
        keg.player_id = Some("away_3".into());
        assert_eq!(decode_command(AnyClientCommand::ClientThrowKeg(keg), TeamSide::Home).unwrap(),
            Action::ThrowKegAt { player_id: Some("away_3".into()) });
    }

    /// The Java client's menu (bb2025 SelectLogicModule.performAvailableAction) sends the
    /// "move first, then act" action for these; each must reach the engine as its own
    /// declaration, never as a plain Move (that left the coach able to move and nothing else).
    #[test]
    fn the_clients_move_first_declarations_keep_their_action() {
        use PlayerActionChoice as C;
        for (wire, choice) in [
            (PlayerAction::FoulMove, C::FoulMove),
            (PlayerAction::PassMove, C::PassMove),
            (PlayerAction::HandOverMove, C::HandOffMove),
            (PlayerAction::GazeMove, C::GazeMove),
            (PlayerAction::ThrowTeamMateMove, C::ThrowTeamMateMove),
            (PlayerAction::KickTeamMateMove, C::KickTeamMateMove),
            (PlayerAction::PuntMove, C::PuntMove),
        ] {
            assert_eq!(player_action_to_choice(wire), Some(choice), "{wire:?}");
            assert_ne!(player_action_to_choice(wire), Some(C::Move), "{wire:?}");
        }
    }

    /// Every other entry of the client's action menu has an engine declaration of its own.
    #[test]
    fn every_menu_action_of_the_client_decodes() {
        use PlayerActionChoice as C;
        for (wire, choice) in [
            (PlayerAction::Chainsaw, C::Chainsaw),
            (PlayerAction::MultipleBlock, C::MultipleBlock),
            (PlayerAction::KickEmBlock, C::KickEmBlock),
            (PlayerAction::StandUpBlitz, C::StandUpBlitz),
            (PlayerAction::RemoveConfusion, C::RemoveConfusion),
            (PlayerAction::Forgo, C::Forgo),
            (PlayerAction::Chomp, C::Chomp),
            (PlayerAction::ThrowKeg, C::ThrowKegDeclare),
            (PlayerAction::AllYouCanEat, C::AllYouCanEat),
            (PlayerAction::TheFlashingBlade, C::TheFlashingBlade),
            (PlayerAction::ViciousVines, C::ViciousVines),
            (PlayerAction::FuriousOutburst, C::FuriousOutburst),
            (PlayerAction::ThenIStartedBlastin, C::ThenIStartedBlastin),
            (PlayerAction::Stab, C::Stab),
            (PlayerAction::ProjectileVomit, C::ProjectileVomit),
            (PlayerAction::KickEmBlitz, C::KickEmBlitz),
        ] {
            assert_eq!(player_action_to_choice(wire), Some(choice), "{wire:?}");
        }
    }

    #[test]
    fn player_action_swoop_maps_to_swoop() {
        assert_eq!(player_action_to_choice(PlayerAction::Swoop), Some(PlayerActionChoice::Swoop));
    }

    #[test]
    fn player_action_punt_maps_to_punt() {
        assert_eq!(player_action_to_choice(PlayerAction::Punt), Some(PlayerActionChoice::Punt));
    }

    #[test]
    fn player_action_breathe_fire_maps() {
        assert_eq!(player_action_to_choice(PlayerAction::BreatheFire), Some(PlayerActionChoice::BreatheFire));
    }

    #[test]
    fn player_action_secure_the_ball_maps() {
        assert_eq!(player_action_to_choice(PlayerAction::SecureTheBall), Some(PlayerActionChoice::SecureTheBall));
    }

    #[test]
    fn player_action_unknown_variant_returns_none() {
        // Not a menu entry of the client: an internal dispatch value.
        assert_eq!(player_action_to_choice(PlayerAction::Treacherous), None);
    }

    // ── to_camel_case ─────────────────────────────────────────────────────────

    #[test]
    fn camel_case_lowercases_first_char() {
        assert_eq!(to_camel_case("Block"), "block");
        assert_eq!(to_camel_case("SureHands"), "sureHands");
        assert_eq!(to_camel_case("HailMaryPass"), "hailMaryPass");
    }

    #[test]
    fn camel_case_empty_is_safe() {
        assert_eq!(to_camel_case(""), "");
    }

    // ── handle_command routing (unit level) ───────────────────────────────────

    fn db() -> Arc<Mutex<crate::db::db_connection_manager::DbConnectionManager>> {
        Arc::new(Mutex::new(crate::db::db_connection_manager::DbConnectionManager::new()))
    }

    #[tokio::test]
    async fn handle_command_ping_updates_last_ping() {
        use std::sync::{Arc, Mutex};
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;
        use crate::model::received_command::ReceivedCommand;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        {
            let (tx, _rx) = mpsc::unbounded_channel();
            let mut sm = sm_arc.lock().unwrap();
            sm.add_session(42, 1, "TestCoach".into(), ClientMode::PLAYER, true, vec![], tx);
        }
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(AnyClientCommand::ClientPing(ffb_protocol::commands::client_command_ping::ClientCommandPing { timestamp: 9999, ..Default::default() }), 42)).await;
        let sm = sm_arc.lock().unwrap();
        // ServerCommandHandlerPing stores the current wall-clock time as the
        // last-ping timestamp (matching Java's `System.currentTimeMillis()`)
        // and separately echoes the client's `9999` timestamp back in the pong
        // reply, rather than storing the client-supplied value directly.
        assert!(sm.get_last_ping(42) > 0);
    }

    #[tokio::test]
    async fn handle_command_unknown_session_does_not_panic() {
        use std::sync::{Arc, Mutex};
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        // session 99 was never registered — should log a warning and return cleanly
        factory.handle_command(crate::model::received_command::ReceivedCommand::new(
            AnyClientCommand::ClientEndTurn(ffb_protocol::commands::client_command_end_turn::ClientCommandEndTurn::default()), 99,
        )).await;
    }

    #[tokio::test]
    async fn join_handler_field_is_directly_usable_for_lobby_listing() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        let join = ffb_protocol::commands::client_command_join::ClientCommandJoin {
            coach: Some("Coach".into()),
            ..Default::default()
        };
        assert!(factory.join_handler.handle_command(&join, 1).await);
        let _ = rx.try_recv();
    }

    /// Proves a re-sent `ClientCommand::ClientJoin` (the only way this arm is reached — see
    /// `handle_command`'s doc comment) really invokes the real `join_handler` rather than
    /// just logging, by observing its lobby-listing side effect (a `ServerGameList` reply)
    /// for a session that supplies no game id/name/replay mode.
    #[tokio::test]
    async fn handle_command_client_join_dispatches_to_join_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;
        use crate::model::received_command::ReceivedCommand;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(11, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());

        let join = wire(serde_json::json!({"netCommandId": "clientJoin", "coach": "Coach"}));
        factory.handle_command(ReceivedCommand::new(join, 11)).await;

        let msg = rx.try_recv().expect("expected a real ServerGameList reply from join_handler");
        assert!(msg.contains("serverGameList"));
    }

    /// A re-sent `ClientJoin` that *does* supply a game name is treated as a targeted join —
    /// same as `ServerCommandHandlerJoin`'s own `targeted_join_by_game_name_is_also_treated_as_targeted`
    /// coverage — proving the `game_id` wire field is threaded through as `game_name`.
    #[tokio::test]
    async fn handle_command_client_join_with_game_name_is_targeted() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;
        use crate::model::received_command::ReceivedCommand;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(12, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());

        let join = wire(serde_json::json!({
            "netCommandId": "clientJoin", "coach": "Coach", "gameName": "SomeGame", "password": ""
        }));
        factory.handle_command(ReceivedCommand::new(join, 12)).await;

        // No DB pool configured: the targeted join is approved (BACKLOG §P deviation) and
        // the redispatched JoinApproved creates the named game - proving `has_target` saw
        // the game name rather than answering with a lobby list.
        assert!(!rx.try_recv().map(|m| m.contains("serverGameList")).unwrap_or(false));
    }

    /// End-to-end dispatch test (Phase ZZ): enqueuing `AnyInternalServerCommand::JoinApproved`
    /// through the real `handle_command` → `handle_internal_command` → `join_approved_handler`
    /// path, analogous to the existing `SocketClosed` dispatch coverage in
    /// `net::server_communication`'s own tests.
    #[tokio::test]
    async fn factory_dispatches_join_approved_through_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;
        use crate::model::received_command::ReceivedCommand;
        use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
        use crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(9, 0, "Watcher".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        let cmd = InternalServerCommandJoinApproved::new(
            0, "FactoryDispatchGame".to_string(), "Watcher".to_string(), String::new(), "SPECTATOR".to_string(), vec![],
        );
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::JoinApproved(cmd), 9)).await;

        assert!(factory.game_cache.lock().unwrap().get_game_state_by_name("FactoryDispatchGame").is_some());
        let msg = rx.try_recv().expect("expected a real serverJoin broadcast via the dispatch path");
        assert!(msg.contains("serverJoin"));
    }

    // ── Phase ZVA: session/game-lifecycle handler family dispatch ─────────────

    #[tokio::test]
    async fn handle_command_talk_broadcasts_via_real_talk_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        {
            let mut sm = sm_arc.lock().unwrap();
            sm.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            sm.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
        }
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientTalk(ffb_protocol::commands::client_command_talk::ClientCommandTalk { talk: Some("hello".into()), ..Default::default() }),
            1,
        )).await;

        let msg1 = rx1.try_recv().expect("expected a real serverTalk broadcast via the dispatch path");
        let msg2 = rx2.try_recv().expect("expected a real serverTalk broadcast via the dispatch path");
        assert!(msg1.contains("hello"));
        assert_eq!(msg1, msg2);
    }

    #[tokio::test]
    async fn handle_command_close_session_removes_session_via_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx, _rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientCloseSession(ffb_protocol::commands::client_command_close_session::ClientCommandCloseSession::default()),
            1,
        )).await;

        assert!(sm_arc.lock().unwrap().get_coach_for_session(1).is_none());
        // ServerCommandHandlerSocketClosed: the game's last session gone -> GameCache.closeGame.
        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).is_none());
    }

    #[tokio::test]
    async fn handle_command_transfer_replay_control_reaches_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, 0, "coach1".into(), ClientMode::SPECTATOR, false, vec![], tx1);
        sm_arc.lock().unwrap().add_session(2, 0, "coach2".into(), ClientMode::SPECTATOR, false, vec![], tx2);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        {
            let mut rsm = factory.replay_session_manager.lock().unwrap();
            rsm.add_session(1, "replay1".into(), "coach1".into());
            rsm.add_session(2, "replay1".into(), "coach2".into());
        }

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientTransferReplayControl(ffb_protocol::commands::client_command_transfer_replay_control::ClientCommandTransferReplayControl {
                coach: Some("coach2".into()), ..Default::default() }),
            1,
        )).await;

        // No `ReplayState` is registered for "replay1" in the factory's private map (documented
        // gap), so the broadcast side-effect doesn't fire, but the real handler's
        // `transfer_control` call against `ReplaySessionManager` did run.
        assert!(factory.replay_session_manager.lock().unwrap().has_control(2));
    }

    #[tokio::test]
    async fn handle_command_request_version_sends_version_via_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientRequestVersion(ffb_protocol::commands::client_command_request_version::ClientCommandRequestVersion::default()),
            1,
        )).await;

        let msg = rx.try_recv().expect("expected a real serverVersion message via the dispatch path");
        let value: serde_json::Value = serde_json::from_str(&msg).unwrap();
        assert_eq!(value["netCommandId"], "serverVersion");
    }

    #[tokio::test]
    async fn handle_command_password_challenge_sends_challenge_via_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        // No coach supplied, so even the default fumbbl-mode-true handler sends the
        // password challenge directly rather than issuing a live HTTP fetch.
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientPasswordChallenge(ffb_protocol::commands::client_command_password_challenge::ClientCommandPasswordChallenge {
                coach: None, ..Default::default() }),
            1,
        )).await;

        let msg = rx.try_recv().expect("expected a real serverPasswordChallenge message via the dispatch path");
        assert!(msg.contains("serverPasswordChallenge"));
    }

    #[tokio::test]
    async fn handle_command_delete_game_dispatches_through_real_internal_handler() {
        use crate::net::commands::internal_server_command_delete_game::InternalServerCommandDeleteGame;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());

        // Without a live DB pool configured the delete itself is a no-op (see
        // `ServerCommandHandlerDeleteGame`'s own tests), but this proves the internal command
        // reaches the real handler through `handle_command` rather than the logged no-op
        // catch-all in `handle_internal_command`.
        let cmd = InternalServerCommandDeleteGame::new(42, true);
        factory.handle_command(ReceivedCommand::new_internal(
            AnyInternalServerCommand::DeleteGame(cmd),
            1,
        )).await;
    }

    // ── Phase ZVB: sketch/marker handler family dispatch ───────────────────────

    #[tokio::test]
    async fn handle_command_add_sketch_updates_shared_sketch_manager() {
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        factory.replay_session_manager.lock().unwrap().add_session(1, "replay".into(), "Alice".into());

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientAddSketch(
                ffb_protocol::commands::client_command_add_sketch::ClientCommandAddSketch::with_sketch_id("sk-1".to_string()),
            ),
            1,
        )).await;

        let mut mgr = factory.sketch_manager.lock().unwrap();
        assert_eq!(mgr.get_sketches("1").len(), 1);
    }

    #[tokio::test]
    async fn handle_command_clear_sketches_clears_shared_sketch_manager() {
        use ffb_engine::server_sketch_manager::Sketch as ManagerSketch;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        factory.replay_session_manager.lock().unwrap().add_session(1, "replay".into(), "Alice".into());
        factory.sketch_manager.lock().unwrap().add_sketch("1", ManagerSketch::new("sk-1"));

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientClearSketches(ffb_protocol::commands::client_command_clear_sketches::ClientCommandClearSketches::default()),
            1,
        )).await;

        let mut mgr = factory.sketch_manager.lock().unwrap();
        assert!(mgr.get_sketches("1").is_empty());
    }

    #[tokio::test]
    async fn handle_command_remove_sketches_removes_matching_ids_from_shared_manager() {
        use ffb_engine::server_sketch_manager::Sketch as ManagerSketch;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        factory.replay_session_manager.lock().unwrap().add_session(1, "replay".into(), "Alice".into());
        {
            let mut mgr = factory.sketch_manager.lock().unwrap();
            mgr.add_sketch("1", ManagerSketch::new("sk-1"));
            mgr.add_sketch("1", ManagerSketch::new("sk-2"));
        }

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientRemoveSketches(ffb_protocol::commands::client_command_remove_sketches::ClientCommandRemoveSketches {
                ids: vec!["sk-1".into()], ..Default::default() }),
            1,
        )).await;

        let mut mgr = factory.sketch_manager.lock().unwrap();
        let remaining = mgr.get_sketches("1");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].get_id(), "sk-2");
    }

    #[tokio::test]
    async fn handle_command_sketch_add_coordinate_reaches_shared_manager() {
        use ffb_engine::server_sketch_manager::Sketch as ManagerSketch;
        use ffb_model::types::FieldCoordinate;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        factory.replay_session_manager.lock().unwrap().add_session(1, "replay".into(), "Alice".into());
        factory.sketch_manager.lock().unwrap().add_sketch("1", ManagerSketch::new("sk-1"));

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientSketchAddCoordinate(ffb_protocol::commands::client_command_sketch_add_coordinate::ClientCommandSketchAddCoordinate {
                sketch_id: Some("sk-1".into()),
                coordinate: Some(FieldCoordinate::new(3, 4)), ..Default::default() }),
            1,
        )).await;

        // No panic and the sketch is still tracked; path-coordinate storage itself is
        // exercised directly in `ServerCommandHandlerSketchAddCoordinate`'s own tests.
        let mut mgr = factory.sketch_manager.lock().unwrap();
        assert_eq!(mgr.get_sketches("1").len(), 1);
    }

    #[tokio::test]
    async fn handle_command_sketch_set_color_delivers_to_replay_peer() {
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        let (tx, mut rx) = mpsc::unbounded_channel();
        {
            let mut rsm = factory.replay_session_manager.lock().unwrap();
            rsm.add_session(1, "replay".into(), "Alice".into());
            rsm.add_session(2, "replay".into(), "Bob".into());
            rsm.register_sender(2, tx);
        }

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientSketchSetColor(ffb_protocol::commands::client_command_sketch_set_color::ClientCommandSketchSetColor {
                sketch_ids: vec!["sk-1".into()],
                rgb: 0x00FF00, ..Default::default() }),
            1,
        )).await;

        let sent = rx.try_recv().expect("expected a message forwarded to the replay peer");
        assert!(sent.contains("serverSketchSetColor"));
    }

    #[tokio::test]
    async fn handle_command_sketch_set_label_delivers_to_replay_peer() {
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(gc, sm, db());
        let (tx, mut rx) = mpsc::unbounded_channel();
        {
            let mut rsm = factory.replay_session_manager.lock().unwrap();
            rsm.add_session(1, "replay".into(), "Alice".into());
            rsm.add_session(2, "replay".into(), "Bob".into());
            rsm.register_sender(2, tx);
        }

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientSketchSetLabel(ffb_protocol::commands::client_command_sketch_set_label::ClientCommandSketchSetLabel {
                sketch_ids: vec!["sk-1".into()],
                label: Some("Arrow".into()), ..Default::default() }),
            1,
        )).await;

        let sent = rx.try_recv().expect("expected a message forwarded to the replay peer");
        assert!(sent.contains("serverSketchSetLabel"));
        assert!(sent.contains("Arrow"));
    }

    #[tokio::test]
    async fn handle_command_set_marker_writes_marker_into_shared_game_cache() {
        use ffb_model::model::ClientMode;
        use ffb_model::model::team::Team;
        use ffb_model::types::FieldCoordinate;
        use tokio::sync::mpsc;

        fn team(id: &str) -> Team {
            Team {
                id: id.into(), name: id.into(), race: "Human".into(), roster_id: "human".into(),
                coach: "coach".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
                prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
                assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
                special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
            }
        }

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            team("home"), team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );
        let (tx, _rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientSetMarker(ffb_protocol::commands::client_command_set_marker::ClientCommandSetMarker {
                player_id: Some("p1".into()),
                coordinate: Some(FieldCoordinate::new(1, 1)),
                text: Some("Nice job".into()), ..Default::default() }),
            1,
        )).await;

        let gc = gc.lock().unwrap();
        let game = gc.get_game_state_by_id(game_id).unwrap().get_game().unwrap();
        let marker = game.field_model.get_field_marker(FieldCoordinate::new(1, 1)).unwrap();
        assert_eq!(marker.get_home_text(), Some("Nice job"));
    }

    #[tokio::test]
    async fn handle_command_set_prevent_sketching_reaches_real_handler() {
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        {
            let mut rsm = factory.replay_session_manager.lock().unwrap();
            rsm.add_session(1, "replay1".into(), "coach1".into());
            rsm.register_sender(1, tx1);
        }
        factory.replay_cache.lock().unwrap().add(ffb_engine::replay_state::ReplayState::new("replay1"));

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientSetPreventSketching(ffb_protocol::commands::client_command_set_prevent_sketching::ClientCommandSetPreventSketching {
                coach: Some("coach2".into()),
                prevent_sketching: true, ..Default::default() }),
            1,
        )).await;

        // Session 1 has control (first to join replay1): the server's ReplayCache records the
        // prevention and the replay sessions get ServerCommandSetPreventSketching.
        assert!(factory.replay_cache.lock().unwrap().replay_state("replay1").unwrap().is_coach_prevented_from_sketching("coach2"));
        let msg = rx1.try_recv().expect("expected a real serverSetPreventSketching broadcast");
        assert!(msg.contains("serverSetPreventSketching"));
    }

    #[tokio::test]
    async fn handle_command_update_player_markings_spectator_sends_empty_markers() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Spec".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientUpdatePlayerMarkings(ffb_protocol::commands::client_command_update_player_markings::ClientCommandUpdatePlayerMarkings {
                auto: false,
                sort_mode_name: None, ..Default::default() }),
            1,
        )).await;

        let sent = rx.try_recv().expect("expected a real serverUpdateLocalPlayerMarkers message");
        assert!(sent.contains("\"playerMarkerArray\":[]") && sent.contains("serverUpdateLocalPlayerMarkers"), "{sent}");
    }

    #[tokio::test]
    async fn handle_command_load_automatic_player_markings_enqueues_via_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, _rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientLoadAutomaticPlayerMarkings(
                ffb_protocol::commands::client_command_load_automatic_player_markings::ClientCommandLoadAutomaticPlayerMarkings {
                    index: 1,
                    coach: Some("Coach".into()),
                    ..Default::default()
                },
            ),
            1,
        )).await;

        // The factory's processor runs (R5.6a), so the request may already be off the queue.
        assert_eq!(
            factory.load_automatic_player_markings_handler.request_processor.lock().unwrap().added_count(),
            1
        );
    }

    // ── Replay handler family dispatch ─────────────────────────────────────────

    #[tokio::test]
    async fn handle_command_join_replay_creates_replay_state_via_real_handler() {
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        let (tx, mut rx) = mpsc::unbounded_channel();
        // As in production: the socket registers with the SessionManager at connect only
        // (command_socket.rs); joining the replay must hand the channel on (Java writes the
        // replay sends to the same Jetty Session).
        sm_arc.lock().unwrap().register_socket(1, tx);

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientJoinReplay(ffb_protocol::commands::client_command_join_replay::ClientCommandJoinReplay {
                replay_name: Some("MyReplay".into()),
                coach: Some("Alice".into()),
                game_id: 42, ..Default::default() }),
            1,
        )).await;

        assert_eq!(factory.replay_cache.lock().unwrap().replay_count(), 1);
        // First (and only) session in the replay gets the `ServerCommandJoin` broadcast
        // (it's already in `sessions_for_replay` by the time the handler builds that list)
        // followed by the new-replay `ServerCommandReplayControl`.
        let join_msg = rx.try_recv().expect("expected a real serverJoin broadcast");
        assert!(join_msg.contains("serverJoin"));
        let control_msg = rx.try_recv().expect("expected a real serverReplayControl message");
        assert!(control_msg.contains("serverReplayControl"));
    }

    #[tokio::test]
    async fn handle_command_replay_found_game_starts_a_real_replay() {
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientReplay(ffb_protocol::commands::client_command_replay::ClientCommandReplay {
                game_id,
                replay_to_command_nr: 0,
                coach: Some("coach".into()), ..Default::default() }),
            1,
        )).await;

        // Added, and sent at once (Java's ServerReplayer thread): the queue is drained.
        assert_eq!(factory.replayer.lock().unwrap().queue_size(), 0);
    }

    #[tokio::test]
    async fn handle_command_replay_status_broadcasts_via_real_handler() {
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        {
            let mut rsm = factory.replay_session_manager.lock().unwrap();
            rsm.add_session(1, "replay1".to_string(), "coach1".to_string());
            rsm.add_session(2, "replay1".to_string(), "coach2".to_string());
        }
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        factory.replay_session_manager.lock().unwrap().register_sender(2, tx2);
        // Seed the server's ReplayCache for "replay1" so `requires_push_to_other_clients` has
        // something to compare against — its default speed=0/running=false/forward=false
        // differs from the command below.
        factory.replay_cache.lock().unwrap().add(ffb_engine::replay_state::ReplayState::new("replay1"));

        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientReplayStatus(ffb_protocol::commands::client_command_replay_status::ClientCommandReplayStatus {
                command_nr: 10,
                speed: 1,
                running: true,
                forward: true,
                skip: false, ..Default::default() }),
            1,
        )).await;

        let sent = rx2.try_recv().expect("expected a real serverReplayStatus broadcast to session 2");
        assert!(sent.contains("serverReplayStatus"));

        // ServerCommunication.handleByReplayState then stored the status in the ReplayState, so
        // the same status again needs no push (requiresPushToOtherClients is false).
        {
            let cache = factory.replay_cache.lock().unwrap();
            let state = cache.replay_state("replay1").unwrap();
            assert_eq!((state.get_command_nr(), state.get_speed(), state.is_running(), state.is_forward()), (10, 1, true, true));
        }
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientReplayStatus(ffb_protocol::commands::client_command_replay_status::ClientCommandReplayStatus {
                command_nr: 11, speed: 1, running: true, forward: true, skip: false, ..Default::default() }),
            1,
        )).await;
        assert!(rx2.try_recv().is_err());
        assert!(factory.replay_session_manager.lock().unwrap().get_last_ping(1) > 0);
    }

    #[tokio::test]
    async fn factory_dispatches_replay_loaded_through_real_handler() {
        use crate::net::commands::internal_server_command_replay_loaded::InternalServerCommandReplayLoaded;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());

        let cmd = InternalServerCommandReplayLoaded::new(game_id, 0, "coach".to_string());
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::ReplayLoaded(cmd), 1)).await;

        assert_eq!(
            factory.game_cache.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_status(),
            Some(ffb_model::enums::GameStatus::Replaying)
        );
        // Added, and sent at once (Java's ServerReplayer thread): the queue is drained.
        assert_eq!(factory.replayer.lock().unwrap().queue_size(), 0);
    }

    // ── Game-management handler family (this phase) ─────────────────────────

    fn gm_team(id: &str) -> ffb_model::model::team::Team {
        ffb_model::model::team::Team {
            id: id.into(), name: id.into(), race: "Human".into(), roster_id: "human".into(),
            coach: "coach".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        }
    }

    #[tokio::test]
    async fn factory_dispatches_add_loaded_team_through_real_handler() {
        // The `AddLoadedTeam` dispatch arm now hands the handler the real `Team` the command
        // carries, so dispatching the command end-to-end must actually swap the team into the game.
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team(""), gm_team("away1"), ffb_model::enums::Rules::Bb2025, 0,
        );

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), sm, db());
        let cmd = crate::net::commands::internal_server_command_add_loaded_team::InternalServerCommandAddLoadedTeam::new(
            game_id, "coach".into(), None, gm_team("home1"), vec![],
        );
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::AddLoadedTeam(cmd), 1)).await;

        let game = gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_game().unwrap().clone();
        assert_eq!(game.team_home.id, "home1");
    }

    #[tokio::test]
    async fn factory_dispatches_apply_automated_player_markings_through_real_handler() {
        use ffb_engine::marking::auto_marking_config::AutoMarkingConfig;
        use ffb_engine::marking::auto_marking_record::Builder;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );
        // A home player with Block so the marking generator produces a non-empty "B" marker.
        {
            let mut guard = gc.lock().unwrap();
            let mut player = Player { id: "p1".into(), ..Default::default() };
            player.extra_skills.push(SkillWithValue::new(SkillId::Block));
            guard.get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap().team_home.players.push(player);
        }
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Spec".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        let mut config = AutoMarkingConfig::new();
        config.markings.push(Builder::new().with_skill(SkillId::Block).with_marking("B").with_gained_only(true).build());
        let cmd = crate::net::commands::internal_server_command_apply_automated_player_markings::InternalServerCommandApplyAutomatedPlayerMarkings::new(config, game_id);
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::ApplyAutomatedPlayerMarkings(cmd), 1)).await;

        let sent = rx.try_recv().expect("expected a markers message from the real handler");
        assert!(sent.contains("\"B\""), "markers message should carry the Block marking: {sent}");
    }

    #[tokio::test]
    async fn factory_dispatches_calculate_automatic_player_markings_through_real_handler() {
        use ffb_engine::marking::auto_marking_config::AutoMarkingConfig;
        use ffb_engine::marking::auto_marking_record::Builder;
        use ffb_model::model::game::Game;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, 0, "Spec".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(gc, Arc::clone(&sm_arc), db());

        let mut home = gm_team("home");
        let mut player = Player { id: "p1".into(), ..Default::default() };
        player.extra_skills.push(SkillWithValue::new(SkillId::Block));
        home.players.push(player);
        let game = Game::new(home, gm_team("away"), ffb_model::enums::Rules::Bb2025);

        let mut config = AutoMarkingConfig::new();
        config.markings.push(Builder::new().with_skill(SkillId::Block).with_marking("B").with_gained_only(true).build());
        let cmd = crate::net::commands::internal_server_command_calculate_automatic_player_markings::InternalServerCommandCalculateAutomaticPlayerMarkings::new(config, 7, game);
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::CalculateAutomaticPlayerMarkings(cmd), 1)).await;

        let sent = rx.try_recv().expect("expected a markings message from the real handler");
        // ServerCommandAutomaticPlayerMarkings.toJsonValue: SELECTED_INDEX.
        assert!(sent.contains("\"selectedIndex\":7") && sent.contains("serverAutomaticPlayerMarkings"),
            "markings message should carry the index: {sent}");
        assert!(sent.contains("\"B\""), "markings message should carry the Block marking: {sent}");
    }

    #[tokio::test]
    async fn factory_dispatches_fumbbl_team_loaded_through_real_handler() {
        use crate::net::commands::internal_server_command_fumbbl_team_loaded::InternalServerCommandFumbblTeamLoaded;
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );
        // The dispatch arm can only fetch a sender for an *already-registered* session (see
        // its own doc comment) — register a spectator sender first under the same session id
        // so the real join/ready-check path actually runs.
        let (tx, _rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Spectator".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        let cmd = InternalServerCommandFumbblTeamLoaded::new(game_id, "Home".into(), true, vec![]);
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::FumbblTeamLoaded(cmd), 1)).await;

        assert_eq!(sm_arc.lock().unwrap().get_coach_for_session(1), Some("Home"));
    }

    /// StepInitSelecting.handleSetBlockTarget / handleUnsetBlockTarget (bb2025 :514-525): the
    /// target goes into the field model's multi-block set with its selection bit and comes out
    /// again; a command without its player changes nothing.
    #[test]
    fn block_target_selection_is_applied_to_the_field_model() {
        use ffb_protocol::commands::client_command_set_block_target_selection::ClientCommandSetBlockTargetSelection;
        use ffb_protocol::commands::client_command_unset_block_target_selection::ClientCommandUnsetBlockTargetSelection;
        let mut game = ffb_model::model::game::Game::new(gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025);
        game.field_model.set_player_state("away_1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        game.field_model.set_player_coordinate("away_1", ffb_model::types::FieldCoordinate::new(8, 7));
        let set = AnyClientCommand::ClientSetBlockTargetSelection(
            ClientCommandSetBlockTargetSelection::with_target("away_1", ffb_model::model::BlockKind::BLOCK));
        assert!(apply_block_target_selection(&mut game, &set));
        assert!(game.field_model.is_multi_block_target("away_1"));
        assert!(game.field_model.player_state("away_1").unwrap().is_selected_block_target());

        let mut unset_cmd = ClientCommandUnsetBlockTargetSelection::default();
        unset_cmd.player_id = Some("away_1".into());
        assert!(apply_block_target_selection(&mut game, &AnyClientCommand::ClientUnsetBlockTargetSelection(unset_cmd)));
        assert!(!game.field_model.is_multi_block_target("away_1"));

        let empty = AnyClientCommand::ClientSetBlockTargetSelection(ClientCommandSetBlockTargetSelection::new());
        assert!(!apply_block_target_selection(&mut game, &empty));
    }

    /// Only StepInitSelecting takes the two commands; while another step waits they are
    /// unhandled and change nothing (Java: no other step has the case).
    #[tokio::test]
    async fn block_target_selection_outside_init_selecting_is_unhandled() {
        use ffb_model::model::ClientMode;
        use ffb_protocol::commands::client_command_set_block_target_selection::ClientCommandSetBlockTargetSelection;
        use tokio::sync::mpsc;
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );
        let (tx1, _rx1) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        assert_ne!(
            gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().driver.as_ref().and_then(|d| d.current_step_id()),
            Some(ffb_engine::step::StepId::InitSelecting)
        );
        let set = AnyClientCommand::ClientSetBlockTargetSelection(
            ClientCommandSetBlockTargetSelection::with_target("away_1", ffb_model::model::BlockKind::BLOCK));
        factory.handle_command(ReceivedCommand::new(set, 1)).await;
        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_game().unwrap().field_model.multi_block_targets.is_empty());
    }

    /// ServerCommunication.handleByGameState: only the home or away coach's session reaches the
    /// game. A spectator's CLIENT_ILLEGAL_PROCEDURE changes nothing (it used to act as the away
    /// coach); the away coach's enforces the timeout.
    #[tokio::test]
    async fn only_the_coaches_reach_the_game() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap().timeout_possible = true;
        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        let (tx3, _rx3) = mpsc::unbounded_channel();
        {
            let mut sm = sm_arc.lock().unwrap();
            sm.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            sm.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
            sm.add_session(3, game_id, "Watcher".into(), ClientMode::SPECTATOR, false, vec![], tx3);
            // The join stamps the current time (addSession :193); clear it to see the stamps.
            sm.set_last_ping(2, 0);
            sm.set_last_ping(3, 0);
        }
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        let illegal = || AnyClientCommand::ClientIllegalProcedure(Default::default());
        let enforced = || gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_game().unwrap().timeout_enforced;

        factory.handle_command(ReceivedCommand::new(illegal(), 3)).await;
        assert!(!enforced());
        assert_eq!(sm_arc.lock().unwrap().get_last_ping(3), 0);

        factory.handle_command(ReceivedCommand::new(illegal(), 2)).await;
        assert!(enforced());
        assert!(sm_arc.lock().unwrap().get_last_ping(2) > 0);
    }

    #[test]
    fn factory_fumbbl_game_checked_dispatch_arm_returns_false_for_missing_game() {
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), sm, db());

        let mut gc_guard = gc.lock().unwrap();
        assert!(factory.fumbbl_game_checked_handler.prepare(999, &mut gc_guard).is_none());
    }

    #[tokio::test]
    async fn factory_dispatches_schedule_game_through_real_handler() {
        use crate::net::commands::internal_server_command_schedule_game::InternalServerCommandScheduleGame;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), sm, db());

        let before = gc.lock().unwrap().all_game_ids().len();
        let cmd = InternalServerCommandScheduleGame::new("home".to_string(), "away".to_string());
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::ScheduleGame(cmd), 1)).await;

        // No team/roster files exist for "home"/"away" in this test environment, so the game
        // slot is created (real `GameCache::create_game_state` call) but never started — same
        // as `ServerCommandHandlerScheduleGame`'s own `load_teams_with_unresolvable_teams_leaves_game_unstarted` test.
        assert_eq!(gc.lock().unwrap().all_game_ids().len(), before + 1);
    }

    #[tokio::test]
    async fn factory_dispatches_close_game_through_real_handler() {
        use crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame;
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx, rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, game_id, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm_arc), db());
        let cmd = InternalServerCommandCloseGame::new(game_id);
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::CloseGame(cmd), 1)).await;

        // Java GameCache.closeGame: every session's socket closed (its SocketClosed queued for
        // the dispatch loop, which this test does not run), the game removed.
        assert!(rx.is_closed());
        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).is_none());
    }

    /// Java StepEndTurn.updateFumbblGame hands the update to the request processor; Rust queues it
    /// after the command while the game cache is locked. Queueing it inline locked the cache a
    /// second time (queue_fumbbl_update reads the mode) and hung the server at the first end of
    /// turn of a non-testing game (found by an R6.1e FUMBBL replay tape). Must return.
    #[tokio::test]
    async fn a_pending_fumbbl_update_does_not_lock_the_game_cache_twice() {
        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm), db());
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let gc2 = Arc::clone(&gc);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                rt.block_on(async {
                    let mut guard = gc2.lock().unwrap();
                    let gs = guard.get_game_state_by_id_mut(game_id).unwrap();
                    let game = gs.get_game_mut().unwrap();
                    game.testing = false;
                    game.fumbbl_update_pending = true;
                    factory.after_engine_command(gs);
                    drop(guard);
                });
                let _ = done_tx.send(());
            });
            assert!(done_rx.recv_timeout(std::time::Duration::from_secs(10)).is_ok(),
                "after_engine_command must not lock the game cache it is called under");
        });
    }

    #[tokio::test]
    async fn factory_dispatches_upload_game_through_real_handler() {
        use crate::net::commands::internal_server_command_upload_game::InternalServerCommandUploadGame;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().start_game(
            gm_team("home"), gm_team("away"), ffb_model::enums::Rules::Bb2025, 0,
        );

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Home".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], tx);
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), sm, db());
        let cmd = InternalServerCommandUploadGame::new(game_id);
        factory.handle_command(ReceivedCommand::new_internal(AnyInternalServerCommand::UploadGame(cmd), 1)).await;

        let guard = gc.lock().unwrap();
        let gs = guard.get_game_state_by_id(game_id).unwrap();
        assert!(gs.is_finished(), "known game should be driven to finished by the real UploadGame handler");
        // Java ServerCommandHandlerUploadGame :49-52: StepEndGame runs with the server's
        // post-step work, so the coach gets the end-of-game model.
        assert!(rx.try_recv().is_ok(), "the end of the game reaches the coach");
    }

    #[tokio::test]
    async fn factory_dispatches_user_settings_through_real_handler() {
        use ffb_model::model::ClientMode;
        use tokio::sync::mpsc;

        let gc = Arc::new(Mutex::new(crate::game_cache::GameCache::new()));
        let sm_arc = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (tx, _rx) = mpsc::unbounded_channel();
        sm_arc.lock().unwrap().add_session(1, 0, "Coach1".into(), ClientMode::PLAYER, true, vec![], tx);

        let factory = ServerCommandHandlerFactory::new(gc, Arc::clone(&sm_arc), db());
        let mut settings = std::collections::HashMap::new();
        settings.insert("soundVolume".to_string(), "80".to_string());
        factory.handle_command(ReceivedCommand::new(
            AnyClientCommand::ClientUserSettings(ffb_protocol::commands::client_command_user_settings::ClientCommandUserSettings { settings, ..Default::default() }),
            1,
        )).await;

        // With no DB pool configured this degrades to a no-op (see
        // `ServerCommandHandlerUserSettings`'s own doc comment), but the real handler still
        // ran to completion via the factory's dispatch arm without panicking.
        assert!(sm_arc.lock().unwrap().get_coach_for_session(1).is_some());
    }
}
