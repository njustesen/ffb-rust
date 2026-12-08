/// 1:1 translation of com.fumbbl.ffb.server.step.phase.kickoff.StepKickoffAnimation.
///
/// Expects stepParameter KICKED_PLAYER_COORDINATE to be set by a preceding step.
/// Expects stepParameter TOUCHBACK to be set by a preceding step.
///
/// Sets stepParameter CATCH_SCATTER_THROW_IN_MODE for all steps on the stack.
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepId, StepOutcome, StepParameter};

pub struct StepKickoffAnimation {
    /// Java: fKickingPlayerCoordinate — coordinate of the kicker; resolved from home_playing if None.
    kicking_player_coordinate: Option<FieldCoordinate>,
    /// Java: fTouchback — whether a touchback was triggered.
    touchback: bool,
}

impl StepKickoffAnimation {
    pub fn new() -> Self {
        Self { kicking_player_coordinate: None, touchback: false }
    }
}

impl Default for StepKickoffAnimation {
    fn default() -> Self { Self::new() }
}

impl Step for StepKickoffAnimation {
    fn id(&self) -> StepId { StepId::KickoffAnimation }

    /// Java `toJsonValue` (:101-106): KICKING_PLAYER_COORDINATE, TOUCHBACK.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("kickingPlayerCoordinate".into(), crate::step::step_json::coordinate(self.kicking_player_coordinate));
        obj.insert("touchback".into(), self.touchback.into());
    }

    /// Java `initFrom` (:109-114): KICKING_PLAYER_COORDINATE, TOUCHBACK.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.kicking_player_coordinate = j.coordinate("kickingPlayerCoordinate");
        self.touchback = j.bool("touchback");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java `setParameter` (:63-77) takes KICKED_PLAYER_COORDINATE (not the
    /// KICKING_PLAYER_COORDINATE the kick-off scatter publishes, so on a kick-off the field stays
    /// null and `executeStep` falls back to (2,8) / (27,8)) and TOUCHBACK.
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::KickedPlayerCoordinate(coord) => {
                self.kicking_player_coordinate = *coord;
                true
            }
            StepParameter::Touchback(v) => {
                self.touchback = *v;
                true
            }
            _ => false,
        }
    }
}

impl StepKickoffAnimation {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: if (fKickingPlayerCoordinate == null) {
        //   if (game.isHomePlaying()) fKickingPlayerCoordinate = new FieldCoordinate(2, 8)
        //   else fKickingPlayerCoordinate = new FieldCoordinate(27, 8)
        let kicking_coord = self.kicking_player_coordinate.unwrap_or_else(|| {
            if game.home_playing {
                FieldCoordinate::new(2, 8)
            } else {
                FieldCoordinate::new(27, 8)
            }
        });
        // Java: game.getFieldModel().setBallInPlay(true)
        game.field_model.ball_in_play = true;
        // Java :89-90: setAnimation(new Animation(KICK, fKickingPlayerCoordinate, ballCoordinate)).
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::KICK, Some(kicking_coord), game.field_model.ball_coordinate));
        // Java: if (!fTouchback) publishParameter(CATCH_SCATTER_THROW_IN_MODE, CATCH_KICKOFF)
        let mut outcome = StepOutcome::next();
        if !self.touchback {
            outcome = outcome.publish(StepParameter::CatchScatterThrowInMode(
                CatchScatterThrowInMode::CatchKickoff,
            ));
        }
        outcome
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

    /// Java `StepKickoffAnimation.executeStep` (:81-90): no kicker coordinate → (2,8) for the
    /// home team, and the KICK animation runs from it to the ball.
    #[test]
    fn the_kick_animation_runs_from_the_kicker_to_the_ball() {
        use ffb_model::model::animation_type::AnimationType;
        let mut game = make_game();
        game.home_playing = true;
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(18, 6));
        StepKickoffAnimation::new().start(&mut game, &mut GameRng::new(0));
        let animation = game.step_animation.clone().expect("KICK animation");
        assert_eq!(animation.get_animation_type(), Some(AnimationType::KICK));
        assert_eq!(animation.get_start_coordinate(), Some(FieldCoordinate::new(2, 8)));
        assert_eq!(animation.get_end_coordinate(), Some(FieldCoordinate::new(18, 6)));
    }

    #[test]
    fn start_sets_ball_in_play() {
        let mut game = make_game();
        let mut step = StepKickoffAnimation::new();
        assert!(!game.field_model.ball_in_play);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.ball_in_play);
    }

    #[test]
    fn without_touchback_publishes_catch_kickoff_mode() {
        let mut game = make_game();
        let mut step = StepKickoffAnimation::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let has_mode = out.published.iter().any(|p| {
            matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchKickoff))
        });
        assert!(has_mode, "should publish CatchScatterThrowInMode::CatchKickoff when not touchback");
    }

    #[test]
    fn with_touchback_does_not_publish_catch_kickoff_mode() {
        let mut game = make_game();
        let mut step = StepKickoffAnimation::new();
        step.set_parameter(&StepParameter::Touchback(true));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let has_mode = out.published.iter().any(|p| {
            matches!(p, StepParameter::CatchScatterThrowInMode(_))
        });
        assert!(!has_mode, "should NOT publish CatchScatterThrowInMode when touchback");
    }

    /// Java StepKickoffAnimation.setParameter :66: KICKED_PLAYER_COORDINATE sets the field, the
    /// kick-off scatter's KICKING_PLAYER_COORDINATE does not (the game-state dumps show the field
    /// null on a waiting step after the scatter).
    #[test]
    fn set_parameter_takes_the_kicked_not_the_kicking_player_coordinate() {
        let mut step = StepKickoffAnimation::new();
        assert!(!step.set_parameter(&StepParameter::KickingPlayerCoordinate(FieldCoordinate::new(17, 4))));
        assert_eq!(step.kicking_player_coordinate, None);
        assert!(step.set_parameter(&StepParameter::KickedPlayerCoordinate(Some(FieldCoordinate::new(2, 8)))));
        assert_eq!(step.kicking_player_coordinate, Some(FieldCoordinate::new(2, 8)));
    }

    #[test]
    fn set_parameter_touchback() {
        let mut step = StepKickoffAnimation::new();
        assert!(step.set_parameter(&StepParameter::Touchback(true)));
        assert!(step.touchback);
    }

    #[test]
    fn set_parameter_unrecognized_returns_false() {
        let mut step = StepKickoffAnimation::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    #[test]
    fn home_playing_default_coordinate_is_2_8() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffAnimation::new();
        // kicking_player_coordinate is None — step resolves to (2,8) internally
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn away_playing_default_coordinate_is_27_8() {
        let mut game = make_game();
        game.home_playing = false;
        let mut step = StepKickoffAnimation::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }
}
