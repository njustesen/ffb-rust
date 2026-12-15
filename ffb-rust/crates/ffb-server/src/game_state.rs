/// Server-side game state wrapper.
///
/// Analogous to com.fumbbl.ffb.server.GameState but adapted for the Rust
/// engine API.  In Java, GameState owns the StepStack and drives step
/// execution.  In Rust, that role is played by `DriverGameState` (the engine
/// crate's game loop).  This struct wraps it and adds server-specific state:
/// the game log, command counter, and outgoing model-change list.
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::enums::{GameStatus, Rules};
use ffb_model::events::GameEvent;
use ffb_engine::step::driver::DriverGameState;
use ffb_engine::action::Action;
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::game_log::GameLog;

/// Java: the `Game` that `GameCache.createGameState` builds -- `setHomePlaying(true)`,
/// `setTurnMode(START_GAME)`, `setDialogParameter(new DialogStartGameParameter())` (the
/// client answers that dialog with CLIENT_START_GAME), `setWeather(NICE)`.
/// §U1.3: the revision the server's games behave as, from `FFB_SERVER_REVISION` (a tag
/// `ServerRevision::at` knows). Unset or unknown: the 3.2.0 base, the revision of the in-repo jar
/// the server is compared with (bot games, BC tapes, gui_check), the same rule as ffb-parity's
/// `server_revision_from_env`. `Game::new`'s default (the newest) would play upstream behaviour
/// against a 3.2.0 oracle (BC cert25 s1206237: Dwarfen Wisdom steps in the kick-off).
pub fn server_revision_from_env() -> ffb_model::model::server_revision::ServerRevision {
    use ffb_model::model::server_revision::ServerRevision;
    std::env::var("FFB_SERVER_REVISION").ok()
        .and_then(|t| ServerRevision::at(&t).ok())
        .unwrap_or_else(ServerRevision::base)
}

fn new_server_game() -> Game {
    let mut game = Game::new(Team::default(), Team::default(), Rules::Bb2025);
    game.server_revision = server_revision_from_env();
    game.home_playing = true;
    game.set_turn_mode(ffb_model::enums::TurnMode::StartGame);
    game.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::StartGame(
        Default::default(),
    ));
    game.weather = ffb_model::enums::Weather::Nice;
    game
}

/// Server-side wrapper around `DriverGameState`.
pub struct GameState {
    /// Java: `fGame` — the live game model (accessed via driver)
    pub driver: Option<DriverGameState>,
    /// Java: GameState id (derived from Game.id)
    game_id: i64,
    /// Java: `fCommandNrGenerator`
    command_nr: i64,
    /// Java: `fGameLog` — the replayable server command log for this game.
    pub game_log: GameLog,
    /// Java: `fGame` before the game starts -- `new GameState(server)` always holds a blank
    /// `Game` that `GameCache.addTeamToGame` fills at join. Moved into the engine driver by
    /// `start_joined_game`; `get_game` reads the driver's game from then on.
    pending_game: Game,
    /// The game as the clients last received it (a `serverGameState` or the end state of the last
    /// `serverModelSync`). BACKLOG §P P3: the next sync is `diff(synced, game)`.
    pub synced: Option<Game>,
    /// How many of the engine's reports (`Game::report_list`, append-only) the clients have
    /// received in a `serverModelSync` `reportList`.
    pub reports_sent: usize,
    /// Java: `fSpectatorCooldownTime` (transient) -- per coach, when their last emote sound
    /// played (`getSpectatorCooldownTime` reads 0 for a coach not in the map).
    pub spectator_cooldown_time: std::collections::HashMap<String, i64>,
    /// StepEndGame's server tail (DB update, replay backup) ran for this game: Java runs it in
    /// the step once, when `game.getFinished()` was still null (:50-65).
    pub end_game_handled: bool,
    /// Java `getServer().getDebugLog()`: the server's DebugLog, set when the game enters the
    /// GameCache (`GameCache::add_game`), so the send sites, which hold the game, can log the
    /// commands they send (`DebugLog.logServerCommand`, R5.5b5).
    pub debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
    /// Java's GameState DiceRoller test rolls (`/roll`) queued before the engine starts; they
    /// go into the engine's dice at the start.
    pub pre_engine_test_rolls: Vec<(String, Vec<i32>)>,
    /// Java: the game's teams that are still `TeamSkeleton`s (FumbblRequestLoadTeam), by team id,
    /// with their XML; ServerCommandHandlerFumbblGameChecked inflates them with the game's rules.
    pub team_skeleton_xml: std::collections::HashMap<String, String>,
    /// How many of the game's `server_sounds` this command's syncs have sent already.
    pub server_sounds_sent: usize,
    /// FINISH_BACKLOG R6.1a: the tape this game is recorded on (`FFB_TAPE_DIR`).
    pub tape: Option<crate::tape::TapeRecorder>,
    /// U5.1: when `Some`, the events of every `handle_action` are kept here (the command path
    /// otherwise drops them) for a tape replay's event stream (`tape::Streams`).
    pub kept_events: Option<Vec<GameEvent>>,
}

