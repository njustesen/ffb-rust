use crate::commands::client_command::ClientCommand;
use crate::net_command::NetCommand;
use ffb_model::enums::NetCommandId;
use ffb_model::model::inducement_set::InducementSet;

/// 1:1 translation of com.fumbbl.ffb.net.commands.ClientCommandBuyInducements.

#[derive(Debug, Clone, Default)]
pub struct ClientCommandBuyInducements {
    /// Java: base-class `ClientCommand.fEntropy`.
    pub entropy: Option<u8>,
    /// Java: `fTeamId`
    pub team_id: Option<String>,
    /// Java: `fAvailableGold`
    pub available_gold: i32,
    /// Java: `fInducementSet` — `InducementSet` already derives Serialize/Deserialize.
    pub inducement_set: Option<InducementSet>,
    /// Java: `fStarPlayerPositionIds`
    pub star_player_position_ids: Vec<String>,
    /// Java: `fMercenaryPositionIds`
    pub mercenary_position_ids: Vec<String>,
    /// Java: `staffPositionIds`
    pub staff_position_ids: Vec<String>,
    /// Java: `fMercenarySkills` — DEFERRED: Skill is complex; stored as skill id/name strings.
    pub mercenary_skill_ids: Vec<String>,
}

impl ClientCommandBuyInducements {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java: `getTeamId()`
    pub fn get_team_id(&self) -> Option<&str> {
        self.team_id.as_deref()
    }

    /// Java: `getAvailableGold()`
    pub fn get_available_gold(&self) -> i32 {
        self.available_gold
    }

    /// Java: `getInducementSet()`
    pub fn get_inducement_set(&self) -> Option<&InducementSet> {
        self.inducement_set.as_ref()
    }

    /// Java: `getStarPlayerPositionIds()`
    pub fn get_star_player_position_ids(&self) -> &[String] {
        &self.star_player_position_ids
    }

    /// Java: `getMercenaryPositionIds()`
    pub fn get_mercenary_position_ids(&self) -> &[String] {
        &self.mercenary_position_ids
    }

    /// Java: `getStaffPositionIds()`
    pub fn get_staff_position_ids(&self) -> &[String] {
        &self.staff_position_ids
    }

    /// Java: `getMercenarySkills()` — DEFERRED: returns skill id/name strings.
    pub fn get_mercenary_skill_ids(&self) -> &[String] {
        &self.mercenary_skill_ids
    }

    /// Java: `ClientCommandBuyInducements.toJsonValue()` (calls `super.toJsonValue()` first).
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ClientCommand { entropy: self.entropy };
        let mut map = base.base_json_fields(self.get_id());
        if let Some(team_id) = &self.team_id {
            map.insert("teamId".to_string(), serde_json::json!(team_id));
        }
        // Java `IJsonOption.INDUCEMENT_SET.addTo(jsonObject, fInducementSet.toJsonValue())`:
        // InducementSet's own JSON (`inducementArray`, `cardsAvailable`, ...). The server is
        // BB2025 only (decision 2026-12-02), which names the prayers.
        if let Some(inducement_set) = &self.inducement_set {
            map.insert(
                "inducementSet".to_string(),
                inducement_set.to_json_value(ffb_model::enums::Rules::Bb2025).unwrap_or(serde_json::Value::Null),
            );
        }
        map.insert(
            "starPlayerPositionIds".to_string(),
            serde_json::json!(self.star_player_position_ids),
        );
        map.insert("availableGold".to_string(), serde_json::json!(self.available_gold));
        map.insert(
            "mercenaryPositionIds".to_string(),
            serde_json::json!(self.mercenary_position_ids),
        );
        map.insert("mercenarySkills".to_string(), serde_json::json!(self.mercenary_skill_ids));
        map.insert("staffPositionIds".to_string(), serde_json::json!(self.staff_position_ids));
        serde_json::Value::Object(map)
    }

    /// Java: `ClientCommandBuyInducements.initFrom(source, jsonValue)`.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ClientCommand::base_from_json(json);
        let team_id = json.get("teamId").and_then(|v| v.as_str()).map(|s| s.to_string());
        // Java: `fInducementSet = new InducementSet();` unconditionally, then
        // `fInducementSet.initFrom(source, inducementSetObject)` only `if (inducementSetObject != null)`.
        // `initFrom` reads Java's keys (`inducementArray` of {inducementType, value, uses, ...},
        // the card names, `starPlayerPositionIds`, `prayers`); it was serde's derive, whose
        // snake_case keys never matched, so a GUI coach's bought inducements were dropped. The
        // server is BB2025 only. An element Java would turn into null stops the read there.
        let mut inducement_set = InducementSet::new();
        if let Some(v) = json.get("inducementSet").filter(|v| !v.is_null()) {
            let options = ffb_model::model::game_options::GameOptions::new();
            if let Err(e) = inducement_set.init_from(ffb_model::enums::Rules::Bb2025, &options, v) {
                log::warn!("clientBuyInducements: inducementSet not fully read: {e}");
            }
        }
        let inducement_set = Some(inducement_set);
        let star_player_position_ids = json
            .get("starPlayerPositionIds")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        // Java: `if (IJsonOption.STAFF_POSITION_IDS.isDefinedIn(jsonObject)) { ... }`.
        let staff_position_ids = json
            .get("staffPositionIds")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let available_gold = json.get("availableGold").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let mercenary_position_ids: Vec<String> = json
            .get("mercenaryPositionIds")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let mercenary_skill_ids: Vec<String> = json
            .get("mercenarySkills")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        // Java: only populates mercenary positions/skills when both arrays are non-empty (`StringTool.isProvided`).
        let (mercenary_position_ids, mercenary_skill_ids) =
            if !mercenary_position_ids.is_empty() && !mercenary_skill_ids.is_empty() {
                (mercenary_position_ids, mercenary_skill_ids)
            } else {
                (Vec::new(), Vec::new())
            };
        Self {
            entropy: base.entropy,
            team_id,
            available_gold,
            inducement_set,
            star_player_position_ids,
            mercenary_position_ids,
            staff_position_ids,
            mercenary_skill_ids,
        }
    }
}

