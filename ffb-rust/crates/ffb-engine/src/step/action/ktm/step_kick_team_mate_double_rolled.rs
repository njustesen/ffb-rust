/// 1:1 translation of com.fumbbl.ffb.server.step.action.ktm.StepKickTeamMateDoubleRolled (COMMON).
///
/// Handles the "double rolled" KTM failure path: restores the kicked player to their
/// original position and applies a crowd injury (always KNOCKED_OUT, no armor roll).
///
/// Expected preceding params: KICKED_PLAYER_ID, KICKED_PLAYER_STATE, KICKED_PLAYER_COORDINATE.
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_KNOCKED_OUT};
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::{InjuryContext, InjuryResult};
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter};

pub struct StepKickTeamMateDoubleRolled {
    /// Java: fKickedPlayerId
    pub kicked_player_id: Option<String>,
    /// Java: fKickedPlayerState
    pub kicked_player_state: Option<PlayerState>,
    /// Java: fKickedPlayerCoordinate
    pub kicked_player_coordinate: Option<FieldCoordinate>,
}

impl StepKickTeamMateDoubleRolled {
    pub fn new() -> Self {
        Self {
            kicked_player_id: None,
            kicked_player_state: None,
            kicked_player_coordinate: None,
        }
    }
}

impl Default for StepKickTeamMateDoubleRolled {
    fn default() -> Self { Self::new() }
}

impl Step for StepKickTeamMateDoubleRolled {
    fn id(&self) -> StepId { StepId::KickTeamMateDoubleRolled }

    /// Java `StepKickTeamMateDoubleRolled.toJsonValue` (:103-109): KICKED_PLAYER_ID,
    /// KICKED_PLAYER_STATE, KICKED_PLAYER_COORDINATE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("kickedPlayerId".into(), self.kicked_player_id.as_deref().into());
        obj.insert("kickedPlayerState".into(), step_json::player_state(self.kicked_player_state));
        obj.insert("kickedPlayerCoordinate".into(), step_json::coordinate(self.kicked_player_coordinate));
    }

    /// Java `StepKickTeamMateDoubleRolled.initFrom` (:112-119), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.kicked_player_id = j.opt_str("kickedPlayerId");
        self.kicked_player_state = j.player_state("kickedPlayerState");
        self.kicked_player_coordinate = j.coordinate("kickedPlayerCoordinate");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::KickedPlayerId(v) => { self.kicked_player_id = v.clone(); true }
            StepParameter::KickedPlayerState(v) => { self.kicked_player_state = Some(*v); true }
            StepParameter::KickedPlayerCoordinate(v) => { self.kicked_player_coordinate = *v; true }
            _ => false,
        }
    }
}

impl StepKickTeamMateDoubleRolled {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut outcome = StepOutcome::next();