impl GameState {
    /// Java: `new GameState(server)` — creates an empty slot awaiting teams.
    pub fn new(game_id: i64) -> Self {
        Self {
            driver: None,
            game_id,
            command_nr: 0,
            game_log: GameLog::new(),
            pending_game: new_server_game(),
            synced: None,
            reports_sent: 0,
            spectator_cooldown_time: std::collections::HashMap::new(),
            end_game_handled: false,
            debug_log: None,
            pre_engine_test_rolls: Vec::new(),
            team_skeleton_xml: std::collections::HashMap::new(),
            server_sounds_sent: 0,
            tape: None,
            kept_events: None,
        }
    }

    /// Java: `UtilServerStartGame.startGame` for a fresh game whose teams joined through
    /// `GameCache.addTeamToGame`: hands the joined `Game` to the engine, which pushes the
    /// edition's `StartGame` sequence and runs to the first prompt.
    pub fn start_joined_game(&mut self, seed: u64) {
        self.start_joined_game_with_source(seed, None);
    }

    /// As `start_joined_game`, the dice from `source` (the server's Fortuna) when given.
    pub fn start_joined_game_with_source(
        &mut self,
        seed: u64,
        source: Option<Box<dyn ffb_model::util::rng::DieSource>>,
    ) {
        let mut game = std::mem::replace(
            &mut self.pending_game,
            new_server_game(),
        );
        game.id = self.game_id as u64;
        let test_rolls = std::mem::take(&mut self.pre_engine_test_rolls);
        self.driver = Some(DriverGameState::start_joined_game_with_test_rolls(game, seed, source, &test_rolls));
    }

    /// Java: `getId()`
    pub fn get_id(&self) -> i64 { self.game_id }

    /// Java: `getStatus()`. The status lives on the game (`Game::status`), which the engine's
    /// StepInitStartGame / StepEndGame set as Java's set this GameState's `fStatus`; Java's
    /// GameCache sets it at creation (:225-228), so it is never null.
    pub fn get_status(&self) -> Option<GameStatus> { self.get_game().map(|g| g.status) }

    /// Java: `setStatus(GameStatus)`.
    pub fn set_status(&mut self, status: GameStatus) {
        if let Some(game) = self.get_game_mut() {
            game.status = status;
        }
    }

    /// Java: `getGame()`
    pub fn get_game(&self) -> Option<&Game> {
        Some(match &self.driver {
            Some(d) => &d.game,
            None => &self.pending_game,
        })
    }

    /// Java: `getGame()` — mutable
    pub fn get_game_mut(&mut self) -> Option<&mut Game> {
        Some(match &mut self.driver {
            Some(d) => &mut d.game,
            None => &mut self.pending_game,
        })
    }

    /// Whether both teams have joined and the engine is initialized.
    pub fn is_started(&self) -> bool { self.driver.is_some() }

    /// Initialize the engine once both teams are present.
    ///
    /// Java equivalent: `GameCache.addTeamToGame()` + `UtilServerStartGame.startGame()`
    pub fn start_game(&mut self, home: Team, away: Team, rules: Rules, seed: u64) {
        let driver = DriverGameState::new(home, away, rules, seed);
        self.driver = Some(driver);
    }

    /// The engine's dice from `source` (the server's Fortuna) from now on; nothing without a
    /// started engine or a source.
    pub fn set_die_source(&mut self, source: Option<Box<dyn ffb_model::util::rng::DieSource>>) {
        if let (Some(driver), Some(source)) = (self.driver.as_mut(), source) {
            driver.rng.set_source(source);
        }
    }

    /// Java: `generateCommandNr()`
    pub fn generate_command_nr(&mut self) -> i64 {
        self.command_nr += 1;
        self.command_nr
    }

