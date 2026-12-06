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
            Action::StartGame { home } => {
                if *home {
                    self.started_home = true;
                } else {
                    self.started_away = true;
                }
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
    /// Java: `executeStep()` — proceeds to `leave_step()` only once
    /// `game.getStarted() != null`, i.e. once both coaches have sent
    /// `CLIENT_START_GAME` (`fStartedHome && fStartedAway`). Otherwise the step
    /// keeps waiting (`Continue`).
    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        if self.started_home && self.started_away {
            self.leave_step(game)
        } else {
            StepOutcome::cont()
        }
    }

    /// Java: `leaveStep()` — sets the game active and advances to the next step.
    /// Java sets `game.setStarted(new Date())` once both coaches have started
    /// (`fStartedHome && fStartedAway && game.getStarted() == null`), which is the
    /// same condition that reaches this point.
    fn leave_step(&self, game: &mut Game) -> StepOutcome {
        if game.started.is_none() {
            let millis = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            // Java writes the Date as `yyyy-MM-dd'T'HH:mm:ss.SSS` (UtilJson).
            game.started = Some(ffb_model::util::java_json::format_date_millis(millis as i64));
        }
        game.status = GameStatus::Active;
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

    #[test]
    fn start_after_both_coaches_already_ready_sets_game_active_and_returns_next_step() {
        let mut step = StepInitStartGame::new();
        step.started_home = true;
        step.started_away = true;
        let mut game = make_game();
        let mut rng = make_rng();
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(game.status, GameStatus::Active);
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
