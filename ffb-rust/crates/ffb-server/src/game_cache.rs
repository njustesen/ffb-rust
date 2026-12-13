/// 1:1 translation of com.fumbbl.ffb.server.GameCache (in-memory MVP only — no DB).
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};

use ffb_model::enums::{PlayerState, SendToBoxReason, PS_MISSING, PS_RESERVE};
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::util::util_box::UtilBox;
use mysql_async::Error as DbError;

use crate::db::db_connection_manager::DbConnectionManager;
use crate::db::delete::db_player_markers_delete_parameter::DbPlayerMarkersDeleteParameter;
use crate::db::insert::db_player_markers_insert_parameter_list::DbPlayerMarkersInsertParameterList;
use crate::db::query::db_games_serialized_query::DbGamesSerializedQuery;
use crate::db::query::db_user_settings_query::DbUserSettingsQuery;
use crate::db::update::db_games_info_update_parameter::DbGamesInfoUpdateParameter;
use crate::db::update::db_games_serialized_update_parameter::DbGamesSerializedUpdateParameter;
use crate::game_state::GameState;
use crate::net::server_communication::ServerCommunication;
use crate::net::session_manager::SessionManager;
use crate::roster_cache::RosterCache;
use crate::team_cache::TeamCache;

static NEXT_GAME_ID: AtomicI64 = AtomicI64::new(1);

/// FINISH_BACKLOG R9.1: teams given as Java Team JSON (a replay's team, its roster embedded), by
/// team id. They are served in place of the team cache's XML teams (`FFB_BOT=<file>.json:<agent>`).
static JSON_TEAMS: std::sync::OnceLock<std::sync::Mutex<HashMap<String, serde_json::Value>>> = std::sync::OnceLock::new();

/// Registers a Java Team JSON; its team id, or why it is no team.
pub fn register_json_team(json: serde_json::Value) -> Result<String, String> {
    let mut probe = Team::default();
    probe.init_from(ffb_model::enums::Rules::Bb2025, &json)?;
    JSON_TEAMS.get_or_init(Default::default).lock().unwrap().insert(probe.id.clone(), json);
    Ok(probe.id)
}

/// A registered JSON team, parsed for the game's rules (Java `Team.initFrom`).
fn json_team(team_id: &str, game: Option<&Game>) -> Option<std::io::Result<Team>> {
    let json = JSON_TEAMS.get()?.lock().unwrap().get(team_id)?.clone();
    let rules = game.map_or(ffb_model::enums::Rules::Bb2025, |g| g.rules);
    let mut team = Team::default();
    Some(team.init_from(rules, &json).map(|_| team)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)))
}

fn next_game_id() -> i64 {
    NEXT_GAME_ID.fetch_add(1, Ordering::Relaxed)
}

/// In-memory game cache.  The Java version backs this with a database; the
/// Rust MVP uses `HashMap`s only.
///
/// Java: `GameCache`
pub struct GameCache {
    /// Java: `fGameStateById`
    game_state_by_id: HashMap<i64, GameState>,
    /// Java: `fGameIdByName`
    game_id_by_name: HashMap<String, i64>,
    /// The Rust-only `FFB_BOT_GAME` (no Java counterpart): its name stays mapped after the start
    /// so spectators can join it by name (user 12-08: Java's behaviour plus this on top).
    bot_game_id: Option<i64>,
    /// Java: `fServer.getFortuna()` -- the server's one Fortuna behind every game's
    /// `DiceRoller`. `None` for a cache built without a server (tests): the engine's seeded
    /// stream then rolls.
    fortuna: Option<std::sync::Arc<std::sync::Mutex<ffb_engine::util::rng::fortuna::Fortuna>>>,
    /// Java `FantasyFootballServer.fBlockingNewGames` (`/admin/block`): no new game is created
    /// on a join while set.
    blocking_new_games: bool,
    /// Java `fServer.getProperties()` (the server.ini `FantasyFootballServer.main` loads);
    /// empty for a cache built without a server.
    properties: std::sync::Arc<HashMap<String, String>>,
    /// Java `fServer.getMode()`; `None` for a cache built without a server.
    mode: Option<ffb_engine::server_mode::ServerMode>,
    /// Java `fServer.getDebugLog()`; `None` without one.
    debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
    /// Java `fServer.getRequestProcessor()` and what a request queued from server code needs
    /// (the HTTP client, the dispatch queue, this cache); `None` for a cache without a server.
    request_context: Option<RequestContext>,
}

/// The server parts a request queued from inside the server needs (Java reaches them all
/// through `getServer()`): set by the command dispatcher when it is built.
#[derive(Clone)]
pub struct RequestContext {
    pub request_processor: std::sync::Arc<std::sync::Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
    pub client: std::sync::Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    pub dispatch_tx: tokio::sync::mpsc::UnboundedSender<crate::model::received_command::ReceivedCommand>,
    /// This cache (weak: the cache holds the context).
    pub game_cache: std::sync::Weak<std::sync::Mutex<GameCache>>,
}

impl GameCache {
    /// Java: `new GameCache(server)`
    pub fn new() -> Self {
        Self {
            game_state_by_id: HashMap::new(),
            game_id_by_name: HashMap::new(),
            bot_game_id: None,
            fortuna: None,
            blocking_new_games: false,
            properties: std::sync::Arc::new(HashMap::new()),
            mode: None,
            debug_log: None,
            request_context: None,
        }
    }

    /// The server's request processor and its companions.
    pub fn set_request_context(&mut self, context: RequestContext) {
        self.request_context = Some(context);
    }

    /// Java `getServer().getRequestProcessor()` and friends.
    pub fn request_context(&self) -> Option<RequestContext> {
        self.request_context.clone()
    }

    /// The server's DebugLog (`new GameCache(server)` keeps the server).
    pub fn set_debug_log(&mut self, debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>) {
        self.debug_log = debug_log;
    }

    /// Java `getServer().getDebugLog()`.
    pub fn debug_log(&self) -> Option<std::sync::Arc<crate::debug_log::DebugLog>> {
        self.debug_log.clone()
    }

    /// The server's mode (`new GameCache(server)` keeps the server).
    pub fn set_mode(&mut self, mode: ffb_engine::server_mode::ServerMode) {
        self.mode = Some(mode);
    }

    /// Java `getServer().getMode()`.
    pub fn mode(&self) -> Option<ffb_engine::server_mode::ServerMode> {
        self.mode
    }

    /// The server's properties (`new GameCache(server)` keeps the server).
    pub fn set_properties(&mut self, properties: std::sync::Arc<HashMap<String, String>>) {
        self.properties = properties;
    }

