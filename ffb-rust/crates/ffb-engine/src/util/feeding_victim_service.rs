//! Upstream `com.fumbbl.ffb.server.util.bb2025.FeedingVictimService` (added by `44dd0f5b7`,
//! master 2026-11-14, unchanged to the head). bb2025 StepInitFeeding offers this list and, from
//! the server revision switch `FEEDING_VICTIM_SERVICE`, accepts only a victim from it.
//! The list itself is the one 3.2.0's StepInitFeeding built inline (:151-155 +
//! `findOpponentsToFeedOn` :200-213), so the step uses it at every revision.

use ffb_model::enums::PlayerType;
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::util_player::UtilPlayer;

/// Java `FeedingVictimService`.
#[derive(Debug, Default, Clone, Copy)]
pub struct FeedingVictimService;

impl FeedingVictimService {
    /// Java `MAX_OPPONENT_STRENGTH`.
    const MAX_OPPONENT_STRENGTH: i32 = 3;

    pub fn new() -> Self { Self }

    /// Java `findVictims(game, team, coordinate, canBiteOpponents)` (:24-30): adjacent players
    /// to feed on (UtilPlayer.findAdjacentPlayersToFeedOn), then, with canBiteOpponents, the
    /// adjacent opponents.
    pub fn find_victims(&self, game: &Game, team: &Team, coordinate: FieldCoordinate, can_bite_opponents: bool) -> Vec<String> {
        let mut victims: Vec<String> = UtilPlayer::find_adjacent_players_to_feed_on(game, team, coordinate)
            .into_iter().map(|id| id.to_string()).collect();
        if can_bite_opponents {
            victims.extend(self.find_opponents_to_feed_on(game, team, coordinate));
        }
        victims
    }

    /// Java `findOpponentsToFeedOn` (:32-45): adjacent non-Star opponents with ST 3 or lower.
    fn find_opponents_to_feed_on(&self, game: &Game, team: &Team, coordinate: FieldCoordinate) -> Vec<String> {
        let mut opponents = Vec::new();
        for adjacent in game.field_model.adjacent_on_pitch(coordinate) {
            if let Some(id) = game.field_model.player_at(adjacent) {
                if team.has_player(id) { continue; }
                if let Some(player) = game.player(id) {
                    if player.player_type != PlayerType::Star && player.strength_with_modifiers() <= Self::MAX_OPPONENT_STRENGTH {
                        opponents.push(id.to_string());
                    }
                }
            }
        }
        opponents
    }
}
