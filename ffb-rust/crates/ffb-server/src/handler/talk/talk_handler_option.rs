/// 1:1 translation of com.fumbbl.ffb.server.handler.talk.TalkHandlerOption.
/// Handles /option command — sets a single game option by ID and value. The trailing
/// `syncGameModel` (when the game has started) is the dispatch's (`talk_dispatch.rs`).
use std::collections::HashSet;
use ffb_model::factory::game_option_factory::GameOptionFactory;
use ffb_model::factory::game_option_id_factory::GameOptionIdFactory;
use ffb_model::model::game::Game;
use crate::handler::talk::talk_handler::TalkHandler;
use crate::handler::talk::talk_requirements::{Client, Environment};

pub struct TalkHandlerOption {
    base: TalkHandler,
}

impl TalkHandlerOption {
    /// Java: `TalkHandlerOption()` — `super("/option", 1, Client.PLAYER, Environment.TEST_GAME)`.
    pub fn new() -> Self {
        let mut commands = HashSet::new();
        commands.insert("/option".to_string());
        Self {
            base: TalkHandler::new(commands, 1, Client::Player, Environment::TestGame, HashSet::new()),
        }
    }

    pub fn base(&self) -> &TalkHandler { &self.base }

    /// Java: `handle(FantasyFootballServer, GameState, String[], Team, Session)` — sets
    /// the game option named by `commands[1]` to `commands[2]`. Returns the info message
    /// Java would have sent via `communication.sendPlayerTalk`, or `None` if the option id
    /// or the resulting option object couldn't be resolved (mirrors the Java early returns).
    pub fn handle(&self, game: &mut Game, commands: &[String]) -> Option<String> {
        let option_name = commands.get(1)?;
        let option_id = GameOptionIdFactory::default().for_name(option_name)?;
        // Java `new GameOptionFactory().createGameOption(optionId)`, `setValue(commands[2])`,
        // `game.getOptions().addOption(gameOption)` (with its mutual exclusions).
        let mut option = GameOptionFactory::new().create_game_option(option_id)?;
        let value = commands.get(2)?;
        option.set_value(value);
        let info = format!("Setting game option {} to value {}.", option.get_id(), option.get_value_as_string());
        game.options.add_option(Some(option));
        Some(info)
    }
}

impl Default for TalkHandlerOption {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::team::Team;

    fn team(name: &str) -> Team {
        Team {
            id: name.into(), name: name.into(), race: "Human".into(), roster_id: "human".into(),
            coach: "Coach".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        }
    }

    fn game() -> Game {
        Game::new(team("Home"), team("Away"), Rules::Bb2025)
    }

    #[test]
    fn handle_sets_option_value() {
        let h = TalkHandlerOption::new();
        let mut g = game();
        let commands = vec!["/option".to_string(), "maxPlayersOnField".to_string(), "11".to_string()];
        let info = h.handle(&mut g, &commands).unwrap();
        assert_eq!(g.options.get("maxPlayersOnField"), Some("11"));
        assert!(info.contains("maxPlayersOnField"));
        assert!(info.contains("11"));
    }

    /// Java TalkHandlerOption: an unknown option is ignored; addOption's mutual exclusion runs.
    #[test]
    fn handle_ignores_unknown_options_and_keeps_the_exclusions() {
        let h = TalkHandlerOption::new();
        let mut g = game();
        let unknown = vec!["/option".to_string(), "noSuchOption".to_string(), "1".to_string()];
        assert!(h.handle(&mut g, &unknown).is_none());
        for (id, v) in [("pilingOnInjuryOnly", "true"), ("pilingOnArmorOnly", "true")] {
            h.handle(&mut g, &["/option".to_string(), id.to_string(), v.to_string()]).unwrap();
        }
        assert_eq!(g.options.get("pilingOnInjuryOnly"), Some("false"));
    }

    #[test]
    fn handle_returns_none_when_option_missing() {
        let h = TalkHandlerOption::new();
        let mut g = game();
        let commands = vec!["/option".to_string(), "maxPlayersOnField".to_string()];
        assert!(h.handle(&mut g, &commands).is_none());
        assert!(g.options.get("maxPlayersOnField").is_none());
    }

    #[test]
    fn handle_returns_none_when_option_id_empty() {
        let h = TalkHandlerOption::new();
        let mut g = game();
        let commands = vec!["/option".to_string(), "".to_string(), "11".to_string()];
        assert!(h.handle(&mut g, &commands).is_none());
    }

    #[test]
    fn handle_overwrites_existing_value() {
        let h = TalkHandlerOption::new();
        let mut g = game();
        g.options.set("turntime", "60");
        let commands = vec!["/option".to_string(), "turntime".to_string(), "90".to_string()];
        h.handle(&mut g, &commands).unwrap();
        assert_eq!(g.options.get("turntime"), Some("90"));
    }
}
