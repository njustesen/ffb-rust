/// 1:1 translation of com.fumbbl.ffb.server.step.action.ktm.StepEndKickTeamMate (COMMON).
///
/// Final cleanup step of the KTM sequence. Resets the kicked player to their original
/// position if the sequence was aborted before they landed. Clears pass_coordinate.
///
/// Then `cleanupStepStack(END_MOVING)` and the game's EndPlayerAction sequence (feeding allowed,
/// end player action, END_TURN); a CLIENT_ACTING_PLAYER pushes the Select sequence and repeats.
/// Java builds both through the game's SequenceGeneratorFactory: bb2016's generators for BB2016
/// (the only edition whose sequences contain this step), the bb2025 classes otherwise.
use ffb_model::enums::PlayerState;
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

pub struct StepEndKickTeamMate {
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: fKickedPlayerId (also set by THROWN_PLAYER_ID)
    pub kicked_player_id: Option<String>,
    /// Java: fKickedPlayerState (also set by THROWN_PLAYER_STATE)
    pub kicked_player_state: Option<PlayerState>,
    /// Java: fKickedPlayerHasBall (also set by THROWN_PLAYER_HAS_BALL)
    pub kicked_player_has_ball: bool,
    /// Java: fKickedPlayerCoordinate (also set by THROWN_PLAYER_COORDINATE)
    pub kicked_player_coordinate: Option<FieldCoordinate>,
}

impl StepEndKickTeamMate {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            kicked_player_id: None,
            kicked_player_state: None,
            kicked_player_has_ball: false,
            kicked_player_coordinate: None,
        }
    }
}

impl Default for StepEndKickTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndKickTeamMate {
    fn id(&self) -> StepId { StepId::EndKickTeamMate }

    /// Java `StepEndKickTeamMate.toJsonValue` (:144-153): END_TURN, END_PLAYER_ACTION,
    /// KICKED_PLAYER_ID, KICKED_PLAYER_STATE (the int), KICKED_PLAYER_HAS_BALL,
    /// KICKED_PLAYER_COORDINATE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("kickedPlayerId".into(), self.kicked_player_id.as_deref().into());
        obj.insert("kickedPlayerState".into(), step_json::player_state(self.kicked_player_state));
        obj.insert("kickedPlayerHasBall".into(), self.kicked_player_has_ball.into());
        obj.insert("kickedPlayerCoordinate".into(), step_json::coordinate(self.kicked_player_coordinate));
    }

    /// Java `StepEndKickTeamMate.initFrom` (:156-166), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.kicked_player_id = j.opt_str("kickedPlayerId");
        self.kicked_player_state = j.player_state("kickedPlayerState");
        self.kicked_player_has_ball = j.bool("kickedPlayerHasBall");
        self.kicked_player_coordinate = j.coordinate("kickedPlayerCoordinate");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java :105-110: CLIENT_ACTING_PLAYER → Select.pushSequence(false), NEXT_STEP_AND_REPEAT.
            Action::ActivatePlayer { .. } => StepOutcome::next_and_repeat().push_seq(Self::select_sequence(game)),
            _ => self.execute_step(game),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            // Java: both KICKED_PLAYER_ID and THROWN_PLAYER_ID map to kicked_player_id
            StepParameter::KickedPlayerId(v) => { self.kicked_player_id = v.clone(); true }
            StepParameter::ThrownPlayerId(v) => { self.kicked_player_id = v.clone(); true }
            // Java: both KICKED_PLAYER_STATE and THROWN_PLAYER_STATE
            StepParameter::KickedPlayerState(v) => { self.kicked_player_state = Some(*v); true }
            StepParameter::ThrownPlayerState(v) => { self.kicked_player_state = Some(*v); true }
            // Java: both KICKED_PLAYER_HAS_BALL and THROWN_PLAYER_HAS_BALL
            StepParameter::KickedPlayerHasBall(v) => { self.kicked_player_has_ball = *v; true }
            StepParameter::ThrownPlayerHasBall(v) => { self.kicked_player_has_ball = *v; true }
            // Java: both KICKED_PLAYER_COORDINATE and THROWN_PLAYER_COORDINATE
            StepParameter::KickedPlayerCoordinate(v) => { self.kicked_player_coordinate = *v; true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.kicked_player_coordinate = v.clone(); true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (END_TURN and the THROWN_/KICKED_PLAYER_*
    // pairs; END_PLAYER_ACTION is not in Java's setParameter and is not consumed).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::EndTurn(_)
            | StepParameter::KickedPlayerCoordinate(_) | StepParameter::ThrownPlayerCoordinate(_)
            | StepParameter::KickedPlayerHasBall(_) | StepParameter::ThrownPlayerHasBall(_)
            | StepParameter::KickedPlayerId(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::KickedPlayerState(_) | StepParameter::ThrownPlayerState(_))
    }
}

impl StepEndKickTeamMate {
    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: game.setPassCoordinate(null)
        game.pass_coordinate = None;
        // Java: game.getFieldModel().setRangeRuler(null)
        game.field_model.range_ruler = None;

        // Java: reset thrown/kicked player if sequence was aborted before landing
        if let (Some(ref kicked_id), Some(coord), Some(state)) = (
            &self.kicked_player_id,
            self.kicked_player_coordinate,
            self.kicked_player_state,
        ) {
            if state.id() > 0 {
                game.field_model.set_player_coordinate(kicked_id, coord);
                game.field_model.set_player_state(kicked_id, state);
                if self.kicked_player_has_ball {
                    game.field_model.ball_coordinate = Some(coord);
                }
            }
        }

