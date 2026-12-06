/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.move.StepResetFumblerooskie`.
///
/// Resolves the Fumblerooskie skill at the end of a player's action.  If the
/// acting player still has the ball and the Fumblerooskie was pending, the ball
/// may be committed (made not-moving) and a pickup sound/report may be emitted.
///
/// Init parameters (optional): RESET_FOR_FAILED_BLOCK, END_PLAYER_ACTION, IN_SELECT.
/// Incoming parameters: END_PLAYER_ACTION, END_TURN.
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::mixed::report_fumblerooskie::ReportFumblerooskie;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepResetFumblerooskie` (mixed/move, BB2020 + BB2025).
#[derive(Debug, Default)]
pub struct StepResetFumblerooskie {
    /// Java: `resetForFailedBlock` — init flag: step was inserted because a block failed.
    pub reset_for_failed_block: bool,
    /// Java: `endPlayerAction` — received via setParameter or init.
    pub end_player_action: bool,
    /// Java: `inSelect` — init flag: step is inside a select sequence.
    pub in_select: bool,
}

impl StepResetFumblerooskie {
    pub fn new() -> Self { Self::default() }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        let jumping = game.acting_player.jumping;

        if !jumping {
            let player_id = match game.acting_player.player_id.clone() {
                Some(id) => id,
                None => return StepOutcome::next(),
            };

            // Java: actingPlayer.isFumblerooskiePending()
            //       && fieldModel.isBallMoving()
            //       && fieldModel.getBallCoordinate().equals(fieldModel.getPlayerCoordinate(actingPlayer))
            let ball_moving = game.field_model.ball_moving;
            let ball_coord = game.field_model.ball_coordinate;
            let player_coord = game.field_model.player_coordinate(&player_id);

            // Java: actingPlayer.isFumblerooskiePending() — set by StepInitMoving/StepInitSelecting
            // on CLIENT_USE_FUMBLEROOSKIE, cleared below once the ball stops moving.
            let fumblerooskie_pending = game.acting_player.is_fumblerooskie_pending();
            let ball_on_player = ball_coord.is_some() && player_coord.is_some()
                && ball_coord == player_coord;

            if fumblerooskie_pending && ball_moving && ball_on_player {
                // Java: boolean ballCarrierStanding = fieldModel.getPlayerState(...).canBeBlocked()
                let player_state = game.field_model.player_state(&player_id);
                let ball_carrier_standing = player_state
                    .map(|s| s.can_be_blocked())
                    .unwrap_or(false);

                // Java: if (resetForFailedBlock && !ballCarrierStanding) publish DROPPED_BALL_CARRIER
                let mut outcome = StepOutcome::next();
                if self.reset_for_failed_block && !ball_carrier_standing {
                    outcome = outcome.publish(StepParameter::DroppedBallCarrier(Some(player_id.clone())));
                }

                let next_move_possible = UtilPlayer::is_next_move_possible(game, jumping);

                // Java: if (endPlayerAction || !ballCarrierStanding || !isNextMovePossible)
                //           fieldModel.setBallMoving(false)
                if self.end_player_action || !ball_carrier_standing || !next_move_possible {
                    game.field_model.ball_moving = false;
                }

                // Java: if (endPlayerAction || (ballCarrierStanding && !isNextMovePossible))
                //           setSound(PICKUP) + addReport(new ReportFumblerooskie(playerId, false))
                if self.end_player_action || (ball_carrier_standing && !next_move_possible) {
                    // Java: getResult().addReport(new ReportFumblerooskie(actingPlayer.getPlayerId(), false))
                    game.report_list.add(ReportFumblerooskie::new(Some(player_id.clone()), false));
                    game.step_sound = Some(ffb_model::model::SoundId::PICKUP);
                    outcome = outcome.with_event(GameEvent::Fumblerooskie {
                        player_id: player_id.clone(),
                        used: false,
                    });
                }

                if !game.field_model.ball_moving {
                    game.acting_player.set_fumblerooskie_pending(false);
                }
                return outcome;
            }

            // Java: if (!fieldModel.isBallMoving()) actingPlayer.setFumblerooskiePending(false)
            if !game.field_model.ball_moving {
                game.acting_player.set_fumblerooskie_pending(false);
            }
        }

        StepOutcome::next()
    }
}

impl Step for StepResetFumblerooskie {
    fn id(&self) -> StepId { StepId::ResetFumblerooskie }

