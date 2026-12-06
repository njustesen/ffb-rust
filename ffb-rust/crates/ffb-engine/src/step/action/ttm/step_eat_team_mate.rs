/// 1:1 translation of com.fumbbl.ffb.server.step.action.ttm.StepEatTeamMate (COMMON).
///
/// Step in TTM sequence to eat a team-mate (Always Hungry failure).
///
/// Expected preceding params: THROWN_PLAYER_COORDINATE, THROWN_PLAYER_ID.
/// Publishes: INJURY_RESULT, THROWN_PLAYER_COORDINATE(null), and if ball was at that coord:
///   END_TURN(true), CATCH_SCATTER_THROW_IN_MODE(ScatterBall).
/// Always returns NEXT_STEP.
///
/// Injury: real InjuryTypeEatPlayer via UtilServerInjury.handleInjury (armorBroken=true, injury=RIP, no dice).
use ffb_model::enums::ApothecaryMode;
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::injuryType::injury_type_eat_player::InjuryTypeEatPlayer;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter};
use crate::step::util_server_injury::handle_injury;

pub struct StepEatTeamMate {
    /// Java: fThrownPlayerCoordinate — set by preceding step parameter.
    pub thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: fThrownPlayerId — set by preceding step parameter.
    pub thrown_player_id: Option<String>,
}

impl StepEatTeamMate {
    pub fn new() -> Self {
        Self {
            thrown_player_coordinate: None,
            thrown_player_id: None,
        }
    }
}

impl Default for StepEatTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepEatTeamMate {
    fn id(&self) -> StepId { StepId::EatTeamMate }

    /// Java `toJsonValue` (:108-113): THROWN_PLAYER_COORDINATE, THROWN_PLAYER_ID.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("thrownPlayerCoordinate".into(), crate::step::step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
    }

    /// Java `initFrom` (:116-122): THROWN_PLAYER_COORDINATE, THROWN_PLAYER_ID.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepEatTeamMate {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let thrown_player_exists = self.thrown_player_id.as_deref()
            .and_then(|id| game.player(id))
            .is_some();

        let mut out = StepOutcome::next();

        if thrown_player_exists {
            if let Some(coord) = self.thrown_player_coordinate {
                // Java: if (coord.equals(game.getFieldModel().getBallCoordinate()))
                if game.field_model.ball_coordinate == Some(coord) {
                    game.field_model.ball_moving = true;
                    out = out
                        .publish(StepParameter::EndTurn(true))
                        .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall));
                }

                // Java: UtilServerInjury.handleInjury(this, new InjuryTypeEatPlayer(), null, thrownPlayer, ...)
                let thrown_player_id = self.thrown_player_id.as_deref().unwrap_or_default();
                let mut injury_type = InjuryTypeEatPlayer::new();
                let injury = handle_injury(
                    game, rng, &mut injury_type,
                    None, thrown_player_id,
                    coord, None, None,
                    ApothecaryMode::ThrownPlayer,
                );

                out = out
                    .publish(StepParameter::InjuryResult(Box::new(injury)))
                    // Java: publishParameter(THROWN_PLAYER_COORDINATE, null) — avoid reset in end step
                    .publish(StepParameter::ThrownPlayerCoordinate(None));
                // Java StepEatTeamMate:100: setSound(NOMNOM).
                game.step_sound = Some(ffb_model::model::SoundId::NOMNOM);
            }
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{CatchScatterThrowInMode, StepAction, StepParameter};
    use ffb_model::enums::{PlayerGender, PlayerType, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::types::FieldCoordinate;

    fn make_player(id: &str) -> Player {
        Player {
            id: id.to_string(), name: id.to_string(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
}

    fn make_game_with_player(id: &str) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(make_player(id));
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game
    }

    #[test]
    fn no_thrown_player_does_nothing_returns_next() {
        let mut home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        // thrown_player_id not set → game.player() returns None → no publish
        let out = StepEatTeamMate::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.is_empty());
    }

    #[test]
    fn valid_player_publishes_injury_and_clears_coord() {
        let mut game = make_game_with_player("eaten");
        game.field_model.set_player_coordinate("eaten", FieldCoordinate::new(5, 5));
        let mut step = StepEatTeamMate::new();
        step.thrown_player_id = Some("eaten".into());
        step.thrown_player_coordinate = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep);

        let has_injury = out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(ir) if ir.rip && ir.injury_context.armor_broken));
        assert!(has_injury, "should publish InjuryResult with rip=true and armor_broken=true");

        // Real InjuryTypeEatPlayer dispatch (via handle_injury) populates defender_id/coordinate,
        // unlike the old hand-inlined version which built a bare InjuryContext with only
        // armor_broken/injury set — proves the real struct is now genuinely reached.
        let has_context = out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(ir)
            if ir.injury_context.defender_id.as_deref() == Some("eaten")
            && ir.injury_context.defender_coordinate == Some(FieldCoordinate::new(5, 5))));
        assert!(has_context, "InjuryResult should carry defender_id/coordinate from the real InjuryTypeEatPlayer dispatch");

        let has_null_coord = out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None)));
        assert!(has_null_coord, "should publish ThrownPlayerCoordinate(None) sentinel");
    }

    #[test]
    fn ball_at_thrown_coord_triggers_scatter_and_end_turn() {
        let mut game = make_game_with_player("eaten");
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("eaten", coord);
        game.field_model.ball_coordinate = Some(coord);
        let mut step = StepEatTeamMate::new();
        step.thrown_player_id = Some("eaten".into());
        step.thrown_player_coordinate = Some(coord);
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert!(game.field_model.ball_moving);
        let has_end_turn = out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true)));
        assert!(has_end_turn);
        let has_scatter = out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall)));
        assert!(has_scatter);
    }

    #[test]
    fn ball_not_at_thrown_coord_does_not_scatter() {
        let mut game = make_game_with_player("eaten");
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("eaten", coord);
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(3, 3));
        let mut step = StepEatTeamMate::new();
        step.thrown_player_id = Some("eaten".into());
        step.thrown_player_coordinate = Some(coord);
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert!(!game.field_model.ball_moving);
        let has_end_turn = out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(_)));
        assert!(!has_end_turn);
        let has_scatter = out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(_)));
        assert!(!has_scatter);
    }

    /// Java StepEatTeamMate.initFrom (:116-122) reads back what toJsonValue (:108-113) writes.
    #[test]
    fn json_round_trip_restores_the_fields() {
        let mut step = StepEatTeamMate::new();
        step.thrown_player_coordinate = Some(FieldCoordinate::new(7, 3));
        step.thrown_player_id = Some("eaten".into());
        let mut a = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut a);
        let mut back = StepEatTeamMate::new();
        back.init_json_fields(Rules::Bb2025, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut b);
        assert_eq!(a, b);
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(7, 3)));
        assert_eq!(back.thrown_player_id.as_deref(), Some("eaten"));
    }

    #[test]
    fn thrown_player_id_parameter_accepted() {
        let mut step = StepEatTeamMate::new();
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn thrown_player_coordinate_parameter_accepted() {
        let mut step = StepEatTeamMate::new();
        let coord = FieldCoordinate::new(3, 4);
        step.set_parameter(&StepParameter::ThrownPlayerCoordinate(Some(coord)));
        assert_eq!(step.thrown_player_coordinate, Some(coord));
    }
}