    /// Apply an action to the engine and return the resulting events.
    ///
    /// Java: `gameState.handleCommand(receivedCommand)` → step dispatch
    pub fn handle_action(&mut self, side: TeamSide, action: Action) -> Result<Vec<GameEvent>, String> {
        match &mut self.driver {
            Some(driver) if !driver.has_waiting_step() => Err("no step waits for a command".to_string()),
            Some(driver) => {
                // `server_game_sync::sync_game` sends one sync per step that reported, as Java does.
                driver.begin_report_snapshots();
                // Java's "Current Step is .." DEBUG lines, written by `sync_game` (R5.5b5d).
                // (WARN is enough: StepInitStartGame writes its start lines at WARN.)
                if self.debug_log.as_ref().is_some_and(|l| l.is_logging(ffb_engine::i_server_log_level::IServerLogLevel::WARN)) {
                    driver.begin_step_log();
                }
                // Java `UtilServerSteps.checkCommandIsFromHomePlayer`: the sender, for this one
                // command (`Game::command_from_home`).
                driver.game.command_from_home = Some(matches!(side, TeamSide::Home));
                let events = driver.apply(side, action);
                driver.game.command_from_home = None;
                let events = events?;
                if let Some(kept) = self.kept_events.as_mut() {
                    kept.extend(events.iter().cloned());
                }
                Ok(events)
            }
            None => Err("game not started".to_string()),
        }
    }

    /// Drain events accumulated since the last call.
    ///
    /// Java: events are sent immediately inside step execution; here we
    /// accumulate them and drain after each command.
    pub fn take_events(&mut self) -> Vec<GameEvent> {
        match &mut self.driver {
            Some(driver) => driver.take_events(),
            None => Vec::new(),
        }
    }

    /// Whether the game is finished.
    pub fn is_finished(&self) -> bool {
        self.driver.as_ref().map(|d| d.is_finished()).unwrap_or(false)
    }

    /// The current side that should act (home or away).
    pub fn active_side(&self) -> Option<TeamSide> {
        self.driver.as_ref().map(|d| d.active_side())
    }

    /// Java: `gameState.getStepStack().clear()`.
    pub fn clear_step_stack(&mut self) {
        if let Some(driver) = &mut self.driver {
            driver.clear_step_stack();
        }
    }

    /// Java: `((EndGame) factory.forName("EndGame")).pushSequence(new EndGame.SequenceParams(gameState, adminMode))`.
    pub fn push_end_game_sequence(&mut self, admin_mode: bool) {
        if let Some(driver) = &mut self.driver {
            driver.push_end_game_sequence(admin_mode);
        }
    }

    /// Java: `gameState.startNextStep()`.
    pub fn start_next_step(&mut self) {
        if let Some(driver) = &mut self.driver {
            driver.run_until_prompt();
        }
    }

    /// Java: `GameState.toJsonValue()` (:469-513) = `toJsonValue(includeLog = true, 0)`: the
    /// engine's game state in Java's JSON (game, step stack, current step, pass / blitz / prayer
    /// state, active effects), this GameState's `fStatus` and its game log (R5.4f). Before the
    /// engine started it is Java's for the blank pre-join game: that game, an empty step stack,
    /// no current step (what `createGameState` serializes, :238-240).
    pub fn to_json_value(&self) -> Option<serde_json::Value> {
        let mut json = match self.driver.as_ref() {
            Some(driver) => driver.to_json_value(),
            None => DriverGameState::from_game(self.pending_game.clone(), 0).to_json_value(),
        };
        json["gameLog"] = self.game_log.to_json_value();
        Some(json)
    }

    /// A state serialized before the engine started (`to_json_value` of a pending game): no
    /// step on the stack, no current step, and the game not yet past STARTING / SCHEDULED.
    fn is_pre_start_json(value: &serde_json::Value) -> bool {
        let no_steps = value["stepStack"]["steps"].as_array().is_none_or(|s| s.is_empty());
        let no_current = value.get("currentStep").is_none_or(|c| c.is_null());
        let status = value["gameStatus"].as_str().and_then(GameStatus::from_name);
        no_steps && no_current && matches!(status, None | Some(GameStatus::Starting) | Some(GameStatus::Scheduled))
    }

    /// Java: `GameState.toJsonValue(includeLog, logLimit)` (:473-489): without the log when
    /// `include_log` is false, with only the last `log_limit` logged commands when it is > 0.
    pub fn to_json_value_with(&self, include_log: bool, log_limit: i32) -> Option<serde_json::Value> {
        let mut json = self.to_json_value()?;
        if !include_log {
            if let Some(o) = json.as_object_mut() { o.remove("gameLog"); }
        } else if log_limit > 0 {
            if let Some(array) = json["gameLog"]["commandArray"].as_array_mut() {
                let start = array.len().saturating_sub(log_limit as usize);
                array.drain(..start);
            }
        }
        Some(json)
    }