    /// Java `getServer().getProperty(key)`: `None` where Java's is null.
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties.get(key).map(|s| s.as_str())
    }

    /// Java `getServer().getPropertyKeys()` with their values.
    pub fn properties(&self) -> std::sync::Arc<HashMap<String, String>> {
        std::sync::Arc::clone(&self.properties)
    }

    /// Java `FantasyFootballServer.isInTestMode()`: `Boolean.parseBoolean(SERVER_TEST)`.
    pub fn is_in_test_mode(&self) -> bool {
        self.property(ffb_engine::i_server_property::IServerProperty::SERVER_TEST)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    }

    /// Java: `allGameStates()`.
    pub fn all_game_states(&self) -> Vec<&GameState> {
        self.game_state_by_id.values().collect()
    }

    /// Java: `getGameName(gameId)`: the name a game was mapped under, if any.
    pub fn get_game_name(&self, game_id: i64) -> Option<String> {
        self.game_id_by_name.iter().find(|(_, id)| **id == game_id).map(|(name, _)| name.clone())
    }

    /// Java `FantasyFootballServer.isBlockingNewGames()`.
    pub fn is_blocking_new_games(&self) -> bool {
        self.blocking_new_games
    }

    /// Java `FantasyFootballServer.setBlockingNewGames(boolean)`.
    pub fn set_blocking_new_games(&mut self, blocking: bool) {
        self.blocking_new_games = blocking;
    }

    /// The server's Fortuna (`new GameCache(server)` keeps the server).
    pub fn set_fortuna(&mut self, fortuna: std::sync::Arc<std::sync::Mutex<ffb_engine::util::rng::fortuna::Fortuna>>) {
        self.fortuna = Some(fortuna);
    }

    /// Java: `getServer().getFortuna()`.
    pub fn fortuna(&self) -> Option<std::sync::Arc<std::sync::Mutex<ffb_engine::util::rng::fortuna::Fortuna>>> {
        self.fortuna.clone()
    }

    /// Java `DiceRoller.rollDice`: `getGameState().getServer().getFortuna().getDieRoll(..)`,
    /// as the die source a game's engine draws from.
    pub fn die_source(&self) -> Option<Box<dyn ffb_model::util::rng::DieSource>> {
        self.fortuna.as_ref().map(|f| {
            Box::new(ffb_engine::util::rng::fortuna::SharedFortuna(std::sync::Arc::clone(f)))
                as Box<dyn ffb_model::util::rng::DieSource>
        })
    }

    /// Java: `getGameStateById(long)`
    pub fn get_game_state_by_id(&self, game_id: i64) -> Option<&GameState> {
        self.game_state_by_id.get(&game_id)
    }

    /// Java: `getGameStateById(long)` — mutable
    pub fn get_game_state_by_id_mut(&mut self, game_id: i64) -> Option<&mut GameState> {
        self.game_state_by_id.get_mut(&game_id)
    }

    /// Java: `getGameStateByName(String)`
    pub fn get_game_state_by_name(&self, game_name: &str) -> Option<&GameState> {
        let id = self.game_id_by_name.get(game_name)?;
        self.game_state_by_id.get(id)
    }

    /// Java: `getGameStateByName` — mutable
    pub fn get_game_state_by_name_mut(&mut self, game_name: &str) -> Option<&mut GameState> {
        let id = *self.game_id_by_name.get(game_name)?;
        self.game_state_by_id.get_mut(&id)
    }

    /// Java: `createGameState(GameStartMode)` — creates a new, empty game slot.
    pub fn create_game_state(&mut self) -> i64 {
        let game_id = next_game_id();
        let mut gs = GameState::new(game_id);
        gs.debug_log = self.debug_log.clone();
        self.game_state_by_id.insert(game_id, gs);
        game_id
    }

    /// Java `createGameState(START_TEST_GAME / START_GAME)` (:214-229): the new game's
    /// `setTesting(mode == START_TEST_GAME)`, status STARTING.
    pub fn create_game_state_testing(&mut self, testing: bool) -> i64 {
        let game_id = self.create_game_state();
        Self::init_started_game(self.game_state_by_id.get_mut(&game_id), testing);
        game_id
    }

    fn init_started_game(game_state: Option<&mut GameState>, testing: bool) {
        if let Some(gs) = game_state {
            if let Some(game) = gs.get_game_mut() {
                game.testing = testing;
            }
            gs.set_status(ffb_model::enums::GameStatus::Starting);
        }
    }

    /// Java `createGameState(START_TEST_GAME / START_GAME)` with the database (:214-238): the
    /// games-info row is inserted from the new game (DbGamesInfoInsertQuery) and its generated
    /// key is the game's id; the game goes into the cache; the serialized game is inserted
    /// (DbGamesSerializedInsertParameter, queued on the DbUpdater): the blank pre-join game's JSON.
    /// Without a database the id comes from the counter, as [`Self::create_game_state_testing`].
    pub async fn create_game_state_persisted(
        game_cache: &std::sync::Mutex<GameCache>,
        db_connection_manager: &DbConnectionManager,
        testing: bool,
    ) -> i64 {
        if !db_connection_manager.pool_ready() {
            return game_cache.lock().unwrap().create_game_state_testing(testing);
        }
        let mut template = GameState::new(0);
        Self::init_started_game(Some(&mut template), testing);
        let game = template.get_game().cloned();
        let inserted = async {
            let mut conn = db_connection_manager.open_db_connection().await?;
            let id = match &game {
                Some(game) => crate::db::query::db_games_info_insert_query::DbGamesInfoInsertQuery::new()
                    .execute_for_game(&mut conn, game).await?,
                None => 0,
            };
            db_connection_manager.close_db_connection(conn).await?;
            Ok::<i64, DbError>(id)
        }.await;
        let mut gc = game_cache.lock().unwrap();
        match inserted {
            Ok(id) if id > 0 => {
                let mut gs = GameState::new(id);
                gs.debug_log = gc.debug_log.clone();
                Self::init_started_game(Some(&mut gs), testing);
                if let Some(game) = gs.get_game_mut() {
                    game.id = id as u64;
                }
                // Java :237-240: the serialization is queued on the DbUpdater.
                let transaction = Self::serialized_insert_transaction(db_connection_manager, id, gs.to_json_value());
                gc.game_state_by_id.insert(id, gs);
                drop(gc);
                db_connection_manager.queue_transaction(transaction);
                id
            }
            // Java throws (FantasyFootballException); the Rust server logs it and keeps going
            // with a counter id.
            other => {
                if let (Err(e), Some(log)) = (&other, &gc.debug_log) {
                    log.log_error(0, e);
                }
                gc.create_game_state_testing(testing)
            }
        }
    }

    /// `new DbGamesSerializedInsertParameter(gameState)` in its transaction: the blob is
    /// `UtilJson.gzip(gameState.toJsonValue())`; DbGamesSerializedInsert.fillDbStatement (:59-68)
    /// writes its TRACE size line.
    pub fn serialized_insert_transaction(
        db_connection_manager: &DbConnectionManager,
        id: i64,
        game_state_json: Option<serde_json::Value>,
    ) -> crate::db::db_transaction::DbTransaction {
        let json_length = game_state_json.as_ref().map(|j| j.to_string().chars().count()).unwrap_or(0);
        let blob = crate::util::util_json_gzip::gzip(game_state_json.as_ref()).unwrap_or_default();
        db_connection_manager.log(ffb_engine::i_server_log_level::IServerLogLevel::TRACE, id, || {
            Self::serialized_line("inserting", blob.len() as i64, json_length as i64)
        });
        let mut transaction = crate::db::db_transaction::DbTransaction::new();
        transaction.add(Box::new(
            crate::db::insert::db_games_serialized_insert_parameter::DbGamesSerializedInsertParameter::new(id, blob),
        ));
        transaction
    }

    /// Java: `mapGameNameToId(String, long)`
    pub fn map_game_name_to_id(&mut self, game_name: String, game_id: i64) {
        self.game_id_by_name.insert(game_name, game_id);
    }

    /// Java: `addGame(GameState)` — register a game that already has an ID.
    pub fn add_game(&mut self, game_state: GameState) {
        let mut game_state = game_state;
        // Java: a GameState reaches the DebugLog through its server (`getServer().getDebugLog()`).
        if game_state.debug_log.is_none() {
            game_state.debug_log = self.debug_log.clone();
        }
        self.game_state_by_id.insert(game_state.get_id(), game_state);
    }

    /// Not a direct Java method — lets async handlers (e.g.
    /// `ServerCommandHandlerJoinApproved`) take temporary ownership of a `GameState` so
    /// `util::server_start_game::start_game`'s awaited DB calls don't hold this cache's
    /// `Mutex` guard across an `.await` point (which would make the enclosing future
    /// non-`Send`, breaking `tokio::spawn` in `net::server_communication::dispatch_loop`).
    /// The name mapping is left untouched, so a game taken this way must be handed back
    /// via `add_game` before anything else looks it up by id or name.
    pub fn take_game_state(&mut self, game_id: i64) -> Option<GameState> {
        self.game_state_by_id.remove(&game_id)
    }

    /// Java: `allGameStates()`
    pub fn all_game_ids(&self) -> Vec<i64> {
        self.game_state_by_id.keys().copied().collect()
    }

    /// Java `findActiveGames()` (:189-199): an entry (`GameListEntry.init(game)`) for every
    /// cached game whose status is ACTIVE. (Java walks a HashMap; here by game id.)
    pub fn find_active_games(&self) -> ffb_model::model::game_list::GameList {
        let mut ids = self.all_game_ids();
        ids.sort();
        let mut list = ffb_model::model::game_list::GameList::new();
        for id in ids {
            let game_state = &self.game_state_by_id[&id];
            if game_state.get_status() == Some(ffb_model::enums::GameStatus::Active) {
                let mut entry = ffb_model::model::game_list_entry::GameListEntry::new();
                entry.init(game_state.get_game());
                list.add(entry);
            }
        }
        list
    }

    /// Java `findOpenGamesForCoach(coach)` (:201-212): DbGameListQueryOpenGamesByCoach, the
    /// unfinished games the coach plays in, from the database (none without one).
    pub async fn find_open_games_for_coach(
        db: &DbConnectionManager,
        coach: &str,
    ) -> ffb_model::model::game_list::GameList {
        let mut list = ffb_model::model::game_list::GameList::new();
        if !db.pool_ready() {
            return list;
        }
        let Ok(mut conn) = db.open_db_connection().await else { return list };
        let rows = crate::db::query::db_game_list_query_open_games_by_coach::DbGameListQueryOpenGamesByCoach::new()
            .execute(&mut conn, coach).await;
        let _ = db.close_db_connection(conn).await;
        for row in rows.unwrap_or_default() {
            list.add(row.to_game_list_entry());
        }
        list
    }

    /// Marks `FFB_BOT_GAME`'s game, whose name stays mapped after its start.
    pub fn set_bot_game_id(&mut self, game_id: i64) {
        self.bot_game_id = Some(game_id);
    }

    /// Java StepInitStartGame :93 `gameCache.removeMappingForGameId(id)`, asked once the game
    /// has started: afterwards a join by that name creates a new game. The Rust-only bot game
    /// keeps its name (spectators join it by name).
    pub fn remove_mapping_after_start(&mut self, game_id: i64) {
        if self.bot_game_id != Some(game_id) {
            self.remove_mapping_for_game_id(game_id);
        }
    }

    /// Java: `removeMappingForGameId(long)`.
    fn remove_mapping_for_game_id(&mut self, game_id: i64) {
        let game_name = self
            .game_id_by_name
            .iter()
            .find(|(_, &id)| id == game_id)
            .map(|(name, _)| name.clone());
        if let Some(name) = game_name {
            self.game_id_by_name.remove(&name);
        }
    }

    /// Java: `private removeGame(long gameId)`.
    ///
    /// Java also decides whether to `queueDbDelete` based on the game never having
    /// finished joining, or being scheduled-but-not-started, or being a test game.
    /// This crate's `Game` model has no `scheduled`/`started` date fields (see
    /// `ffb-model/src/model/game.rs`), so the "hasn't started" half of Java's OR
    /// condition can't be evaluated here; the team-not-joined and `isTesting()`
    /// checks are ported faithfully. Returns `Some(should_queue_db_delete)` if a
    /// game was actually removed, `None` if there was nothing cached under `game_id`.
    fn remove_game(&mut self, game_id: i64) -> Option<bool> {
        let cached = self.game_state_by_id.remove(&game_id)?;
        self.remove_mapping_for_game_id(cached.get_id());

        let should_delete = match cached.get_game() {
            Some(game) => {
                game.team_home.id.is_empty() || game.team_away.id.is_empty() || game.testing
            }
            // Java: a GameState with no Game at all has certainly never started.
            None => true,
        };
        Some(should_delete)
    }

    /// Java: `closeGame(long gameId)`.
    ///
    /// Java reaches `SessionManager`/`ServerCommunication`/`DbUpdater`/`RequestProcessor`
    /// via `getServer().getX()`; per this crate's convention (see module doc comment on
    /// `roster_cache.rs`, `server_command_handler_password_challenge.rs`) they are
    /// threaded through explicitly instead. The `FumbblRequestRemoveGamestate`/
    /// `fServer.closeResources(gameId)` tail (mode-dependent cleanup) has no Rust
    /// equivalent yet — same documented gap as elsewhere in this phase — so this performs
    /// the real, portable half: closing every session tracking the game and removing it
    /// from the cache (returning whether a DB delete should be queued, mirroring
    /// `remove_game`).
    ///
    /// Lock order: the caller holds this cache; the session manager is locked briefly for the
    /// session list and again by each `communication.close` (game cache before session manager,
    /// as everywhere else).
    pub fn close_game(
        &mut self,
        game_id: i64,
        communication: &ServerCommunication,
    ) -> Option<bool> {
        if game_id <= 0 {
            return None;
        }
        if self.game_state_by_id.get(&game_id).is_none() {
            return None;
        }
        let sessions = communication.session_manager().lock().unwrap().get_sessions_for_game_id(game_id);
        for session_id in sessions {
            communication.close(session_id);
        }
        self.remove_game(game_id)
    }

    /// Java: `addTeamToGame(GameState, Team, boolean)`.
    ///
    /// Java's `player instanceof ZappedPlayer` / `player instanceof RosterPlayer`
    /// reconciliation has no direct equivalent here: this codebase's `Player` is a single
    /// unified struct (with a `zapped: bool` flag) rather than Java's two subtypes, and
    /// zap application/restoration already happens via `Game::add_zapped_player` /
    /// `Game::remove_zapped_player` (see `ffb-model/src/model/game.rs`) at the point a
    /// card effect actually zaps/restores a player — a `Team`'s `players` list is never
    /// split across two subtypes here the way Java's is, so there is nothing left to
    /// reconcile in this method. The remaining logic (swap team into the field model,
    /// set RESERVE/MISSING+MNG state, box placement, copy `currentSpps`) is ported below.
    ///
    /// Callers are responsible for the trailing `queueDbUpdate(gameState, true)` (see
    /// `GameCache::queue_db_update`), matching this crate's convention of threading DB
    /// access through explicitly rather than reaching a `getServer()` singleton.
    /// Java: `GameCache.getTeamById(String, Game)` — `teamCache.getTeamById(id, game)` followed
    /// by the private `updateRoster(Team, Game)` helper (standalone-mode roster resolution:
    /// `RosterCache.getRosterForTeam` + `Team.updateRoster` + `UtilTeamValue.findTeamValue`).
    /// Threaded through explicitly (this crate's convention — see `util/server_start_game.rs`'s
    /// module doc comment) rather than owned as a `GameCache` field, since `TeamCache`/
    /// `RosterCache` are read-only lookup tables built once at server startup.
    pub fn get_team_by_id(team_id: &str, team_cache: &TeamCache, roster_cache: &RosterCache) -> std::io::Result<Team> {
        Self::get_team_by_id_for_game(team_id, None, team_cache, roster_cache)
    }

    /// Java: `GameCache.getTeamById(String, Game)` -- the team XML is parsed against `game`.
    pub fn get_team_by_id_for_game(
        team_id: &str,
        game: Option<&Game>,
        team_cache: &TeamCache,
        roster_cache: &RosterCache,
    ) -> std::io::Result<Team> {
        if let Some(team) = json_team(team_id, game) {
            return team;
        }
        let mut team = team_cache
            .get_team_by_id_for_game(team_id, game)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no team found for id {team_id}")))??;
        Self::update_roster(&mut team, game, roster_cache)?;
        Ok(team)
    }

    /// Java: `GameCache.getTeamsForCoach(String, Game)` — `teamCache.getTeamsForCoach` then,
    /// in standalone mode, `updateRoster` on each result.
    pub fn get_teams_for_coach(coach: &str, team_cache: &TeamCache, roster_cache: &RosterCache) -> std::io::Result<Vec<Team>> {
        let mut teams = team_cache.get_teams_for_coach(coach)?;
        for team in &mut teams {
            Self::update_roster(team, None, roster_cache)?;
        }
        Ok(teams)
    }

    /// Java: `private Team updateRoster(Team team, Game game)` (standalone-mode branch only —
    /// `ServerMode.FUMBBL == getServer().getMode()` is a no-op in that mode, matching this
    /// crate's standalone-only disk-XML roster pipeline).
    fn update_roster(team: &mut Team, game: Option<&Game>, roster_cache: &RosterCache) -> std::io::Result<()> {
        let roster = roster_cache.get_roster_for_team_for_game(&team.id, &team.roster_id, game)?;
        let reroll_cost = roster.reroll_cost;
        team.update_roster(&roster);
        // Java `Team.updateRoster`: `fRoster = pRoster` -- the team carries its roster (the
        // client reads it from the game state: positions, icons).
        team.vampire_lord = roster.has_vampire_lord();
        team.necromancer = roster.has_necromancer();
        team.roster = Some(Box::new(roster));
        team.team_value = ffb_model::util::util_team_value::UtilTeamValue::find_team_value_with_reroll_cost(team, reroll_cost);
        Ok(())
    }

    pub fn add_team_to_game(game: &mut Game, team: Team, home_team: bool) {
        let old_ids: Vec<String> = if home_team {
            game.team_home.players.iter().map(|p| p.id.clone()).collect()
        } else {
            game.team_away.players.iter().map(|p| p.id.clone()).collect()
        };
        for id in &old_ids {
            game.field_model.remove_player(id);
        }

        if home_team {
            game.team_home = team;
        } else {
            game.team_away = team;
        }

        let players: Vec<(String, bool, i32)> = {
            let new_team = if home_team { &game.team_home } else { &game.team_away };
            new_team
                .players
                .iter()
                .map(|p| (p.id.clone(), p.recovering_injury.is_some(), p.current_spps))
                .collect()
        };

        for (player_id, has_recovering_injury, current_spps) in players {
            if has_recovering_injury {
                game.field_model.set_player_state(&player_id, PlayerState::new(PS_MISSING));
                let team_result = if home_team { &mut game.game_result.home } else { &mut game.game_result.away };
                team_result.player_result_mut(&player_id).send_to_box_reason = Some(SendToBoxReason::Mng);
            } else {
                game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
            }

            UtilBox::put_player_into_box(game, &player_id);

            if current_spps > 0 {
                let team_result = if home_team { &mut game.game_result.home } else { &mut game.game_result.away };
                team_result.player_result_mut(&player_id).current_spps = current_spps;
            }
        }
    }

    /// Java: `queueDbUpdate(GameState, boolean withSerialization)` (:310-320): one DbTransaction
    /// with the games-info update and, with serialization, the serialized-game update, handed
    /// to the DbUpdater (`DbConnectionManager::queue_transaction`); a no-op without a database.
    ///
    /// `Game` has no `scheduled`/`started`/`finished` date fields (see
    /// `add_team_to_game`'s doc comment), so `DbGamesInfoUpdateParameter`'s corresponding
    /// fields are left `None`. With serialization, the blob is Java's
    /// `DbGamesSerializedUpdateParameter.gzip()`: `UtilJson.gzip(gameState.toJsonValue())`
    /// (R5.4f). The caller passes `GameState::to_json_value()` (taken under the cache lock).
    pub async fn queue_db_update(
        db_connection_manager: &DbConnectionManager,
        game: &Game,
        with_serialization: bool,
        game_state_json: Option<serde_json::Value>,
    ) -> Result<(), DbError> {
        Self::queue_db_update_now(db_connection_manager, game, with_serialization, game_state_json);
        Ok(())
    }

    /// `queue_db_update` for a caller that cannot await (the command handler's after-command
    /// tail): building the transaction and queueing it never waits.
    pub fn queue_db_update_now(
        db_connection_manager: &DbConnectionManager,
        game: &Game,
        with_serialization: bool,
        game_state_json: Option<serde_json::Value>,
    ) {
        if !db_connection_manager.pool_ready() {
            return;
        }
        let mut transaction = crate::db::db_transaction::DbTransaction::new();
        transaction.add(Box::new(Self::games_info_update_parameter(game)));
        if with_serialization {
            let mut ser_param = DbGamesSerializedUpdateParameter::new(game.id as i64);
            ser_param.json_length = game_state_json.as_ref().map(|j| j.to_string().chars().count()).unwrap_or(0);
            ser_param.data = crate::util::util_json_gzip::gzip(game_state_json.as_ref()).unwrap_or_default();
            // Java DbGamesSerializedUpdate.fillDbStatement :60-68, at TRACE.
            db_connection_manager.log(ffb_engine::i_server_log_level::IServerLogLevel::TRACE, ser_param.id, || {
                Self::serialized_update_line(ser_param.data.len() as i64, ser_param.json_length as i64)
            });
            transaction.add(Box::new(ser_param));
        }
        db_connection_manager.queue_transaction(transaction);
    }

    /// Java DbGamesSerializedUpdate.fillDbStatement's TRACE text (:62-66): the blob size, its
    /// share of the JSON (`Math.round`) and the JSON size, thousands with commas.
    pub fn serialized_update_line(new_length: i64, old_length: i64) -> String {
        Self::serialized_line("updating", new_length, old_length)
    }

    /// The TRACE text of DbGamesSerializedInsert (:61-66, "inserting") and DbGamesSerializedUpdate
    /// (:62-66, "updating"): identical but for the verb.
    fn serialized_line(verb: &str, new_length: i64, old_length: i64) -> String {
        use ffb_model::util::string_tool::format_thousands;
        let percent = if old_length > 0 { ((new_length * 100) as f64 / old_length as f64).round() as i64 } else { 0 };
        format!("{verb} compressed serialized game of {} bytes ({percent}% of original {} bytes)",
            format_thousands(new_length), format_thousands(old_length))
    }

    /// Java `new DbGamesInfoUpdateParameter(gameState)` (:38-60).
    pub fn games_info_update_parameter(game: &Game) -> DbGamesInfoUpdateParameter {
        DbGamesInfoUpdateParameter::from_game(game)
    }

    /// Java: `queueDbDelete(long gameStateId, boolean withGamesInfo)` (:322-332): one
    /// DbTransaction (games info first when asked, then the serialized game) to the DbUpdater.
    pub async fn queue_db_delete(
        db_connection_manager: &DbConnectionManager,
        game_state_id: i64,
        with_games_info: bool,
    ) -> Result<(), DbError> {
        if game_state_id <= 0 {
            return Ok(());
        }
        if !db_connection_manager.pool_ready() {
            return Ok(());
        }
        db_connection_manager.queue_transaction(Self::db_delete_transaction(game_state_id, with_games_info));
        Ok(())
    }

    /// The transaction `queueDbDelete` builds (:326-330).
    pub fn db_delete_transaction(game_state_id: i64, with_games_info: bool) -> crate::db::db_transaction::DbTransaction {
        use crate::db::delete::db_games_info_delete_parameter::DbGamesInfoDeleteParameter;
        use crate::db::delete::db_games_serialized_delete_parameter::DbGamesSerializedDeleteParameter;
        let mut transaction = crate::db::db_transaction::DbTransaction::new();
        if with_games_info {
            transaction.add(Box::new(DbGamesInfoDeleteParameter::new(game_state_id)));
        }
        transaction.add(Box::new(DbGamesSerializedDeleteParameter::new(game_state_id)));
        transaction
    }

    /// Java: `queryFromDb(long gameId)` -> `DbGamesSerializedQuery.execute`: the blob gunzipped
    /// (`UtilJson.gunzip`) and read into a new `GameState` (`initFrom`, R5.4f); `None` for no
    /// row, an empty blob or a blob that does not read back (Java logs and returns null).
    pub async fn query_from_db(
        db_connection_manager: &DbConnectionManager,
        game_id: i64,
    ) -> Result<Option<GameState>, DbError> {
        if game_id <= 0 {
            return Ok(None);
        }
        if !db_connection_manager.pool_ready() {
            return Ok(None);
        }
        let mut conn = db_connection_manager.open_db_connection().await?;
        let result = DbGamesSerializedQuery::new().execute(&mut conn, game_id).await;
        db_connection_manager.close_db_connection(conn).await?;
        let game_state = result?.and_then(|blob| Self::game_state_from_blob(game_id, &blob));
        // Java DbGamesSerializedQuery.execute :57-62: the loaded current step, at TRACE.
        if let Some(step) = game_state.as_ref().and_then(|gs| gs.driver.as_ref()).and_then(|d| d.current_step_id()) {
            db_connection_manager.log(ffb_engine::i_server_log_level::IServerLogLevel::TRACE, game_id, || {
                format!("loaded CurrentStep {}", ffb_engine::factory::step_id_factory::StepIdFactory::name_for(step))
            });
        }
        Ok(game_state)
    }

    /// The decode half of `DbGamesSerializedQuery.execute`: gunzip the blob and read the
    /// GameState from its JSON (Java `new GameState(server).initFrom(source, json)`).
    pub fn game_state_from_blob(game_id: i64, blob: &[u8]) -> Option<GameState> {
        let json = crate::util::util_json_gzip::gunzip(blob).ok()??;
        let mut game_state = GameState::new(game_id);
        game_state.init_from(&json.to_string()).ok()?;
        Some(game_state)
    }

    /// Java: `queueDbPlayerMarkersUpdate(GameState)`.
    pub async fn queue_db_player_markers_update(
        db_connection_manager: &DbConnectionManager,
        game_state: &GameState,
    ) -> Result<(), DbError> {
        match game_state.get_game() {
            Some(game) => Self::queue_db_player_markers_update_for_game(db_connection_manager, game).await,
            None => Ok(()),
        }
    }

    /// `queueDbPlayerMarkersUpdate` on the state's game (Java reads nothing else of it), for a
    /// caller that cannot hold the GameState across an await.
    pub async fn queue_db_player_markers_update_for_game(
        db_connection_manager: &DbConnectionManager,
        game: &Game,
    ) -> Result<(), DbError> {
        if !db_connection_manager.pool_ready() {
            return Ok(());
        }
        let mut conn = db_connection_manager.open_db_connection().await?;

        let mut user_settings_query = DbUserSettingsQuery::new();
        user_settings_query.execute(&mut conn, &game.team_home.coach).await?;
        let load_auto_home = user_settings_query
            .get_setting_value("player_marking_type")
            .map(|v| v.eq_ignore_ascii_case("auto"))
            .unwrap_or(false);

        user_settings_query.execute(&mut conn, &game.team_away.coach).await?;
        let load_auto_away = user_settings_query
            .get_setting_value("player_marking_type")
            .map(|v| v.eq_ignore_ascii_case("auto"))
            .unwrap_or(false);

        db_connection_manager.close_db_connection(conn).await?;
        db_connection_manager.queue_transaction(Self::player_markers_transaction(game, load_auto_home, load_auto_away));
        Ok(())
    }

    /// The transaction `queueDbPlayerMarkersUpdate` builds (:385-398): each team's markers
    /// deleted unless its coach loads automatic markings, then the game's markers inserted.
    pub fn player_markers_transaction(game: &Game, load_auto_home: bool, load_auto_away: bool) -> crate::db::db_transaction::DbTransaction {
        let mut transaction = crate::db::db_transaction::DbTransaction::new();
        if !load_auto_home && !game.team_home.id.is_empty() {
            transaction.add(Box::new(DbPlayerMarkersDeleteParameter::new(game.team_home.id.clone())));
        }
        if !load_auto_away && !game.team_away.id.is_empty() {
            transaction.add(Box::new(DbPlayerMarkersDeleteParameter::new(game.team_away.id.clone())));
        }
        let mut insert_list = DbPlayerMarkersInsertParameterList::new();
        insert_list.init_from_game(Some(game), load_auto_home, load_auto_away);
        transaction.add_list(&insert_list);
        transaction
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::player::Player;

    /// R9.1: a registered Java Team JSON (Team.initFrom) is served by its id, ahead of the XML
    /// team cache, which knows no such team.
    #[test]
    fn a_registered_json_team_is_served_by_id() {
        let json = serde_json::json!({"teamId": "bcJsonTeam1", "teamName": "Json Team", "coach": "bcCoach",
            "race": "Human", "reRolls": 3, "apothecaries": 1, "playerArray": []});
        assert_eq!(register_json_team(json).unwrap(), "bcJsonTeam1");
        let team = GameCache::get_team_by_id("bcJsonTeam1", &TeamCache::new(), &RosterCache::new()).unwrap();
        assert_eq!((team.name.as_str(), team.coach.as_str(), team.rerolls), ("Json Team", "bcCoach", 3));
        assert!(register_json_team(serde_json::json!({"teamName": "no id"})).is_err());
    }

    /// Java StepInitStartGame :93 + GameCache.removeMappingForGameId: a started game can no
    /// longer be found by its name (a join by that name then creates a new game); the Rust-only
    /// bot game keeps its name for spectators.
    #[test]
    fn a_started_game_loses_its_name_but_the_bot_game_keeps_it() {
        let mut gc = GameCache::new();
        let game = gc.create_game_state();
        gc.map_game_name_to_id("Game".into(), game);
        let bot = gc.create_game_state();
        gc.map_game_name_to_id("BotGame".into(), bot);
        gc.set_bot_game_id(bot);
        gc.remove_mapping_after_start(game);
        gc.remove_mapping_after_start(bot);
        assert!(gc.get_game_state_by_name("Game").is_none());
        assert!(gc.get_game_state_by_id(game).is_some(), "the game itself stays cached");
        assert_eq!(gc.get_game_state_by_name("BotGame").map(|gs| gs.get_id()), Some(bot));
    }

    /// DbGamesSerializedUpdate :62-66: Java's TRACE text (StringTool.formatThousands, Math.round).
    #[test]
    fn the_serialized_update_trace_line_reads_as_java_s() {
        assert_eq!(GameCache::serialized_update_line(12_345, 1_234_567),
            "updating compressed serialized game of 12,345 bytes (1% of original 1,234,567 bytes)");
        assert_eq!(GameCache::serialized_update_line(150, 1000),
            "updating compressed serialized game of 150 bytes (15% of original 1,000 bytes)");
    }

    /// BACKLOG §P: every team the standalone server offers (Java's `ffb-server/teams` + `rosters`)
    /// loads against a BB2025 game -- as `joinWithTeam` re-reads them -- and the game state the
    /// clients receive serializes (`Game.toJsonValue`), for both sides.
    #[test]
    fn every_standalone_team_serializes_in_a_bb2025_game() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../ffb-java/ffb/ffb-server");
        if !base.join("teams").is_dir() {
            return;
        }
        let mut teams = TeamCache::new();
        teams.init(&base.join("teams")).unwrap();
        let mut rosters = RosterCache::new();
        rosters.init(&base.join("rosters")).unwrap();
        let mut probe = Game::new(Team::default(), Team::default(), Rules::Bb2025);
        ffb_engine::util::util_server_start_game::UtilServerStartGame::add_default_game_options(&mut probe);
        let ids: Vec<String> = std::fs::read_dir(base.join("teams")).unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| std::fs::read_to_string(e.path()).ok())
            .filter_map(|xml| xml.split("<team id=\"").nth(1).and_then(|r| r.split('"').next()).map(str::to_string))
            .collect();
        let mut failures = Vec::new();
        for id in &ids {
            let team = match GameCache::get_team_by_id_for_game(id, Some(&probe), &teams, &rosters) {
                Ok(t) => t,
                // A team without its roster file fails in Java's RosterCache too.
                Err(e) if e.to_string().starts_with("No roster found") => continue,
                Err(e) => {
                    failures.push(format!("{id}: load {e}"));
                    continue;
                }
            };
            let mut game = probe.clone();
            GameCache::add_team_to_game(&mut game, team.clone(), true);
            GameCache::add_team_to_game(&mut game, team, false);
            if let Err(e) = game.to_json_value() {
                failures.push(format!("{id}: {e}"));
            }
        }
        assert!(ids.len() > 50, "only {} teams found", ids.len());
        assert!(failures.is_empty(), "{} of {} teams fail:\n{}", failures.len(), ids.len(), failures.join("\n"));
    }

    #[test]
    fn create_and_lookup() {
        let mut cache = GameCache::new();
        let id = cache.create_game_state();
        assert!(id > 0);
        assert!(cache.get_game_state_by_id(id).is_some());
    }

    #[test]
    fn name_mapping() {
        let mut cache = GameCache::new();
        let id = cache.create_game_state();
        cache.map_game_name_to_id("TestGame".to_string(), id);
        assert!(cache.get_game_state_by_name("TestGame").is_some());
        assert!(cache.get_game_state_by_name("Missing").is_none());
    }

    #[test]
    fn unknown_id_returns_none() {
        let cache = GameCache::new();
        assert!(cache.get_game_state_by_id(999).is_none());
    }

    /// DiceRoller.rollDice(int):44,54: a game's dice come from the server's Fortuna; the
    /// started engine draws its pregame dice from it (Fortuna's byte count moves, the seeded
    /// stream's call count is the source's).
    #[test]
    fn a_started_game_rolls_on_the_servers_fortuna() {
        use ffb_engine::util::rng::fortuna::Fortuna;
        use std::sync::{Arc, Mutex};
        let fortuna = Arc::new(Mutex::new(Fortuna::seeded([1u8; 32])));
        let mut cache = GameCache::new();
        assert!(cache.die_source().is_none());
        cache.set_fortuna(Arc::clone(&fortuna));
        let mut source = cache.die_source().expect("source");
        let mut twin = Fortuna::seeded([1u8; 32]);
        assert_eq!(source.get_die_roll(6), twin.get_die_roll(6));
        assert!(fortuna.lock().unwrap().get_number_of_bytes() > 0);
    }

    fn team(id: &str, coach: &str, player_ids: &[&str]) -> Team {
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
            players: player_ids.iter().map(|id| Player { id: id.to_string(), ..Default::default() }).collect(),
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn game_with_teams(home_ids: &[&str], away_ids: &[&str]) -> Game {
        Game::new(team("home", "Kalimar", home_ids), team("away", "BattleLore", away_ids), Rules::Bb2025)
    }

    #[test]
    fn add_team_to_game_sets_reserve_state_and_boxes_players() {
        let mut game = game_with_teams(&[], &[]);
        let new_home = team("newhome", "Kalimar", &["h1", "h2"]);

        GameCache::add_team_to_game(&mut game, new_home, true);

        assert_eq!(game.team_home.id, "newhome");
        assert_eq!(game.field_model.player_state("h1").unwrap(), PlayerState::new(PS_RESERVE));
        assert_eq!(game.field_model.player_state("h2").unwrap(), PlayerState::new(PS_RESERVE));
        // Boxed players get a field coordinate assigned by UtilBox.
        assert!(game.field_model.player_coordinate("h1").is_some());
    }

    #[test]
    fn add_team_to_game_removes_old_team_players_from_field() {
        let mut game = game_with_teams(&["old1"], &[]);
        game.field_model.set_player_state("old1", PlayerState::new(PS_RESERVE));
        game.field_model.set_player_coordinate("old1", ffb_model::types::FieldCoordinate::new(1, 1));

        let new_home = team("newhome", "Kalimar", &["h1"]);
        GameCache::add_team_to_game(&mut game, new_home, true);

        assert!(game.field_model.player_state("old1").is_none());
        assert!(game.field_model.player_coordinate("old1").is_none());
    }

    #[test]
    fn add_team_to_game_sets_missing_and_mng_reason_for_recovering_injury() {
        let mut game = game_with_teams(&[], &[]);
        let mut new_away = team("newaway", "BattleLore", &["a1"]);
        new_away.players[0].recovering_injury = Some(ffb_model::enums::SeriousInjuryKind::BrokenArmPa);

        GameCache::add_team_to_game(&mut game, new_away, false);

        assert_eq!(game.field_model.player_state("a1").unwrap().base(), PS_MISSING);
        let result = game.game_result.away.player_result("a1").unwrap();
        assert_eq!(result.send_to_box_reason, Some(SendToBoxReason::Mng));
    }

    #[test]
    fn add_team_to_game_copies_current_spps_into_player_result() {
        let mut game = game_with_teams(&[], &[]);
        let mut new_home = team("newhome", "Kalimar", &["h1"]);
        new_home.players[0].current_spps = 12;

        GameCache::add_team_to_game(&mut game, new_home, true);

        let result = game.game_result.home.player_result("h1").unwrap();
        assert_eq!(result.current_spps, 12);
    }

    #[test]
    fn remove_game_reports_should_delete_for_test_game() {
        let mut cache = GameCache::new();
        let id = cache.create_game_state();
        // A cached GameState with no started Game (driver == None) is treated as
        // never-started, matching Java's null-Game-implies-never-started intent.
        assert_eq!(cache.remove_game(id), Some(true));
        assert!(cache.get_game_state_by_id(id).is_none());
    }

    #[test]
    fn remove_game_missing_id_returns_none() {
        let mut cache = GameCache::new();
        assert_eq!(cache.remove_game(999), None);
    }

    #[tokio::test]
    async fn close_game_removes_from_cache_and_reports_should_delete() {
        let mut cache = GameCache::new();
        let id = cache.create_game_state();
        let communication = ServerCommunication::new(
            std::sync::Arc::new(std::sync::Mutex::new(GameCache::new())),
            std::sync::Arc::new(std::sync::Mutex::new(SessionManager::new())),
            std::sync::Arc::new(std::sync::Mutex::new(DbConnectionManager::new())),
        );

        let result = cache.close_game(id, &communication);
        assert_eq!(result, Some(true));
        assert!(cache.get_game_state_by_id(id).is_none());
    }

    #[tokio::test]
    async fn close_game_with_invalid_id_is_a_noop() {
        let mut cache = GameCache::new();
        let communication = ServerCommunication::new(
            std::sync::Arc::new(std::sync::Mutex::new(GameCache::new())),
            std::sync::Arc::new(std::sync::Mutex::new(SessionManager::new())),
            std::sync::Arc::new(std::sync::Mutex::new(DbConnectionManager::new())),
        );
        assert_eq!(cache.close_game(0, &communication), None);
        assert_eq!(cache.close_game(42, &communication), None);
    }

    /// Java FantasyFootballServer.isInTestMode (:457-460): `server.test` provided and
    /// `Boolean.parseBoolean` (case ignored); getProperty is null for a missing key.
    #[test]
    fn the_server_properties_answer_get_property_and_test_mode() {
        let mut cache = GameCache::new();
        assert!(!cache.is_in_test_mode());
        let mut props = HashMap::new();
        props.insert("server.test".to_string(), "TRUE".to_string());
        props.insert("client.x".to_string(), "1".to_string());
        cache.set_properties(std::sync::Arc::new(props));
        assert!(cache.is_in_test_mode());
        assert_eq!(cache.property("client.x"), Some("1"));
        assert_eq!(cache.property("missing"), None);
    }

    /// Java DbGamesInfoUpdateParameter:51: the status column holds the status's type string
    /// ("B" for BACKUPED, Java GameStatus), which DbAdminListByStatusQuery:63 asks for.
    #[test]
    fn the_games_info_status_is_the_type_string() {
        let mut game = game_with_teams(&[], &[]);
        game.status = ffb_model::enums::GameStatus::Backuped;
        assert_eq!(GameCache::games_info_update_parameter(&game).status, "B");
    }

    /// Java GameCache.createGameState(START_TEST_GAME) (:214-238) without a database here: the
    /// game is cached, STARTING, testing set; with one, its id would be the insert's key.
    #[tokio::test]
    async fn create_game_state_persisted_without_a_database_uses_the_counter() {
        let gc = std::sync::Mutex::new(GameCache::new());
        let db = DbConnectionManager::new();
        let id = GameCache::create_game_state_persisted(&gc, &db, true).await;
        let cache = gc.lock().unwrap();
        let game = cache.get_game_state_by_id(id).unwrap().get_game().unwrap();
        assert!(game.testing);
        assert_eq!(game.status, ffb_model::enums::GameStatus::Starting);
    }

    #[tokio::test]
    async fn queue_db_update_without_pool_is_a_noop() {
        let db = DbConnectionManager::new();
        let game = game_with_teams(&[], &[]);
        assert!(GameCache::queue_db_update(&db, &game, true, None).await.is_ok());
    }

    /// Java `DbGamesSerializedUpdateParameter.gzip()` (UtilJson.gzip of toJsonValue) and
    /// `DbGamesSerializedQuery.execute` (gunzip + GameState.initFrom): a started game's blob
    /// reads back to the same game state (R5.4f).
    #[test]
    fn a_game_state_blob_reads_back_to_the_same_game_state() {
        let mut gs = GameState::new(7);
        gs.start_game(game_with_teams(&["h1"], &[]).team_home, game_with_teams(&[], &["a1"]).team_away,
            ffb_model::enums::Rules::Bb2025, 5);
        let json = gs.to_json_value().expect("started");
        let blob = crate::util::util_json_gzip::gzip(Some(&json)).unwrap();
        let loaded = GameCache::game_state_from_blob(7, &blob).expect("reads back");
        assert_eq!(loaded.to_json_value().unwrap(), json);
        assert!(GameCache::game_state_from_blob(7, &[]).is_none());
    }

    #[tokio::test]
    async fn queue_db_delete_without_pool_is_a_noop() {
        let db = DbConnectionManager::new();
        assert!(GameCache::queue_db_delete(&db, 42, true).await.is_ok());
    }

    #[tokio::test]
    async fn queue_db_delete_zero_id_is_a_noop() {
        let db = DbConnectionManager::new();
        assert!(GameCache::queue_db_delete(&db, 0, true).await.is_ok());
    }

    #[tokio::test]
    async fn query_from_db_without_pool_returns_none() {
        let db = DbConnectionManager::new();
        assert!(GameCache::query_from_db(&db, 42).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn queue_db_player_markers_update_without_started_game_is_a_noop() {
        let db = DbConnectionManager::new();
        let game_state = GameState::new(1);
        assert!(GameCache::queue_db_player_markers_update(&db, &game_state).await.is_ok());
    }

    /// GameCache.createGameState (:214-240): the first blob is the blank pre-join game
    /// (`gameState.toJsonValue()` before any team joined); read back (DbGamesSerializedQuery +
    /// initFrom) it is that game again, still waiting for its teams.
    #[test]
    fn a_pre_start_blob_reads_back_as_the_waiting_game() {
        let mut gs = GameState::new(9);
        GameCache::init_started_game(Some(&mut gs), true);
        gs.get_game_mut().unwrap().id = 9;
        let json = gs.to_json_value().expect("a pending game serializes");
        assert_eq!(json["stepStack"]["steps"].as_array().map(Vec::len), Some(0));
        let blob = crate::util::util_json_gzip::gzip(Some(&json)).unwrap();
        let loaded = GameCache::game_state_from_blob(9, &blob).expect("reads back");
        assert!(!loaded.is_started(), "the loaded game waits for its teams");
        let game = loaded.get_game().unwrap();
        assert_eq!(game.id, 9);
        assert!(game.testing);
        assert_eq!(game.status, ffb_model::enums::GameStatus::Starting);
    }

    /// DbGamesSerializedInsert.fillDbStatement (:61-66): Java's TRACE text for the insert.
    #[test]
    fn the_serialized_insert_trace_line_reads_as_java_s() {
        assert_eq!(GameCache::serialized_line("inserting", 12_345, 1_234_567),
            "inserting compressed serialized game of 12,345 bytes (1% of original 1,234,567 bytes)");
        let db = DbConnectionManager::new();
        assert_eq!(GameCache::serialized_insert_transaction(&db, 5, None).size(), 1);
    }

    /// GameCache.queueDbDelete (:326-330): the games-info delete only when asked, the
    /// serialized-game delete always -- one transaction.
    #[test]
    fn the_delete_transaction_holds_games_info_only_when_asked() {
        assert_eq!(GameCache::db_delete_transaction(42, true).size(), 2);
        assert_eq!(GameCache::db_delete_transaction(42, false).size(), 1);
    }

    /// GameCache.queueDbPlayerMarkersUpdate (:385-398): a team's markers are deleted unless its
    /// coach loads automatic markings; the inserts come from the game's markers (none here).
    #[test]
    fn the_player_markers_transaction_deletes_for_manual_coaches_only() {
        let game = game_with_teams(&["h1"], &["a1"]);
        assert_eq!(GameCache::player_markers_transaction(&game, false, false).size(), 2);
        assert_eq!(GameCache::player_markers_transaction(&game, true, false).size(), 1);
        assert_eq!(GameCache::player_markers_transaction(&game, true, true).size(), 0);
    }

    /// `getServer().getDbUpdater().add(transaction)`: queued on the server's updater, in order;
    /// without a database nothing is queued.
    #[test]
    fn transactions_go_to_the_server_s_updater() {
        let mut db = DbConnectionManager::new();
        assert!(!db.queue_transaction(GameCache::db_delete_transaction(1, true)));
        let updater = std::sync::Arc::new(crate::db_updater::DbUpdater::new());
        db.db_updater = Some(updater.clone());
        assert!(db.queue_transaction(GameCache::db_delete_transaction(1, true)));
        assert!(db.queue_transaction(GameCache::db_delete_transaction(2, false)));
        assert_eq!(updater.queue_size(), 2);
    }
}