        // Java :134-138: cleanupStepStack(END_MOVING), then EndPlayerAction(true, true, fEndTurn).
        StepOutcome::next()
            .with_cleanup_step_stack(crate::step::generator::sequence::labels::END_MOVING)
            .push_seq(self.end_player_action_sequence(game))
    }

    fn end_player_action_sequence(&self, game: &Game) -> Vec<crate::step::framework::SequenceStep> {
        if game.rules == ffb_model::enums::Rules::Bb2016 {
            use crate::step::generator::bb2016::end_player_action::{EndPlayerAction, EndPlayerActionParams};
            EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: true, end_player_action: true, end_turn: self.end_turn,
            })
        } else {
            use crate::step::generator::bb2025::EndPlayerAction;
            use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
            EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: true, end_player_action: true, end_turn: self.end_turn,
                check_forgo: false, rules: game.rules, revision: game.server_revision,
            })
        }
    }

    fn select_sequence(game: &Game) -> Vec<crate::step::framework::SequenceStep> {
        if game.rules == ffb_model::enums::Rules::Bb2016 {
            use crate::step::generator::bb2016::Select;
            use crate::step::generator::bb2016::select::SelectParams;
            Select::build_sequence(&SelectParams { update_persistence: false })
        } else {
            use crate::step::generator::bb2025::Select;
            use crate::step::generator::bb2025::select::SelectParams;
            Select::build_sequence(&SelectParams { update_persistence: false, is_blitz_move: false, rules: game.rules, ..Default::default() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game
    }

    #[test]
    fn clears_pass_coordinate() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(5, 5));

        let mut step = StepEndKickTeamMate::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.pass_coordinate.is_none());
    }

    #[test]
    fn restores_kicked_player_position_when_state_valid() {
        let mut game = make_game();
        let original_coord = FieldCoordinate::new(3, 4);
        game.field_model.set_player_coordinate("k1", FieldCoordinate::new(9, 9));
        game.field_model.set_player_state("k1", PlayerState::new(PS_STANDING));

        let mut step = StepEndKickTeamMate::new();
        step.kicked_player_id = Some("k1".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_coordinate = Some(original_coord);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("k1"), Some(original_coord));
    }

    #[test]
    fn restores_ball_when_player_had_ball() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(6, 6);

        let mut step = StepEndKickTeamMate::new();
        step.kicked_player_id = Some("k2".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_coordinate = Some(coord);
        step.kicked_player_has_ball = true;

        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, Some(coord));
    }

    #[test]
    fn skips_restore_when_state_zero() {
        let mut game = make_game();
        let original_coord = FieldCoordinate::new(2, 2);
        game.field_model.set_player_coordinate("k3", original_coord);

        let mut step = StepEndKickTeamMate::new();
        step.kicked_player_id = Some("k3".into());
        step.kicked_player_state = Some(PlayerState::new(0)); // id == 0 → skip
        step.kicked_player_coordinate = Some(FieldCoordinate::new(9, 9));

        step.start(&mut game, &mut GameRng::new(0));
        // Coordinate should NOT be changed
        assert_eq!(game.field_model.player_coordinate("k3"), Some(original_coord));
    }

    /// Java StepEndKickTeamMate:134-138: cleanupStepStack(END_MOVING) and the EndPlayerAction
    /// sequence; :105-110: CLIENT_ACTING_PLAYER pushes Select and repeats the command.
    #[test]
    fn ends_the_player_action_and_selects_on_a_new_activation() {
        let mut game = make_game();
        game.rules = Rules::Bb2016;
        let mut step = StepEndKickTeamMate::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.cleanup_to_label.as_deref(), Some("END_MOVING"));
        // bb2016 EndPlayerAction: INIT_FEEDING, END_FEEDING.
        assert!(out.pushes.iter().flatten().any(|s| s.step_id == StepId::InitFeeding), "{:?}", out.pushes);
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "p".into(), player_action: crate::action::PlayerActionChoice::Move, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStepAndRepeat);
        assert!(out.pushes.iter().flatten().any(|s| s.step_id == StepId::InitSelecting));
    }

    /// Java StepEndKickTeamMate.toJsonValue :144-153, initFrom :156-166.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndKickTeamMate::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.kicked_player_id = Some("k1".into());
        step.kicked_player_state = Some(PlayerState::new(PS_STANDING));
        step.kicked_player_has_ball = true;
        step.kicked_player_coordinate = Some(FieldCoordinate::new(3, 4));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["kickedPlayerId"], serde_json::json!("k1"));
        assert_eq!(obj["kickedPlayerState"], serde_json::json!(PS_STANDING));
        assert_eq!(obj["kickedPlayerHasBall"], serde_json::json!(true));
        assert_eq!(obj["kickedPlayerCoordinate"], serde_json::json!([3, 4]));
        let mut back = StepEndKickTeamMate::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert!(back.end_turn && back.end_player_action && back.kicked_player_has_ball);
        assert_eq!(back.kicked_player_id.as_deref(), Some("k1"));
        assert_eq!(back.kicked_player_state, Some(PlayerState::new(PS_STANDING)));
        assert_eq!(back.kicked_player_coordinate, Some(FieldCoordinate::new(3, 4)));
    }

    #[test]
    fn thrown_player_params_also_accepted() {
        let mut step = StepEndKickTeamMate::new();
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("tp1".into())));
        step.set_parameter(&StepParameter::ThrownPlayerState(PlayerState::new(PS_STANDING)));
        step.set_parameter(&StepParameter::ThrownPlayerHasBall(true));
        assert_eq!(step.kicked_player_id.as_deref(), Some("tp1"));
        assert!(step.kicked_player_state.is_some());
        assert!(step.kicked_player_has_ball);
    }
}