    /// Java: `GameState.initFrom(IFactorySource emptySource, JsonValue jsonValue)` (:515-578) --
    /// the DB load (`DbGamesSerializedQuery`) and the backup load (`ServerRequestLoadReplay`):
    /// the game, its step stack and current step, the pass / blitz / prayer state and active
    /// effects (`DriverGameState::from_json`), `fStatus`, and the game log (R5.4f). The command
    /// counter starts again (Java's generator is the GameState's own, fresh).
    pub fn init_from(&mut self, json: &str) -> Result<(), String> {
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if let Some(e) = Self::sd003_unreadable(&value) {
            return Err(e);
        }
        // `gameStatus` is read onto the game by the driver (read_state_json).
        let mut driver = DriverGameState::from_json(&value, 0)?;
        // §U1.7: the revision is the server's, not part of the JSON (a Java server's games play
        // as its jar). `Game`'s default is the newest; a game resumed on a 3.2.0 server would
        // otherwise play and write head behaviour to its 3.2.0 clients (gui_check resume).
        driver.game.server_revision = server_revision_from_env();
        self.game_log = GameLog::new();
        if let Some(log) = value.get("gameLog") {
            self.game_log.init_from(Some(driver.game.rules), log);
        }
        if Self::is_pre_start_json(&value) {
            // The blank pre-join game (`createGameState`'s blob): it waits for its teams.
            self.pending_game = driver.game;
            self.driver = None;
        } else {
            self.driver = Some(driver);
        }
        self.command_nr = 0;
        // A game loaded after its end has had StepEndGame already.
        self.end_game_handled = self.is_finished();
        Ok(())
    }

