// 1:1 translation of com.fumbbl.ffb.server.util.UtilServerStartGame.
//
// Translated methods:
//   add_default_game_options(game) — sets game options for standalone/dev mode
//
// Skipped (touch DB / WebSocket / SessionManager / SequenceGenerator):
//   joinGameAsPlayerAndCheckIfReadyToStart,
//   sendServerJoin, sendUserSettings, startGame

use ffb_model::model::game::Game;

/// Option key constants: Java GameOptionId names (the ffb-model ids, e.g. "pitchUrl").
pub mod opt {
    pub use ffb_model::option::game_option_id::*;
}

pub struct UtilServerStartGame;

impl UtilServerStartGame {
    /// Java: UtilServerStartGame.addDefaultGameOptions(GameState pGameState)
    ///
    /// Populates `game.options` with the default option values used in standalone
    /// (development) mode.  Only the options that are commented-in in the Java
    /// source are set here.
    pub fn add_default_game_options(game: &mut Game) {
        game.options.set(
            opt::PITCH_URL,
            "http://localhost:2224/icons/pitches/fumbblcup.zip",
        );
        game.options.set(opt::WIZARD_AVAILABLE, "true");
        game.options.set(opt::INDUCEMENT_IGORS_MAX, "9");
        game.options.set(opt::INDUCEMENT_APOS_MAX, "9");
        game.options.set(opt::MVP_NOMINATIONS, "6");
        game.options.set(opt::RULESVERSION, "BB2025");
        game.options.set(opt::INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG, "false");
        game.options.set(opt::INDUCEMENT_PRAYERS_MAX, "3");
        game.options.set(opt::INDUCEMENT_PRAYERS_COST, "30000");
        game.options.set(opt::CLAW_DOES_NOT_STACK, "false");
        game.options.set(opt::ALLOW_STAFF_ON_BOTH_TEAMS, "true");
        game.options.set(opt::ALLOW_BALL_AND_CHAIN_RE_ROLL, "true");
        game.options.set(opt::ENABLE_TACKLEZONE_OVERLAYS, "true");
        game.options.set(opt::INDUCEMENT_BRIBES_REDUCED_MAX, "5");
        game.options.set(opt::INDUCEMENT_CHEFS_REDUCED_MAX, "5");
        game.options.set(opt::MB_STACKS_AGAINST_CHAINSAW, "true");
        game.options.set(opt::FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.options.set(opt::PETTY_CASH_AFFECTS_TV, "true");
        // §U1.8 DIVING_CATCH_CHOICE (c9f8dc6b4 "Implement DC NAF recommendation", master 08-28;
        // u14head UtilServerStartGame.java:322-324): local games' bombs explode on an empty square.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::DIVING_CATCH_CHOICE) {
            game.options.set(opt::BOMB_BOUNCES_ON_EMPTY_SQUARES, "false");
        }
        // §U1.5 BRETONNIAN_PASTRIES n389 (40bd49f83, u14head UtilServerStartGame.java:325-327):
        // local test games may buy up to 5 Bretonnian Pastries.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::BRETONNIAN_PASTRIES) {
            game.options.set(opt::INDUCEMENT_BRETONNIAN_PASTRIES_MAX, "5");
        }
    }
}

impl Default for UtilServerStartGame {
    fn default() -> Self {
        Self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::opt;
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;
    use ffb_model::model::team::Team;

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "coach".into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0,
            bloodweiser_kegs: 0,
            riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn empty_game() -> Game {
        Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025)
    }

    #[test]
    fn add_default_game_options_sets_rulesversion() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert_eq!(game.options.get(opt::RULESVERSION), Some("BB2025"));
    }

    #[test]
    fn add_default_game_options_sets_wizard_available() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert!(game.options.is_enabled(opt::WIZARD_AVAILABLE));
    }

    #[test]
    fn add_default_game_options_sets_mvp_nominations() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert_eq!(game.options.get_int(opt::MVP_NOMINATIONS), Some(6));
    }

    #[test]
    fn add_default_game_options_prayers_not_available_for_underdog() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert!(!game.options.is_enabled(opt::INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG));
    }

    #[test]
    fn add_default_game_options_bribes_reduced_max_is_5() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert_eq!(game.options.get_int(opt::INDUCEMENT_BRIBES_REDUCED_MAX), Some(5));
    }

    #[test]
    fn add_default_game_options_allow_staff_on_both_teams() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert!(game.options.is_enabled(opt::ALLOW_STAFF_ON_BOTH_TEAMS));
    }

    #[test]
    fn add_default_game_options_claw_does_not_stack_false() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert!(!game.options.is_enabled(opt::CLAW_DOES_NOT_STACK));
    }

    #[test]
    fn add_default_game_options_prayer_cost() {
        let mut game = empty_game();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert_eq!(game.options.get_int(opt::INDUCEMENT_PRAYERS_COST), Some(30000));
    }

    /// §U1.5 BRETONNIAN_PASTRIES n389: u14head UtilServerStartGame.java:325-327 sets
    /// INDUCEMENT_BRETONNIAN_PASTRIES_MAX to 5 for local games; 3.2.0 has no such option.
    #[test]
    fn local_games_allow_five_pastries_from_the_switch_on() {
        let mut game = empty_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert_eq!(game.options.get(opt::INDUCEMENT_BRETONNIAN_PASTRIES_MAX), None);
        let mut game = empty_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::newest();
        UtilServerStartGame::add_default_game_options(&mut game);
        assert_eq!(game.options.get_int(opt::INDUCEMENT_BRETONNIAN_PASTRIES_MAX), Some(5));
    }

    /// §U1.8, DIVING_CATCH_CHOICE (c9f8dc6b4, master 08-28; u14head UtilServerStartGame.java:322-324):
    /// local games set bombBouncesOnEmptySquares to false, so a bb2025 bomb landing on an empty
    /// square explodes there (StepInitBomb :188-191); 3.2.0 leaves the factory default true.
    #[test]
    fn local_games_bombs_do_not_bounce_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, want) in [(ServerRevision::base(), None), (ServerRevision::at("2026-08-27").unwrap(), None),
                            (ServerRevision::at("c9f8dc6b4").unwrap(), Some("false")),
                            (ServerRevision::at("u14head").unwrap(), Some("false"))] {
            let mut game = empty_game();
            game.server_revision = rev;
            UtilServerStartGame::add_default_game_options(&mut game);
            assert_eq!(game.options.get(opt::BOMB_BOUNCES_ON_EMPTY_SQUARES), want, "{}", rev.tag());
        }
    }
}
