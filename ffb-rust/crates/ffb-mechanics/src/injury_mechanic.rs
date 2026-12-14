use ffb_model::enums::{PlayerState, Rules, SendToBoxReason};
use ffb_model::enums::PlayerType;
use ffb_model::model::{Game, Player, RosterPosition, Team, TeamResult};
use ffb_model::util::raise_type::RaiseType;
use crate::mechanic::{Mechanic, MechanicType};

/// 1:1 translation of com.fumbbl.ffb.mechanics.InjuryMechanic.
pub trait InjuryMechanic: Mechanic {
    fn get_type(&self) -> MechanicType { MechanicType::INJURY }

    fn raised_by_nurgle_reason(&self) -> SendToBoxReason;
    fn raised_by_nurgle_message(&self) -> String;
    fn can_raise_infected_players(&self, team: &Team, team_result: &TeamResult, attacker: Option<&Player>, dead_player: &Player) -> bool;
    /// [`Self::can_raise_infected_players`] with the game, for the parts Java reads through
    /// `teamResult.getGame()` (the bb2025 acting player's action from §U1.5
    /// PLAGUE_RIDDEN_BLOCK_ONLY). The callers hold the game; the Rust `TeamResult` does not.
    fn can_raise_infected_players_in(&self, _game: &Game, team: &Team, team_result: &TeamResult,
                                     attacker: Option<&Player>, dead_player: &Player) -> bool {
        self.can_raise_infected_players(team, team_result, attacker, dead_player)
    }
    fn infected_goes_to_reserves(&self) -> bool;
    fn can_raise_dead(&self, team: &Team, team_result: &TeamResult, dead_player: &Player) -> bool;
    fn raised_nurgle_type(&self) -> PlayerType;
    fn can_use_apo(&self, game: &Game, defender: &Player, player_state: PlayerState) -> bool;
    /// Java: `raisePositions(Team)`. Takes `rules` because the position list is read off the
    /// team's ROSTER, which the headless `Team` does not carry (only `roster_id`); the loader is
    /// keyed by (roster_id, rules). Java reaches it as `team.getRoster()`.
    fn raise_positions(&self, team: &Team, rules: Rules) -> Vec<RosterPosition>;
    fn raise_type(&self, team: &Team) -> RaiseType;
}
