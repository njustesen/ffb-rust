/// 1:1 translation of `com.fumbbl.ffb.server.step.game.start.StepInitStartGame`.
///
/// Java: gates the start-game sequence on both coaches signalling ready
/// (`game.getStarted() != null`, set only once both `fStartedHome` and `fStartedAway`
/// are true) and (in FUMBBL server mode) a FUMBBL game-state record being created. In
/// standalone mode, once both coaches are ready, the step transitions once both teams
/// are present (which is always true in our engine).
///
/// Rust: only standalone mode is supported. `start()` → `execute_step()` checks whether
/// both `started_home` and `started_away` are already true (mirrors `game.getStarted()
/// != null`); if not, the step returns `Continue` and waits for `Action::StartGame`
/// commands from both coaches via `handle_command()`. Once both have signalled,
/// `leave_step()` sets `GameStatus::Active` and returns `NextStep`.
use ffb_model::enums::GameStatus;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepCommandStatus, StepId, StepOutcome};

pub struct StepInitStartGame {
    /// Java: `fFumbblGameCreated` — true once the FUMBBL API acknowledged the game.
    /// Unused in standalone mode; retained for serialization parity.
    fumbbl_game_created: bool,
    /// Java: `fStartedHome` — true once the home coach sent `CLIENT_START_GAME`.
    started_home: bool,
    /// Java: `fStartedAway` — true once the away coach sent `CLIENT_START_GAME`.
    started_away: bool,
}

impl StepInitStartGame {
    pub fn new() -> Self {
        Self {
            fumbbl_game_created: false,
            started_home: false,
            started_away: false,
        }
    }
}

impl Default for StepInitStartGame {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitStartGame {
    fn id(&self) -> StepId { StepId::InitStartGame }

    /// Java `toJsonValue` (StepInitStartGame.java:141-145): FUMBBL_GAME_CREATED only
    /// (`fStartedHome` / `fStartedAway` are not saved).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("fumbblGameCreated".into(), self.fumbbl_game_created.into());
    }

    /// Java `initFrom` (StepInitStartGame.java:148-153): FUMBBL_GAME_CREATED.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.fumbbl_game_created = j.bool("fumbblGameCreated");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let command_status = match action {
            // Java :65-77: the coach's flag; with both set and no start date yet,
            // `game.setStarted(new Date())`.
            Action::StartGame { home } => {
                if *home {
                    self.started_home = true;
                } else {
                    self.started_away = true;
                }
                if self.started_home && self.started_away && game.started.is_none() {
                    let millis = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    // Java writes the Date as `yyyy-MM-dd'T'HH:mm:ss.SSS` (UtilJson).
                    game.started = Some(ffb_model::util::java_json::format_date_millis(millis as i64));
                }
                StepCommandStatus::ExecuteStep
            }
            // Java :60-63.
            Action::FumbblGameCreated => {
                self.fumbbl_game_created = true;
                StepCommandStatus::ExecuteStep
            }
            _ => StepCommandStatus::UnhandledCommand,
        };
        if command_status == StepCommandStatus::ExecuteStep {
            self.execute_step(game)
        } else {
            StepOutcome::cont()
        }
    }
}

