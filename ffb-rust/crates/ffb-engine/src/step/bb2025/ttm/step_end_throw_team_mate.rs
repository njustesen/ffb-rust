use ffb_model::enums::{PlayerAction, PlayerState};
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter, SequenceStep};
use crate::step::generator::bb2025::{EndPlayerAction, Move, Select};
use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2025::move_::MoveParams;
use crate::step::generator::bb2025::select::SelectParams;
use crate::step::util_server_steps;

/// Finalises the throw-team-mate sequence. Resets thrown player state/position,
/// then routes to Move (blood lust) or EndPlayerAction.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.ttm.StepEndThrowTeamMate.
pub struct StepEndThrowTeamMate {
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: checkForgo
    pub check_forgo: bool,
    /// Java: fThrownPlayerCoordinate
    pub thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: fThrownPlayerHasBall
    pub thrown_player_has_ball: bool,
    /// Java: fThrownPlayerId
    pub thrown_player_id: Option<String>,
    /// Java: fThrownPlayerState
    pub thrown_player_state: Option<PlayerState>,
    /// Java: oldPlayerState
    pub old_player_state: Option<PlayerState>,
    /// Java: bloodlustAction (PlayerAction)
    pub bloodlust_action: Option<PlayerAction>,
}

impl StepEndThrowTeamMate {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            check_forgo: false,
            thrown_player_coordinate: None,
            thrown_player_has_ball: false,
            thrown_player_id: None,
            thrown_player_state: None,
            old_player_state: None,
            bloodlust_action: None,
        }
    }
}

impl Default for StepEndThrowTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndThrowTeamMate {
    fn id(&self) -> StepId { StepId::EndThrowTeamMate }

    /// Java bb2025 `StepEndThrowTeamMate.toJsonValue` (:176-188): END_TURN, END_PLAYER_ACTION,
    /// THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE,
    /// OLD_DEFENDER_STATE, PLAYER_ACTION (bloodlustAction name), CHECK_FORGO.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_player_state));
        obj.insert("playerAction".into(), self.bloodlust_action.map(|a| a.name()).into());
        obj.insert("checkForgo".into(), self.check_forgo.into());
    }

    /// Java bb2025 `StepEndThrowTeamMate.initFrom` (:191-204).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.old_player_state = j.player_state("oldDefenderState");
        self.bloodlust_action = j.opt_str("playerAction").and_then(|a| PlayerAction::for_name_loaded(&a));
        self.check_forgo = j.bool("checkForgo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::SelectPlayer { ..
} => {
                // Java: CLIENT_ACTING_PLAYER → push Select sequence → NEXT_STEP_AND_REPEAT (SKIP_STEP)
                let seq = Select::build_sequence(&SelectParams { update_persistence: false, is_blitz_move: false, ..Default::default() });
                return StepOutcome {
                    action: StepAction::NextStepAndRepeat,
                    goto_label: None,
                    events: vec![],
                    pushes: vec![seq],
                    published: vec![],
                    prompt: None,
                    clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new()
                };
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerState(v) => { self.thrown_player_state = Some(*v); true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::OldDefenderState(v) => { self.old_player_state = Some(*v); true }
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s every key it accepts (the full list above).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::EndTurn(_) | StepParameter::ThrownPlayerCoordinate(_)
            | StepParameter::ThrownPlayerHasBall(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::ThrownPlayerState(_) | StepParameter::EndPlayerAction(_)
            | StepParameter::OldDefenderState(_) | StepParameter::BloodLustAction(_)
            | StepParameter::CheckForgo(_))
    }
}

impl StepEndThrowTeamMate {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        game.pass_coordinate = None;
        game.field_model.range_ruler = None;
        game.defender_id = None;
        game.thrower_id = None;

        // Java: moveDueToBloodlust = actingPlayer.isSufferingBloodLust() && bloodlustAction != null
        let suffering_blood_lust = game.acting_player.suffering_blood_lust;
        let move_due_to_bloodlust = suffering_blood_lust && self.bloodlust_action.is_some();

        // Java: reset thrown player position/state
        if let (Some(ref thrown_id), Some(thrown_coord)) = (&self.thrown_player_id, self.thrown_player_coordinate) {
            // Restore state. Java: `if ((fEndPlayerAction || moveDueToBloodlust) && oldPlayerState
            // != null && oldPlayerState.getId() > 0) {..} else if (fThrownPlayerState != null &&
            // fThrownPlayerState.getId() > 0) {..}` -- the old-state test is PART of the first
            // condition, so an ending action without an old state falls through to the thrown
            // state. Rust nested it, skipping the else-branch in exactly that case.
            let old_valid = self.old_player_state.filter(|s| s.0 > 0);
            if (self.end_player_action || move_due_to_bloodlust) && old_valid.is_some() {
                game.field_model.set_player_state(thrown_id, old_valid.unwrap());
            } else if let Some(thrown_state) = self.thrown_player_state.filter(|s| s.0 > 0) {
                game.field_model.set_player_state(thrown_id, thrown_state);
            }
            game.field_model.set_player_coordinate(thrown_id, thrown_coord);
            if self.thrown_player_has_ball {
                game.field_model.ball_coordinate = Some(thrown_coord);
            }
        }

