/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepEndThrowTeamMate`.
///
/// Final step of the throw-team-mate sequence. Resets thrown player position/state
/// to their pre-throw values, clears pass coordinate and range ruler, then pushes
/// the EndPlayerAction generator sequence.
///
/// Consumes: END_TURN, THROWN_PLAYER_COORDINATE, THROWN_PLAYER_HAS_BALL,
///           THROWN_PLAYER_ID, THROWN_PLAYER_STATE.
///
/// client-only: UtilServerDialog.hideDialog (dialog layer not translated).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::enums::PlayerState;
use ffb_model::types::FieldCoordinate;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepAction, StepId, StepParameter};
use crate::step::generator::bb2016::end_player_action::{EndPlayerAction, EndPlayerActionParams};
use crate::step::generator::bb2016::Select;
use crate::step::generator::bb2016::select::SelectParams;

/// Java: `StepEndThrowTeamMate` (bb2016/ttm).
pub struct StepEndThrowTeamMate {
    /// Java: `fEndTurn`
    end_turn: bool,
    /// Java: `fEndPlayerAction`
    end_player_action: bool,
    /// Java: `fThrownPlayerCoordinate`
    thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: `fThrownPlayerHasBall`
    thrown_player_has_ball: bool,
    /// Java: `fThrownPlayerId`
    thrown_player_id: Option<String>,
    /// Java: `fThrownPlayerState`
    thrown_player_state: Option<PlayerState>,
}

impl StepEndThrowTeamMate {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            thrown_player_coordinate: None,
            thrown_player_has_ball: false,
            thrown_player_id: None,
            thrown_player_state: None,
        }
    }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        // client-only: UtilServerDialog.hideDialog
        game.pass_coordinate = None;
        game.field_model.range_ruler = None;
        game.defender_id = None;

        // Reset thrown player to pre-throw coordinate/state if all values present.
        if let (Some(id), Some(coord), Some(state)) = (
            &self.thrown_player_id,
            self.thrown_player_coordinate,
            self.thrown_player_state,
        ) {
            // Only reset when state.id > 0 (i.e. a real player state, not cleared).
            if state.0 > 0 {
                game.field_model.set_player_coordinate(id, coord);
                game.field_model.set_player_state(id, state);
                if self.thrown_player_has_ball {
                    game.field_model.ball_coordinate = Some(coord);
                }
            }
        }
        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: self.end_turn,
        });
        StepOutcome::next().push_seq(seq)
    }
}

impl Default for StepEndThrowTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndThrowTeamMate {
    fn id(&self) -> StepId { StepId::EndThrowTeamMate }

    /// Java `bb2016.ttm.StepEndThrowTeamMate.toJsonValue` (:142-151): END_TURN,
    /// END_PLAYER_ACTION, THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL,
    /// THROWN_PLAYER_COORDINATE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
    }

    /// Java `initFrom` (:154-164), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_ACTING_PLAYER → Select.pushSequence(false) + NEXT_STEP_AND_REPEAT.
            Action::ActivatePlayer { .. } => {
                let select_seq = Select::build_sequence(&SelectParams { update_persistence: false });
                return StepOutcome {
                    action: StepAction::NextStepAndRepeat,
                    goto_label: None,
                    published: vec![],
                    pushes: vec![select_seq],
                    events: vec![],
                    prompt: None,
                    clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new()
                };
            }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v)                  => { self.end_turn = *v; true }
            StepParameter::ThrownPlayerCoordinate(v)   => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerHasBall(v)      => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerId(v)           => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerState(v)        => { self.thrown_player_state = Some(*v); true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::EndTurn(_) | StepParameter::ThrownPlayerCoordinate(_)
            | StepParameter::ThrownPlayerHasBall(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::ThrownPlayerState(_))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2016 StepEndThrowTeamMate.toJsonValue :142-151, initFrom :154-164.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndThrowTeamMate::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.thrown_player_id = Some("t".into());
        step.thrown_player_state = Some(PlayerState::new(ffb_model::enums::PS_STANDING));
        step.thrown_player_has_ball = true;
        step.thrown_player_coordinate = Some(FieldCoordinate::new(6, 7));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["thrownPlayerState"], serde_json::json!(ffb_model::enums::PS_STANDING));
        assert_eq!(obj["thrownPlayerHasBall"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([6, 7]));
        let mut back = StepEndThrowTeamMate::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert!(back.end_turn && back.end_player_action && back.thrown_player_has_ball);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t"));
        assert_eq!(back.thrown_player_state, step.thrown_player_state);
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(6, 7)));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let out = StepEndThrowTeamMate::new().start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn clears_pass_coordinate() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        StepEndThrowTeamMate::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.pass_coordinate.is_none());
    }

    #[test]
    fn clears_range_ruler() {
        let mut game = make_game();
        game.field_model.range_ruler = Some(ffb_model::types::RangeRuler::new("p".into(), None, 3, true));
        StepEndThrowTeamMate::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.range_ruler.is_none());
    }

    #[test]
    fn set_parameter_end_turn() {
        let mut step = StepEndThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn start_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let out = StepEndThrowTeamMate::new().start(&mut game, &mut GameRng::new(0));
        assert!(!out.pushes.is_empty());
    }

    #[test]
    fn activate_player_pushes_select_and_next_step_and_repeat() {
        use crate::action::PlayerActionChoice;
        let mut game = make_game();
        let mut step = StepEndThrowTeamMate::new();
        let out = step.handle_command(
            &Action::ActivatePlayer { player_id: "p1".into(), player_action: PlayerActionChoice::Move, block_defender_id: None },
            &mut game,
            &mut GameRng::new(0),
        );
        // Java: Select.pushSequence(false) + NEXT_STEP_AND_REPEAT
        assert_eq!(out.action, StepAction::NextStepAndRepeat);
        assert_eq!(out.pushes.len(), 1);
    }
}