impl NetCommand for ClientCommandBuyInducements {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientBuyInducements
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_available_gold_is_zero() {
        let cmd = ClientCommandBuyInducements::new();
        assert_eq!(cmd.get_available_gold(), 0);
    }

    #[test]
    fn stores_team_id_and_gold() {
        let cmd = ClientCommandBuyInducements {
            team_id: Some("team_home".to_string()),
            available_gold: 150000,
            ..Default::default()
        };
        assert_eq!(cmd.get_team_id(), Some("team_home"));
        assert_eq!(cmd.get_available_gold(), 150000);
    }

    #[test]
    fn star_player_ids_stored() {
        let cmd = ClientCommandBuyInducements {
            star_player_position_ids: vec!["pos1".to_string()],
            ..Default::default()
        };
        assert_eq!(cmd.get_star_player_position_ids().len(), 1);
    }

    #[test]
    fn get_id_is_client_buy_inducements() {
        assert_eq!(ClientCommandBuyInducements::new().get_id(), NetCommandId::ClientBuyInducements);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_team_id() {
        let cmd = ClientCommandBuyInducements {
            team_id: Some("team_home".to_string()),
            ..Default::default()
        };
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "clientBuyInducements");
        assert_eq!(json["teamId"], "team_home");
    }

    /// R5.1 (found by the Java client fixtures): Java's InducementSet JSON (`inducementArray` of
    /// {inducementType, value, uses}, InducementSet.toJsonValue / initFrom) is what the GUI sends;
    /// serde's snake_case derive never read it, so a GUI coach's bought inducements were lost.
    #[test]
    fn the_java_inducement_set_json_is_read() {
        let java = serde_json::json!({
            "netCommandId": "clientBuyInducements", "teamId": "teamHuman",
            "inducementSet": {"inducementArray": [{"inducementType": "bribes", "value": 2, "uses": 0}],
                              "cardsAvailable": [], "cardsActive": [], "cardsDeactivated": [], "prayers": []},
            "starPlayerPositionIds": [], "availableGold": 0, "mercenaryPositionIds": [],
            "mercenarySkills": [], "staffPositionIds": []});
        let cmd = ClientCommandBuyInducements::from_json(&java);
        let bought = cmd.get_inducement_set().unwrap().get_inducements();
        assert_eq!(bought.iter().map(|i| (i.type_id.as_str(), i.value)).collect::<Vec<_>>(), vec![("bribes", 2)]);
        assert_eq!(cmd.to_json_value()["inducementSet"], java["inducementSet"]);
    }

    #[test]
    fn round_trip_with_populated_data() {
        // The server is BB2025 only, which has no cards; an inducement stands for the set.
        let mut inducement_set = InducementSet::new();
        let mut bribes = ffb_model::inducement::inducement::Inducement::default();
        bribes.init_from(ffb_model::enums::Rules::Bb2025, &serde_json::json!({"inducementType": "bribes", "value": 1})).unwrap();
        inducement_set.add_inducement(bribes);
        let cmd = ClientCommandBuyInducements {
            entropy: Some(7),
            team_id: Some("team_home".to_string()),
            available_gold: 150000,
            inducement_set: Some(inducement_set),
            star_player_position_ids: vec!["pos1".to_string()],
            mercenary_position_ids: vec!["merc1".to_string()],
            staff_position_ids: vec!["staff1".to_string()],
            mercenary_skill_ids: vec!["BLOCK".to_string()],
        };
        let json = cmd.to_json_value();
        let restored = ClientCommandBuyInducements::from_json(&json);
        assert_eq!(restored.entropy, Some(7));
        assert_eq!(restored.get_team_id(), Some("team_home"));
        assert_eq!(restored.get_available_gold(), 150000);
        assert_eq!(restored.get_inducement_set().unwrap().get_inducements().len(), 1);
        assert_eq!(restored.get_star_player_position_ids(), &["pos1".to_string()]);
        assert_eq!(restored.get_mercenary_position_ids(), &["merc1".to_string()]);
        assert_eq!(restored.get_staff_position_ids(), &["staff1".to_string()]);
        assert_eq!(restored.get_mercenary_skill_ids(), &["BLOCK".to_string()]);
    }

    #[test]
    fn round_trip_with_default_empty_data() {
        let cmd = ClientCommandBuyInducements::new();
        let json = cmd.to_json_value();
        let restored = ClientCommandBuyInducements::from_json(&json);
        assert_eq!(restored.entropy, None);
        assert!(restored.get_team_id().is_none());
        assert_eq!(restored.get_available_gold(), 0);
        assert!(restored.get_inducement_set().unwrap().get_all_cards().is_empty());
        assert!(restored.get_star_player_position_ids().is_empty());
        assert!(restored.get_mercenary_position_ids().is_empty());
        assert!(restored.get_staff_position_ids().is_empty());
        assert!(restored.get_mercenary_skill_ids().is_empty());
    }
}