        if move_due_to_bloodlust {
            if let (Some(ref pid), Some(action)) = (&game.acting_player.player_id.clone(), self.bloodlust_action) {
                util_server_steps::change_player_action(game, pid, action, false);
            }
            let seq = Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() });
            return StepOutcome::next().push_seq(seq);
        }

        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: self.end_turn,
            check_forgo: self.check_forgo,
                    rules: game.rules, revision: game.server_revision,
        });
        StepOutcome::next().push_seq(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::Rules;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::model::player::Player;

    fn make_game() -> Game {
        { let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025); g.server_revision = ffb_model::model::server_revision::ServerRevision::base(); g }
    }

    #[test]
    fn default_start_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndThrowTeamMate::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn start_clears_pass_coordinate_and_ids() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(5, 5));
        game.defender_id = Some("d1".into());
        game.thrower_id = Some("t1".into());
        let mut step = StepEndThrowTeamMate::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.pass_coordinate.is_none());
        assert!(game.defender_id.is_none());
        assert!(game.thrower_id.is_none());
        assert!(game.field_model.range_ruler.is_none());
    }

    #[test]
    fn restores_thrown_player_to_old_state_on_end_player_action() {
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "thrown".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("thrown", FieldCoordinate::new(3, 3));
        let old_state = PlayerState(0x101); // STANDING | ACTIVE
        let thrown_state = PlayerState(0x600); // some different state

        let mut step = StepEndThrowTeamMate::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(FieldCoordinate::new(7, 7));
        step.old_player_state = Some(old_state);
        step.thrown_player_state = Some(thrown_state);
        step.end_player_action = true;
        step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(game.field_model.player_state("thrown"), Some(old_state));
        assert_eq!(game.field_model.player_coordinate("thrown"), Some(FieldCoordinate::new(7, 7)));
    }

    #[test]
    fn restores_thrown_player_to_thrown_state_when_not_ending_action() {
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "thrown".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("thrown", FieldCoordinate::new(3, 3));
        let thrown_state = PlayerState(0x600);

        let mut step = StepEndThrowTeamMate::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(FieldCoordinate::new(7, 7));
        step.thrown_player_state = Some(thrown_state);
        step.end_player_action = false;
        step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(game.field_model.player_state("thrown"), Some(thrown_state));
    }

    #[test]
    fn ball_coordinate_set_when_thrown_player_has_ball() {
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "thrown".into();
        game.team_home.players.push(p);
        game.field_model.ball_coordinate = None;

        let mut step = StepEndThrowTeamMate::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(FieldCoordinate::new(8, 6));
        step.thrown_player_has_ball = true;
        step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(game.field_model.ball_coordinate, Some(FieldCoordinate::new(8, 6)));
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_check_forgo_accepted() {
        let mut step = StepEndThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(step.check_forgo);
    }

    #[test]
    fn set_parameter_thrown_player_has_ball_accepted() {
        let mut step = StepEndThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerHasBall(true)));
        assert!(step.thrown_player_has_ball);
    }

    #[test]
    fn set_parameter_unknown_rejected() {
        let mut step = StepEndThrowTeamMate::new();
        assert!(!step.set_parameter(&StepParameter::UsingChainsaw(true)));
    }

    /// Java bb2025 StepEndThrowTeamMate.toJsonValue (:176-188) / initFrom (:191-204).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::{PS_STANDING, PS_PRONE};
        let mut step = StepEndThrowTeamMate::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.check_forgo = true;
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_has_ball = true;
        step.thrown_player_coordinate = Some(FieldCoordinate::new(9, 4));
        step.old_player_state = Some(PlayerState::new(PS_PRONE));
        step.bloodlust_action = Some(PlayerAction::Move);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([9, 4]));
        assert_eq!(obj["oldDefenderState"], PlayerState::new(PS_PRONE).0);
        assert_eq!(obj["playerAction"], PlayerAction::Move.name());
        assert_eq!(obj["checkForgo"], true);
        let mut back = StepEndThrowTeamMate::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_turn && back.end_player_action && back.check_forgo && back.thrown_player_has_ball);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(9, 4)));
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_PRONE)));
        assert_eq!(back.bloodlust_action, Some(PlayerAction::Move));
    }
}
