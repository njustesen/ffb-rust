/// 1:1 translation of com.fumbbl.ffb.server.FantasyFootballServer.
///
/// Top-level orchestrator: owns `GameCache`, `SessionManager`, and
/// `ServerCommunication`; binds the axum HTTP/WebSocket listener.
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use axum::Router;
use ffb_engine::util::rng::fortuna::Fortuna;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::game_cache::GameCache;
use crate::net::command_servlet::CommandServlet;
use crate::net::command_socket::AppState;
use crate::net::file_servlet::FileServlet;
use crate::net::server_communication::ServerCommunication;
use crate::net::server_db_keep_alive_task::ServerDbKeepAliveTask;
use crate::net::server_game_time_task::ServerGameTimeTask;
use crate::net::server_network_entropy_task::ServerNetworkEntropyTask;
use crate::net::session_manager::SessionManager;
use crate::net::session_timeout_task::SessionTimeoutTask;

/// Java: `FantasyFootballServer`
pub struct FantasyFootballServer {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    /// Java: `dbConnectionManager` local in `start()`, promoted here so handlers
    /// constructed by `run()` can share the same pool.
    db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    /// Java: `fFortuna`, created in `start()` and exposed via `getFortuna()`.
    fortuna: Arc<Mutex<Fortuna>>,
    /// Java: `fDebugLog` (`getDebugLog()`); `None` without SERVER_LOG_FILE and
    /// SERVER_LOG_FOLDER, where Java's constructor fails on the null folder.
    debug_log: Option<Arc<crate::debug_log::DebugLog>>,
    /// Java: the server's `Properties` (`getProperty`), the ini file then the override
    /// (R5.6e: every setting is read from them, an `FFB_*` variable overriding).
    properties: Arc<std::collections::HashMap<String, String>>,
}

impl FantasyFootballServer {
    /// Java: `new FantasyFootballServer()` without properties (tests; the `FFB_*` variables
    /// alone configure it).
    pub fn new() -> Self {
        Self::with_properties(std::collections::HashMap::new())
    }

    /// Java: `new FantasyFootballServer(serverMode, properties)` and the reads of `start()`:
    /// the debug log and the DB connection manager are built from the loaded properties
    /// (R5.6e), the `FFB_*` variables overriding.
    pub fn with_properties(properties: std::collections::HashMap<String, String>) -> Self {
        let properties = Arc::new(properties);
        let fortuna = Arc::new(Mutex::new(Fortuna::new()));
        // Java: `new GameCache(this)`; the games' dice reach Fortuna through the server.
        let mut game_cache = GameCache::new();
        game_cache.set_fortuna(Arc::clone(&fortuna));
        game_cache.set_properties(Arc::clone(&properties));
        let debug_log = Self::build_debug_log(&properties);
        game_cache.set_debug_log(debug_log.clone());
        let mut db_connection_manager = Self::build_db_connection_manager(&properties);
        db_connection_manager.set_debug_log(debug_log.clone());
        // Java `start()` (:187): `fDbUpdater = new DbUpdater(this)`; its thread starts in `run`.
        if db_connection_manager.pool_ready() {
            db_connection_manager.db_updater = Some(Arc::new(crate::db_updater::DbUpdater::new()));
        }
        Self {
            game_cache: Arc::new(Mutex::new(game_cache)),
            session_manager: Arc::new(Mutex::new(SessionManager::new())),
            db_connection_manager: Arc::new(Mutex::new(db_connection_manager)),
            fortuna,
            debug_log,
            properties,
        }
    }

    /// Java `getProperty(key)`, with the R5.6e `FFB_*` override.
    fn setting(&self, java_key: &str, env_key: &str) -> Option<String> {
        crate::util::server_setting::setting(&self.properties, java_key, env_key)
    }

    /// Java `start()` (:125-153): SERVER_LOG_FILE, SERVER_LOG_FOLDER (created; refused when it
    /// is no writable directory), SERVER_LOG_LEVEL (ERROR when missing or not a number) and
    /// SERVER_LOG_FILE_SPLIT; `FFB_LOG_FILE` / `FFB_LOG_FOLDER` / `FFB_LOG_LEVEL` /
    /// `FFB_LOG_FILE_SPLIT` override them.
    fn build_debug_log(properties: &std::collections::HashMap<String, String>) -> Option<Arc<crate::debug_log::DebugLog>> {
        use crate::util::server_setting::setting;
        use ffb_engine::i_server_property::IServerProperty as P;
        let log_file = setting(properties, P::SERVER_LOG_FILE, "FFB_LOG_FILE").filter(|s| !s.is_empty())?;
        let log_folder = setting(properties, P::SERVER_LOG_FOLDER, "FFB_LOG_FOLDER").filter(|s| !s.is_empty())?;
        let log_path = std::path::PathBuf::from(&log_folder);
        if !log_path.exists() && std::fs::create_dir_all(&log_path).is_err() {
            panic!("Can't create folder {log_folder}");
        }
        if !log_path.is_dir() {
            panic!("Can't create new files in {log_folder}");
        }
        let log_level = setting(properties, P::SERVER_LOG_LEVEL, "FFB_LOG_LEVEL").and_then(|s| s.trim().parse::<i32>().ok())
            .unwrap_or(ffb_engine::i_server_log_level::IServerLogLevel::ERROR);
        let split_logs = setting(properties, P::SERVER_LOG_FILE_SPLIT, "FFB_LOG_FILE_SPLIT")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
        Some(Arc::new(crate::debug_log::DebugLog::new(log_file.into(), log_path, log_level, split_logs)))
    }

    /// Java `new FantasyFootballServer(serverMode, properties)`: the properties `main` loaded
    /// (the ini file, then the override), reachable as `getServer().getProperty(..)` through
    /// the game cache.
    pub fn set_properties(&self, properties: std::collections::HashMap<String, String>) {
        self.game_cache.lock().unwrap().set_properties(Arc::new(properties));
    }

    /// Java `new FantasyFootballServer(serverMode, ..)`: the mode, reachable as
    /// `getServer().getMode()` through the game cache.
    pub fn set_mode(&self, mode: ffb_engine::server_mode::ServerMode) {
        self.game_cache.lock().unwrap().set_mode(mode);
        // Java DbConnectionManager.isStandalone reads `fServer.getMode()`.
        self.db_connection_manager.lock().unwrap().mode = Some(mode);
    }

    /// Java `start()` (:167-173): in an initDb mode the server initialises the database
    /// (`DbInitializer.initDb`) and starts nothing else. Returns whether it did.
    pub async fn init_db_if_asked(&self) -> bool {
        let manager = self.db_connection_manager.lock().unwrap().clone();
        if !manager.mode.is_some_and(|m| m.is_init_db()) {
            return false;
        }
        eprintln!("FantasyFootballServer {} initializing database.", ffb_model::types::constants::VERSION);
        if let Err(e) = crate::db::db_initializer::DbInitializer::new(manager).init_db().await {
            panic!("{e}");
        }
        true
    }

    /// Java: `getDebugLog()`.
    pub fn debug_log(&self) -> Option<Arc<crate::debug_log::DebugLog>> {
        self.debug_log.clone()
    }

    /// Java:
    /// ```java
    /// DbConnectionManager dbConnectionManager = new DbConnectionManager(this);
    /// dbConnectionManager.setDbUrl(getProperty(IServerProperty.DB_URL));
    /// dbConnectionManager.setDbUser(getProperty(IServerProperty.DB_USER));
    /// dbConnectionManager.setDbPassword(getProperty(IServerProperty.DB_PASSWORD));
    /// dbConnectionManager.setDbType(getProperty(IServerProperty.DB_TYPE));
    /// ```
    /// The keys are read from the loaded server properties (`db.url`, `db.user`,
    /// `db.password`, `db.type`; R5.6e), `FFB_DB_URL` / `FFB_DB_USER` / `FFB_DB_PASSWORD` /
    /// `FFB_DB_TYPE` overriding. Without a URL (tests, a DB-less dev run) the pool is left
    /// uninitialized -- mirroring how a misconfigured Java deployment would fail DB calls
    /// lazily rather than at startup.
    fn build_db_connection_manager(properties: &std::collections::HashMap<String, String>) -> DbConnectionManager {
        use crate::util::server_setting::setting;
        use ffb_engine::i_server_property::IServerProperty as P;
        let mut manager = DbConnectionManager::new();
        if let Some(url) = setting(properties, P::DB_URL, "FFB_DB_URL").filter(|u| !u.is_empty()) {
            manager.set_db_url(url);
            manager.set_db_user(setting(properties, P::DB_USER, "FFB_DB_USER").unwrap_or_default());
            manager.set_db_password(setting(properties, P::DB_PASSWORD, "FFB_DB_PASSWORD").unwrap_or_default());
            // Java `setDbType(getProperty(DB_TYPE))`: null when unset (not "mysql").
            manager.set_db_type(setting(properties, P::DB_TYPE, "FFB_DB_TYPE").unwrap_or_default());
            if let Err(e) = manager.init_pool() {
                log::error!("failed to initialize DB pool: {e}");
            }
        } else {
            log::warn!("no db.url (FFB_DB_URL) -- DB layer disabled for this run");
        }
        manager
    }

