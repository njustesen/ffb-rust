use ffb_model::enums::{NetCommandId, PlayerState, SeriousInjuryKind};
use crate::commands::client_command::ClientCommand;
use crate::net_command::NetCommand;

/// 1:1 translation of `com.fumbbl.ffb.net.commands.ClientCommandApothecaryChoice`.
/// Sent when a coach makes an apothecary decision for an injured player.
#[derive(Debug, Clone)]
pub struct ClientCommandApothecaryChoice {
    /// Java: base-class `ClientCommand.fEntropy`.
    pub entropy: Option<u8>,
    /// Java: `fPlayerId`
    pub player_id: Option<String>,
    /// Java: `fPlayerState`
    pub player_state: Option<PlayerState>,
    /// Java: `oldPlayerState`
    pub old_player_state: Option<PlayerState>,
    /// Java: `fSeriousInjury`
    pub serious_injury: Option<SeriousInjuryKind>,
    /// Upstream `choiceNewInjury` (§U1.5 APOTHECARY_CHOICE_FROM_DIALOG, aa579730e / a02ae611c,
    /// merged 294f6a58e 2026-10-27; 1121 `ClientCommandApothecaryChoice.java:15-16`): the client
    /// names only old or new, the server takes the injury from its dialog. Not part of the 3.2.0
    /// wire format; read when present, written only when set.
    pub choice_new_injury: Option<bool>,
}

impl Default for ClientCommandApothecaryChoice {
    fn default() -> Self {
        Self {
            entropy: None,
            player_id: None,
            player_state: None,
            old_player_state: None,
            serious_injury: None,
            choice_new_injury: None,
        }
    }
}

impl ClientCommandApothecaryChoice {
    pub fn new() -> Self { Self::default() }

    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_player_state(&self) -> Option<PlayerState> { self.player_state }
    pub fn get_old_player_state(&self) -> Option<PlayerState> { self.old_player_state }
    pub fn get_serious_injury(&self) -> Option<SeriousInjuryKind> { self.serious_injury }

    /// Java: `ClientCommandApothecaryChoice.toJsonValue()` (calls `super.toJsonValue()` first).
    /// NOTE: Java's `PLAYER_STATE`/`PLAYER_STATE_OLD` options (`JsonPlayerStateOption`) serialize
    /// `PlayerState` as its raw `int` id (`UtilJson.toPlayerState`/`toJsonValue`), matching the
    /// Rust `PlayerState(u32)` newtype's `.id()`. `SERIOUS_INJURY` is a `JsonEnumWithNameOption`
    /// in Java (serializes via the edition-specific `SeriousInjury.getName()`, e.g. "Head Injury
    /// (-AV)"), but the Rust `SeriousInjuryKind` is a flattened, edition-agnostic engine enum with
    /// no such display-name mapping and no `.name()/.from_name()` pair — it does derive
    /// Serialize/Deserialize, so `serde_json::to_value`/`from_value` is used instead (round-trips
    /// self-consistently but does not match Java's wire string).
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ClientCommand { entropy: self.entropy };
        let mut map = base.base_json_fields(self.get_id());
        if let Some(player_id) = &self.player_id {
            map.insert("playerId".to_string(), serde_json::json!(player_id));
        }
        // §U1.7: the upstream form (1121 / head ClientCommandApothecaryChoice.toJsonValue :42-47)
        // has playerId and choiceNewInjury only; the 3.2.0 injury fields are gone from it.
        if let Some(choice_new_injury) = self.choice_new_injury {
            map.insert("choiceNewInjury".to_string(), serde_json::json!(choice_new_injury));
            return serde_json::Value::Object(map);
        }
        if let Some(player_state) = self.player_state {
            map.insert("playerState".to_string(), serde_json::json!(player_state.id()));
        }
        // Java :59 IJsonOption.SERIOUS_INJURY: SeriousInjury.getName().
        if let Some(serious_injury) = self.serious_injury {
            map.insert("seriousInjury".to_string(),
                serde_json::json!(serious_injury.java_name().unwrap_or(serious_injury.name())));
        }
        if let Some(old_player_state) = self.old_player_state {
            map.insert("playerStateOld".to_string(), serde_json::json!(old_player_state.id()));
        }
        // Java addTo writes an unset value as null; the key is never left out.
        for key in ["playerState", "seriousInjury", "playerStateOld"] {
            map.entry(key.to_string()).or_insert(serde_json::Value::Null);
        }
        serde_json::Value::Object(map)
    }

    /// Java: `ClientCommandApothecaryChoice.initFrom(source, jsonValue)`.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ClientCommand::base_from_json(json);
        Self {
            entropy: base.entropy,
            player_id: json.get("playerId").and_then(|v| v.as_str()).map(|s| s.to_string()),
            player_state: json.get("playerState").and_then(|v| v.as_u64()).map(|v| PlayerState::new(v as u32)),
            old_player_state: json.get("playerStateOld").and_then(|v| v.as_u64()).map(|v| PlayerState::new(v as u32)),
            // Java :69: the SeriousInjury of that name.
            serious_injury: json.get("seriousInjury").and_then(|v| v.as_str())
                .and_then(|s| SeriousInjuryKind::from_java_name(s).or_else(|| SeriousInjuryKind::from_name(s))),
            choice_new_injury: json.get("choiceNewInjury").and_then(|v| v.as_bool()),
        }
    }
}

