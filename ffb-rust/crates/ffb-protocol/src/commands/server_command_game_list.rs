use ffb_model::model::game_list::GameList;
use ffb_model::enums::NetCommandId;
use crate::commands::server_command::ServerCommand;
use crate::net_command::NetCommand;

/// 1:1 translation of `com.fumbbl.ffb.net.commands.ServerCommandGameList`.
/// Sends the lobby game list to the client.
#[derive(Debug, Clone, Default)]
pub struct ServerCommandGameList {
    /// Java: base-class `ServerCommand.fCommandNr`.
    pub command_nr: i32,
    /// Java: `fGameList` — the list of available games (`null` when unset: no key).
    pub game_list: Option<GameList>,
}

impl ServerCommandGameList {
    pub fn new(game_list: GameList) -> Self { Self { command_nr: 0, game_list: Some(game_list) } }
    pub fn get_game_list(&self) -> Option<&GameList> { self.game_list.as_ref() }

    /// Java: `isReplayable()`.
    pub fn is_replayable(&self) -> bool {
        false
    }

    /// Java: `ServerCommandGameList.toJsonValue()` (:46-48) -- the list as `GameList.toJsonValue()`
    /// when there is one.
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ServerCommand { command_nr: self.command_nr };
        let mut map = base.base_json_fields(self.get_id());
        if let Some(game_list) = &self.game_list {
            map.insert("gameList".to_string(), game_list.to_json_value());
        }
        serde_json::Value::Object(map)
    }

    /// Java: `ServerCommandGameList.initFrom(source, jsonValue)` (:56-60): absent → null.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ServerCommand::base_from_json(json);
        let game_list = json.get("gameList").filter(|v| v.is_object()).map(GameList::from_json);
        Self { command_nr: base.command_nr, game_list }
    }
}

impl NetCommand for ServerCommandGameList {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ServerGameList
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_stored() {
        let cmd = ServerCommandGameList::new(GameList::default());
        let _ = cmd.get_game_list();
    }

    #[test]
    fn get_id_is_server_game_list() {
        assert_eq!(ServerCommandGameList::default().get_id(), NetCommandId::ServerGameList);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_game_list() {
        let mut cmd = ServerCommandGameList::new(GameList::default());
        cmd.command_nr = 2;
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "serverGameList");
        assert_eq!(json["commandNr"], 2);
        assert!(json.get("gameList").is_some());
    }

    #[test]
    fn round_trip_with_entries() {
        use ffb_model::model::game_list_entry::GameListEntry;
        let mut list = GameList::default();
        list.add(GameListEntry::default());
        let mut cmd = ServerCommandGameList::new(list);
        cmd.command_nr = 9;
        let json = cmd.to_json_value();
        let restored = ServerCommandGameList::from_json(&json);
        assert_eq!(restored.command_nr, 9);
        assert_eq!(restored.game_list.map(|l| l.len()), Some(1));
    }

    /// Java :46-48 / :56-60: no list, no key; read back as none.
    #[test]
    fn round_trip_without_a_game_list() {
        let cmd = ServerCommandGameList::default();
        let json = cmd.to_json_value();
        assert!(json.get("gameList").is_none());
        assert!(ServerCommandGameList::from_json(&json).game_list.is_none());
    }
}
