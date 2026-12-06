use ffb_model::enums::{PlayerState, PS_STANDING};
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};
use crate::step::generator::bb2020::scatter_player::{ScatterPlayer, ScatterPlayerParams};

/// Finalises the scattered-player position. If the player still has a non-null coordinate
/// (landing was blocked by an obstacle), pushes a new ScatterPlayer sequence to continue
/// the scatter loop.
///
/// Java executeStep logic:
///   thrownPlayer = game.getPlayerById(fThrownPlayerId)
///   if thrownPlayer != null && fThrownPlayerState != null && fThrownPlayerCoordinate != null:
///     push ScatterPlayer sequence(fThrownPlayerId, fThrownPlayerState, fThrownPlayerHasBall,
///       fThrownPlayerCoordinate, false, false, false, false)
///     if fIsKickedPlayer: publish IS_KICKED_PLAYER=true
///     publish OLD_DEFENDER_STATE=oldPlayerState
///   NEXT_STEP
///
/// Parameter notes:
///   fThrownPlayerCoordinate is NOT consumed (note: Java doesn't call consume() on it).
///   All other parameters are consumed.
///
/// Unported utilities:
///   TODO: ScatterPlayer sequence generator (SequenceGenerator.ScatterPlayer.pushSequence)
///   TODO: game.getPlayerById (player lookup)
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2020.ttm.StepEndScatterPlayer`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.ttm.StepEndScatterPlayer` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
pub struct StepEndScatterPlayer {
    /// Java: fThrownPlayerId (consumed)
    pub thrown_player_id: Option<String>,
    /// Java: fThrownPlayerHasBall (consumed)
    pub thrown_player_has_ball: bool,
    /// Java: fThrownPlayerState (consumed)
    pub thrown_player_state: Option<PlayerState>,
    /// Java: oldPlayerState
    pub old_player_state: Option<PlayerState>,
    /// Java: fThrownPlayerCoordinate (NOT consumed — null means stop loop)
    pub thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: fIsKickedPlayer
    pub is_kicked_player: bool,
    /// Java bb2020: crashLanding
    pub crash_landing: bool,
}

impl StepEndScatterPlayer {
    pub fn new() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_has_ball: false,
            thrown_player_state: None,
            old_player_state: None,
            thrown_player_coordinate: None,
            is_kicked_player: false,
            crash_landing: false,
        }
    }
}

impl Default for StepEndScatterPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndScatterPlayer {
    fn id(&self) -> StepId { StepId::EndScatterPlayer }

    /// Java bb2020 `StepEndScatterPlayer.toJsonValue` (:125-134): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE, IS_KICKED_PLAYER,
    /// CRASH_LANDING. The bb2020 class has no oldPlayerState, so `old_player_state` is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("isKickedPlayer".into(), self.is_kicked_player.into());
        obj.insert("crashLanding".into(), self.crash_landing.into());
    }

    /// Java bb2020 `StepEndScatterPlayer.initFrom` (:137-147): the same keys back.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.is_kicked_player = j.bool("isKickedPlayer");
        self.crash_landing = j.bool("crashLanding");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: `case KICKED_PLAYER_ID: case THROWN_PLAYER_ID:` — both keys share the
            // same field (and likewise for HAS_BALL / STATE / COORDINATE below).
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = *v; true }
            StepParameter::KickedPlayerHasBall(v) => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerState(v) => { self.thrown_player_state = Some(*v); true }
            StepParameter::KickedPlayerState(v) => { self.thrown_player_state = Some(*v); true }
            StepParameter::OldDefenderState(v) => { self.old_player_state = Some(*v); true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::KickedPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::IsKickedPlayer(v) => { self.is_kicked_player = *v; true }
            // Java bb2020: `case CRASH_LANDING: crashLanding = ...; return true;` (not consumed)
            StepParameter::CrashLanding(v) => { self.crash_landing = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (the *_COORDINATE pair, IS_KICKED_PLAYER
    // and OLD_DEFENDER_STATE are set WITHOUT consuming).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::KickedPlayerId(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::KickedPlayerHasBall(_) | StepParameter::ThrownPlayerHasBall(_)
            | StepParameter::KickedPlayerState(_) | StepParameter::ThrownPlayerState(_))
    }
}

