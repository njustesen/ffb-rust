use ffb_model::enums::{InducementPhase, TurnMode};
use ffb_model::prompts::AgentPrompt;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::common::Inducement;
use crate::step::generator::common::inducement::InducementParams;
use crate::util::util_server_game::UtilServerGame;

/// Accepts the kicker's placement choice; publishes `KickoffStartCoordinate`
/// and pushes two `BeforeKickoffScatter` Inducement sequences (home + away).
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.kickoff.StepKickoff`.
pub struct StepKickoff {
    /// Java: fKickoffStartCoordinate
    pub kickoff_start_coordinate: Option<FieldCoordinate>,
}

impl StepKickoff {
    pub fn new() -> Self {
        Self { kickoff_start_coordinate: None }
    }
}

impl Default for StepKickoff {
    fn default() -> Self { Self::new() }
}

impl Step for StepKickoff {
    fn id(&self) -> StepId { StepId::Kickoff }

    /// Java `toJsonValue` (:95-99): KICKOFF_START_COORDINATE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("kickoffStartCoordinate".into(), crate::step::step_json::coordinate(self.kickoff_start_coordinate));
    }

    /// Java `initFrom` (:102-107): KICKOFF_START_COORDINATE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.kickoff_start_coordinate = j.coordinate("kickoffStartCoordinate");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java CLIENT_KICKOFF: store ball coordinate (possibly transformed for away team).
        if let Action::KickBall { coord } = action {
            let normalized = if game.home_playing {
                *coord
            } else {
                coord.transform()
            };
            self.kickoff_start_coordinate = Some(normalized);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

impl StepKickoff {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match self.kickoff_start_coordinate {
            Some(coord) => {
                // Java: UtilServerDialog.hideDialog(getGameState()) (bb2025 and mixed StepKickoff alike)
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                // Java bb2025.StepKickoff:78 `UtilServerGame.updatePlayerStateDependentProperties(this)`.
                // (BB2016/BB2020 build mixed.kickoff.StepKickoff, which has no such call: there a
                // Leader on the pitch is first announced at the end of the kicking turn.)
                UtilServerGame::update_player_state_dependent_properties(game);
                // Java: pushSequence(InducementPhase.BEFORE_KICKOFF_SCATTER, home_playing)
                // Java: pushSequence(InducementPhase.BEFORE_KICKOFF_SCATTER, !home_playing)
                let seq_home = Inducement::build_sequence(&InducementParams {
                    inducement_phase: InducementPhase::BeforeKickoffScatter,
                    home_team: game.home_playing,
                    check_forgo: false,
                });
                let seq_away = Inducement::build_sequence(&InducementParams {
                    inducement_phase: InducementPhase::BeforeKickoffScatter,
                    home_team: !game.home_playing,
                    check_forgo: false,
                });
                StepOutcome::next()
                    .publish(StepParameter::KickoffStartCoordinate(coord))
                    .push_seq(seq_home)
                    .push_seq(seq_away)
            }
            None => {
                // Waiting for CLIENT_KICKOFF command: set TurnMode to Kickoff so the
                // client knows it should offer a placement UI.
                game.set_turn_mode(TurnMode::Kickoff);
                StepOutcome::cont().with_prompt(AgentPrompt::KickBall)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java `initFrom` (:102-107) is the inverse of `toJsonValue` (:95-99).
    #[test]
    fn json_round_trip() {
        let mut step = StepKickoff::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(18, 7));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepKickoff::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert_eq!(back.kickoff_start_coordinate, Some(FieldCoordinate::new(18, 7)));
    }

    #[test]
    fn start_without_coordinate_returns_cont() {
        let mut game = make_game();
        let mut step = StepKickoff::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn start_without_coordinate_sets_kickoff_turn_mode() {
        let mut game = make_game();
        let mut step = StepKickoff::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }

    #[test]
    fn kick_ball_action_home_team_stores_coordinate_as_is() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoff::new();
        let coord = FieldCoordinate::new(13, 7);
        let action = Action::KickBall { coord };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.kickoff_start_coordinate, Some(coord));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickoffStartCoordinate(c) if *c == coord)));
    }

    #[test]
    fn kick_ball_action_away_team_transforms_coordinate() {
        let mut game = make_game();
        game.home_playing = false;
        let mut step = StepKickoff::new();
        let coord = FieldCoordinate::new(13, 7);
        let action = Action::KickBall { coord };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        let expected = coord.transform();
        assert_eq!(step.kickoff_start_coordinate, Some(expected));
    }

    #[test]
    fn kickoff_with_coordinate_set_returns_next_step() {
        let mut game = make_game();
        let mut step = StepKickoff::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java StepKickoff.executeStep calls UtilServerGame.updatePlayerStateDependentProperties(this)
    /// before publishing KICKOFF_START_COORDINATE. This recomputes single_use_rerolls (among other
    /// things), so a stale sentinel value must be overwritten with the recomputed value (0 for a
    /// team with no matching skills), proving the call happens.
    #[test]
    fn kickoff_with_coordinate_updates_player_state_dependent_properties() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.single_use_rerolls = 99;
        game.turn_data_away.single_use_rerolls = 99;
        let mut step = StepKickoff::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.single_use_rerolls, 0);
        assert_eq!(game.turn_data_away.single_use_rerolls, 0);
    }

    #[test]
    fn kickoff_with_coordinate_pushes_two_inducement_sequences() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoff::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 2, "should push two Inducement sequences");
        assert_eq!(out.pushes[0][0].step_id, StepId::InitInducement);
        assert_eq!(out.pushes[1][0].step_id, StepId::InitInducement);
    }
}
