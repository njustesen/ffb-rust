/// 1:1 translation of BB2016 `CustardPieHandler`.
use ffb_model::model::game::Game;
use ffb_model::inducement::card::Card;
use ffb_model::util::util_player::UtilPlayer;
use crate::inducements::card_handler::CardHandler;

pub struct CustardPieHandler;

impl CustardPieHandler {
    pub fn new() -> Self { Self }
}

impl Default for CustardPieHandler {
    fn default() -> Self { Self::new() }
}

impl CardHandler for CustardPieHandler {
    fn handler_key_name(&self) -> &'static str { "CUSTARD_PIE" }

    fn get_name(&self) -> &'static str { "CustardPieHandler" }

    /// Java: findAdjacentStandingOrPronePlayers(game, ownTeam, playerCoordinate).length > 0
    /// BB2016 differs from BB2020: allows standing OR prone neighbors (not just blockable/active).
    fn allows_player(&self, game: &Game, card: &Card, player_id: &str) -> bool {
        let coord = match game.field_model.player_coordinate(player_id) {
            Some(c) => c,
            None => return false,
        };
        // Java :43-44: `ownTeam` is the CARD OWNER's team (home when the home set holds the card
        // available), and the opposing target must stand next to one of its players. Rust took
        // the target's own team (wood_elf bb2016 seed 1005557: Rust pied a Treeman next to its
        // own team-mates, Java the player next to the card owner's).
        let own_team = if game.turn_data_home.inducement_set.is_available(&card.name) {
            &game.team_home
        } else {
            &game.team_away
        };
        // Java: findAdjacentStandingOrPronePlayers = adjacent own-team players that are not stunned
        let adjacent = UtilPlayer::find_adjacent_players(game, own_team, coord);
        adjacent.iter().any(|id| {
            game.field_model.player_state(id).map(|s| !s.is_stunned()).unwrap_or(false)
        })
    }

    /// Java: game.getFieldModel().setPlayerState(player, playerState.changeHypnotized(true))
    fn activate_on_game(&self, game: &mut Game, _card: &Card, player_id: &str, _rng: &mut ffb_model::util::rng::GameRng) -> bool {
        if let Some(state) = game.field_model.player_state(player_id) {
            game.field_model.set_player_state(player_id, state.change_hypnotized(true));
        }
        true
    }

    /// Java: if playerState.isHypnotized() → changeHypnotized(false)
    fn deactivate_on_game(&self, game: &mut Game, _card: &Card, player_id: &str) {
        if let Some(state) = game.field_model.player_state(player_id) {
            if state.is_hypnotized() {
                game.field_model.set_player_state(player_id, state.change_hypnotized(false));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn is_responsible_for_correct_key() {
        let h = CustardPieHandler;
        let card = Card::new("Custard Pie", Some("CUSTARD_PIE"));
        assert!(h.is_responsible(&card));
    }

    // NOTE (test equalization): unknown-player guard pruned - Rust id-based lookup guard;
    // Java's allowsPlayer takes a Player object, a missing id is inexpressible (the Java twin
    // covers the off-pitch/isolated variant instead where applicable).

    /// Java `allowsPlayer` :42-48: the opposing target must be adjacent to a non-stunned player
    /// of the CARD OWNER's team (the team whose set holds the card available), not of its own.
    #[test]
    fn the_target_must_stand_next_to_the_card_owners_player() {
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        for (home, id, x) in [(true, "own", 10), (false, "target", 11), (false, "mate", 12), (false, "alone", 20)] {
            let p = Player { id: id.into(), ..Default::default() };
            if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 7));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
        }
        game.turn_data_home.inducement_set.add_available_card("Custard Pie");
        let card = Card::new("Custard Pie", Some("CUSTARD_PIE"));
        let h = CustardPieHandler;
        assert!(h.allows_player(&game, &card, "target"), "next to the owner's player");
        assert!(!h.allows_player(&game, &card, "alone"), "next to nobody");
        // "mate" stands next to its own team-mate "target" only: not allowed.
        assert!(!h.allows_player(&game, &card, "mate"));
    }

    #[test]
    fn get_name_returns_struct_name() {
        let h = CustardPieHandler;
        assert_eq!(h.get_name(), "CustardPieHandler");
    }

    #[test]
    fn activate_sets_hypnotized_state() {
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(13, 7));
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        let h = CustardPieHandler;
        let card = Card::new("Custard Pie", Some("CUSTARD_PIE"));
        h.activate_on_game(&mut game, &card, "p1", &mut ffb_model::util::rng::GameRng::new(0));
        let state = game.field_model.player_state("p1").unwrap();
        assert!(state.is_hypnotized());
    }

    #[test]
    fn deactivate_clears_hypnotized_state() {
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(13, 7));
        let hypno = PlayerState::new(PS_STANDING).change_hypnotized(true);
        game.field_model.set_player_state("p1", hypno);
        let h = CustardPieHandler;
        let card = Card::new("Custard Pie", Some("CUSTARD_PIE"));
        h.deactivate_on_game(&mut game, &card, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert!(!state.is_hypnotized());
    }
}
