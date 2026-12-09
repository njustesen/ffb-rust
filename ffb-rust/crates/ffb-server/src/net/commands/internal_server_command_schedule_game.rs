/// 1:1 translation of com.fumbbl.ffb.server.net.commands.InternalServerCommandScheduleGame.
use super::internal_server_command::InternalServerCommand;

pub struct InternalServerCommandScheduleGame {
    pub team_home_id: String,
    pub team_away_id: String,
    /// Java `fGameIdListener`: told the new game's id once it is scheduled (AdminServlet's
    /// `/schedule` waits for it).
    game_id_listener: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<i64>>>,
}

impl InternalServerCommandScheduleGame {
    pub fn new(team_home_id: String, team_away_id: String) -> Self {
        Self { team_home_id, team_away_id, game_id_listener: std::sync::Mutex::new(None) }
    }

    /// Java `setGameIdListener`.
    pub fn set_game_id_listener(&mut self, listener: tokio::sync::oneshot::Sender<i64>) {
        self.game_id_listener = std::sync::Mutex::new(Some(listener));
    }

    /// Java `getGameIdListener().setGameId(gameId)` (once; nothing without a listener).
    pub fn notify_game_id(&self, game_id: i64) {
        if let Some(listener) = self.game_id_listener.lock().unwrap().take() {
            let _ = listener.send(game_id);
        }
    }

    pub fn get_team_home_id(&self) -> &str {
        &self.team_home_id
    }

    pub fn get_team_away_id(&self) -> &str {
        &self.team_away_id
    }
}

impl InternalServerCommand for InternalServerCommandScheduleGame {
    fn get_id(&self) -> &'static str {
        "internalServerScheduleGame"
    }

    fn get_game_id(&self) -> i64 {
        0
    }

    /// Java toJsonValue (:51-56): + `teamHomeId`, `teamAwayId`.
    fn to_json_value(&self) -> serde_json::Value {
        super::internal_server_command::with_fields(self.get_id(), 0, vec![
            ("teamHomeId", self.team_home_id.clone().into()),
            ("teamAwayId", self.team_away_id.clone().into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_team_home_id() {
        let c = InternalServerCommandScheduleGame::new("homeTeam".to_string(), "a".to_string());
        assert_eq!(c.get_team_home_id(), "homeTeam");
    }

    #[test]
    fn get_team_away_id() {
        let c = InternalServerCommandScheduleGame::new("h".to_string(), "awayTeam".to_string());
        assert_eq!(c.get_team_away_id(), "awayTeam");
    }

}
