use serde::{Deserialize, Serialize};
use crate::enums::SkillId;
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogSkillUseParameter.
/// Note: SkillUse/CommonProperty serialized as String (stubs not yet translated).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogSkillUseParameter {
    pub player_id: Option<String>,
    pub default_value_key: Option<String>,
    pub skill: Option<SkillId>,
    pub modifying_skill: Option<SkillId>,
    pub minimum_roll: i32,
    pub show_never_use: bool,
    /// SkillUse serialized by name.
    pub skill_use: Option<String>,
    /// CommonProperty serialized by key.
    pub menu_property: Option<String>,
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS (n255 1a9a8aba5; 1121 DialogSkillUseParameter.java `messages`,
    /// written as "messageArray" by toJsonValue): `None` is the 3.2.0 class, which has no such
    /// member; only the 1121 bb2025 jump (free modifier skill question) sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messages: Option<Vec<String>>,
    /// U1.8 BULLSEYE_SCATTER_CHOICE (n398-n404; head DialogSkillUseParameter.java:77-89
    /// `thrownPlayerCoordinate`, written as "playerCoordinate" when set, :165-167): the square the
    /// thrown player is shown in while the Bullseye re-roll dialog is open. Only the head bb2025
    /// StepInitScatterPlayer.offerScatterReRoll sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thrown_player_coordinate: Option<crate::types::FieldCoordinate>,
}

impl DialogSkillUseParameter {
    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_default_value_key(&self) -> Option<&str> { self.default_value_key.as_deref() }
    pub fn get_skill(&self) -> Option<SkillId> { self.skill }
    pub fn get_modifying_skill(&self) -> Option<SkillId> { self.modifying_skill }
    pub fn get_minimum_roll(&self) -> i32 { self.minimum_roll }
    pub fn is_show_never_use(&self) -> bool { self.show_never_use }
    pub fn get_skill_use(&self) -> Option<&str> { self.skill_use.as_deref() }
    pub fn get_menu_property(&self) -> Option<&str> { self.menu_property.as_deref() }
}