    /// JAVA_DEFECTS SD-003, ported: Java cannot read back an `InjuryTypeServer`. A non-null
    /// `injuryType` reaches `InjuryTypeServerFactory.forName` (:58-63), whose `serverType`
    /// (:70-74) takes `clazz.getTypeParameters()[0]` of classes that declare none and throws
    /// ArrayIndexOutOfBoundsException, so `GameState.initFrom` fails. The readers: every
    /// `StepFallDown.initFrom` (bb2016 :119, bb2020 / bb2025 :111, unconditional) and
    /// `SteadyFootingContext.initFrom` (:106-107, when defined) under `StepSteadyFooting`
    /// (:310). A null value never reaches the factory (`JsonEnumWithNameOption` :31-33). The
    /// harness's resume check (`DriverGameState::reload_from_json`) does not come here, as the
    /// Java follower strips the key (`ReplayFollow.stripInjuryTypeServer`).
    pub fn sd003_unreadable(value: &serde_json::Value) -> Option<String> {
        let steps = value.pointer("/stepStack/steps").and_then(|s| s.as_array()).into_iter().flatten()
            .chain(value.get("currentStep"));
        for step in steps {
            let injury_type = match step.get("stepId").and_then(|s| s.as_str()) {
                Some("fallDown") => step.get("injuryType"),
                Some("steadyFooting") => step.pointer("/steadyFootingContext/injuryType"),
                _ => None,
            };
            if let Some(name) = injury_type.and_then(|v| v.as_str()) {
                return Some(format!("SD-003: InjuryTypeServer '{name}' cannot be read back \
                    (ArrayIndexOutOfBoundsException: Index 0 out of bounds for length 0)"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §U1.3: without FFB_SERVER_REVISION a server game behaves as the 3.2.0 base (the in-repo
    /// jar's revision), not as `Game::new`'s newest default (BC cert25 s1206237).
    #[test]
    fn a_new_server_game_is_the_base_revision_without_the_variable() {
        if std::env::var_os("FFB_SERVER_REVISION").is_some() {
            return;
        }
        let gs = GameState::new(1);
        assert_eq!(gs.pending_game.server_revision, ffb_model::model::server_revision::ServerRevision::base());
    }

    /// Java GameState has one `fStatus`: ServerCommandHandlerSocketClosed:85 sets PAUSED and
    /// UtilServerStartGame:153 reads it back to resume, so set_status is what the game shows.
    #[test]
    fn set_status_is_the_games_status() {
        let mut gs = GameState::new(1);
        gs.set_status(GameStatus::Scheduled);
        assert_eq!(gs.get_game().unwrap().status, GameStatus::Scheduled);
        gs.start_game(empty_team("h"), empty_team("a"), Rules::Bb2025, 3);
        gs.set_status(GameStatus::Paused);
        assert_eq!(gs.get_game().unwrap().status, GameStatus::Paused);
        assert_eq!(gs.get_status(), Some(GameStatus::Paused));
        assert_eq!(gs.to_json_value().unwrap()["gameStatus"], "paused");
    }

    #[test]
    fn generate_command_nr_increments() {
        let mut gs = GameState::new(1);
        assert_eq!(gs.generate_command_nr(), 1);
        assert_eq!(gs.generate_command_nr(), 2);
    }

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "coach".into(),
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

    fn started_game_state() -> GameState {
        let mut gs = GameState::new(1);
        gs.start_game(empty_team("home"), empty_team("away"), Rules::Bb2025, 42);
        gs
    }

    #[test]
    fn clear_step_stack_and_push_end_game_sequence_drives_game_to_finished() {
        let mut gs = started_game_state();
        assert!(!gs.is_finished());
        gs.clear_step_stack();
        gs.push_end_game_sequence(true);
        gs.start_next_step();
        assert!(gs.is_finished());
    }

    #[test]
    fn bridge_methods_are_no_ops_before_game_started() {
        let mut gs = GameState::new(1);
        gs.clear_step_stack();
        gs.push_end_game_sequence(true);
        gs.start_next_step();
        assert!(!gs.is_started());
    }

    /// Java `GameState.toJsonValue` (:469-513) / `initFrom` (:515-578): a started game saved
    /// and loaded keeps its game, step stack and JSON.
    #[test]
    fn init_from_round_trips_a_serialized_game() {
        let started = started_game_state();
        let json = started.to_json_value().unwrap();

        let mut restored = GameState::new(1);
        restored.init_from(&json.to_string()).unwrap();

        assert!(restored.is_started());
        assert_eq!(restored.get_game().unwrap().team_home.id, started.get_game().unwrap().team_home.id);
        assert_eq!(restored.to_json_value().unwrap(), json);
    }

    /// §U1.7: a game loaded from the DB (resume) plays as the server's revision, the 3.2.0 base
    /// without FFB_SERVER_REVISION, not `Game`'s default (the newest). Java GameState.initFrom
    /// (:515-578) has no revision: its server is one jar.
    #[test]
    fn init_from_plays_as_the_server_s_revision() {
        use ffb_model::model::server_revision::ServerRevision;
        let started = started_game_state();
        let json = started.to_json_value().unwrap().to_string();
        let mut restored = GameState::new(1);
        restored.init_from(&json).unwrap();
        assert_eq!(restored.get_game().unwrap().server_revision, server_revision_from_env());
        if std::env::var("FFB_SERVER_REVISION").is_err() {
            assert_eq!(restored.get_game().unwrap().server_revision, ServerRevision::base());
        }
    }

    #[test]
    fn init_from_resets_command_nr_and_game_log() {
        let mut gs = started_game_state();
        gs.generate_command_nr();
        gs.generate_command_nr();
        let json = gs.to_json_value().unwrap().to_string();

        gs.init_from(&json).unwrap();

        assert_eq!(gs.generate_command_nr(), 1);
    }

    /// SD-003 (InjuryTypeServerFactory :70-74 via StepFallDown.initFrom :111 and
    /// SteadyFootingContext.initFrom :106-107): a saved injury type cannot be read back; a null one,
    /// and the common `injuryType` of an injury context elsewhere, can.
    #[test]
    fn a_saved_server_injury_type_cannot_be_read_back_sd003() {
        use serde_json::json;
        let fall = json!({"stepStack": {"steps": [{"stepId": "fallDown", "injuryType": "dropGFI"}]}});
        assert!(GameState::sd003_unreadable(&fall).is_some());
        let steady = json!({"currentStep": {"stepId": "steadyFooting",
            "steadyFootingContext": {"injuryType": "block"}}});
        assert!(GameState::sd003_unreadable(&steady).is_some());
        let null_type = json!({"stepStack": {"steps": [{"stepId": "fallDown", "injuryType": null}]}});
        assert!(GameState::sd003_unreadable(&null_type).is_none());
        let elsewhere = json!({"currentStep": {"stepId": "apothecary",
            "injuryResult": {"injuryContext": {"injuryType": "block"}}}});
        assert!(GameState::sd003_unreadable(&elsewhere).is_none());
        let mut gs = GameState::new(1);
        assert!(gs.init_from(&fall.to_string()).unwrap_err().starts_with("SD-003"));
    }

    #[test]
    fn init_from_invalid_json_returns_err() {
        let mut gs = GameState::new(1);
        assert!(gs.init_from("not json").is_err());
        assert!(!gs.is_started());
    }
}