    /// Java `toJsonValue` (:124-130): RESET_FOR_FAILED_BLOCK, END_PLAYER_ACTION, IN_SELECT.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("resetForFailedBlock".into(), self.reset_for_failed_block.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("inSelect".into(), self.in_select.into());
    }

    /// Java `initFrom`: RESET_FOR_FAILED_BLOCK, END_PLAYER_ACTION, IN_SELECT.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.reset_for_failed_block = j.bool("resetForFailedBlock");
        self.end_player_action = j.bool("endPlayerAction");
        self.in_select = j.bool("inSelect");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v)          => { self.end_player_action = *v; true }
            StepParameter::ResetForFailedBlock(v) => { self.reset_for_failed_block = *v; true }
            StepParameter::InSelect(v)         => { self.in_select = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_no_acting_player() {
        let mut step = StepResetFumblerooskie::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn jumping_player_returns_next() {
        let mut step = StepResetFumblerooskie::new();
        let mut game = make_game();
        game.acting_player.jumping = true;
        game.acting_player.player_id = Some("p1".into());
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_end_player_action() {
        let mut step = StepResetFumblerooskie::new();
        step.set_parameter(&StepParameter::EndPlayerAction(true));
        assert!(step.end_player_action);
    }

    #[test]
    fn set_parameter_end_turn_maps_to_end_player_action() {
        let mut step = StepResetFumblerooskie::new();
        step.set_parameter(&StepParameter::EndTurn(true));
        assert!(step.end_player_action);
    }

    #[test]
    fn fumblerooskie_report_added_when_end_player_action_and_ball_on_player() {
        let mut step = StepResetFumblerooskie::new();
        step.end_player_action = true;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.has_moved = true;
        game.acting_player.fumblerooskie_pending = true;
        let coord = ffb_model::types::FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_moving = true;
        // Set player state to standing (can_be_blocked = true)
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::FUMBLEROOSKIE));
    }

    #[test]
    fn fumblerooskie_report_added_when_standing_but_next_move_impossible() {
        // Java: endPlayerAction=false, ballCarrierStanding=true, !isNextMovePossible=true
        // (held_in_place forces isNextMovePossible to false) still triggers the report —
        // regression test for a prior bug where this branch was unreachable unless
        // end_player_action was already true.
        let mut step = StepResetFumblerooskie::new();
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.has_moved = true;
        game.acting_player.fumblerooskie_pending = true;
        game.acting_player.held_in_place = true;
        let coord = ffb_model::types::FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_moving = true;
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::FUMBLEROOSKIE));
        assert!(!game.field_model.ball_moving);
    }

    #[test]
    fn no_fumblerooskie_report_when_standing_and_next_move_possible() {
        // Java: endPlayerAction=false, ballCarrierStanding=true, isNextMovePossible=true
        // → neither branch fires; ball stays moving, no report.
        use ffb_model::enums::PlayerState;
        use ffb_model::model::player::Player;
        // PS_STANDING(0x1) | BIT_ACTIVE(0x100) = 0x101 — matches step_end_fouling.rs's
        // established test convention for "able to move".
        const ACTIVE_STANDING: PlayerState = PlayerState(0x101);

        let mut step = StepResetFumblerooskie::new();
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        p.movement = 6;
        game.team_home.players.push(p);
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.has_moved = true;
        game.acting_player.fumblerooskie_pending = true;
        game.acting_player.current_move = 0;
        let coord = ffb_model::types::FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_moving = true;
        game.field_model.set_player_state("p1", ACTIVE_STANDING);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::FUMBLEROOSKIE));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn no_fumblerooskie_report_when_pending_flag_not_set() {
        // Regression test: `has_moved && ball_moving` is NOT a substitute for the real
        // `actingPlayer.isFumblerooskiePending()` flag. Without the flag explicitly set
        // (e.g. player never used CLIENT_USE_FUMBLEROOSKIE), no report should fire even
        // though the player has moved and the ball happens to be moving on their square.
        let mut step = StepResetFumblerooskie::new();
        step.end_player_action = true;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.has_moved = true;
        // fumblerooskie_pending intentionally left false
        let coord = ffb_model::types::FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_moving = true;
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::FUMBLEROOSKIE));
        assert!(game.field_model.ball_moving, "ball should be untouched when pending flag is not set");
    }

    #[test]
    fn fumblerooskie_pending_cleared_once_ball_stops_moving() {
        // Java: if (!fieldModel.isBallMoving()) actingPlayer.setFumblerooskiePending(false);
        let mut step = StepResetFumblerooskie::new();
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.fumblerooskie_pending = true;
        game.field_model.ball_moving = false;
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!game.acting_player.is_fumblerooskie_pending());
    }

    #[test]
    fn no_fumblerooskie_report_when_no_acting_player() {
        let mut step = StepResetFumblerooskie::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::FUMBLEROOSKIE));
    }
}