    /// Java: `getDbConnectionManager()` — shared handle used by handlers that need DB access.
    pub fn db_connection_manager(&self) -> Arc<Mutex<DbConnectionManager>> {
        Arc::clone(&self.db_connection_manager)
    }

    /// Java: `getFortuna()`.
    pub fn fortuna(&self) -> Arc<Mutex<Fortuna>> {
        Arc::clone(&self.fortuna)
    }

    /// Java: `start()` — binds the HTTP/WebSocket listener, wires the servlets,
    /// schedules the `TimerTask`s, and runs the event loop.
    ///
    /// The Rust server has no properties-file layer (see `build_db_connection_manager`'s
    /// doc comment), so the servlet-mapping/timer-scheduling gates Java reads from
    /// `IServerProperty` are read from environment variables instead:
    ///   - `FFB_SERVER_COMMAND_COMPRESSION` → `IServerProperty.SERVER_COMMAND_COMPRESSION`
    ///   - `FFB_HTTP_DIR`                   → `IServerProperty.SERVER_BASE_DIR` (`httpDir`)
    ///   - `FFB_TIMER_DB_KEEP_ALIVE_MS`     → `IServerProperty.TIMER_DB_KEEP_ALIVE`
    ///   - `FFB_TIMER_NETWORK_ENTROPY_MS`   → `IServerProperty.TIMER_NETWORK_ENTROPY`
    ///   - `FFB_TIMER_SESSION_TIMEOUT_ENABLED` → `IServerProperty.TIMER_SESSION_TIMEOUT_ENABLED`
    ///   - `FFB_TIMER_SESSION_TIMEOUT_SCHEDULE_MS` → `IServerProperty.TIMER_SESSION_TIMEOUT_SCHEDULE`
    ///   - `FFB_SESSION_TIMEOUT_VALUE_MS`   → `IServerProperty.SESSION_TIMEOUT_VALUE`
    /// R5.6e: each is read from the loaded server properties under its Java key, the `FFB_*`
    /// variable overriding (`util/server_setting.rs`).
    pub async fn run(self, addr: SocketAddr) {
        use ffb_engine::i_server_property::IServerProperty as P;
        // Java `start()` (:180-189): the update factory prepares its connection, then the
        // DbUpdater's thread runs the queued transactions on it.
        let manager = self.db_connection_manager.lock().unwrap().clone();
        if let Some(updater) = manager.db_updater.clone() {
            tokio::spawn(async move {
                let mut update_factory = crate::db::db_update_factory::DbUpdateFactory::new(manager);
                if let Err(e) = update_factory.prepare_statements().await {
                    // Java's start fails on the SQLException; here the factory opens its
                    // connection again on the first transaction (`DbUpdateFactory::connection`).
                    log::error!("DbUpdateFactory.prepareStatements: {e}");
                }
                updater.run(&mut update_factory).await;
            });
        }
        let server_comms = Arc::new(ServerCommunication::new(
            Arc::clone(&self.game_cache),
            Arc::clone(&self.session_manager),
            Arc::clone(&self.db_connection_manager),
        ));

        // Java: `context.addServlet(new ServletHolder(new CommandServlet(this)), "/command/*")`.
        // Default `true`: Java's shipped `ffb-server/server.ini` sets `server.command.compression=true`
        // and the client's `client.ini` sets `client.command.compression=true`; both ends must agree.
        let command_compression = self.setting(P::SERVER_COMMAND_COMPRESSION, "FFB_SERVER_COMMAND_COMPRESSION")
            .map(|v| v.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(true);
        let admin_password = self.setting(P::ADMIN_PASSWORD, "FFB_ADMIN_PASSWORD").unwrap_or_default();
        let admin_salt = self.setting(P::ADMIN_SALT, "FFB_ADMIN_SALT").unwrap_or_default();
        let backup_dir = self.setting(P::BACKUP_DIR, "FFB_BACKUP_DIR").unwrap_or_default();
        let backup_extension = self.setting(P::BACKUP_EXTENSION, "FFB_BACKUP_EXTENSION").unwrap_or_else(|| "json".into());
        let backup_salt = self.setting(P::BACKUP_SALT, "FFB_BACKUP_SALT").unwrap_or_default();

        let state = AppState {
            game_cache: Arc::clone(&self.game_cache),
            session_manager: Arc::clone(&self.session_manager),
            dispatch_tx: server_comms.sender(),
            command_compression,
        };
        let command_servlet = CommandServlet::new(command_compression);
        let mut app: Router = command_servlet.configure(Router::new()).with_state(state);

        // Java: `context.addServlet(new ServletHolder(new AdminServlet(this)), "/admin/*")`. The
        // admin password (the hex of its MD5) and salt are Java's ADMIN_PASSWORD / ADMIN_SALT
        // properties, here `FFB_ADMIN_PASSWORD` / `FFB_ADMIN_SALT`.
        let admin_state = AdminRouteState {
            servlet: Arc::new(Mutex::new(crate::admin::admin_servlet::AdminServlet::new())),
            game_cache: Arc::clone(&self.game_cache),
            session_manager: Arc::clone(&self.session_manager),
            db: Arc::clone(&self.db_connection_manager),
            dispatch_tx: server_comms.sender(),
            admin_password: admin_password.clone(),
            admin_salt: admin_salt.clone(),
            backup_dir: backup_dir.clone(),
            backup_extension: backup_extension.clone(),
            debug_log: self.debug_log.clone(),
        };
        let admin_router: Router = Router::new()
            .route("/admin/*command", axum::routing::get(admin_get_handler))
            .with_state(admin_state);
        app = app.merge(admin_router);

        // Java: `context.addServlet(new ServletHolder(new GameStateServlet(this)), "/gamestate/*")`
        // (R5.5b2): challenge / get / reset (GET) and set (POST) over the game cache, the backup
        // (`FFB_BACKUP_DIR` / `FFB_BACKUP_EXTENSION`, Java BACKUP_DIR / BACKUP_EXTENSION) and the DB.
        let game_state_route = GameStateRouteState {
            servlet: Arc::new(Mutex::new(crate::admin::game_state_servlet::GameStateServlet::new())),
            game_cache: Arc::clone(&self.game_cache),
            session_manager: Arc::clone(&self.session_manager),
            db: Arc::clone(&self.db_connection_manager),
            communication: Arc::clone(&server_comms),
            admin_password: admin_password.clone(),
            admin_salt,
            backup_dir: backup_dir.clone(),
            backup_extension: backup_extension.clone(),
        };
        let game_state_router: Router = Router::new()
            .route("/gamestate/*command", axum::routing::get(game_state_get_handler).post(game_state_post_handler))
            .with_state(game_state_route);
        app = app.merge(game_state_router);

        // Java: `context.addServlet(new ServletHolder(new BackupServlet(this)), "/backup/*")`
        // (R5.5b2): challenge, load (gzip when accepted) and save; the challenge salt is Java's
        // BACKUP_SALT property, here `FFB_BACKUP_SALT`.
        let backup_route = BackupRouteState {
            servlet: Arc::new(Mutex::new(crate::admin::backup_servlet::BackupServlet::new())),
            game_cache: Arc::clone(&self.game_cache),
            db: Arc::clone(&self.db_connection_manager),
            admin_password,
            backup_salt,
            backup_dir,
            backup_extension,
        };
        let backup_router: Router = Router::new()
            .route("/backup/*command", axum::routing::get(backup_get_handler))
            .with_state(backup_route);
        app = app.merge(backup_router);

        // Java:
        // ```java
        // ServletHolder fileServletHolder = new ServletHolder(new FileServlet(this));
        // fileServletHolder.setInitParameter("resourceBase", httpDir.getAbsolutePath());
        // context.addServlet(fileServletHolder, "/*");
        // ```
        // gated (in Java) on both `SERVER_PORT` and `SERVER_BASE_DIR` being provided;
        // `SERVER_PORT` is already required to reach `run()` at all here, so only
        // SERVER_BASE_DIR (`FFB_HTTP_DIR` overriding) is checked.
        if let Some(http_dir) = self.setting(P::SERVER_BASE_DIR, "FFB_HTTP_DIR").filter(|d| !d.is_empty()) {
            let file_state = FileState { root_dir: std::path::PathBuf::from(http_dir), debug_log: self.debug_log.clone() };
            let file_router: Router<FileState> = Router::new()
                .route("/*path", axum::routing::get(file_get_handler));
            app = app.merge(file_router.with_state(file_state));
        }

        // Java: `if (dbKeepAlivePeriod > 0) { ...schedule(new ServerDbKeepAliveTask(...), 0, dbKeepAlivePeriod); }`.
        if let Some(period_ms) = crate::util::server_setting::period_ms(&self.properties, P::TIMER_DB_KEEP_ALIVE, "FFB_TIMER_DB_KEEP_ALIVE_MS") {
            let task = ServerDbKeepAliveTask::new(Arc::clone(&self.db_connection_manager));
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(period_ms.max(1)));
                loop {
                    interval.tick().await;
                    task.run().await;
                }
            });
        }

        // Java: `if (networkEntropyPeriod > 0) { ...schedule(new ServerNetworkEntropyTask(this), 0, networkEntropyPeriod); }`.
        if let Some(period_ms) = crate::util::server_setting::period_ms(&self.properties, P::TIMER_NETWORK_ENTROPY, "FFB_TIMER_NETWORK_ENTROPY_MS") {
            let task = ServerNetworkEntropyTask::new();
            let fortuna = Arc::clone(&self.fortuna);
            spawn_interval(period_ms, move || task.run(&fortuna));
        }

        // Java: `fServerGameTimeTimer.scheduleAtFixedRate(new ServerGameTimeTask(this), 0, 1000);`
        // — always scheduled, not gated by a property.
        {
            let task = ServerGameTimeTask::new(Arc::clone(&self.game_cache), Arc::clone(&self.session_manager));
            spawn_interval(1000, move || task.run());
        }

        // Java:
        // ```java
        // if (Boolean.parseBoolean(timerEnabledProperty)) {
        //     sessionTimeoutTimer.scheduleAtFixedRate(
        //         new SessionTimeoutTask(fSessionManager, replaySessionManager, fCommunication, sessionTimeout),
        //         0, timerSchedule);
        // }
        // ```
        let session_timeout_enabled = self.setting(P::TIMER_SESSION_TIMEOUT_ENABLED, "FFB_TIMER_SESSION_TIMEOUT_ENABLED")
            .map(|v| v.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if session_timeout_enabled {
            if let (Some(schedule_ms), Some(timeout_ms)) = (
                crate::util::server_setting::period_ms(&self.properties, P::TIMER_SESSION_TIMEOUT_SCHEDULE, "FFB_TIMER_SESSION_TIMEOUT_SCHEDULE_MS"),
                crate::util::server_setting::period_ms(&self.properties, P::SESSION_TIMEOUT_VALUE, "FFB_SESSION_TIMEOUT_VALUE_MS"),
            ) {
                let task = SessionTimeoutTask::new(
                    Arc::clone(&self.session_manager),
                    server_comms.replay_session_manager(),
                    Arc::clone(&server_comms),
                    timeout_ms as i64,
                );
                spawn_interval(schedule_ms, move || task.run());
            } else {
                log::warn!(
                    "FFB_TIMER_SESSION_TIMEOUT_ENABLED set but FFB_TIMER_SESSION_TIMEOUT_SCHEDULE_MS / \
                     FFB_SESSION_TIMEOUT_VALUE_MS missing — session timeout task not scheduled"
                );
            }
        }

        log::info!("FFB server listening on ws://{}", addr);
        let listener = tokio::net::TcpListener::bind(addr).await
            .unwrap_or_else(|e| panic!("failed to bind {}: {}", addr, e));
        axum::serve(listener, app).await
            .unwrap_or_else(|e| panic!("server error: {}", e));
    }
}

