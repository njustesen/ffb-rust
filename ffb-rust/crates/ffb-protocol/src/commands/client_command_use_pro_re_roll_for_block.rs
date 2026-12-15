use ffb_model::enums::NetCommandId;
use crate::commands::client_command::ClientCommand;
use crate::net_command::NetCommand;

/// 1:1 translation of `com.fumbbl.ffb.net.commands.ClientCommandUseProReRollForBlock`.
/// Sent when Pro skill re-roll is used for a specific block die.
#[derive(Debug, Clone, Default)]
pub struct ClientCommandUseProReRollForBlock {
    /// Java: base-class `ClientCommand.fEntropy`.
    pub entropy: Option<u8>,
    /// Java: `proIndex`
    pub pro_index: i32,
    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n321, 1121 ClientCommandUseProReRollForBlock.java:18-31):
    /// Pro or a Pro composition with fallback re-rolls; null defaults to Pro. Written only when
    /// set, so a 3.2.0 command is unchanged.
    pub re_roll_source: Option<String>,
    /// §U1.7: the command is upstream's (1121 / head :51 `RE_ROLL_SOURCE.addTo` writes the key
    /// always, `null` when unset); read from the key's presence. 3.2.0 has no such key.
    pub upstream_form: bool,
}

impl ClientCommandUseProReRollForBlock {
    pub fn new(pro_index: i32) -> Self { Self { entropy: None, pro_index, re_roll_source: None, upstream_form: false } }
    pub fn get_pro_index(&self) -> i32 { self.pro_index }

    /// Java: `ClientCommandUseProReRollForBlock.toJsonValue()` (calls `super.toJsonValue()` first).
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ClientCommand { entropy: self.entropy };
        let mut map = base.base_json_fields(self.get_id());
        map.insert("proIndex".to_string(), serde_json::json!(self.pro_index));
        if self.upstream_form || self.re_roll_source.is_some() {
            map.insert("reRollSource".to_string(), serde_json::json!(self.re_roll_source));
        }
        serde_json::Value::Object(map)
    }

    /// Java: `ClientCommandUseProReRollForBlock.initFrom(source, jsonValue)`.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ClientCommand::base_from_json(json);
        Self {
            entropy: base.entropy,
            pro_index: json.get("proIndex").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            re_roll_source: json.get("reRollSource").and_then(|v| v.as_str()).map(str::to_owned),
            upstream_form: json.get("reRollSource").is_some(),
        }
    }
}

impl NetCommand for ClientCommandUseProReRollForBlock {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientUseProReRollForBlock
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_stored() {
        assert_eq!(ClientCommandUseProReRollForBlock::new(2).get_pro_index(), 2);
    }
    #[test]
    fn default_zero() {
        assert_eq!(ClientCommandUseProReRollForBlock::default().pro_index, 0);
    }

    #[test]
    fn get_id_is_client_use_pro_re_roll_for_block() {
        assert_eq!(ClientCommandUseProReRollForBlock::new(0).get_id(), NetCommandId::ClientUseProReRollForBlock);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_pro_index() {
        let cmd = ClientCommandUseProReRollForBlock::new(2);
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "clientUseProReRollForBlock");
        assert_eq!(json["proIndex"], 2);
    }

    #[test]
    fn round_trip_with_index_and_entropy() {
        let mut cmd = ClientCommandUseProReRollForBlock::new(3);
        cmd.entropy = Some(6);
        let json = cmd.to_json_value();
        let restored = ClientCommandUseProReRollForBlock::from_json(&json);
        assert_eq!(restored.entropy, Some(6));
        assert_eq!(restored.pro_index, 3);
    }

    /// 1121 ClientCommandUseProReRollForBlock toJsonValue / initFrom (:48-60): RE_ROLL_SOURCE.
    #[test]
    fn re_roll_source_round_trips_and_is_absent_when_unset() {
        let mut cmd = ClientCommandUseProReRollForBlock::new(1);
        assert!(cmd.to_json_value().get("reRollSource").is_none());
        cmd.re_roll_source = Some("Pro Team ReRoll".into());
        let restored = ClientCommandUseProReRollForBlock::from_json(&cmd.to_json_value());
        assert_eq!(restored.re_roll_source.as_deref(), Some("Pro Team ReRoll"));
    }

    /// §U1.7, head ClientCommandUseProReRollForBlock :51: a plain Pro re-roll from the head client
    /// carries `"reRollSource": null`, and Rust writes it back so.
    #[test]
    fn a_head_null_re_roll_source_round_trips() {
        let head = serde_json::json!({"netCommandId": "clientUseProReRollForBlock", "entropy": 1,
            "proIndex": 3, "reRollSource": null});
        let cmd = ClientCommandUseProReRollForBlock::from_json(&head);
        assert!(cmd.re_roll_source.is_none());
        assert_eq!(cmd.to_json_value(), head);
    }

    #[test]
    fn round_trip_with_default_index() {
        let cmd = ClientCommandUseProReRollForBlock::default();
        let json = cmd.to_json_value();
        let restored = ClientCommandUseProReRollForBlock::from_json(&json);
        assert_eq!(restored.pro_index, 0);
    }
}
