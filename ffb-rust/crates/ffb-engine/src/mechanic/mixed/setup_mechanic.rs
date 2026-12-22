/// 1:1 translation of `com.fumbbl.ffb.server.mechanic.mixed.SetupMechanic`.
///
/// BB2016/BB2020 setup validation and pin-players-in-tacklezones.
/// Reads field limits from `game.options` (via `UtilGameOption`).
use ffb_model::dialog::dialog_id::DialogId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id;
use ffb_model::option::util_game_option;
use ffb_model::types::FieldCoordinateBounds;
use ffb_model::util::util_player::UtilPlayer;

use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::util::util_server_dialog::UtilServerDialog;

pub struct SetupMechanic;

impl SetupMechanic {
    pub fn new() -> Self { Self }
}

impl Default for SetupMechanic {
    fn default() -> Self { Self::new() }
}

impl SetupMechanicTrait for SetupMechanic {
    fn check_setup(&self, game: &mut Game, home_team: bool) -> bool {
        self.check_setup_with_swarmers(game, home_team, 0)
    }

    /// Java: `checkSetup(GameState, boolean, int additionalSwarmers)`.
    ///
    /// Validates team placement counts (LoS, wide zones, max/min on field).
    /// Returns `true` if valid; returns `false` and logs messages if invalid.
    fn check_setup_with_swarmers(
        &self,
        game: &mut Game,
        home_team: bool,
        additional_swarmers: i32,
    ) -> bool {
        let mut swarmers_on_field = 0i32;
        let mut players_on_field = 0i32;
        let mut players_in_upper_wide_zone = 0i32;
        let mut players_in_lower_wide_zone = 0i32;
        let mut players_on_los = 0i32;
        let mut available_players = 0i32;
        let mut messages: Vec<String> = Vec::new();

        let team_id = if home_team {
            game.team_home.id.clone()
        } else {
            game.team_away.id.clone()
        };

        // Gather per-player data without borrowing game mutably mid-loop.
        let player_data: Vec<(String, bool, bool)> = {
            let team = if home_team { &game.team_home } else { &game.team_away };
            team.players.iter().map(|p| {
                let is_keen = p.has_skill_property(NamedProperties::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN);
                let is_swarmer = p.has_skill_property(NamedProperties::CAN_SNEAK_EXTRA_PLAYERS_ONTO_PITCH);
                (p.id.clone(), is_keen, is_swarmer)
            }).collect()
        };

        for (player_id, is_keen, is_swarmer) in &player_data {
            let state = game.field_model.player_state(player_id);
            let coord = game.field_model.player_coordinate(player_id);

            // Keen Players (canJoinTeamIfLessThanEleven) are available but excluded from counts.
            if state.map(|s| s.can_be_set_up_next_drive()).unwrap_or(false) && !is_keen {
                available_players += 1;
            }

            let Some(coord) = coord else { continue };

            let in_home_half = FieldCoordinateBounds::HALF_HOME.is_in_bounds(coord);
            let in_away_half = FieldCoordinateBounds::HALF_AWAY.is_in_bounds(coord);

            if (home_team && in_home_half) || (!home_team && in_away_half) {
                if *is_swarmer {
                    swarmers_on_field += 1;
                } else {
                    players_on_field += 1;
                }
            }

            let in_upper_home = FieldCoordinateBounds::UPPER_WIDE_ZONE_HOME.is_in_bounds(coord);
            let in_upper_away = FieldCoordinateBounds::UPPER_WIDE_ZONE_AWAY.is_in_bounds(coord);
            if (home_team && in_upper_home) || (!home_team && in_upper_away) {
                players_in_upper_wide_zone += 1;
            }

            let in_lower_home = FieldCoordinateBounds::LOWER_WIDE_ZONE_HOME.is_in_bounds(coord);
            let in_lower_away = FieldCoordinateBounds::LOWER_WIDE_ZONE_AWAY.is_in_bounds(coord);
            if (home_team && in_lower_home) || (!home_team && in_lower_away) {
                players_in_lower_wide_zone += 1;
            }

            let on_los_home = FieldCoordinateBounds::LOS_HOME.is_in_bounds(coord);
            let on_los_away = FieldCoordinateBounds::LOS_AWAY.is_in_bounds(coord);
            if (home_team && on_los_home) || (!home_team && on_los_away) {
                players_on_los += 1;
            }
        }

        let max_players_on_field = util_game_option::get_int_option(game, game_option_id::MAX_PLAYERS_ON_FIELD);
        let all_players_on_field = players_on_field + swarmers_on_field;

        if all_players_on_field > max_players_on_field + additional_swarmers
            || players_on_field > max_players_on_field
        {
            messages.push(format!(
                "You placed {} Players on the field. Maximum are {} players.",
                all_players_on_field,
                max_players_on_field + additional_swarmers
            ));
            if additional_swarmers > 0 {
                messages.push(format!(
                    "Maximum {} regular Players and maximum {} Swarming Players.",
                    max_players_on_field, additional_swarmers
                ));
            }
        }

        if all_players_on_field < max_players_on_field && available_players >= max_players_on_field {
            messages.push(format!(
                "You placed {} Players on the field. You have to put {} players on the field (except Keen Players).",
                all_players_on_field, max_players_on_field
            ));
        } else if all_players_on_field < max_players_on_field && all_players_on_field < available_players {
            messages.push(format!(
                "You placed {} Players on the field. You have to put all players (except Keen Players) on the field.",
                all_players_on_field
            ));
        }

        let max_players_in_wide_zone = util_game_option::get_int_option(game, game_option_id::MAX_PLAYERS_IN_WIDE_ZONE);
        if players_in_lower_wide_zone > max_players_in_wide_zone {
            messages.push(format!(
                "You placed {} Players in the lower wide zone. Only {} allowed there.",
                players_in_lower_wide_zone, max_players_in_wide_zone
            ));
        }
        if players_in_upper_wide_zone > max_players_in_wide_zone {
            messages.push(format!(
                "You placed {} Players in the upper wide zone. Only {} allowed there.",
                players_in_upper_wide_zone, max_players_in_wide_zone
            ));
        }

        let min_players_on_los = util_game_option::get_int_option(game, game_option_id::MIN_PLAYERS_ON_LOS);
        if players_on_los < min_players_on_los && available_players >= min_players_on_los {
            messages.push(format!(
                "You placed {} Players on the Line of Scrimmage. You have to put {} there.",
                players_on_los, min_players_on_los
            ));
        } else if players_on_los < min_players_on_los && players_on_los < available_players {
            messages.push(format!(
                "You placed {} Players on the Line of Scrimmage. You have to put all your Players there.",
                players_on_los
            ));
        }

        if !messages.is_empty() {
            // Java: UtilServerDialog.showDialog(pGameState, new DialogSetupErrorParameter(team.getId(),
            //     messageList.toArray(new String[0])), false)
            UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SetupError(
                    ffb_model::dialog::dialog_setup_error_parameter::DialogSetupErrorParameter {
                        team_id: Some(team_id.to_string()),
                        setup_errors: messages,
                    },
                ),
                false,
            );
            false
        } else {
            true
        }
    }

    fn pin_players_in_tacklezones(&self, game: &mut Game, team_id: &str) {
        self.pin_players_in_tacklezones_chain(game, team_id, false);
    }

    /// Java: `pinPlayersInTacklezones(GameState, Team, boolean pinBallAndChain)`.
    ///
    /// Marks active players as inactive when adjacent to an opponent tacklezone,
    /// or (when `pin_ball_and_chain=true`) the player has the `movesRandomly` property.
    fn pin_players_in_tacklezones_chain(
        &self,
        game: &mut Game,
        team_id: &str,
        pin_ball_and_chain: bool,
    ) {
        let other_team_id = if game.team_home.id == team_id {
            game.team_away.id.clone()
        } else {
            game.team_home.id.clone()
        };

        let player_data: Vec<(String, bool)> = {
            let team = if game.team_home.id == team_id { &game.team_home } else { &game.team_away };
            team.players.iter().map(|p| {
                let moves_randomly = p.has_skill_property(NamedProperties::MOVES_RANDOMLY);
                (p.id.clone(), moves_randomly)
            }).collect()
        };

        let mut to_pin: Vec<String> = Vec::new();
        for (player_id, moves_randomly) in &player_data {
            let state = match game.field_model.player_state(player_id) {
                Some(s) => s,
                None => continue,
            };
            if !state.is_active() {
                continue;
            }
            let coord = match game.field_model.player_coordinate(player_id) {
                Some(c) => c,
                None => continue,
            };

            let other_team = if game.team_home.id == other_team_id {
                &game.team_home
            } else {
                &game.team_away
            };
            let adjacent = UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, coord, false);
            let should_pin = !adjacent.is_empty() || (pin_ball_and_chain && *moves_randomly);
            if should_pin {
                to_pin.push(player_id.clone());
            }
        }

        for player_id in &to_pin {
            if let Some(s) = game.field_model.player_state(player_id) {
                game.field_model.set_player_state(player_id, s.change_active(false));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, SkillId, PlayerState, PS_STANDING};
    use ffb_model::model::game::Game;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::model::team::Team;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = Team {
            id: "home".into(), name: "Home".into(), race: "human".into(),
            roster_id: "human".into(), coach: "Coach".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0, assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0,
            team_value: 0, treasury: 0, special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        };
        let away = Team { id: "away".into(), ..home.clone() };
        Game::new(home, away, Rules::Bb2016)
    }

    fn add_player(game: &mut Game, team: &str, id: &str, coord: FieldCoordinate) {
        let player = ffb_model::model::player::Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: std::collections::HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if team == "home" {
            game.team_home.players.push(player);
        } else {
            game.team_away.players.push(player);
        }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
    }

    fn add_player_with_skill(game: &mut Game, team: &str, id: &str, coord: FieldCoordinate, skill: SkillId) {
        let player = ffb_model::model::player::Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: skill, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: std::collections::HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if team == "home" {
            game.team_home.players.push(player);
        } else {
            game.team_away.players.push(player);
        }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
    }

    fn mechanic() -> SetupMechanic { SetupMechanic }

    #[test]
    fn check_setup_empty_team_no_options_is_valid() {
        // No players, no options set → all counts are 0, limits are 0 → valid.
        let mut game = make_game();
        assert!(mechanic().check_setup(&mut game, true));
    }

    #[test]
    fn check_setup_with_swarmers_zero_matches_check_setup() {
        let mut game = make_game();
        let a = mechanic().check_setup(&mut game, true);
        let b = mechanic().check_setup_with_swarmers(&mut game, true, 0);
        assert_eq!(a, b);
    }

    #[test]
    fn pin_players_in_tacklezones_empty_team_is_noop() {
        let mut game = make_game();
        mechanic().pin_players_in_tacklezones(&mut game, "home");
    }

    #[test]
    fn pin_players_in_tacklezones_chain_both_variants_no_panic() {
        let mut game = make_game();
        mechanic().pin_players_in_tacklezones_chain(&mut game, "home", true);
        mechanic().pin_players_in_tacklezones_chain(&mut game, "home", false);
    }

    #[test]
    fn check_setup_options_read_from_game() {
        let mut game = make_game();
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "11");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "3");
        assert!(mechanic().check_setup(&mut game, true));
    }

    #[test]
    fn check_setup_too_many_players_is_invalid() {
        let mut game = make_game();
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "2");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "0");
        // Home half: x=1..8, so place 3 players in home half
        add_player(&mut game, "home", "p1", FieldCoordinate::new(5, 3));
        add_player(&mut game, "home", "p2", FieldCoordinate::new(5, 4));
        add_player(&mut game, "home", "p3", FieldCoordinate::new(5, 5));
        assert!(!mechanic().check_setup(&mut game, true));
    }

    fn setup_errors(game: &Game) -> (Option<String>, Vec<String>) {
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SetupError(p)) =>
                (p.team_id.clone(), p.setup_errors.clone()),
            other => panic!("no setupError dialog: {other:?}"),
        }
    }

    /// NEVER_REACHED bb2016 / bb2020 dialog setupError. Java mechanic/mixed/SetupMechanic.java
    /// (the SetupMechanic of BB2016 and BB2020): too many players on the field (:74-76), too
    /// many in the lower (:92-95) and upper (:96-99) wide zone and too few on the line of
    /// scrimmage with enough available (:101-103) each add a message; :110-113 show
    /// `DialogSetupErrorParameter(team.getId(), messages)` and return false. A legal setup shows
    /// nothing and returns true (:114-116).
    #[test]
    fn an_illegal_setup_shows_the_setup_error_dialog_with_each_message() {
        for (rules, home) in [(Rules::Bb2016, true), (Rules::Bb2020, true), (Rules::Bb2016, false)] {
            let mut game = make_game();
            game.rules = rules;
            game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "2");
            game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "1");
            game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "1");
            let team = if home { "home" } else { "away" };
            // Home half is x 0..12, away half x 13..25; wide zones are y 0..3 and y 11..14.
            let x = if home { 5 } else { 18 };
            add_player(&mut game, team, "p1", FieldCoordinate::new(x, 1));
            add_player(&mut game, team, "p2", FieldCoordinate::new(x + 1, 2));
            add_player(&mut game, team, "p3", FieldCoordinate::new(x, 12));
            add_player(&mut game, team, "p4", FieldCoordinate::new(x + 1, 13));
            assert!(!mechanic().check_setup(&mut game, home), "{rules:?}");
            assert_eq!(game.dialog_id, Some(DialogId::SETUP_ERROR));
            let (team_id, errors) = setup_errors(&game);
            assert_eq!(team_id.as_deref(), Some(team));
            assert_eq!(errors, vec![
                "You placed 4 Players on the field. Maximum are 2 players.".to_string(),
                "You placed 2 Players in the lower wide zone. Only 1 allowed there.".to_string(),
                "You placed 2 Players in the upper wide zone. Only 1 allowed there.".to_string(),
                "You placed 0 Players on the Line of Scrimmage. You have to put 1 there.".to_string(),
            ], "{rules:?} home={home}");
        }
    }

    /// Java mechanic/mixed/SetupMechanic.java: too few players fielded with enough available
    /// (:82-84), or fewer than available (:86-88); the same pair for the line of scrimmage
    /// (:101-103, :105-107); with extra swarmers the maximum message gets its second line
    /// (:77-80). Fixing the setup makes the check pass without a new dialog (:114-116).
    #[test]
    fn the_too_few_players_messages_and_the_swarming_line() {
        use ffb_model::enums::PS_RESERVE;
        // :82-84 and :101-103: 3 available, 1 fielded off the line, maximum 2, line minimum 2.
        let mut game = make_game();
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "2");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "2");
        add_player(&mut game, "home", "p1", FieldCoordinate::new(5, 7));
        for id in ["p2", "p3"] {
            add_player(&mut game, "home", id, FieldCoordinate::new(-1, 0));
            game.field_model.set_player_state(id, PlayerState::new(PS_RESERVE));
        }
        assert!(!mechanic().check_setup(&mut game, true));
        assert_eq!(setup_errors(&game).1, vec![
            "You placed 1 Players on the field. You have to put 2 players on the field (except Keen Players).".to_string(),
            "You placed 0 Players on the Line of Scrimmage. You have to put 2 there.".to_string(),
        ]);
        // The coach fixes it: two on the line of scrimmage (x 12, y 4..10).
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 6));
        game.field_model.set_player_coordinate("p2", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("p2", PlayerState::new(PS_STANDING));
        game.dialog_parameter = None;
        assert!(mechanic().check_setup(&mut game, true));
        assert!(game.dialog_parameter.is_none());

        // :86-88 and :105-107: 2 available, 1 fielded off the line, maximum 11, line minimum 3.
        let mut game = make_game();
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "11");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "3");
        add_player(&mut game, "home", "p1", FieldCoordinate::new(5, 7));
        add_player(&mut game, "home", "p2", FieldCoordinate::new(-1, 0));
        game.field_model.set_player_state("p2", PlayerState::new(PS_RESERVE));
        assert!(!mechanic().check_setup(&mut game, true));
        assert_eq!(setup_errors(&game).1, vec![
            "You placed 1 Players on the field. You have to put all players (except Keen Players) on the field.".to_string(),
            "You placed 0 Players on the Line of Scrimmage. You have to put all your Players there.".to_string(),
        ]);

        // :74-80: one regular player over the maximum while one swarmer is allowed.
        let mut game = make_game();
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "1");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "0");
        add_player(&mut game, "home", "p1", FieldCoordinate::new(5, 7));
        add_player(&mut game, "home", "p2", FieldCoordinate::new(6, 7));
        assert!(!mechanic().check_setup_with_swarmers(&mut game, true, 1));
        assert_eq!(setup_errors(&game).1, vec![
            "You placed 2 Players on the field. Maximum are 2 players.".to_string(),
            "Maximum 1 regular Players and maximum 1 Swarming Players.".to_string(),
        ]);
    }

    #[test]
    fn pin_players_pins_player_adjacent_to_opponent_with_tacklezone() {
        let mut game = make_game();
        // Place home player at (5,5) and away player at (6,5) — adjacent.
        // Both active, away player has tacklezone (default active state).
        add_player(&mut game, "home", "h1", FieldCoordinate::new(5, 5));
        add_player(&mut game, "away", "a1", FieldCoordinate::new(6, 5));

        mechanic().pin_players_in_tacklezones_chain(&mut game, "home", false);

        // Home player should be pinned (inactive).
        let state = game.field_model.player_state("h1").unwrap();
        assert!(!state.is_active(), "Player adjacent to opponent tackle zone should be pinned");
    }

    #[test]
    fn pin_players_does_not_pin_player_not_adjacent_to_opponent() {
        let mut game = make_game();
        // Place home player far from away player.
        add_player(&mut game, "home", "h1", FieldCoordinate::new(3, 3));
        add_player(&mut game, "away", "a1", FieldCoordinate::new(10, 10));

        mechanic().pin_players_in_tacklezones_chain(&mut game, "home", false);

        let state = game.field_model.player_state("h1").unwrap();
        assert!(state.is_active(), "Player not adjacent to any opponent should remain active");
    }

    #[test]
    fn pin_ball_and_chain_pins_moves_randomly_player() {
        let mut game = make_game();
        // Home player with MOVES_RANDOMLY (BallAndChain) at (5,5), no adjacent opponents.
        add_player_with_skill(&mut game, "home", "h1", FieldCoordinate::new(5, 5), SkillId::BallAndChain);

        mechanic().pin_players_in_tacklezones_chain(&mut game, "home", true);

        let state = game.field_model.player_state("h1").unwrap();
        assert!(!state.is_active(), "BallAndChain player should be pinned when pin_ball_and_chain=true");
    }

    #[test]
    fn pin_ball_and_chain_false_does_not_pin_moves_randomly() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "home", "h1", FieldCoordinate::new(5, 5), SkillId::BallAndChain);

        mechanic().pin_players_in_tacklezones_chain(&mut game, "home", false);

        let state = game.field_model.player_state("h1").unwrap();
        assert!(state.is_active(), "BallAndChain player should not be pinned when pin_ball_and_chain=false and no adjacent opponents");
    }
}
