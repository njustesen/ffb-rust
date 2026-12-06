use ffb_model::enums::InducementPhase;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::sequences::inducement_sequence;

/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.kickoff.StepKickoff`.
///
/// Waits for `CLIENT_KICKOFF` (via `Action::Kickoff`) carrying the ball
/// placement coordinate. Once received, publishes
/// `StepParameter::KickoffStartCoordinate` and pushes inducement sequences
/// for the BEFORE_KICKOFF_SCATTER phase for both teams.
///
/// Sets stepParameter `KICKOFF_START_COORDINATE` for all steps on the stack.
///
/// BB2016 / BB2020.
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

    /// Java `mixed/kickoff/StepKickoff.toJsonValue` (:96-100): KICKOFF_START_COORDINATE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("kickoffStartCoordinate".into(), crate::step::step_json::coordinate(self.kickoff_start_coordinate));
    }

    /// Java `mixed/kickoff/StepKickoff.initFrom` (:103-108): KICKOFF_START_COORDINATE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.kickoff_start_coordinate = j.coordinate("kickoffStartCoordinate");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::KickBall { coord } = action {
            // Java: CLIENT_KICKOFF → store coordinate (transform if away-kicking for field symmetry)
            self.kickoff_start_coordinate = Some(if game.home_playing {
                *coord
            } else {
                coord.transform()
            });
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

impl StepKickoff {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if let Some(coord) = self.kickoff_start_coordinate {
            // Java: UtilServerDialog.hideDialog(getGameState())
            crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
            let home = game.home_playing;
            // Java: push Inducement BEFORE_KICKOFF_SCATTER for both teams (home first, then away)
            return StepOutcome::next()
                .publish(StepParameter::KickoffStartCoordinate(coord))
                .push_seq(inducement_sequence(InducementPhase::BeforeKickoffScatter, home))
                .push_seq(inducement_sequence(InducementPhase::BeforeKickoffScatter, !home));
        }
        // No coordinate yet — wait for CLIENT_KICKOFF. (The mixed class does not set
        // TurnMode.KICKOFF here; only the bb2025 class has that else-branch.) The agents need an
        // explicit ask.
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::KickBall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::model::game::Game;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java `initFrom` (:103-108) is the inverse of `toJsonValue` (:96-100).
    #[test]
    fn json_round_trip() {
        let mut step = StepKickoff::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(17, 3));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        let mut back = StepKickoff::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2020, &mut again);
        assert_eq!(obj, again);
        assert_eq!(back.kickoff_start_coordinate, Some(FieldCoordinate::new(17, 3)));
    }

    /// Java StepFactory: BB2016 and BB2020 games build `mixed.kickoff.StepKickoff`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016_and_bb2020() {
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let step = crate::step::driver::make_step_for(StepId::Kickoff, rules);
            assert!(step.type_name().contains("::mixed::kickoff::step_kickoff::"), "{rules:?}");
        }
    }

    /// Java mixed.StepKickoff has no `else { game.setTurnMode(TurnMode.KICKOFF) }` (bb2025 does):
    /// waiting for the kick leaves the turn mode alone.
    #[test]
    fn start_waits_without_coordinate_and_leaves_the_turn_mode() {
        let mut step = StepKickoff::new();
        let mut game = make_game();
        game.set_turn_mode(ffb_model::enums::TurnMode::Setup);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::KickBall)));
        assert_eq!(game.turn_mode, ffb_model::enums::TurnMode::Setup);
    }

    /// Java mixed.StepKickoff does not call updatePlayerStateDependentProperties (bb2025 does):
    /// a Leader on the pitch is not announced at the kick-off.
    #[test]
    fn the_kick_does_not_announce_a_leader() {
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut step = StepKickoff::new();
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "l".into(), name: "l".into(), nr: 1,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Leader, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("l", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("l", PlayerState::new(PS_STANDING));
        let rerolls = game.turn_data_home.rerolls;
        step.handle_command(&Action::KickBall { coord: FieldCoordinate::new(20, 7) }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.rerolls, rerolls);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::LEADER));
    }

    #[test]
    fn kickoff_action_stores_coordinate_home_playing() {
        let mut step = StepKickoff::new();
        let mut game = make_game();
        game.home_playing = true;
        let coord = FieldCoordinate::new(7, 5);
        let out = step.handle_command(&Action::KickBall { coord }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.kickoff_start_coordinate, Some(coord));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickoffStartCoordinate(_))));
    }

    #[test]
    fn kickoff_action_transforms_coordinate_away_playing() {
        let mut step = StepKickoff::new();
        let mut game = make_game();
        game.home_playing = false;
        let coord = FieldCoordinate::new(7, 5);
        step.handle_command(&Action::KickBall { coord }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.kickoff_start_coordinate, Some(coord.transform()));
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepKickoff::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    #[test]
    fn kickoff_pushes_inducement_sequences_for_both_teams() {
        let mut step = StepKickoff::new();
        let mut game = make_game();
        game.home_playing = true;
        let coord = FieldCoordinate::new(7, 5);
        let out = step.handle_command(&Action::KickBall { coord }, &mut game, &mut GameRng::new(0));
        // Two inducement sequences pushed (one per team)
        assert_eq!(out.pushes.len(), 2);
    }
}