/// Java: `Timer.schedule(task, 0, period)` / `scheduleAtFixedRate(task, 0, period)`
/// for a synchronous `TimerTask::run`. Not a Java method itself — the
/// `tokio::time::interval` loop that stands in for Jetty's `java.util.Timer`.
fn spawn_interval<F>(period_ms: u64, mut tick: F)
where
    F: FnMut() + Send + 'static,
{
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(period_ms.max(1)));
        loop {
            interval.tick().await;
            tick();
        }
    });
}

/// What the `/admin/*` route needs of the server (Java's `AdminServlet` holds the server).
#[derive(Clone)]
struct AdminRouteState {
    servlet: Arc<Mutex<crate::admin::admin_servlet::AdminServlet>>,
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    db: Arc<Mutex<DbConnectionManager>>,
    dispatch_tx: tokio::sync::mpsc::UnboundedSender<crate::model::received_command::ReceivedCommand>,
    admin_password: String,
    admin_salt: String,
    backup_dir: String,
    backup_extension: String,
    debug_log: Option<Arc<crate::debug_log::DebugLog>>,
}

/// Java `AdminServlet.doGet` reached via `/admin/*`: the path after `/admin/` is the command, the
/// query its parameters; the servlet's effects are carried out on the server, and the XML is
/// answered as `text/xml; charset=UTF-8`.
async fn admin_get_handler(
    axum::extract::State(state): axum::extract::State<AdminRouteState>,
    axum::extract::Path(command): axum::extract::Path<String>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if command == crate::admin::admin_servlet::AdminServlet::LOGFILE {
        // Java doGet (:156, :176, :212): a plain response; a wrong response writes nothing.
        let response = params.get(crate::admin::admin_servlet::AdminServlet::PARAMETER_RESPONSE).cloned().unwrap_or_default();
        if !state.servlet.lock().unwrap().check_response(&response, &state.admin_password) {
            return String::new().into_response();
        }
        let game_id_string = params.get(crate::admin::admin_servlet::AdminServlet::PARAMETER_GAME_ID).cloned().unwrap_or_default();
        return admin_logfile_response(state.debug_log.as_deref(), &game_id_string);
    }
    let now = ffb_engine::util::util_server_timer::now_millis();
    let blocking = state.game_cache.lock().unwrap().is_blocking_new_games();
    let (active_games, test_mode) = {
        let gc = state.game_cache.lock().unwrap();
        (crate::handler::server_command_handler_talk::active_games(&gc), gc.is_in_test_mode())
    };
    let cache_view = if command == crate::admin::admin_servlet::AdminServlet::CACHE {
        admin_cache_view(&state.game_cache, &state.session_manager)
    } else {
        Vec::new()
    };
    let portrait = if command == crate::admin::admin_servlet::AdminServlet::PORTRAIT {
        let db = state.db.lock().unwrap().clone();
        let coach = params.get(crate::admin::admin_servlet::AdminServlet::PARAMETER_COACH).cloned().unwrap_or_default();
        admin_portrait_from_db(&db, &coach).await
    } else {
        false
    };
    let admin_list = if command == crate::admin::admin_servlet::AdminServlet::LIST {
        let db = state.db.lock().unwrap().clone();
        let fumbbl_mode = state.game_cache.lock().unwrap().mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl);
        Some(admin_list_from_db(&db, &params, fumbbl_mode).await)
    } else if command == crate::admin::admin_servlet::AdminServlet::PURGE_TEST {
        let db = state.db.lock().unwrap().clone();
        let limit = params.get(crate::admin::admin_servlet::AdminServlet::PARAMETER_LIMIT)
            .and_then(|l| l.parse::<i64>().ok()).unwrap_or(0);
        Some(test_games_from_db(&db, limit).await)
    } else {
        None
    };
    let stats_view = if command == crate::admin::admin_servlet::AdminServlet::STATS {
        admin_stats_view(&state)
    } else {
        Default::default()
    };
    let (mut xml, effects) = {
        let mut servlet = state.servlet.lock().unwrap();
        servlet.blocking_new_games = blocking;
        servlet.cache_view = cache_view;
        servlet.portrait = portrait;
        servlet.stats_view = stats_view;
        servlet.active_games = active_games;
        servlet.test_mode = test_mode;
        servlet.handle_get_with_effects(&command, &params, &state.admin_password, &state.admin_salt, now, admin_list.as_ref())
    };
    let save_replay = |game_id| spawn_save_replay(game_id, &state.game_cache, &state.db, &state.backup_dir, &state.backup_extension);
    if let Some(game_id) = apply_admin_effects(effects, &state.game_cache, &state.session_manager, &state.dispatch_tx,
        save_replay, state.debug_log.as_deref(), &state.db) {
        // Java handleSchedule: `latch.await()`, then `addValueElement(GAME_ID, gameIdHolder.get())`.
        let id = game_id.await.unwrap_or(0);
        xml = xml.replacen("<status>", &format!("<gameId>{id}</gameId><status>"), 1);
    }
    ([(axum::http::header::CONTENT_TYPE, "text/xml; charset=UTF-8")], xml).into_response()
}

