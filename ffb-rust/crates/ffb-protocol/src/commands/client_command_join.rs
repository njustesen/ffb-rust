/// 1:1 translation of com.fumbbl.ffb.net.commands.ClientCommandJoin.
use ffb_model::enums::NetCommandId;
use ffb_model::model::ClientMode;
use crate::commands::client_command::ClientCommand;
use crate::net_command::NetCommand;

#[derive(Debug, Clone, Default)]
pub struct ClientCommandJoin {
    /// Java: base-class `ClientCommand.fEntropy`.
    pub entropy: Option<u8>,
    /// Java: `fCoach`
    pub coach: Option<String>,
    /// Java: `fPassword`
    pub password: Option<String>,
    /// Java: `fGameName`
    pub game_name: Option<String>,
    /// Java: `fTeamId`
    pub team_id: Option<String>,
    /// Java: `fTeamName`
    pub team_name: Option<String>,
    /// Java: `fGameId`
    pub game_id: i64,
    /// Java: `fClientMode`
    pub client_mode: Option<ClientMode>,
    /// §U1.7: upstream's `protocolVersion` / `clientName` / `clientVersion` (row n290); `None` on
    /// the 3.2.0 wire, which has none of the three keys.
    pub client_info: Option<JoinClientInfo>,
}

/// §U1.7, upstream_delta.csv row n290 (head ClientCommandJoin :131-133 / :147-149,
/// ClientCommandJoinReplay :64-66 / :76-78): what the client tells the server about itself. Java
/// (JsonStringOption.addTo) writes the three keys always, `null` when unset; the 3.2.0 client
/// knows none of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JoinClientInfo {
    pub protocol_version: Option<String>,
    pub client_name: Option<String>,
    pub client_version: Option<String>,
}

impl JoinClientInfo {
    pub const KEYS: [&'static str; 3] = ["protocolVersion", "clientName", "clientVersion"];

    /// The three fields when the JSON names any of them (an upstream client), else `None`.
    pub fn from_json(json: &serde_json::Value) -> Option<Self> {
        if !Self::KEYS.iter().any(|k| json.get(k).is_some()) {
            return None;
        }
        let s = |k: &str| json.get(k).and_then(|v| v.as_str()).map(String::from);
        Some(Self { protocol_version: s("protocolVersion"), client_name: s("clientName"), client_version: s("clientVersion") })
    }

    /// Java's addTo of the three, in order.
    pub fn add_to(&self, map: &mut serde_json::Map<String, serde_json::Value>) {
        map.insert("protocolVersion".to_string(), serde_json::json!(self.protocol_version));
        map.insert("clientName".to_string(), serde_json::json!(self.client_name));
        map.insert("clientVersion".to_string(), serde_json::json!(self.client_version));
    }
}

impl ClientCommandJoin {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java: `getCoach()`
    pub fn get_coach(&self) -> Option<&str> {
        self.coach.as_deref()
    }

    /// Java: `getPassword()`
    pub fn get_password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    /// Java: `getGameName()`
    pub fn get_game_name(&self) -> Option<&str> {
        self.game_name.as_deref()
    }

    /// Java: `getTeamId()`
    pub fn get_team_id(&self) -> Option<&str> {
        self.team_id.as_deref()
    }

    /// Java: `getTeamName()`
    pub fn get_team_name(&self) -> Option<&str> {
        self.team_name.as_deref()
    }

    /// Java: `getGameId()`
    pub fn get_game_id(&self) -> i64 {
        self.game_id
    }

    /// Java: `getClientMode()`
    pub fn get_client_mode(&self) -> Option<&ClientMode> {
        self.client_mode.as_ref()
    }

    /// Java: `ClientCommandJoin.toJsonValue()`.
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ClientCommand { entropy: self.entropy };
        let mut map = base.base_json_fields(self.get_id());
        if let Some(client_mode) = self.client_mode {
            map.insert("clientMode".to_string(), serde_json::json!(client_mode.get_name()));
        }
        map.insert("coach".to_string(), serde_json::json!(self.coach));
        map.insert("password".to_string(), serde_json::json!(self.password));
        map.insert("gameId".to_string(), serde_json::json!(self.game_id));
        map.insert("gameName".to_string(), serde_json::json!(self.game_name));
        map.insert("teamId".to_string(), serde_json::json!(self.team_id));
        map.insert("teamName".to_string(), serde_json::json!(self.team_name));
        if let Some(info) = &self.client_info {
            info.add_to(&mut map);
        }
        serde_json::Value::Object(map)
    }

