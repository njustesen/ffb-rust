/// 1:1 translation of com.fumbbl.ffb.server.net.commands.InternalServerCommandReplayLoaded.
use super::internal_server_command::InternalServerCommand;

pub struct InternalServerCommandReplayLoaded {
    pub game_id: i64,
    pub replay_to_command_nr: i32,
    pub coach: String,
}

impl InternalServerCommandReplayLoaded {
    pub fn new(game_id: i64, replay_to_command_nr: i32, coach: String) -> Self {
        Self { game_id, replay_to_command_nr, coach }
    }

    pub fn get_replay_to_command_nr(&self) -> i32 {
        self.replay_to_command_nr
    }

    pub fn get_coach(&self) -> &str {
        &self.coach
    }
}

impl InternalServerCommand for InternalServerCommandReplayLoaded {
    fn get_id(&self) -> &'static str {
        // Java NetCommandId.java:43 INTERNAL_SERVER_REPLAY_LOADED("internalServerReplayGameLoaded").
        "internalServerReplayGameLoaded"
    }

    fn get_game_id(&self) -> i64 {
        self.game_id
    }

    /// Java toJsonValue (:41-46): + `replayToCommandNr`, `coach`.
    fn to_json_value(&self) -> serde_json::Value {
        super::internal_server_command::with_fields(self.get_id(), self.game_id, vec![
            ("replayToCommandNr", self.replay_to_command_nr.into()),
            ("coach", self.coach.clone().into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_replay_to_command_nr() {
        let c = InternalServerCommandReplayLoaded::new(1, 42, "c".to_string());
        assert_eq!(c.get_replay_to_command_nr(), 42);
    }

}