        // Java: if (kickedPlayer != null && coord != null && state.getId() > 0)
        if let (Some(ref kicked_id), Some(coord), Some(state)) = (
            &self.kicked_player_id,
            self.kicked_player_coordinate,
            self.kicked_player_state,
        ) {
            if state.id() > 0 {
                // Java: setPlayerCoordinate(kickedPlayer, coord); setPlayerState(defender, state)
                game.field_model.set_player_coordinate(kicked_id, coord);
                // Java: `setPlayerState(game.getDefender(), fKickedPlayerState)` -- the DEFENDER
                // (the kick sequence made the kicked player the defender), a no-op without one.
                if let Some(defender_id) = game.defender_id.clone() {
                    game.field_model.set_player_state(&defender_id, state);
                }
                game.defender_id = None;

                // Java: InjuryResult injury = UtilServerInjury.handleInjury(this,
                //   new InjuryTypeKTMCrowd(), null, kickedPlayer, fKickedPlayerCoordinate, null,
                //   null, ApothecaryMode.THROWN_PLAYER);
                // (the whole of handleInjury: the injury type's own outcome, then the context
                // evaluation every injury gets -- not a hand-built result)
                let mut injury_type =
                    crate::injury::injuryType::injury_type_ktm_crowd::InjuryTypeKTMCrowd::new();
                let injury = crate::step::util_server_injury::handle_injury(
                    game, rng, &mut injury_type, None, kicked_id, coord, None, None,
                    ApothecaryMode::ThrownPlayer);

                outcome = outcome.publish(StepParameter::InjuryResult(Box::new(injury)));

                // Java: if kicked coord == ball coord → ball_moving = true, publish END_TURN + SCATTER_BALL mode
                if game.field_model.ball_coordinate == Some(coord) {
                    game.field_model.ball_moving = true;
                    outcome = outcome
                        .publish(StepParameter::EndTurn(true))
                        .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall));
                }
            }
        }

        // Java: publish KICKED_PLAYER_COORDINATE(null) — avoids reset in end step
        outcome.publish(StepParameter::KickedPlayerCoordinate(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    /// Java StepKickTeamMateDoubleRolled.toJsonValue :103-109, initFrom :112-119.
    #[test]
    fn json_round_trip() {
        let mut step = StepKickTeamMateDoubleRolled::new();
        step.kicked_player_id = Some("k1".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_coordinate = Some(FieldCoordinate::new(7, 2));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["kickedPlayerId"], serde_json::json!("k1"));
        assert_eq!(obj["kickedPlayerState"], serde_json::json!(PS_STANDING));
        assert_eq!(obj["kickedPlayerCoordinate"], serde_json::json!([7, 2]));
        let mut back = StepKickTeamMateDoubleRolled::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.kicked_player_id.as_deref(), Some("k1"));
        assert_eq!(back.kicked_player_state, Some(PlayerState::new(PS_STANDING)));
        assert_eq!(back.kicked_player_coordinate, Some(FieldCoordinate::new(7, 2)));
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game
    }

    #[test]
    fn restores_player_position_and_publishes_injury() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("k1", FieldCoordinate::new(9, 9));
        game.defender_id = Some("k1".into());

        let mut step = StepKickTeamMateDoubleRolled::new();
        step.kicked_player_id = Some("k1".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_coordinate = Some(coord);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("k1"), Some(coord));
        assert_eq!(game.defender_id, None);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }

    #[test]
    fn ball_at_kicked_coord_triggers_scatter_and_end_turn() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("k2", coord);
        game.field_model.ball_coordinate = Some(coord);

        let mut step = StepKickTeamMateDoubleRolled::new();
        step.kicked_player_id = Some("k2".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_coordinate = Some(coord);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.ball_moving);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
    }

    #[test]
    fn invalid_state_skips_injury_but_still_publishes_coord_clear() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(3, 3);

        let mut step = StepKickTeamMateDoubleRolled::new();
        step.kicked_player_id = Some("k3".into());
        step.kicked_player_state = Some(PlayerState::new(0)); // id == 0 → skipped
        step.kicked_player_coordinate = Some(coord);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
        // KICKED_PLAYER_COORDINATE(null) sentinel is always published
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickedPlayerCoordinate(_))));
    }

    /// Java: `publishParameter(new StepParameter(KICKED_PLAYER_COORDINATE, null))` — the
    /// published value must be the `null` sentinel (Rust: `None`), not a placeholder
    /// coordinate. A concrete placeholder would look like a "valid" coordinate to
    /// StepEndKickTeamMate's reset guard (`fKickedPlayerCoordinate != null`), causing
    /// it to wrongly restore the crowd-injured player's pre-injury position/state.
    #[test]
    fn kicked_player_coordinate_none_sentinel_is_published() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(3, 3);

        let mut step = StepKickTeamMateDoubleRolled::new();
        step.kicked_player_id = Some("k4".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_coordinate = Some(coord);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            out.published.iter().any(|p| matches!(p, StepParameter::KickedPlayerCoordinate(None))),
            "expected KickedPlayerCoordinate(None) sentinel, got: {:?}",
            out.published.iter().find(|p| matches!(p, StepParameter::KickedPlayerCoordinate(_)))
        );
    }

    /// Regression test: the None sentinel published by StepKickTeamMateDoubleRolled must
    /// actually clear a downstream StepEndKickTeamMate's coordinate field (simulating the
    /// stack-broadcast `publish` mechanism), otherwise the end step's reset-position guard
    /// would incorrectly fire and overwrite the crowd-injured player's KNOCKED_OUT state.
    #[test]
    fn none_sentinel_clears_downstream_end_step_coordinate() {
        use crate::step::action::ktm::step_end_kick_team_mate::StepEndKickTeamMate;

        let mut end_step = StepEndKickTeamMate::new();
        // Simulate StepInitKickTeamMate having already set a concrete coordinate on the
        // end step earlier in the sequence.
        end_step.set_parameter(&StepParameter::KickedPlayerCoordinate(Some(FieldCoordinate::new(9, 9))));
        assert_eq!(end_step.kicked_player_coordinate, Some(FieldCoordinate::new(9, 9)));

        // StepKickTeamMateDoubleRolled now publishes the null sentinel.
        let consumed = end_step.set_parameter(&StepParameter::KickedPlayerCoordinate(None));
        assert!(consumed);
        assert_eq!(end_step.kicked_player_coordinate, None);
    }

    #[test]
    fn set_parameter_kicked_player_id_accepted() {
        let mut step = StepKickTeamMateDoubleRolled::new();
        assert!(step.set_parameter(&StepParameter::KickedPlayerId(Some("kp".into()))));
        assert_eq!(step.kicked_player_id.as_deref(), Some("kp"));
    }

    #[test]
    fn set_parameter_kicked_player_state_accepted() {
        use ffb_model::enums::PS_STANDING;
        let mut step = StepKickTeamMateDoubleRolled::new();
        let state = PlayerState::new(PS_STANDING);
        assert!(step.set_parameter(&StepParameter::KickedPlayerState(state)));
        assert_eq!(step.kicked_player_state, Some(state));
    }
}