    /// Java: `ClientCommandJoin.initFrom(source, jsonValue)`.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ClientCommand::base_from_json(json);
        Self {
            entropy: base.entropy,
            client_mode: json.get("clientMode").and_then(|v| v.as_str()).and_then(ClientMode::for_name),
            coach: json.get("coach").and_then(|v| v.as_str()).map(String::from),
            password: json.get("password").and_then(|v| v.as_str()).map(String::from),
            game_id: json.get("gameId").and_then(|v| v.as_i64()).unwrap_or(0),
            game_name: json.get("gameName").and_then(|v| v.as_str()).map(String::from),
            team_id: json.get("teamId").and_then(|v| v.as_str()).map(String::from),
            team_name: json.get("teamName").and_then(|v| v.as_str()).map(String::from),
            client_info: JoinClientInfo::from_json(json),
        }
    }
}

impl NetCommand for ClientCommandJoin {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientJoin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_game_id_is_zero() {
        let cmd = ClientCommandJoin::new();
        assert_eq!(cmd.get_game_id(), 0);
    }

    #[test]
    fn stores_coach_and_game_id() {
        let cmd = ClientCommandJoin {
            coach: Some("TestCoach".to_string()),
            game_id: 42,
            ..Default::default()
        };
        assert_eq!(cmd.get_coach(), Some("TestCoach"));
        assert_eq!(cmd.get_game_id(), 42);
    }

    #[test]
    fn team_id_stored() {
        let cmd = ClientCommandJoin {
            team_id: Some("team-abc".to_string()),
            ..Default::default()
        };
        assert_eq!(cmd.get_team_id(), Some("team-abc"));
    }

    #[test]
    fn get_id_is_client_join() {
        assert_eq!(ClientCommandJoin::new().get_id(), NetCommandId::ClientJoin);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_client_mode() {
        let cmd = ClientCommandJoin {
            client_mode: Some(ClientMode::PLAYER),
            ..Default::default()
        };
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "clientJoin");
        assert_eq!(json["clientMode"], "player");
    }

    #[test]
    fn round_trip_with_all_fields_and_entropy() {
        let cmd = ClientCommandJoin {
            entropy: Some(1),
            coach: Some("Coach".to_string()),
            password: Some("pw".to_string()),
            game_name: Some("Game1".to_string()),
            team_id: Some("t1".to_string()),
            team_name: Some("Team1".to_string()),
            game_id: 77,
            client_mode: Some(ClientMode::SPECTATOR),
            client_info: None,
        };
        let json = cmd.to_json_value();
        let restored = ClientCommandJoin::from_json(&json);
        assert_eq!(restored.entropy, Some(1));
        assert_eq!(restored.get_coach(), Some("Coach"));
        assert_eq!(restored.get_password(), Some("pw"));
        assert_eq!(restored.get_game_name(), Some("Game1"));
        assert_eq!(restored.get_team_id(), Some("t1"));
        assert_eq!(restored.get_team_name(), Some("Team1"));
        assert_eq!(restored.get_game_id(), 77);
        assert_eq!(restored.get_client_mode(), Some(&ClientMode::SPECTATOR));
    }

    /// §U1.7, head ClientCommandJoin :131-133 / :147-149: the three client keys round-trip (null
    /// when unset), and a 3.2.0 join carries none of them.
    #[test]
    fn the_head_client_info_round_trips_and_3_2_0_has_none() {
        let head = serde_json::json!({"netCommandId": "clientJoin", "clientMode": "player", "coach": "c",
            "password": "p", "gameId": 0, "gameName": "g", "teamId": null, "teamName": null,
            "protocolVersion": "1", "clientName": "ffb-client", "clientVersion": null});
        let cmd = ClientCommandJoin::from_json(&head);
        assert_eq!(cmd.client_info.as_ref().unwrap().client_name.as_deref(), Some("ffb-client"));
        assert_eq!(cmd.to_json_value(), head);
        let old = ClientCommandJoin::default().to_json_value();
        assert!(JoinClientInfo::KEYS.iter().all(|k| old.get(k).is_none()));
    }

    #[test]
    fn round_trip_default() {
        let cmd = ClientCommandJoin::default();
        let json = cmd.to_json_value();
        let restored = ClientCommandJoin::from_json(&json);
        assert!(restored.coach.is_none());
        assert!(restored.client_mode.is_none());
        assert_eq!(restored.game_id, 0);
    }
}
