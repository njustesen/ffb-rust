/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepEndScatterPlayer`.
///
/// Step to end TTM scatter sequence. If player, state, and coordinate are all
/// present it pushes a ScatterPlayer sequence; otherwise falls through.
///
/// Consumes: THROWN_PLAYER_ID, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_STATE (all).
/// Does NOT consume THROWN_PLAYER_COORDINATE (left for driver to propagate further).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::enums::PlayerState;
use ffb_model::types::FieldCoordinate;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::generator::bb2016::scatter_player::{ScatterPlayer, ScatterPlayerParams};

/// Java: `StepEndScatterPlayer` (bb2016/ttm).
pub struct StepEndScatterPlayer {
    /// Java: `fThrownPlayerId`
    thrown_player_id: Option<String>,
    /// Java: `fThrownPlayerHasBall`
    thrown_player_has_ball: bool,
    /// Java: `fThrownPlayerState`
    thrown_player_state: Option<PlayerState>,
    /// Java: `fThrownPlayerCoordinate`
    thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: `fIsKickedPlayer`
    is_kicked_player: bool,
}

impl StepEndScatterPlayer {
    pub fn new() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_has_ball: false,
            thrown_player_state: None,
            thrown_player_coordinate: None,
            is_kicked_player: false,
        }
    }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        // Java: Player<?> thrownPlayer = game.getPlayerById(fThrownPlayerId);
        //       if ((thrownPlayer != null) && ...)
        let thrown_player_exists = self.thrown_player_id.as_deref()
            .map(|id| game.player(id).is_some())
            .unwrap_or(false);
        let all_present = thrown_player_exists
            && self.thrown_player_state.is_some()
            && self.thrown_player_coordinate.is_some();
        let mut out = StepOutcome::next();
        if all_present {
            let seq = ScatterPlayer::build_sequence(&ScatterPlayerParams {
                thrown_player_id: self.thrown_player_id.clone(),
                thrown_player_state: self.thrown_player_state,
                thrown_player_has_ball: self.thrown_player_has_ball,
                thrown_player_coordinate: self.thrown_player_coordinate,
                throw_scatter: false,
                has_swoop: false,
            });
            out = out.push_seq(seq);
        }
        if self.is_kicked_player {
            out = out.publish(StepParameter::IsKickedPlayer(true));
        }
        out
    }
}

impl Default for StepEndScatterPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndScatterPlayer {
    fn id(&self) -> StepId { StepId::EndScatterPlayer }

    /// Java `bb2016.ttm.StepEndScatterPlayer.toJsonValue` (:122-130): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE, IS_KICKED_PLAYER.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("isKickedPlayer".into(), self.is_kicked_player.into());
    }

    /// Java `initFrom` (:133-142), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.is_kicked_player = j.bool("isKickedPlayer");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerId(v)           => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerHasBall(v)      => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerState(v)        => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrownPlayerCoordinate(v)   => { self.thrown_player_coordinate = *v; true }
            StepParameter::KickedPlayerId(v)            => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerHasBall(v)       => { self.thrown_player_has_ball = *v; true }
            StepParameter::KickedPlayerState(v)         => { self.thrown_player_state = Some(*v); true }
            StepParameter::KickedPlayerCoordinate(v)   => { self.thrown_player_coordinate = *v; true }
            StepParameter::IsKickedPlayer(v)            => { self.is_kicked_player = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (the *_PLAYER_COORDINATE pair and
    // IS_KICKED_PLAYER are set WITHOUT consume in Java, so they keep propagating).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::KickedPlayerId(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::KickedPlayerHasBall(_) | StepParameter::ThrownPlayerHasBall(_)
            | StepParameter::KickedPlayerState(_) | StepParameter::ThrownPlayerState(_))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    /// Java bb2016 StepEndScatterPlayer.toJsonValue :122-130, initFrom :133-142.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndScatterPlayer::new();
        step.thrown_player_id = Some("t".into());
        step.thrown_player_state = Some(PlayerState::new(ffb_model::enums::PS_STANDING));
        step.thrown_player_has_ball = true;
        step.thrown_player_coordinate = Some(FieldCoordinate::new(2, 3));
        step.is_kicked_player = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["thrownPlayerState"], serde_json::json!(ffb_model::enums::PS_STANDING));
        assert_eq!(obj["thrownPlayerHasBall"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([2, 3]));
        assert_eq!(obj["isKickedPlayer"], serde_json::json!(true));
        let mut back = StepEndScatterPlayer::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t"));
        assert_eq!(back.thrown_player_state, step.thrown_player_state);
        assert!(back.thrown_player_has_ball && back.is_kicked_player);
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(2, 3)));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn nonexistent_thrown_player_returns_next_without_push() {
        // Java: `Player<?> thrownPlayer = game.getPlayerById(fThrownPlayerId); if (thrownPlayer != null) ...`
        // A dangling THROWN_PLAYER_ID that doesn't resolve to a real player must
        // suppress the ScatterPlayer sequence push, even when state/coordinate are set.
        let mut game = make_game();
        let mut step = StepEndScatterPlayer::new();
        step.thrown_player_id = Some("ghost".into());
        step.thrown_player_state = Some(PlayerState::new(0));
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.pushes.is_empty());
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn missing_state_returns_next_without_push() {
        let mut game = make_game();
        let mut step = StepEndScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        // coordinate set, but state missing → no push, still NEXT_STEP
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn is_kicked_player_publishes_param() {
        let mut game = make_game();
        let mut step = StepEndScatterPlayer::new();
        step.is_kicked_player = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::IsKickedPlayer(true))));
    }

    #[test]
    fn not_kicked_player_no_extra_publish() {
        let mut game = make_game();
        let out = StepEndScatterPlayer::new().start(&mut game, &mut GameRng::new(0));
        assert!(out.published.is_empty());
    }

    #[test]
    fn set_parameter_thrown_player_id() {
        let mut step = StepEndScatterPlayer::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }
}