impl NetCommand for ClientCommandApothecaryChoice {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientApothecaryChoice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_all_none() {
        let cmd = ClientCommandApothecaryChoice::new();
        assert!(cmd.player_id.is_none());
        assert!(cmd.player_state.is_none());
        assert!(cmd.old_player_state.is_none());
        assert!(cmd.serious_injury.is_none());
    }

    #[test]
    fn fields_accessible() {
        let mut cmd = ClientCommandApothecaryChoice::new();
        cmd.player_id = Some("p1".into());
        cmd.serious_injury = Some(SeriousInjuryKind::Dead);
        assert_eq!(cmd.get_player_id(), Some("p1"));
        assert_eq!(cmd.get_serious_injury(), Some(SeriousInjuryKind::Dead));
    }

    #[test]
    fn get_id_is_client_apothecary_choice() {
        assert_eq!(ClientCommandApothecaryChoice::new().get_id(), NetCommandId::ClientApothecaryChoice);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_player_state() {
        let mut cmd = ClientCommandApothecaryChoice::new();
        cmd.player_state = Some(PlayerState::new(3));
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "clientApothecaryChoice");
        assert_eq!(json["playerState"], 3);
    }

    #[test]
    fn round_trip_with_populated_fields() {
        let mut cmd = ClientCommandApothecaryChoice::new();
        cmd.entropy = Some(6);
        cmd.player_id = Some("p1".into());
        cmd.player_state = Some(PlayerState::new(7));
        cmd.old_player_state = Some(PlayerState::new(2));
        cmd.serious_injury = Some(SeriousInjuryKind::Dead);
        let json = cmd.to_json_value();
        let restored = ClientCommandApothecaryChoice::from_json(&json);
        assert_eq!(restored.entropy, Some(6));
        assert_eq!(restored.player_id.as_deref(), Some("p1"));
        assert_eq!(restored.player_state, Some(PlayerState::new(7)));
        assert_eq!(restored.old_player_state, Some(PlayerState::new(2)));
        assert_eq!(restored.serious_injury, Some(SeriousInjuryKind::Dead));
    }

    /// Java ClientCommandApothecaryChoice :59/:69: IJsonOption.SERIOUS_INJURY writes and reads
    /// SeriousInjury.getName(), as the GUI sends it (FUMBBL 1965838).
    #[test]
    fn the_serious_injury_is_java_s_name() {
        let json = serde_json::json!({"netCommandId": "clientApothecaryChoice", "playerId": "p1",
            "playerState": 7, "seriousInjury": "Seriously Hurt (MNG)", "playerStateOld": 7});
        let cmd = ClientCommandApothecaryChoice::from_json(&json);
        assert_eq!(cmd.serious_injury, Some(SeriousInjuryKind::SeriouslyHurt));
        assert_eq!(cmd.to_json_value()["seriousInjury"], "Seriously Hurt (MNG)");
    }

    /// §U1.7, head ClientCommandApothecaryChoice.toJsonValue :42-47: playerId + choiceNewInjury,
    /// no playerState / seriousInjury / playerStateOld keys; the 3.2.0 form keeps its three nulls.
    #[test]
    fn the_head_form_is_player_and_choice_only() {
        let json = serde_json::json!({"netCommandId": "clientApothecaryChoice", "entropy": 1,
            "playerId": "p1", "choiceNewInjury": false});
        assert_eq!(ClientCommandApothecaryChoice::from_json(&json).to_json_value(), json);
        let old = ClientCommandApothecaryChoice { player_id: Some("p1".into()), ..Default::default() }.to_json_value();
        assert!(old["playerState"].is_null() && old.get("playerState").is_some() && old.get("choiceNewInjury").is_none());
    }

    #[test]
    fn round_trip_with_default_data() {
        let cmd = ClientCommandApothecaryChoice::new();
        let json = cmd.to_json_value();
        let restored = ClientCommandApothecaryChoice::from_json(&json);
        assert!(restored.player_id.is_none());
        assert!(restored.player_state.is_none());
        assert!(restored.old_player_state.is_none());
        assert!(restored.serious_injury.is_none());
    }
}
