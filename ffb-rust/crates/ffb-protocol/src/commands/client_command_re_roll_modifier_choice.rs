use ffb_model::enums::NetCommandId;
use crate::commands::client_command::ClientCommand;
use crate::net_command::NetCommand;

/// 1:1 translation of upstream `com.fumbbl.ffb.net.commands.ClientCommandReRollModifierChoice`
/// (after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS: 02ec68aa9; 1121 ClientCommandReRollModifierChoice
/// .java). Reports the optional roll modifier skills the coach decided to use. Skills travel by
/// their Java names (the skill factory resolves them in the server).
#[derive(Debug, Clone, Default)]
pub struct ClientCommandReRollModifierChoice {
    /// Java: base-class `ClientCommand.fEntropy`.
    pub entropy: Option<u8>,
    /// Java: `playerId`.
    pub player_id: Option<String>,
    /// Java: `skills` (names).
    pub skills: Vec<String>,
    /// Java: `reRolledAction` (name, e.g. "Dodge").
    pub re_rolled_action: Option<String>,
}

impl ClientCommandReRollModifierChoice {
    pub fn new(player_id: impl Into<String>, skills: Vec<String>, re_rolled_action: impl Into<String>) -> Self {
        Self { entropy: None, player_id: Some(player_id.into()), skills, re_rolled_action: Some(re_rolled_action.into()) }
    }

    /// Java `toJsonValue()` (:57-67): playerId, skillArray, reRolledAction.
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ClientCommand { entropy: self.entropy };
        let mut map = base.base_json_fields(self.get_id());
        map.insert("playerId".to_string(), serde_json::json!(self.player_id));
        map.insert("skillArray".to_string(), serde_json::json!(self.skills));
        map.insert("reRolledAction".to_string(), serde_json::json!(self.re_rolled_action));
        serde_json::Value::Object(map)
    }

    /// Java `initFrom(source, jsonValue)` (:69-86).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ClientCommand::base_from_json(json);
        Self {
            entropy: base.entropy,
            player_id: json.get("playerId").and_then(|v| v.as_str()).map(str::to_string),
            skills: json.get("skillArray").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str()).map(str::to_string).collect())
                .unwrap_or_default(),
            re_rolled_action: json.get("reRolledAction").and_then(|v| v.as_str()).map(str::to_string),
        }
    }
}

impl NetCommand for ClientCommandReRollModifierChoice {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientReRollModifierChoice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FUMBBL replay 1966143 tape command 1184 (a 1121 Java client).
    #[test]
    fn the_java_client_command_round_trips() {
        let java = serde_json::json!({"netCommandId": "clientReRollModifierChoice", "playerId": "18355127",
            "skillArray": ["Break Tackle"], "reRolledAction": "Dodge"});
        let cmd = ClientCommandReRollModifierChoice::from_json(&java);
        assert_eq!(cmd.player_id.as_deref(), Some("18355127"));
        assert_eq!(cmd.skills, vec!["Break Tackle".to_string()]);
        assert_eq!(cmd.re_rolled_action.as_deref(), Some("Dodge"));
        assert_eq!(cmd.to_json_value(), java);
    }
}
