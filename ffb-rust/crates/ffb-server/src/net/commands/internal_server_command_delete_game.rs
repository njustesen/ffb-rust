/// 1:1 translation of com.fumbbl.ffb.server.net.commands.InternalServerCommandDeleteGame.
use super::internal_server_command::InternalServerCommand;

pub struct InternalServerCommandDeleteGame {
    pub game_id: i64,
    pub with_games_info: bool,
}

impl InternalServerCommandDeleteGame {
    pub fn new(game_id: i64, with_games_info: bool) -> Self {
        Self { game_id, with_games_info }
    }

    pub fn is_with_games_info(&self) -> bool {
        self.with_games_info
    }
}

impl InternalServerCommand for InternalServerCommandDeleteGame {
    fn get_id(&self) -> &'static str {
        "internalServerDeleteGame"
    }

    fn get_game_id(&self) -> i64 {
        self.game_id
    }

    /// Java toJsonValue (:37-41): + `withGamesInfo`.
    fn to_json_value(&self) -> serde_json::Value {
        super::internal_server_command::with_fields(self.get_id(), self.game_id,
            vec![("withGamesInfo", self.with_games_info.into())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_with_games_info() {
        let c = InternalServerCommandDeleteGame::new(1, true);
        assert!(c.is_with_games_info());
    }

}