impl StepEndScatterPlayer {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: thrownPlayer = game.getPlayerById(fThrownPlayerId)
        // Java: if thrownPlayer != null && fThrownPlayerState != null && fThrownPlayerCoordinate != null:
        let thrown_player_exists = self.thrown_player_id.as_deref()
            .map(|id| game.player(id).is_some())
            .unwrap_or(false);
        if thrown_player_exists
            && self.thrown_player_state.is_some()
            && self.thrown_player_coordinate.is_some()
        {
            let seq = ScatterPlayer::build_sequence(&ScatterPlayerParams {
                thrown_player_id: self.thrown_player_id.clone(),
                thrown_player_state: self.thrown_player_state,
                thrown_player_has_ball: self.thrown_player_has_ball,
                thrown_player_coordinate: self.thrown_player_coordinate,
                throw_scatter: false,
                has_swoop: false,
                // Re-scatter after a bounce is never a deviate: the deviate is the throw itself.
                deviates: false,
                // Java bb2020: `..., false, false, false, crashLanding)` -- the value
                // INIT_SCATTER_PLAYER published (always false after a landing).
                crash_landing: self.crash_landing,
            });
            let mut outcome = StepOutcome::next().push_seq(seq);
            if self.is_kicked_player {
                outcome = outcome.publish(StepParameter::IsKickedPlayer(true));
            }
            outcome = outcome.publish(StepParameter::OldDefenderState(
                self.old_player_state.unwrap_or(PlayerState(0)),
            ));
            return outcome;
        }
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{PlayerState, Rules};

    /// Java bb2020 `StepEndScatterPlayer.toJsonValue` (:125-134) and `initFrom` (:137-147).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepEndScatterPlayer::new();
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_has_ball = true;
        step.thrown_player_coordinate = Some(FieldCoordinate::new(10, 7));
        step.is_kicked_player = true;
        step.crash_landing = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([10, 7]));
        assert_eq!(obj["isKickedPlayer"], true);
        assert_eq!(obj["crashLanding"], true);
        assert_eq!(obj.len(), 6);
        let mut back = StepEndScatterPlayer::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert!(back.thrown_player_has_ball && back.is_kicked_player && back.crash_landing);
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(10, 7)));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let mut step = StepEndScatterPlayer::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn with_all_fields_pushes_scatter_player_sequence() {
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        game.team_home.players.push(p);
        let mut step = StepEndScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push ScatterPlayer sequence");
        assert_eq!(out.pushes[0][0].step_id, StepId::InitScatterPlayer);
    }

    #[test]
    fn without_all_fields_returns_next_no_push() {
        let mut game = make_game();
        let mut step = StepEndScatterPlayer::new();
        // Only player_id set, no coordinate or state → no push
        step.thrown_player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
    }

    #[test]
    fn set_thrown_player_coordinate_accepted() {
        let mut step = StepEndScatterPlayer::default();
        let coord = FieldCoordinate { x: 3, y: 4 };
        assert!(step.set_parameter(&StepParameter::ThrownPlayerCoordinate(Some(coord))));
        assert_eq!(step.thrown_player_coordinate, Some(coord));
    }

    #[test]
    fn set_is_kicked_player_accepted() {
        let mut step = StepEndScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::IsKickedPlayer(true)));
        assert!(step.is_kicked_player);
    }

    #[test]
    fn set_old_defender_state_accepted() {
        let mut step = StepEndScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING))));
        assert_eq!(step.old_player_state, Some(PlayerState::new(PS_STANDING)));
    }

    // ── Regression: Java's setParameter has `case KICKED_PLAYER_ID: case THROWN_PLAYER_ID:`
    // (and likewise for HAS_BALL / STATE / COORDINATE) — both keys must feed the same fields,
    // since this step is shared between the throw-team-mate and kick-team-mate sequences.

    #[test]
    fn set_kicked_player_id_accepted_same_as_thrown() {
        let mut step = StepEndScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::KickedPlayerId(Some("k1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("k1"));
    }

    #[test]
    fn set_kicked_player_has_ball_accepted_same_as_thrown() {
        let mut step = StepEndScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::KickedPlayerHasBall(true)));
        assert!(step.thrown_player_has_ball);
    }

    #[test]
    fn set_kicked_player_state_accepted_same_as_thrown() {
        let mut step = StepEndScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::KickedPlayerState(PlayerState::new(PS_STANDING))));
        assert_eq!(step.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
    }

    #[test]
    fn set_kicked_player_coordinate_accepted_same_as_thrown() {
        let mut step = StepEndScatterPlayer::default();
        let coord = FieldCoordinate { x: 6, y: 2 };
        assert!(step.set_parameter(&StepParameter::KickedPlayerCoordinate(Some(coord))));
        assert_eq!(step.thrown_player_coordinate, Some(coord));
    }

    #[test]
    fn kicked_player_id_flow_pushes_scatter_player_sequence() {
        // End-to-end: a step fed exclusively via the KICKED_PLAYER_* parameters (as a
        // kick-team-mate caller would) must still push the ScatterPlayer sequence.
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "k1".into();
        game.team_home.players.push(p);

        let mut step = StepEndScatterPlayer::new();
        assert!(step.set_parameter(&StepParameter::KickedPlayerId(Some("k1".into()))));
        assert!(step.set_parameter(&StepParameter::KickedPlayerState(PlayerState::new(PS_STANDING))));
        assert!(step.set_parameter(&StepParameter::KickedPlayerCoordinate(Some(FieldCoordinate { x: 1, y: 1 }))));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "KICKED_PLAYER_* parameters must feed the same fields as THROWN_PLAYER_*");
        assert_eq!(out.pushes[0][0].step_id, StepId::InitScatterPlayer);
    }
}
