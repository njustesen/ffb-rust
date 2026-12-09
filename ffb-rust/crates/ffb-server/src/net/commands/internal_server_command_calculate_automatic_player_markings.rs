/// 1:1 translation of com.fumbbl.ffb.server.net.commands.InternalServerCommandCalculateAutomaticPlayerMarkings.
use ffb_engine::marking::auto_marking_config::AutoMarkingConfig;
use ffb_model::model::game::Game;
use super::internal_server_command::InternalServerCommand;

pub struct InternalServerCommandCalculateAutomaticPlayerMarkings {
    /// Java: `autoMarkingConfig` — a real, already-parsed config.
    pub auto_marking_config: AutoMarkingConfig,
    pub index: i32,
    /// Java: `game` — the full `Game` model. `Game` derives serde, so it round-trips via
    /// serde rather than a hand-rolled `to_json_value`/`from_json` pair (same convention as
    /// `ClientCommandLoadAutomaticPlayerMarkings`'s `game` field).
    pub game: Game,
}

impl InternalServerCommandCalculateAutomaticPlayerMarkings {
    /// Java constructor order: `(autoMarkingConfig, index, game)`.
    pub fn new(auto_marking_config: AutoMarkingConfig, index: i32, game: Game) -> Self {
        Self { auto_marking_config, index, game }
    }

    /// Java: `getAutoMarkingConfig()`.
    pub fn get_auto_marking_config(&self) -> &AutoMarkingConfig {
        &self.auto_marking_config
    }

    pub fn get_index(&self) -> i32 {
        self.index
    }

    /// Java: `getGame()`.
    pub fn get_game(&self) -> &Game {
        &self.game
    }
}

impl InternalServerCommand for InternalServerCommandCalculateAutomaticPlayerMarkings {
    fn get_id(&self) -> &'static str {
        "internalCalculateAutomaticPlayerMarkings"
    }

    fn get_game_id(&self) -> i64 {
        0
    }

    /// Java toJsonValue (:47-52): + `autoMarkingConfig`, `game` (Game.toJsonValue), `selectedIndex`.
    fn to_json_value(&self) -> serde_json::Value {
        super::internal_server_command::with_fields(self.get_id(), 0, vec![
            ("autoMarkingConfig", self.auto_marking_config.to_json_value()),
            ("game", self.game.to_json_value().unwrap_or(serde_json::Value::Null)),
            ("selectedIndex", self.index.into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::team::Team;

    fn team(id: &str) -> Team {
        Team {
            id: id.into(), name: id.into(), race: "Human".into(), roster_id: "human".into(),
            coach: "coach".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        }
    }

    fn game() -> Game {
        Game::new(team("home"), team("away"), Rules::Bb2025)
    }

    fn config() -> AutoMarkingConfig {
        let mut c = AutoMarkingConfig::new();
        c.set_separator("/");
        c
    }

    #[test]
    fn get_index() {
        let c = InternalServerCommandCalculateAutomaticPlayerMarkings::new(config(), 3, game());
        assert_eq!(c.get_index(), 3);
    }

    #[test]
    fn get_auto_marking_config() {
        let c = InternalServerCommandCalculateAutomaticPlayerMarkings::new(config(), 0, game());
        assert_eq!(c.get_auto_marking_config().get_separator(), "/");
    }

    #[test]
    fn get_game_returns_carried_game() {
        let c = InternalServerCommandCalculateAutomaticPlayerMarkings::new(config(), 0, game());
        assert_eq!(c.get_game().team_home.id, "home");
    }
}
