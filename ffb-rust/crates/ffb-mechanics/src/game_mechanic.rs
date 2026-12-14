use std::collections::HashSet;
use ffb_model::enums::{TurnMode, Weather};
use ffb_model::model::{Game, Player, PlayerStats, Roster, RosterPosition, Team, TeamResult};
use crate::mechanic::{Mechanic, MechanicType};

/// 1:1 translation of com.fumbbl.ffb.mechanics.GameMechanic.
pub trait GameMechanic: Mechanic {
    fn get_type(&self) -> MechanicType { MechanicType::GAME }

    fn concession_dialog_messages(&self, legal_concession: bool) -> Vec<String>;
    fn is_foul_action_allowed(&self, turn_mode: TurnMode) -> bool;
    fn is_bomb_action_allowed(&self, turn_mode: TurnMode) -> bool;
    fn is_gaze_action_allowed(&self, game: &Game, player: &Player) -> bool;
    fn declare_gaze_action_at_start(&self) -> bool;
    fn is_kick_team_mate_action_allowed(&self, turn_mode: TurnMode) -> bool;
    fn is_block_action_allowed(&self, turn_mode: TurnMode) -> bool;
    /// Upstream `isActivationWithoutDeclaredAction(PlayerAction)` (head GameMechanic.java:62-66,
    /// §U1.5 SQUIG_RAGE): whether the action activates the player before an actual action is
    /// declared; such a player keeps their base state until an action is declared.
    fn is_activation_without_declared_action(&self, _player_action: Option<ffb_model::enums::PlayerAction>) -> bool { false }
    /// Upstream `remainsProneWhenDeactivated(ActingPlayer)` (:68-72): the acting player was
    /// activated while prone but never stood up. `game` carries Java's ActingPlayer.getGame().
    fn remains_prone_when_deactivated(&self, _game: &Game) -> bool { false }
    /// Upstream `actionForChangingDeclaredAction(ActingPlayer)` (:74-78): the activation without a
    /// declared action the acting player returns to when changing their declared action.
    fn action_for_changing_declared_action(&self, _game: &Game) -> Option<ffb_model::enums::PlayerAction> { None }
    fn zapped_player_stats(&self) -> Box<dyn PlayerStats>;
    fn touchdown_ends_game(&self, game: &Game) -> bool;
    /// `shuffle_rng`: java.util.Collections' shared Random (`game.collections_rng`), which the
    /// bb2020/bb2025 `Collections.shuffle(rosterPositions)` draws from.
    fn riotous_rookies_position(&self, roster: &Roster, shuffle_rng: &mut ffb_model::util::java_random::JavaRandom) -> Option<RosterPosition>;
    fn is_legal_concession(&self, game: &Game, team: &Team) -> bool;
    fn fan_modification_name(&self) -> String;
    fn fan_modification(&self, team_result: &TeamResult) -> i32;
    fn fans(&self, team: &Team) -> i32;
    fn audience_name(&self) -> String;
    fn audience(&self, team_result: &TeamResult) -> i32;
    fn weather_description(&self, weather: Weather) -> String;
    fn enhancements_to_remove_at_end_of_turn(&self) -> HashSet<String>;
    fn enhancements_to_remove_at_end_of_turn_when_not_setting_active(&self) -> HashSet<String>;
    fn roll_for_chef_at_start_of_half(&self) -> bool;
    fn allow_movement_in_end_zone(&self) -> bool;
    fn players_for_go_activations(&self, game: &Game) -> bool;
    fn is_wisdom_available(&self, game: &Game, player: &Player) -> bool;
}
