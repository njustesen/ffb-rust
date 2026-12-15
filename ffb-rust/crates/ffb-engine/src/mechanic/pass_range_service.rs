//! Upstream `com.fumbbl.ffb.mechanics.PassRangeService` (ffb-common, after 3.2.0: added by
//! `1a45f7b3e` 2026-07-08, made an instance service by `4f9986631` 07-18; unchanged from 0909 to
//! the head `25e2eec3e`). Used only behind the server revision switch `PASS_RANGE_GUARD`
//! (§U1.5 group 2); the 3.2.0 engine has no such class.

use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;

/// Java `PassRangeService`: whether a pass target lies in the thrower's passing range.
#[derive(Debug, Default, Clone, Copy)]
pub struct PassRangeService;

impl PassRangeService {
    pub fn new() -> Self { Self }

    /// Java `isInRange(game, thrower, targetCoordinate, throwerAction)` (head :21-34): a Hail Mary
    /// (pass or bomb) is in range whenever a target is given; otherwise the thrower must stand on
    /// the pitch and the edition's `findPassingDistance(game, from, to, false)` must name a
    /// distance.
    pub fn is_in_range(&self, game: &Game, thrower_id: Option<&str>, target_coordinate: Option<FieldCoordinate>,
                       thrower_action: Option<PlayerAction>) -> bool {
        if matches!(thrower_action, Some(PlayerAction::HailMaryPass) | Some(PlayerAction::HailMaryBomb)) {
            return target_coordinate.is_some();
        }
        let (Some(thrower_id), Some(target)) = (thrower_id, target_coordinate) else { return false };
        if game.player(thrower_id).is_none() {
            return false;
        }
        let Some(thrower_coordinate) = game.field_model.player_coordinate(thrower_id) else { return false };
        crate::mechanic::pass_mechanic_for(game.rules)
            .find_passing_distance(game, Some(thrower_coordinate), Some(target), false)
            .is_some()
    }

    /// Whether mixed StepInitPassing ignores a CLIENT_PASS at `coord` from the acting player:
    /// from PASS_RANGE_GUARD only, when `isPassTargetInRange` fails for the acting player and
    /// action (u14head StepInitPassing.java:136-149, :189-192). The Rust steps that apply a
    /// CLIENT_PASS ahead of StepInitPassing (StepInitMoving / StepInitSelecting fold the command)
    /// ask this first, so an ignored command changes no model state there either. Not for a
    /// Dump-Off, whose thrower is the defender.
    pub fn ignores_client_pass(game: &Game, coord: FieldCoordinate) -> bool {
        game.server_revision.is_on(ffb_model::model::server_revision::sw::PASS_RANGE_GUARD)
            && !Self::new().is_in_range(game, game.acting_player.player_id.as_deref(), Some(coord),
                game.acting_player.player_action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, Weather};

    fn game_with_thrower(x: i32, y: i32) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut p = ffb_model::model::player::Player::default();
        p.id = "t".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("t", FieldCoordinate::new(x, y));
        game
    }

    /// PassRangeService.java:22-24: a Hail Mary needs only a target.
    #[test]
    fn a_hail_mary_is_in_range_with_any_target() {
        let game = game_with_thrower(1, 1);
        let s = PassRangeService::new();
        assert!(s.is_in_range(&game, None, Some(FieldCoordinate::new(25, 14)), Some(PlayerAction::HailMaryPass)));
        assert!(s.is_in_range(&game, Some("t"), Some(FieldCoordinate::new(25, 14)), Some(PlayerAction::HailMaryBomb)));
        assert!(!s.is_in_range(&game, Some("t"), None, Some(PlayerAction::HailMaryPass)));
    }

    /// PassRangeService.java:25-33: no thrower, no target or a thrower off the pitch is out of
    /// range; else the passing distance decides (a Long Pass is out in a Blizzard).
    #[test]
    fn a_pass_needs_a_passing_distance() {
        let mut game = game_with_thrower(5, 5);
        let s = PassRangeService::new();
        assert!(s.is_in_range(&game, Some("t"), Some(FieldCoordinate::new(6, 6)), Some(PlayerAction::Pass)));
        assert!(!s.is_in_range(&game, Some("t"), Some(FieldCoordinate::new(20, 14)), Some(PlayerAction::Pass)));
        assert!(!s.is_in_range(&game, None, Some(FieldCoordinate::new(6, 6)), Some(PlayerAction::Pass)));
        assert!(!s.is_in_range(&game, Some("t"), None, Some(PlayerAction::Pass)));
        assert!(!s.is_in_range(&game, Some("nobody"), Some(FieldCoordinate::new(6, 6)), Some(PlayerAction::Pass)));
        assert!(s.is_in_range(&game, Some("t"), Some(FieldCoordinate::new(12, 9)), Some(PlayerAction::Pass)));
        game.field_model.weather = Weather::Blizzard;
        assert!(!s.is_in_range(&game, Some("t"), Some(FieldCoordinate::new(12, 9)), Some(PlayerAction::Pass)));
    }

    /// StepInitPassing.java:136-149 (head): the acting player throws; a box square (-4,0) from
    /// (12,4) has no passing distance, so the command is ignored, from PASS_RANGE_GUARD only.
    #[test]
    fn ignores_client_pass_follows_the_acting_player_and_the_switch() {
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = game_with_thrower(12, 4);
        game.acting_player.player_id = Some("t".into());
        game.acting_player.player_action = Some(PlayerAction::PassMove);
        game.server_revision = ServerRevision::at("u14head").unwrap();
        assert!(PassRangeService::ignores_client_pass(&game, FieldCoordinate::new(-4, 0)));
        assert!(!PassRangeService::ignores_client_pass(&game, FieldCoordinate::new(1, 2)));
        game.server_revision = ServerRevision::base();
        assert!(!PassRangeService::ignores_client_pass(&game, FieldCoordinate::new(-4, 0)));
    }
}