/// Java `AdminServlet.handleLogfile` (:252-338): the game's log files (DebugLog.getLogFiles),
/// each list in folder-number order (FolderComparator); none is a 404, a bad game id a 400
/// (`setError`, plain text). Otherwise an attachment named after the first zipped file (else
/// the first plain one): the zipped files' bytes one after another, then the plain files'
/// lines in one gzip stream. (Java's `getLogFiles` map is empty without log folders and its
/// `files.get(...)` then null; here that is "no files". Without a DebugLog at all, Java's
/// server would not have started.)
fn admin_logfile_response(debug_log: Option<&crate::debug_log::DebugLog>, game_id_string: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    use crate::debug_log::DebugLog;
    let plain_error = |code: axum::http::StatusCode, text: String| {
        (code, [(axum::http::header::CONTENT_TYPE, "text/plain")], text).into_response()
    };
    let game_id = game_id_string.parse::<i64>().unwrap_or(0);
    if game_id <= 0 {
        return plain_error(axum::http::StatusCode::BAD_REQUEST, format!("Invalid game id: {game_id_string}"));
    }
    let mut files = debug_log.map(|log| log.get_log_files(game_id)).unwrap_or_default();
    let folder_number = |p: &std::path::PathBuf| p.parent().and_then(|d| d.file_name())
        .and_then(|n| n.to_str()).and_then(|n| n.parse::<i32>().ok()).unwrap_or(0);
    let mut plain_files = files.remove(DebugLog::GAME_LOG_SUFFIX).unwrap_or_default();
    let mut zipped_files = files.remove(DebugLog::GZ_SUFFIX).unwrap_or_default();
    if plain_files.is_empty() && zipped_files.is_empty() {
        return plain_error(axum::http::StatusCode::NOT_FOUND, format!("Logfiles do not exist for game id{game_id}"));
    }
    zipped_files.sort_by_key(folder_number);
    plain_files.sort_by_key(folder_number);
    let first = zipped_files.first().or(plain_files.first()).unwrap();
    let filename = first.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut body: Vec<u8> = Vec::new();
    for zipped_file in &zipped_files {
        match std::fs::read(zipped_file) {
            Ok(bytes) => body.extend_from_slice(&bytes),
            Err(_) => return plain_error(axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                format!("Error reading {}", zipped_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
        }
    }
    if !plain_files.is_empty() {
        use std::io::{BufRead, Write};
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        for plain_file in &plain_files {
            let Ok(file) = std::fs::File::open(plain_file) else {
                return plain_error(axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Error reading {}", plain_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            };
            for line in std::io::BufReader::new(file).lines().map_while(Result::ok) {
                let _ = writeln!(out, "{line}");
            }
        }
        body.extend_from_slice(&out.finish().unwrap_or_default());
    }
    (axum::http::StatusCode::OK,
        [(axum::http::header::CONTENT_DISPOSITION, format!("attachment; filename={filename}"))],
        body).into_response()
}

/// Java `getRequestProcessor().add(new ServerRequestSaveReplay(gameId))` (BackupServlet save,
/// AdminServlet backup): the request runs on its own task.
fn spawn_save_replay(
    game_id: i64,
    game_cache: &Arc<Mutex<GameCache>>,
    db: &Mutex<DbConnectionManager>,
    backup_dir: &str,
    backup_extension: &str,
) {
    let (game_cache, db) = (Arc::clone(game_cache), db.lock().unwrap().clone());
    let (dir, ext) = (backup_dir.to_string(), backup_extension.to_string());
    tokio::spawn(async move {
        crate::request::server_request_save_replay::ServerRequestSaveReplay::new(game_id)
            .process_on_server(&game_cache, &db, &dir, &ext).await;
    });
}

/// What the `/backup/*` route needs of the server (Java's `BackupServlet` holds it).
#[derive(Clone)]
struct BackupRouteState {
    servlet: Arc<Mutex<crate::admin::backup_servlet::BackupServlet>>,
    game_cache: Arc<Mutex<GameCache>>,
    db: Arc<Mutex<DbConnectionManager>>,
    admin_password: String,
    backup_salt: String,
    backup_dir: String,
    backup_extension: String,
}

/// Java `BackupServlet.doGet` via `/backup/*` (:63-83): `challenge` (:85-122) answers the XML
/// challenge; `save` (:139-180) checks the response and queues `ServerRequestSaveReplay`;
/// `load` (:182-230, no response check in Java) answers the game state JSON from
/// `UtilBackup.loadGameState`, gzipped when the request accepts gzip, nothing when there is no
/// game; any other command answers nothing.
async fn backup_get_handler(
    axum::extract::State(state): axum::extract::State<BackupRouteState>,
    axum::extract::Path(command): axum::extract::Path<String>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    use crate::admin::backup_servlet::BackupServlet;
    let xml_type = (axum::http::header::CONTENT_TYPE, "text/xml;charset=UTF-8");
    let json_type = (axum::http::header::CONTENT_TYPE, "application/json;charset=UTF-8");
    let param = |name: &str| params.get(name).cloned().unwrap_or_default();
    match command.as_str() {
        BackupServlet::CHALLENGE => {
            let now = ffb_engine::util::util_server_timer::now_millis();
            let xml = state.servlet.lock().unwrap().execute_challenge(&state.backup_salt, now);
            ([xml_type], xml).into_response()
        }
        BackupServlet::SAVE => {
            let (xml, game_id) = state.servlet.lock().unwrap()
                .execute_save(&param("gameId"), &param("response"), &state.admin_password);
            if let Some(game_id) = game_id {
                spawn_save_replay(game_id, &state.game_cache, &state.db, &state.backup_dir, &state.backup_extension);
            }
            ([xml_type], xml).into_response()
        }
        BackupServlet::LOAD => {
            let game_id = state.servlet.lock().unwrap().parse_game_id(&param("gameId"));
            let do_gzip = headers.get(axum::http::header::ACCEPT_ENCODING)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.contains("gzip"));
            let db = state.db.lock().unwrap().clone();
            let (debug_log, properties) = { let gc = state.game_cache.lock().unwrap(); (gc.debug_log(), gc.properties()) };
            let json = crate::admin::util_backup::UtilBackup::load_game_state_with(&state.backup_dir, &state.backup_extension,
                game_id, &db, debug_log.as_deref(), Some(&properties))
                .await.and_then(|gs| gs.to_json_value());
            let Some(json) = json else { return ([json_type], Vec::<u8>::new()).into_response() };
            if do_gzip {
                let gzipped = crate::util::util_json_gzip::gzip(Some(&json)).unwrap_or_default();
                // Java BackupServlet :206-208: "Compressing json <length> --> <gzipped length>".
                if let Some(log) = &debug_log {
                    log.log(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, game_id,
                        &format!("Compressing json {} --> {}", json.to_string().chars().count(), gzipped.len()));
                }
                ([json_type, (axum::http::header::CONTENT_ENCODING, "gzip")], gzipped).into_response()
            } else {
                ([json_type], json.to_string()).into_response()
            }
        }
        _ => String::new().into_response(),
    }
}

/// What the `/gamestate/*` route needs of the server (Java's `GameStateServlet` holds it).
#[derive(Clone)]
struct GameStateRouteState {
    servlet: Arc<Mutex<crate::admin::game_state_servlet::GameStateServlet>>,
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    db: Arc<Mutex<DbConnectionManager>>,
    communication: Arc<ServerCommunication>,
    admin_password: String,
    admin_salt: String,
    backup_dir: String,
    backup_extension: String,
}

/// Java `GameStateServlet.doGet` via `/gamestate/*` (:96-135): `challenge` answers the XML
/// challenge; every other command needs the response to it, then `get` (the game state JSON,
/// `includeLog` true / false / a log limit), `reset` (GameStateService.resetStepStack), and a
/// 404 JSON for an unknown method, `behaviours` (the Java skill / behaviour class names of the
/// game's edition, generated from the Java tree) and `result` (the game's FumbblResult XML).
async fn game_state_get_handler(
    axum::extract::State(state): axum::extract::State<GameStateRouteState>,
    axum::extract::Path(command): axum::extract::Path<String>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    use crate::admin::game_state_servlet::GameStateServlet;
    if command == GameStateServlet::CHALLENGE {
        let now = ffb_engine::util::util_server_timer::now_millis();
        let xml = state.servlet.lock().unwrap().handle_challenge(&state.admin_salt, now);
        return ([(axum::http::header::CONTENT_TYPE, "text/xml; charset=UTF-8")], xml).into_response();
    }
    let response = params.get("response").cloned().unwrap_or_default();
    if !state.servlet.lock().unwrap().check_response(&response, &state.admin_password) {
        return ([(axum::http::header::CONTENT_TYPE, "application/json; charset=UTF-8")], String::new()).into_response();
    }
    let game_id_string = params.get("gameId").cloned().unwrap_or_default();
    let game_id = state.servlet.lock().unwrap().parse_game_id(&game_id_string);
    let not_found = || (axum::http::StatusCode::NOT_FOUND,
        serde_json::json!({ "message": format!("Game '{game_id}' not found") }).to_string());
    let (status, body) = match command.as_str() {
        GameStateServlet::GET => {
            // Java :174-181: a number is the log limit, anything else Boolean.parseBoolean.
            let include_string = params.get("includeLog").cloned();
            let (include, log_limit) = match include_string.as_deref().map(|s| (s, s.parse::<i32>())) {
                Some((_, Ok(limit))) => (true, limit),
                Some((s, Err(_))) => (s.eq_ignore_ascii_case("true"), 0),
                None => (false, 0),
            };
            let cached = state.game_cache.lock().unwrap().get_game_state_by_id(game_id)
                .and_then(|gs| gs.to_json_value_with(include, log_limit));
            let json = match cached {
                Some(json) => Some(json),
                None => {
                    let db = state.db.lock().unwrap().clone();
                    let (debug_log, properties) = { let gc = state.game_cache.lock().unwrap(); (gc.debug_log(), gc.properties()) };
                    crate::admin::util_backup::UtilBackup::load_game_state_with(&state.backup_dir, &state.backup_extension,
                        game_id, &db, debug_log.as_deref(), Some(&properties))
                        .await.and_then(|gs| gs.to_json_value_with(include, log_limit))
                }
            };
            match json {
                Some(json) => (axum::http::StatusCode::OK, json.to_string()),
                None => not_found(),
            }
        }
        GameStateServlet::RESULT => {
            // Java handleResult (:137-152): getGameState (the cache, else UtilBackup), then
            // `new FumbblResult(gameState.getGame()).toXml(true)`; 404 without a game.
            let cached = state.game_cache.lock().unwrap().get_game_state_by_id(game_id)
                .and_then(|gs| gs.get_game().cloned());
            let game = match cached {
                Some(game) => Some(game),
                None => {
                    let db = state.db.lock().unwrap().clone();
                    let (debug_log, properties) = { let gc = state.game_cache.lock().unwrap(); (gc.debug_log(), gc.properties()) };
                    crate::admin::util_backup::UtilBackup::load_game_state_with(&state.backup_dir, &state.backup_extension,
                        game_id, &db, debug_log.as_deref(), Some(&properties))
                        .await.and_then(|gs| gs.get_game().cloned())
                }
            };
            match game {
                Some(game) => (axum::http::StatusCode::OK,
                    crate::request::fumbbl::fumbbl_result::FumbblResult::new(Some(&game)).to_xml(true)),
                None => not_found(),
            }
        }
        GameStateServlet::BEHAVIOURS => {
            // Java handleBehaviours (:209-225): the game from the cache only, else 404.
            let rules = state.game_cache.lock().unwrap().get_game_state_by_id(game_id)
                .and_then(|gs| gs.get_game().map(|g| g.rules));
            match rules {
                Some(rules) => (axum::http::StatusCode::OK, GameStateServlet::behaviours_json(rules)),
                None => not_found(),
            }
        }
        GameStateServlet::RESET => {
            // Java handleResetStepStack (:227-245) over getGameState (:154-166): the cached game,
            // else the backup's (UtilBackup.loadGameState, not put in the cache).
            let reset_cached = {
                let mut gc = state.game_cache.lock().unwrap();
                gc.get_game_state_by_id_mut(game_id).map(|gs| {
                    let _ = crate::admin::game_state_service::GameStateService::new().reset_step_stack(gs);
                })
            };
            let found = match reset_cached {
                Some(()) => true,
                None => {
                    let db = state.db.lock().unwrap().clone();
                    let (debug_log, properties) = { let gc = state.game_cache.lock().unwrap(); (gc.debug_log(), gc.properties()) };
                    match crate::admin::util_backup::UtilBackup::load_game_state_with(
                        &state.backup_dir, &state.backup_extension, game_id, &db, debug_log.as_deref(), Some(&properties)).await
                    {
                        Some(mut gs) => {
                            let _ = crate::admin::game_state_service::GameStateService::new().reset_step_stack(&mut gs);
                            true
                        }
                        None => false,
                    }
                }
            };
            if found {
                (axum::http::StatusCode::OK, serde_json::json!({ "message": format!("Game '{game_id}' reset") }).to_string())
            } else {
                (axum::http::StatusCode::NOT_FOUND,
                    serde_json::json!({ "message": format!("Game '{game_id_string}' not found") }).to_string())
            }
        }
        _ => (axum::http::StatusCode::NOT_FOUND,
            serde_json::json!({ "message": format!("method '{command}' not found") }).to_string()),
    };
    (status, [(axum::http::header::CONTENT_TYPE, "application/json; charset=UTF-8")], body).into_response()
}

/// Java `GameStateServlet.doPost` via `/gamestate/*` (:67-93) -> `handleSet` (:193-207): the
/// posted game state JSON read into a new GameState, its game's sessions closed, the DB update
/// queued, the game added to the cache; `{"status":"ok"}`.
async fn game_state_post_handler(
    axum::extract::State(state): axum::extract::State<GameStateRouteState>,
    axum::extract::Path(command): axum::extract::Path<String>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    body: String,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    use crate::admin::game_state_servlet::GameStateServlet;
    let response = params.get("response").cloned().unwrap_or_default();
    if !state.servlet.lock().unwrap().check_response(&response, &state.admin_password) {
        return String::new().into_response();
    }
    if command != GameStateServlet::SET {
        return (axum::http::StatusCode::NOT_FOUND,
            serde_json::json!({ "message": format!("method '{command}' not found") }).to_string()).into_response();
    }
    let value: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => return (axum::http::StatusCode::BAD_REQUEST, serde_json::json!({ "message": e.to_string() }).to_string()).into_response(),
    };
    let game_id = value["game"]["gameId"].as_i64().unwrap_or(0);
    let mut game_state = crate::game_state::GameState::new(game_id);
    if let Err(e) = game_state.init_from(&body) {
        return (axum::http::StatusCode::BAD_REQUEST, serde_json::json!({ "message": e }).to_string()).into_response();
    }
    let sessions = state.session_manager.lock().unwrap().get_sessions_for_game_id(game_id);
    for session in sessions {
        state.communication.close(session);
    }
    let game = game_state.get_game().cloned();
    let game_state_json = game_state.to_json_value();
    if let Some(game) = game {
        let db = state.db.lock().unwrap().clone();
        let _ = GameCache::queue_db_update(&db, &game, true, game_state_json).await;
    }
    state.game_cache.lock().unwrap().add_game(game_state);
    serde_json::json!({ "status": "ok" }).to_string().into_response()
}

/// Java `AdminServlet.handleList` (:578-588): the games of the given status
/// (`GameStatusFactory.forName`, case ignored; `DbAdminListByStatusQuery` by its type string)
/// and of the given game id (`DbAdminListByIdQuery`), into one AdminList. Without a database
/// the list stays empty.
async fn admin_list_from_db(
    db: &DbConnectionManager,
    params: &std::collections::HashMap<String, String>,
    fumbbl_mode: bool,
) -> crate::admin::admin_list::AdminList {
    use crate::admin::admin_servlet::AdminServlet;
    let mut list = crate::admin::admin_list::AdminList::new();
    let status = params.get(AdminServlet::PARAMETER_STATUS)
        .and_then(|s| ffb_model::enums::GameStatus::from_name(&s.to_lowercase()));
    let game_id = params.get(AdminServlet::PARAMETER_GAME_ID).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    if (status.is_none() && game_id <= 0) || !db.pool_ready() {
        return list;
    }
    let Ok(mut conn) = db.open_db_connection().await else { return list };
    if let Some(status) = status {
        let query = crate::db::query::db_admin_list_by_status_query::DbAdminListByStatusQuery::new();
        if let Ok(entries) = query.execute(&mut conn, status.type_string(), fumbbl_mode).await {
            entries.into_iter().for_each(|e| list.add(e));
        }
    }
    if game_id > 0 {
        let query = crate::db::query::db_admin_list_by_id_query::DbAdminListByIdQuery::new();
        if let Ok(entries) = query.execute(&mut conn, game_id, fumbbl_mode).await {
            entries.into_iter().for_each(|e| list.add(e));
        }
    }
    let _ = db.close_db_connection(conn).await;
    list
}

/// Java `AdminServlet.handlePurge` (:749-752): the oldest `limit` test games
/// (`DbTestGameListQuery`). Without a database the list stays empty.
async fn test_games_from_db(db: &DbConnectionManager, limit: i64) -> crate::admin::admin_list::AdminList {
    let mut list = crate::admin::admin_list::AdminList::new();
    if limit < 1 || !db.pool_ready() {
        return list;
    }
    let Ok(mut conn) = db.open_db_connection().await else { return list };
    let query = crate::db::query::db_test_game_list_query::DbTestGameListQuery::new();
    if let Ok(entries) = query.execute(&mut conn, limit).await {
        entries.into_iter().for_each(|e| list.add(e));
    }
    let _ = db.close_db_connection(conn).await;
    list
}

/// Java `AdminServlet.handleStats` (:655-679): Fortuna's rekeyings and bytes, the cache and its
/// ACTIVE games, the sessions. The Rust server keeps only open sessions (a closed one is
/// removed), so none is counted closed; the dispatch queue (tokio's unbounded channel) does not
/// expose its length to senders, so queueLength reads 0.
fn admin_stats_view(state: &AdminRouteState) -> crate::admin::admin_servlet::StatsView {
    let (cache_size, cache_active, fortuna) = {
        let gc = state.game_cache.lock().unwrap();
        let states = gc.all_game_states();
        let active = states.iter().filter(|gs| gs.get_status() == Some(ffb_model::enums::GameStatus::Active)).count();
        (states.len(), active, gc.fortuna())
    };
    let (rekeyings, num_bytes) = fortuna
        .map(|f| { let f = f.lock().unwrap(); (f.get_rekeyings(), f.get_number_of_bytes()) })
        .unwrap_or((0, 0));
    let sessions_open = state.session_manager.lock().unwrap().get_all_sessions().len();
    crate::admin::admin_servlet::StatsView {
        queue_length: 0, rekeyings, num_bytes, cache_size, cache_active, sessions_open, sessions_closed: 0,
    }
}

/// Java `AdminServlet.handlePortrait` (:596-599): the coach's user settings
/// (`DbUserSettingsQuery`), portrait when SETTING_UI_LAYOUT is `pitchPortrait`
/// (`IClientPropertyValue.SETTING_LAYOUT_PORTRAIT`). Without a database: not portrait.
async fn admin_portrait_from_db(db: &DbConnectionManager, coach: &str) -> bool {
    if !db.pool_ready() {
        return false;
    }
    let Ok(mut conn) = db.open_db_connection().await else { return false };
    let mut query = crate::db::query::db_user_settings_query::DbUserSettingsQuery::new();
    let portrait = query.execute(&mut conn, coach).await.is_ok()
        && query.get_setting_value(ffb_model::model::common_property::CommonProperty::SETTING_UI_LAYOUT.get_key())
            == Some("pitchPortrait");
    let _ = db.close_db_connection(conn).await;
    portrait
}

/// What Java `AdminServlet.handleCache` reads per game: id, mapped name, the GameState's status,
/// the team names, started / finished (`DateTool.formatTimestamp`), and the connected players
/// (all sessions minus spectators) and spectators.
fn admin_cache_view(game_cache: &Mutex<GameCache>, session_manager: &Mutex<SessionManager>) -> Vec<crate::admin::admin_servlet::CacheGame> {
    use ffb_model::util::date_tool::DateTool;
    use ffb_model::util::java_json::parse_date_millis;
    let gc = game_cache.lock().unwrap();
    let sm = session_manager.lock().unwrap();
    let timestamp = |d: &Option<String>| d.as_deref().and_then(parse_date_millis).map(DateTool::format_timestamp);
    gc.all_game_states().into_iter().map(|gs| {
        let id = gs.get_id();
        let game = gs.get_game();
        let name = |t: Option<&String>| t.filter(|n| !n.is_empty()).cloned();
        let all = sm.get_sessions_for_game_id(id).len();
        let spectators = sm.get_sessions_of_spectators(id).len();
        crate::admin::admin_servlet::CacheGame {
            id,
            name: gc.get_game_name(id),
            status: gs.get_status().map(|s| s.name().to_string()),
            team_home: name(game.map(|g| &g.team_home.name)),
            team_away: name(game.map(|g| &g.team_away.name)),
            started: game.and_then(|g| timestamp(&g.started)),
            finished: game.and_then(|g| timestamp(&g.finished)),
            players: all.saturating_sub(spectators),
            spectators,
        }
    }).collect()
}

/// The server side of the admin commands: internal commands onto the dispatch queue (Java
/// `getCommunication().handleCommand`), admin messages to every session
/// (`sendAdminMessage`), the blocking flag (`setBlockingNewGames`). Returns the game-id wait of
/// `/schedule`, if any.
fn apply_admin_effects(
    effects: Vec<crate::admin::admin_servlet::AdminEffect>,
    game_cache: &Mutex<GameCache>,
    session_manager: &Mutex<SessionManager>,
    dispatch_tx: &tokio::sync::mpsc::UnboundedSender<crate::model::received_command::ReceivedCommand>,
    save_replay: impl Fn(i64),
    debug_log: Option<&crate::debug_log::DebugLog>,
    db: &Mutex<DbConnectionManager>,
) -> Option<tokio::sync::oneshot::Receiver<i64>> {
    use crate::admin::admin_servlet::AdminEffect;
    let mut wait = None;
    for effect in effects {
        match effect {
            AdminEffect::Internal(command) => {
                let _ = dispatch_tx.send(crate::model::received_command::ReceivedCommand::new_internal(command, 0));
            }
            AdminEffect::AdminMessage(messages) => {
                let json = ffb_protocol::commands::server_command_admin_message::ServerCommandAdminMessage::new(messages)
                    .to_json_value()
                    .to_string();
                let sm = session_manager.lock().unwrap();
                for s in sm.get_all_sessions() {
                    sm.send_to(s, &json);
                }
            }
            AdminEffect::SetBlockingNewGames(blocking) => game_cache.lock().unwrap().set_blocking_new_games(blocking),
            AdminEffect::AwaitGameId(rx) => wait = Some(rx),
            AdminEffect::SaveReplay(game_id) => save_replay(game_id),
            AdminEffect::ForceLog(game_id) => {
                if let Some(log) = debug_log { log.force_log(game_id); }
            }
            AdminEffect::SetLogLevel(level) => {
                if let Some(log) = debug_log { log.set_log_level(level); }
            }
            // Java `redeployHandler.redeploy(getServer(), branch)`: ends the process unless the
            // redeploy properties are missing or wrong (then Java's handler throws; logged).
            AdminEffect::Redeploy(branch) => {
                let (properties, debug_log) = {
                    let gc = game_cache.lock().unwrap();
                    (gc.properties(), gc.debug_log())
                };
                if let Err(e) = crate::handler::redeploy_handler::RedeployHandler::new()
                    .redeploy_logged(&properties, branch.as_deref(), debug_log.as_deref())
                {
                    log::error!("admin redeploy: {e}");
                }
            }
            // Java `new Thread(() -> getServer().stop(0)).start()`: the answer goes out first.
            // `stop` (:397-400) shuts the DbUpdater down, executing what is still queued.
            AdminEffect::Shutdown => {
                let manager = db.lock().unwrap().clone();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    log::warn!("admin shutdown");
                    if let Some(updater) = manager.db_updater.clone() {
                        let debug_log = manager.debug_log.clone();
                        updater.shutdown(&mut crate::db::db_update_factory::DbUpdateFactory::new(manager)).await;
                        if let Some(log) = debug_log {
                            log.log_with_out_game_id(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, "DbUpdater shut down.");
                        }
                    }
                    std::process::exit(0);
                });
            }
        }
    }
    wait
}