impl StepInitStartGame {
    /// Java: `executeStep()` (:88-104) — leaves once `game.getStarted() != null` (set by the
    /// second coach's CLIENT_START_GAME, or already set on a game loaded after its start);
    /// otherwise the step keeps waiting (`Continue`). In FUMBBL mode (:94-99) it first asks for
    /// FumbblRequestCreateGamestate (`fumbbl_create_pending`, which the server takes) and leaves
    /// once INTERNAL_SERVER_FUMBBL_GAME_CREATED arrives. :93 `removeMappingForGameId` is asked of
    /// the server (`remove_name_mapping_pending`, which it takes) on every pass once started.
    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        if game.started.is_none() {
            return StepOutcome::cont();
        }
        game.remove_name_mapping_pending = true;
        if game.fumbbl_mode && !self.fumbbl_game_created {
            game.fumbbl_create_pending = true;
            return StepOutcome::cont();
        }
        self.leave_step(game)
    }

    /// Java: `leaveStep()` (:106-138) — sets the game active and advances to the next step.
    fn leave_step(&self, game: &mut Game) -> StepOutcome {
        game.status = GameStatus::Active;
        // Java :113-131, "log start game": the WARN lines naming the teams and the changed options.
        use crate::i_server_log_level::IServerLogLevel;
        let entry = format!("START GAME {} vs. {}", game.team_home.name, game.team_away.name);
        game.debug_log(IServerLogLevel::WARN, &entry);
        let option_values = game.options.changed_options().into_iter()
            .map(|(id, value)| format!("{id}={value}"))
            .collect::<Vec<_>>()
            .join(",");
        if option_values.is_empty() {
            game.debug_log(IServerLogLevel::WARN, "Default Options");
        } else {
            game.debug_log(IServerLogLevel::WARN, &format!("Options {option_values}"));
        }
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn make_rng() -> GameRng {
        GameRng::new(42)
    }

    /// R5.5b5d. Java StepInitStartGame.leaveStep (:113-131) writes "START GAME <home> vs. <away>"
    /// and then "Options a=b,..." of the changed options (or "Default Options") at WARN.
    #[test]
    fn leaving_writes_the_start_game_lines_at_warn() {
        use crate::i_server_log_level::IServerLogLevel;
        let mut game = make_game();
        game.team_home.name = "Reavers".into();
        game.team_away.name = "Lions".into();
        game.options.set("overtime", "true");
        game.debug_lines = Some(Vec::new());
        StepInitStartGame::new().leave_step(&mut game);
        let lines = game.debug_lines.clone().unwrap();
        assert_eq!(lines[0], (IServerLogLevel::WARN, "START GAME Reavers vs. Lions".to_string()));
        assert!(lines[1].1.starts_with("Options ") && lines[1].1.contains("overtime=true"), "{lines:?}");

        let mut game = make_game();
        game.options = ffb_model::model::game_options::GameOptions::new();
        game.debug_lines = Some(Vec::new());
        StepInitStartGame::new().leave_step(&mut game);
        assert_eq!(game.debug_lines.unwrap()[1], (IServerLogLevel::WARN, "Default Options".to_string()));
    }

    #[test]
    fn start_without_both_coaches_ready_returns_continue_and_leaves_game_starting() {
        // Java: executeStep() only calls leaveStep() once `game.getStarted() != null`,
        // which requires BOTH fStartedHome and fStartedAway to be true. On the initial
        // start() call neither coach has signalled yet, so the step must wait.
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        let mut rng = make_rng();
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::Continue);
        assert_eq!(game.status, GameStatus::Starting);
    }

    /// Java executeStep (:92) reads `game.getStarted()`, not the two coach flags: a game that
    /// already has its start date (loaded after the start with this step on the stack) leaves
    /// at once, and the flags alone without a date do not.
    #[test]
    fn start_leaves_for_a_game_with_a_start_date_and_not_on_the_flags_alone() {
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        game.started = Some("2026-12-07T23:00:00.000".into());
        let outcome = step.start(&mut game, &mut make_rng());
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(game.status, GameStatus::Active);

        let mut step = StepInitStartGame::new();
        step.started_home = true;
        step.started_away = true;
        let mut game = make_game();
        let outcome = step.start(&mut game, &mut make_rng());
        assert_eq!(outcome.action, StepAction::Continue);
        assert_eq!(game.status, GameStatus::Starting);
    }

    /// Java executeStep :94-99 + handleCommand :60-63: in FUMBBL mode a started game asks for
    /// FumbblRequestCreateGamestate and waits; INTERNAL_SERVER_FUMBBL_GAME_CREATED lets it leave.
    #[test]
    fn a_fumbbl_mode_start_waits_for_the_created_gamestate() {
        let mut game = make_game();
        let mut rng = make_rng();
        game.fumbbl_mode = true;
        game.started = Some("2026-12-08T22:00:00.000".into());
        let mut step = StepInitStartGame::new();
        assert_eq!(step.start(&mut game, &mut rng).action, StepAction::Continue);
        assert!(game.fumbbl_create_pending);
        game.fumbbl_create_pending = false;
        let outcome = step.handle_command(&Action::FumbblGameCreated, &mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(!game.fumbbl_create_pending);
        assert_eq!(game.status, GameStatus::Active);
    }

    /// Java executeStep :92-93: once the game has a start date the server is asked to drop the
    /// game's name mapping (both modes); before it, nothing is asked.
    #[test]
    fn a_started_game_asks_to_drop_its_name_mapping() {
        let mut game = make_game();
        let mut rng = make_rng();
        let mut step = StepInitStartGame::new();
        step.start(&mut game, &mut rng);
        assert!(!game.remove_name_mapping_pending, "not started yet");
        game.started = Some("2026-12-08T22:00:00.000".into());
        step.start(&mut game, &mut rng);
        assert!(game.remove_name_mapping_pending);
    }

    #[test]
    fn start_initial_status_is_starting() {
        let game = make_game();
        assert_eq!(game.status, GameStatus::Starting);
    }

    #[test]
    fn handle_command_start_game_home_sets_started_home() {
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        let mut rng = make_rng();
        step.handle_command(&Action::StartGame { home: true }, &mut game, &mut rng);
        assert!(step.started_home);
        assert!(!step.started_away);
    }

    #[test]
    fn handle_command_start_game_away_sets_started_away() {
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        let mut rng = make_rng();
        step.handle_command(&Action::StartGame { home: false }, &mut game, &mut rng);
        assert!(!step.started_home);
        assert!(step.started_away);
    }

    #[test]
    fn handle_command_start_game_from_only_one_coach_does_not_activate_game() {
        // Java: game.setStarted() (and thus leaveStep()) only fires once BOTH
        // fStartedHome and fStartedAway are true. A single coach's ready command
        // must leave the game waiting.
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        let mut rng = make_rng();
        let outcome = step.handle_command(&Action::StartGame { home: true }, &mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::Continue);
        assert_eq!(game.status, GameStatus::Starting);
    }

    #[test]
    fn handle_command_start_game_from_both_coaches_activates_game() {
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        let mut rng = make_rng();
        step.handle_command(&Action::StartGame { home: true }, &mut game, &mut rng);
        let outcome = step.handle_command(&Action::StartGame { home: false }, &mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(game.status, GameStatus::Active);
    }

    #[test]
    fn handle_command_unknown_action_returns_continue() {
        let mut step = StepInitStartGame::new();
        let mut game = make_game();
        let mut rng = make_rng();
        let outcome = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::Continue);
    }

    #[test]
    fn json_round_trip_writes_and_reads_fumbbl_game_created() {
        // Java StepInitStartGame.toJsonValue :143 writes FUMBBL_GAME_CREATED.
        let mut step = StepInitStartGame::new();
        step.fumbbl_game_created = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj.len(), 1);
        assert_eq!(obj["fumbblGameCreated"], serde_json::Value::from(true));
        // Java initFrom :151 reads it back.
        let mut back = StepInitStartGame::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.fumbbl_game_created);
    }
}