impl IDialogParameter for DialogSkillUseParameter {
    fn get_id(&self) -> DialogId { DialogId::SKILL_USE }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

/// §U1.7: upstream CommonProperty.SETTING_DODGE_BLOCK ("setting.dodgeBlock", head
/// CommonProperty.java:19, fa3406ca3), which the 3.2.0 enum lacks. `CommonProperty.forKey`
/// (equalsIgnoreCase) finds it from the DODGE_BLOCK_SETTING switch on (the loading revision); the
/// 3.2.0 class answers null.
fn head_menu_property(key: Option<&str>) -> Option<String> {
    use crate::model::server_revision::{loading_revision, sw};
    const SETTING_DODGE_BLOCK: &str = "setting.dodgeBlock";
    let key = key?;
    (loading_revision().is_on(sw::DODGE_BLOCK_SETTING)
        && crate::util::java_json::java_equals_ignore_case(SETTING_DODGE_BLOCK, key))
    .then(|| SETTING_DODGE_BLOCK.to_string())
}

// JSON serialization (BACKLOG §O).
impl DialogSkillUseParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::model::common_property::CommonProperty;
        use crate::model::skill_use::SkillUse;
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::SKILL_USE, obj)?;
        self.player_id = jj::get_string(obj, "playerId")?;
        self.skill = SkillFactory::from_json_value_in(rules, obj.get("skill"))?;
        self.minimum_roll = jj::get_int(obj, "minimumRoll")?;
        self.modifying_skill = SkillFactory::from_json_value_in(rules, obj.get("modifyingSkill"))?;
        if jj::is_defined_in(obj, "menuProperty") {
            let key = jj::get_string(obj, "menuProperty")?;
            self.menu_property = CommonProperty::for_key_java(key.as_deref())
                .map(|p| p.get_key().to_string())
                .or_else(|| head_menu_property(key.as_deref()));
        }
        self.default_value_key = jj::get_string(obj, "defaultValueKey")?;
        if jj::is_defined_in(obj, "showNeverUse") {
            self.show_never_use = jj::get_boolean(obj, "showNeverUse")?;
        }
        // Newer-server members (e.g. `messageArray`) are not read: they vanish.
        self.skill_use = jj::get_enum_name(obj, "skillUse")?.and_then(|n| SkillUse::for_name_java_at(n, crate::model::server_revision::loading_revision())).map(|u| u.get_name().to_string());
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".into(), Value::from(DialogId::SKILL_USE.get_name()));
        o.insert("playerId".into(), jj::string_or_null(self.player_id.as_deref()));
        o.insert("skill".into(), SkillFactory::to_json_value_in(rules, self.skill)?);
        o.insert("minimumRoll".into(), Value::from(self.minimum_roll));
        o.insert("modifyingSkill".into(), SkillFactory::to_json_value_in(rules, self.modifying_skill)?);
        if let Some(key) = &self.menu_property {
            o.insert("menuProperty".into(), Value::from(key.as_str()));
        }
        o.insert("defaultValueKey".into(), jj::string_or_null(self.default_value_key.as_deref()));
        o.insert("showNeverUse".into(), Value::Bool(self.show_never_use));
        o.insert("skillUse".into(), jj::string_or_null(self.skill_use.as_deref()));
        // 1121 toJsonValue `IJsonOption.MESSAGE_ARRAY.addTo(jsonObject, messages)` (n255).
        if let Some(messages) = &self.messages {
            o.insert("messageArray".into(), jj::string_array(messages));
        }
        // head toJsonValue :165-167: `if (thrownPlayerCoordinate != null) PLAYER_COORDINATE.addTo`.
        if let Some(coordinate) = self.thrown_player_coordinate {
            o.insert("playerCoordinate".into(), jj::field_coordinate_or_null(Some(coordinate)));
        }
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;
    use serde_json::json;

    fn round_trip(rules: Rules, input: serde_json::Value) -> Result<serde_json::Value, String> {
        let mut p = DialogSkillUseParameter::default();
        p.init_from(rules, &input)?;
        p.to_json_value(rules)
    }

    #[test]
    fn json_round_trip_matches_java() {
        let input = json!({"dialogId": "skillUse", "playerId": "p1", "skill": "sidestep", "minimumRoll": 0,
            "modifyingSkill": null, "menuProperty": "setting.reRollBallAndChain", "defaultValueKey": "dodgeBlockAlways",
            "showNeverUse": false, "skillUse": "REROLLPUNTDIRECTION", "messageArray": []});
        let out = round_trip(Rules::Bb2025, input).unwrap();
        // messageArray is not read by this Java class; the skill/skillUse names are canonicalised.
        assert_eq!(out, json!({"dialogId": "skillUse", "playerId": "p1", "skill": "Sidestep", "minimumRoll": 0,
            "modifyingSkill": null, "menuProperty": "setting.reRollBallAndChain", "defaultValueKey": "dodgeBlockAlways",
            "showNeverUse": false, "skillUse": "reRollPuntDirection"}));
    }

    /// 1121 DialogSkillUseParameter.toJsonValue: `messageArray` (n255); the 3.2.0 class (`None`)
    /// writes no such member.
    #[test]
    fn the_1121_messages_are_written_as_message_array() {
        let mut p = DialogSkillUseParameter { player_id: Some("p1".into()), ..Default::default() };
        assert!(p.to_json_value(Rules::Bb2025).unwrap().get("messageArray").is_none());
        p.messages = Some(vec!["why".into()]);
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap()["messageArray"], json!(["why"]));
    }

    /// U1.8: head DialogSkillUseParameter.toJsonValue :165-167 writes `playerCoordinate` only when
    /// the thrown player's square is set (the Bullseye re-roll dialog); otherwise no member.
    #[test]
    fn the_head_thrown_player_coordinate_is_written_as_player_coordinate() {
        let mut p = DialogSkillUseParameter { player_id: Some("p1".into()), ..Default::default() };
        assert!(p.to_json_value(Rules::Bb2025).unwrap().get("playerCoordinate").is_none());
        p.thrown_player_coordinate = Some(crate::types::FieldCoordinate::new(10, 8));
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap()["playerCoordinate"], json!([10, 8]));
    }

    /// `DialogSkillUseParameter.initFrom` (:138) and `ReportSkillUse.initFrom` (:82) read
    /// `skillUse` with the jar's SkillUseFactory: 3.2.0 `SkillUse.java:76` ends at
    /// GRANT_SKILL_TO_TEAM_MATE, so the upstream illCarryYou (ILL_CARRY_YOU), addDodgeModifier /
    /// addAgilityModifier (OPTIONAL_DODGE_MODIFIERS) and reduceTtmScatter (BULLSEYE_SCATTER_CHOICE)
    /// are null there; the head keeps them.
    #[test]
    fn upstream_skill_uses_are_unknown_to_an_older_loading_revision() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        use crate::model::skill_use::SkillUse;
        let names: Vec<&str> = [SkillUse::ILL_CARRY_YOU, SkillUse::ADD_DODGE_MODIFIER, SkillUse::ADD_AGILITY_MODIFIER,
            SkillUse::REDUCE_TTM_SCATTER].iter().map(|u| u.get_name()).collect();
        let read = |name: &str| round_trip(Rules::Bb2025, json!({"dialogId": "skillUse", "skillUse": name})).unwrap()["skillUse"].clone();
        let report = |name: &str| crate::report::report_skill_use::ReportSkillUse::from_json(
            &json!({"reportId": "skillUse", "skillUse": name})).to_json_value()["skillUse"].clone();
        for n in &names {
            assert_eq!(read(n), json!(null), "{n}");
            assert_eq!(report(n), json!(null), "{n}");
        }
        assert_eq!(read("grantSkillToTeamMate"), json!("grantSkillToTeamMate"));
        assert_eq!(report("grantSkillToTeamMate"), json!("grantSkillToTeamMate"));
        let _head = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        for n in &names {
            assert_eq!(read(n), json!(n), "{n}");
            assert_eq!(report(n), json!(n), "{n}");
        }
    }

    #[test]
    fn defaults_unknown_names_and_shared_skill_use_name() {
        // showNeverUse is optional here (only read when defined); an unknown skill or skillUse is null.
        let out = round_trip(Rules::Bb2016, json!({"dialogId": "skillUse", "skill": "Sidestep", "skillUse": "gainFrenzy"})).unwrap();
        assert_eq!(out["skill"], json!(null)); // BB2016 spells it "Side Step"
        assert_eq!(out["showNeverUse"], json!(false));
        assert_eq!(out["skillUse"], json!("gainFrenzy"));
        assert!(out.get("menuProperty").is_none());
        // CommonProperty.forKey of a key Java does not have -> null -> not written.
        let out = round_trip(Rules::Bb2025, json!({"dialogId": "skillUse", "menuProperty": "setting.dodgeBlock"})).unwrap();
        assert!(out.get("menuProperty").is_none());
        assert!(round_trip(Rules::Bb2025, json!({"dialogId": "skillUse", "showNeverUse": null})).is_err());
    }

    /// §U1.7: head DialogSkillUseParameter.initFrom :178-179 `CommonProperty.forKey` knows
    /// SETTING_DODGE_BLOCK (head CommonProperty.java:19); toJsonValue :158-159 writes its key back.
    /// The gui_check head pair fell back to the whole game on the Dodge-on-Stumble dialog.
    #[test]
    fn the_head_dodge_block_menu_property_round_trips() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        let input = json!({"dialogId": "skillUse", "menuProperty": "setting.dodgeBlock"});
        let _head = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        assert_eq!(round_trip(Rules::Bb2025, input).unwrap()["menuProperty"], json!("setting.dodgeBlock"));
    }
}