/// The FileServlet's `resourceBase` and its server's DebugLog.
#[derive(Clone)]
struct FileState {
    root_dir: std::path::PathBuf,
    debug_log: Option<Arc<crate::debug_log::DebugLog>>,
}

/// Java: `FileServlet.doGet` reached via the `/*` servlet mapping; `getRequestURL()` is the
/// scheme, host and path (no query).
async fn file_get_handler(
    axum::extract::State(state): axum::extract::State<FileState>,
    headers: axum::http::HeaderMap,
    uri: axum::http::Uri,
) -> axum::response::Response {
    let host = headers.get(axum::http::header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let request_url = format!("http://{host}{}", uri.path());
    FileServlet::new().do_get_logged(&state.root_dir, uri.path(), &request_url, state.debug_log.as_deref()).await
}

impl Default for FantasyFootballServer {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java start() (:167-173) initialises the DB only in an initDb mode; the mode also reaches
    /// DbConnectionManager.isStandalone (`fServer.getMode()`).
    #[tokio::test]
    async fn the_mode_reaches_the_db_manager_and_only_init_db_initialises() {
        use ffb_engine::server_mode::ServerMode;
        let server = FantasyFootballServer::with_properties(std::collections::HashMap::new());
        server.set_mode(ServerMode::Standalone);
        assert!(server.db_connection_manager.lock().unwrap().is_standalone());
        assert!(!server.init_db_if_asked().await, "a serving mode does not initialise the DB");
        server.set_mode(ServerMode::Fumbbl);
        assert!(!server.db_connection_manager.lock().unwrap().is_standalone());
    }

    // Environment variables are process-global, so these tests run serially via a mutex
    // to avoid interference from cargo's parallel test threads within this file.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn new_without_db_url_leaves_pool_uninitialized() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::remove_var("FFB_DB_URL");
        let server = FantasyFootballServer::new();
        let mgr = server.db_connection_manager();
        assert_eq!(mgr.lock().unwrap().get_db_url(), "");
    }

    #[test]
    fn new_with_db_url_configures_manager() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::set_var("FFB_DB_URL", "jdbc:mysql://127.0.0.1:3306/ffblive");
        std::env::set_var("FFB_DB_USER", "root");
        std::env::set_var("FFB_DB_PASSWORD", "secret");
        std::env::set_var("FFB_DB_TYPE", "mysql");

        let server = FantasyFootballServer::new();
        let mgr = server.db_connection_manager();
        {
            let mgr = mgr.lock().unwrap();
            assert_eq!(mgr.get_db_url(), "jdbc:mysql://127.0.0.1:3306/ffblive");
            assert_eq!(mgr.get_db_user(), "root");
            assert!(mgr.use_mysql_dialect());
        }

        std::env::remove_var("FFB_DB_URL");
        std::env::remove_var("FFB_DB_USER");
        std::env::remove_var("FFB_DB_PASSWORD");
        std::env::remove_var("FFB_DB_TYPE");
    }

    #[test]
    fn db_connection_manager_shares_same_arc() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::remove_var("FFB_DB_URL");
        let server = FantasyFootballServer::new();
        let a = server.db_connection_manager();
        let b = server.db_connection_manager();
        assert!(Arc::ptr_eq(&a, &b));
    }

    #[test]
    fn fortuna_accessor_shares_same_arc() {
        let server = FantasyFootballServer::new();
        let a = server.fortuna();
        let b = server.fortuna();
        assert!(Arc::ptr_eq(&a, &b));
    }

    /// AdminServlet's server calls: setBlockingNewGames, handleCommand(internal), sendAdminMessage.
    #[test]
    fn admin_effects_reach_the_server() {
        use crate::admin::admin_servlet::AdminEffect;
        use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
        use crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame;
        use ffb_model::model::ClientMode;
        let gc = Mutex::new(GameCache::new());
        let sm = Mutex::new(SessionManager::new());
        let (session_tx, mut session_rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 5, "Coach".into(), ClientMode::PLAYER, true, vec![], session_tx);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let saved = std::cell::Cell::new(0i64);
        let log_dir = std::env::temp_dir().join(format!("ffb_admin_effects_log_{}", std::process::id()));
        let debug_log = crate::debug_log::DebugLog::new(log_dir.join("server.log"), log_dir.clone(), 1, false);
        apply_admin_effects(vec![
            AdminEffect::SetBlockingNewGames(true),
            AdminEffect::Internal(AnyInternalServerCommand::CloseGame(InternalServerCommandCloseGame::new(42))),
            AdminEffect::AdminMessage(vec!["down soon".into()]),
            AdminEffect::SaveReplay(42),
            AdminEffect::SetLogLevel(5),
        ], &gc, &sm, &tx, |id| saved.set(id), Some(&debug_log), &Mutex::new(DbConnectionManager::new()));
        assert_eq!(saved.get(), 42);
        assert_eq!(debug_log.get_log_level(), 5);
        let _ = std::fs::remove_dir_all(&log_dir);
        assert!(gc.lock().unwrap().is_blocking_new_games());
        assert!(matches!(rx.try_recv().map(|r| r.command),
            Ok(crate::model::received_command::ReceivedNetCommand::Internal(AnyInternalServerCommand::CloseGame(_)))));
        assert!(session_rx.try_recv().unwrap().contains("down soon"));
    }

    /// handleList without a database (or without a status / id to ask for) lists nothing.
    fn game_state_route(gc: Arc<Mutex<GameCache>>) -> GameStateRouteState {
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let db = Arc::new(Mutex::new(DbConnectionManager::new()));
        GameStateRouteState {
            servlet: Arc::new(Mutex::new(crate::admin::game_state_servlet::GameStateServlet::new())),
            communication: Arc::new(ServerCommunication::new(Arc::clone(&gc), Arc::clone(&sm), Arc::clone(&db))),
            game_cache: gc,
            session_manager: sm,
            db,
            admin_password: "5ebe2294ecd0e0f08eab7690d2a6ee69".into(),
            admin_salt: "salt".into(),
            backup_dir: String::new(),
            backup_extension: "json".into(),
        }
    }

    async fn body_text(response: axum::response::Response) -> (u16, String) {
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    /// A fresh challenge's response (Java GameStateServlet.checkResponse :301-314).
    async fn answer(state: &GameStateRouteState) -> std::collections::HashMap<String, String> {
        use axum::extract::{Path, Query, State};
        let (_, xml) = body_text(game_state_get_handler(State(state.clone()), Path("challenge".into()),
            Query(Default::default())).await).await;
        let challenge = xml.split("<challenge>").nth(1).unwrap().split("</challenge>").next().unwrap().to_string();
        let mut params = std::collections::HashMap::new();
        params.insert("response".to_string(), crate::admin::admin_response(&challenge, &state.admin_password).unwrap());
        params
    }

    /// Java GameStateServlet handleResetStepStack (:227-245) over getGameState (:154-166): a game
    /// not in the cache is taken from the backup (reset there, not cached): "reset", not 404.
    #[tokio::test]
    async fn reset_finds_a_backed_up_game() {
        use axum::extract::{Path, Query, State};
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let dir = std::env::temp_dir().join(format!("ffb_reset_backup_{}", std::process::id()));
        let mut backed_up = crate::game_state::GameState::new(9);
        backed_up.start_game(ffb_model::model::team::Team { id: "home".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        assert!(crate::admin::util_backup::UtilBackup::save(&backed_up, &dir.to_string_lossy(), "json").unwrap());
        let mut state = game_state_route(Arc::clone(&gc));
        state.backup_dir = dir.to_string_lossy().to_string();

        let mut params = answer(&state).await;
        params.insert("gameId".into(), "9".into());
        let (status, body) = body_text(game_state_get_handler(State(state.clone()), Path("reset".into()), Query(params)).await).await;
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("Game '9' reset"), "{body}");
        assert!(gc.lock().unwrap().get_game_state_by_id(9).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java GameStateServlet `get` (:168-191): the game state JSON, without the log unless
    /// `includeLog` asks; `set` (:193-207) reads a posted game state into the cache; an unknown
    /// game is a 404; a wrong response answers nothing.
    #[tokio::test]
    async fn the_game_state_route_gets_and_sets_java_game_state_json() {
        use axum::extract::{Path, Query, State};
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let mut gs = crate::game_state::GameState::new(5);
        gs.start_game(ffb_model::model::team::Team { id: "home".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        gc.lock().unwrap().add_game(gs);
        let state = game_state_route(Arc::clone(&gc));

        let mut params = answer(&state).await;
        params.insert("gameId".into(), "5".into());
        let (status, body) = body_text(game_state_get_handler(State(state.clone()), Path("get".into()), Query(params)).await).await;
        assert_eq!(status, 200);
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert!(json.get("stepStack").is_some() && json.get("gameLog").is_none(), "{body}");

        let mut params = answer(&state).await;
        params.insert("gameId".into(), "5".into());
        params.insert("includeLog".into(), "true".into());
        let (_, body) = body_text(game_state_get_handler(State(state.clone()), Path("get".into()), Query(params)).await).await;
        assert!(serde_json::from_str::<serde_json::Value>(&body).unwrap().get("gameLog").is_some());

        let mut params = answer(&state).await;
        params.insert("gameId".into(), "77".into());
        let (status, _) = body_text(game_state_get_handler(State(state.clone()), Path("get".into()), Query(params)).await).await;
        assert_eq!(status, 404);

        let mut wrong = std::collections::HashMap::new();
        wrong.insert("response".to_string(), "nope".to_string());
        let (_, body) = body_text(game_state_get_handler(State(state.clone()), Path("get".into()), Query(wrong)).await).await;
        assert!(body.is_empty());

        // result (handleResult :137-152): the game's FumbblResult XML; 404 for an unknown game.
        let mut params = answer(&state).await;
        params.insert("gameId".into(), "5".into());
        let (status, body) = body_text(game_state_get_handler(State(state.clone()), Path("result".into()), Query(params)).await).await;
        assert_eq!(status, 200);
        assert!(body.contains("<gameResult"), "{body}");
        let mut params = answer(&state).await;
        params.insert("gameId".into(), "77".into());
        let (status, _) = body_text(game_state_get_handler(State(state.clone()), Path("result".into()), Query(params)).await).await;
        assert_eq!(status, 404);

        // set: a posted game state (game id 9) lands in the cache.
        let mut other = crate::game_state::GameState::new(9);
        other.start_game(ffb_model::model::team::Team { id: "h".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "a".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 4);
        other.get_game_mut().unwrap().id = 9;
        let posted = other.to_json_value().unwrap().to_string();
        let params = answer(&state).await;
        let (status, body) = body_text(game_state_post_handler(State(state.clone()), Path("set".into()),
            Query(params), posted).await).await;
        assert_eq!((status, body.as_str()), (200, "{\"status\":\"ok\"}"));
        assert!(gc.lock().unwrap().get_game_state_by_id(9).is_some());
    }

    /// Java BackupServlet: `save` (:139-180) with a good response backs the game up through
    /// ServerRequestSaveReplay (here awaited by polling the file), a bad one fails; `load`
    /// (:182-230) answers the backed-up JSON, gzipped when accepted, and nothing for no game.
    #[tokio::test]
    async fn the_backup_route_saves_and_loads_java_game_state_json() {
        use axum::extract::{Path, Query, State};
        let dir = std::env::temp_dir().join(format!("ffb_backup_route_{}", std::process::id()));
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let mut gs = crate::game_state::GameState::new(5);
        gs.start_game(ffb_model::model::team::Team { id: "home".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        gc.lock().unwrap().add_game(gs);
        let state = BackupRouteState {
            servlet: Arc::new(Mutex::new(crate::admin::backup_servlet::BackupServlet::new())),
            game_cache: Arc::clone(&gc),
            db: Arc::new(Mutex::new(DbConnectionManager::new())),
            admin_password: "5ebe2294ecd0e0f08eab7690d2a6ee69".into(),
            backup_salt: "salt".into(),
            backup_dir: dir.to_string_lossy().to_string(),
            backup_extension: "json".into(),
        };
        let no_headers = axum::http::HeaderMap::new;
        let save = |response: String| {
            let mut params = std::collections::HashMap::new();
            params.insert("gameId".to_string(), "5".to_string());
            params.insert("response".to_string(), response);
            params
        };
        let (_, body) = body_text(backup_get_handler(State(state.clone()), Path("save".into()),
            Query(save("nope".into())), no_headers()).await).await;
        assert!(body.contains("<status>fail</status>"), "{body}");

        let (_, xml) = body_text(backup_get_handler(State(state.clone()), Path("challenge".into()),
            Query(Default::default()), no_headers()).await).await;
        let challenge = xml.split("<challenge>").nth(1).unwrap().split("</challenge>").next().unwrap().to_string();
        let response = crate::admin::admin_response(&challenge, &state.admin_password).unwrap();
        let (_, body) = body_text(backup_get_handler(State(state.clone()), Path("save".into()),
            Query(save(response)), no_headers()).await).await;
        assert!(body.contains("<save gameId=\"5\"/>") && body.contains("<status>ok</status>"), "{body}");
        for _ in 0..200 {
            if gc.lock().unwrap().get_game_state_by_id(5).unwrap().get_status() == Some(ffb_model::enums::GameStatus::Backuped) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(gc.lock().unwrap().get_game_state_by_id(5).unwrap().get_status(), Some(ffb_model::enums::GameStatus::Backuped));

        let mut load = std::collections::HashMap::new();
        load.insert("gameId".to_string(), "5".to_string());
        let (status, body) = body_text(backup_get_handler(State(state.clone()), Path("load".into()),
            Query(load.clone()), no_headers()).await).await;
        assert_eq!(status, 200);
        assert!(serde_json::from_str::<serde_json::Value>(&body).unwrap().get("stepStack").is_some(), "{body}");

        let mut gzip = axum::http::HeaderMap::new();
        gzip.insert(axum::http::header::ACCEPT_ENCODING, "gzip, deflate".parse().unwrap());
        let response = backup_get_handler(State(state.clone()), Path("load".into()), Query(load), gzip).await;
        assert_eq!(response.headers().get(axum::http::header::CONTENT_ENCODING).unwrap(), "gzip");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(crate::util::util_json_gzip::gunzip(&bytes).unwrap().unwrap().get("stepStack").is_some());

        let mut none = std::collections::HashMap::new();
        none.insert("gameId".to_string(), "77".to_string());
        let (_, body) = body_text(backup_get_handler(State(state.clone()), Path("load".into()),
            Query(none), no_headers()).await).await;
        assert!(body.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java AdminServlet.handleLogfile (:252-338): a zipped and a plain log of the game come
    /// back as one gzip body named after the zipped file; no logs is a 404, a bad id a 400.
    #[tokio::test]
    async fn the_admin_logfile_answers_the_games_logs() {
        use std::io::Read;
        let dir = std::env::temp_dir().join(format!("ffb_admin_logfile_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = crate::debug_log::DebugLog::new(dir.join("server.log"), dir.clone(), 3, true);
        log.log(3, 1234, "first");
        log.close_resources(1234);
        log.log(3, 1234, "second");
        let response = admin_logfile_response(Some(&log), "1234");
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.headers().get(axum::http::header::CONTENT_DISPOSITION).unwrap(),
            "attachment; filename=game_1234.log.gz");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let mut text = String::new();
        flate2::read::MultiGzDecoder::new(&bytes[..]).read_to_string(&mut text).unwrap();
        assert!(text.contains(" 00001234 ---- first") && text.contains(" 00001234 ---- second"), "{text}");
        assert_eq!(admin_logfile_response(Some(&log), "99").status().as_u16(), 404);
        assert_eq!(admin_logfile_response(Some(&log), "x").status().as_u16(), 400);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_admin_list_is_empty_without_a_database() {
        let db = DbConnectionManager::new();
        let mut params = std::collections::HashMap::new();
        params.insert("status".to_string(), "ACTIVE".to_string());
        assert_eq!(admin_list_from_db(&db, &params, false).await.size(), 0);
        assert_eq!(admin_list_from_db(&db, &std::collections::HashMap::new(), false).await.size(), 0);
    }

    /// AdminServlet.handleCache's reads: the mapped name, players = sessions minus spectators.
    #[test]
    fn the_cache_view_reads_the_game_cache_and_sessions() {
        use ffb_model::model::ClientMode;
        let gc = Mutex::new(GameCache::new());
        let id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().map_game_name_to_id("Friendly".into(), id);
        let sm = Mutex::new(SessionManager::new());
        for (sid, mode) in [(1, ClientMode::PLAYER), (2, ClientMode::PLAYER), (3, ClientMode::SPECTATOR)] {
            let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(sid, id, format!("c{sid}"), mode, sid == 1, vec![], tx);
        }
        let view = admin_cache_view(&gc, &sm);
        assert_eq!(view.len(), 1);
        assert_eq!(view[0].name.as_deref(), Some("Friendly"));
        assert_eq!((view[0].players, view[0].spectators), (2, 1));
    }

    /// Java maps `/admin/*` beside the file servlet's `/*`; the two routes must coexist in one
    /// router (axum panics on a conflicting merge).
    #[test]
    fn the_admin_route_coexists_with_the_file_route() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let admin_state = AdminRouteState {
            servlet: Arc::new(Mutex::new(crate::admin::admin_servlet::AdminServlet::new())),
            game_cache: Arc::new(Mutex::new(GameCache::new())),
            session_manager: Arc::new(Mutex::new(SessionManager::new())),
            db: Arc::new(Mutex::new(DbConnectionManager::new())),
            dispatch_tx: tx,
            admin_password: String::new(),
            admin_salt: String::new(),
            backup_dir: String::new(),
            backup_extension: "json".into(),
            debug_log: None,
        };
        let admin: Router = Router::new().route("/admin/*command", axum::routing::get(admin_get_handler)).with_state(admin_state);
        let files: Router<FileState> = Router::new().route("/*path", axum::routing::get(file_get_handler));
        let _app: Router = admin.merge(files.with_state(FileState { root_dir: std::path::PathBuf::from("."), debug_log: None }));
    }

    /// R5.6e, Java `start()` :162-165: the DB connection manager takes `db.url`, `db.user`,
    /// `db.password` and `db.type` from the server's properties (server.ini), and the game
    /// cache answers `getProperty` from the same map.
    #[test]
    fn the_db_settings_come_from_the_server_properties() {
        let _guard = ENV_LOCK.lock().unwrap();
        for k in ["FFB_DB_URL", "FFB_DB_USER", "FFB_DB_PASSWORD", "FFB_DB_TYPE"] {
            std::env::remove_var(k);
        }
        let mut props = std::collections::HashMap::new();
        props.insert("db.url".to_string(), "jdbc:mysql://127.0.0.1:3306/ffblive".to_string());
        props.insert("db.user".to_string(), "root".to_string());
        props.insert("db.type".to_string(), "mariadb".to_string());
        props.insert("server.test".to_string(), "true".to_string());
        let server = FantasyFootballServer::with_properties(props);
        {
            let mgr = server.db_connection_manager();
            let mgr = mgr.lock().unwrap();
            assert_eq!(mgr.get_db_url(), "jdbc:mysql://127.0.0.1:3306/ffblive");
            assert_eq!(mgr.get_db_user(), "root");
        }
        assert!(server.game_cache.lock().unwrap().is_in_test_mode());
        assert_eq!(FantasyFootballServer::new().db_connection_manager().lock().unwrap().get_db_url(), "");
    }
}
