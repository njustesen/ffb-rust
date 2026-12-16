use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use crate::enums::ReRollSource;
use crate::enums::SkillId;
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogReRollForTargetsParameter.
/// ReRolledAction is held by its name (ReRolledActions::for_name_shared resolves it).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogReRollForTargetsParameter {
    pub player_id: Option<String>,
    pub target_ids: Vec<String>,
    pub minimum_rolls: HashMap<String, i32>,
    /// ReRolledAction serialized by name.
    pub re_rolled_action: Option<String>,
    pub re_roll_available_against: Vec<String>,
    pub pro_re_roll_available: bool,
    pub team_re_roll_available: bool,
    pub consummate_available: bool,
    pub re_roll_skill: Option<SkillId>,
    pub single_use_re_roll_source: Option<ReRollSource>,
    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n328 / n329): set, the parameter is 1121's
    /// `DialogReRollForTargetsPropertiesParameter` (dialog id reRollForTargetsProperties, the
    /// same fields plus `reRollProperties`); bb2025 multi-block Dauntless / Foul Appearance.
    #[serde(default)]
    pub re_roll_properties: Option<Vec<Option<crate::enums::ReRollProperty>>>,
}

impl DialogReRollForTargetsParameter {
    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_target_ids(&self) -> &[String] { &self.target_ids }
    pub fn get_minimum_rolls(&self) -> &HashMap<String, i32> { &self.minimum_rolls }
    pub fn get_re_rolled_action(&self) -> Option<&str> { self.re_rolled_action.as_deref() }
    pub fn is_pro_re_roll_available(&self) -> bool { self.pro_re_roll_available }
    pub fn is_team_re_roll_available(&self) -> bool { self.team_re_roll_available }
    pub fn is_consummate_available(&self) -> bool { self.consummate_available }
}

impl IDialogParameter for DialogReRollForTargetsParameter {
    fn get_id(&self) -> DialogId { self.dialog_id() }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogReRollForTargetsParameter {
    /// RE_ROLL_FOR_TARGETS, or RE_ROLL_FOR_TARGETS_PROPERTIES for the properties form.
    pub fn dialog_id(&self) -> DialogId {
        if self.re_roll_properties.is_some() { DialogId::RE_ROLL_FOR_TARGETS_PROPERTIES } else { DialogId::RE_ROLL_FOR_TARGETS }
    }

    /// Java `initFrom(IFactorySource, JsonValue)` (:119-135).
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::factory::re_roll_source_factory::ReRollSourceFactory;
        use crate::factory::skill_factory::SkillFactory;
        use crate::model::re_rolled_actions::ReRolledActions;
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(self.dialog_id(), obj)?;
        // `Arrays.asList(null)` throws for a missing array.
        self.target_ids = jj::get_string_array(obj, "playerIds")?
            .ok_or("playerIds: NullPointerException (Arrays.asList(null))")?.into_iter().flatten().collect();
        self.re_rolled_action = jj::get_enum_name(obj, "reRolledAction")?
            .and_then(|n| ReRolledActions::for_name_shared_at(n, crate::model::server_revision::loading_revision()))
            .map(|a| a.get_name().to_string());
        self.re_roll_available_against = jj::get_string_array(obj, "reRollAvailableFor")?
            .ok_or("reRollAvailableFor: NullPointerException (Arrays.asList(null))")?.into_iter().flatten().collect();
        self.pro_re_roll_available = jj::get_boolean(obj, "proReRollOption")?;
        self.team_re_roll_available = jj::get_boolean(obj, "teamReRollOption")?;
        self.minimum_rolls = jj::get_integer_map(obj, "minimumRolls")?.into_iter().collect();
        self.player_id = jj::get_string(obj, "playerId")?;
        self.re_roll_skill = SkillFactory::from_json_value_in(rules, obj.get("skill"))?;
        self.single_use_re_roll_source =
            jj::get_enum_name(obj, "reRollSourceSingleUse")?.and_then(ReRollSourceFactory::for_name_shared).cloned();
        if jj::is_defined_in(obj, "consummateOption") {
            self.consummate_available = jj::get_boolean(obj, "consummateOption")?;
        }
        // 1121 DialogReRollForTargetsPropertiesParameter.initFrom: RE_ROLL_PROPERTIES when defined.
        if self.re_roll_properties.is_some() && jj::is_defined_in(obj, "reRollProperties") {
            self.re_roll_properties = Some(crate::enums::ReRollProperty::list_from_json(rules, obj)?);
        }
        Ok(())
    }

    /// Java `toJsonValue()` (:103-116). `minimumRolls` is written in key order (Java's HashMap
    /// order is not reproducible; the map is read by key).
    pub fn to_json_value(&self, rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".into(), Value::from(self.dialog_id().get_name()));
        o.insert("playerIds".into(), jj::string_array(&self.target_ids));
        o.insert("reRolledAction".into(), jj::string_or_null(self.re_rolled_action.as_deref()));
        o.insert("reRollAvailableFor".into(), jj::string_array(&self.re_roll_available_against));
        o.insert("proReRollOption".into(), Value::Bool(self.pro_re_roll_available));
        o.insert("teamReRollOption".into(), Value::Bool(self.team_re_roll_available));
        let mut rolls: Vec<(String, i32)> = self.minimum_rolls.iter().map(|(k, v)| (k.clone(), *v)).collect();
        rolls.sort();
        o.insert("minimumRolls".into(), jj::integer_map(&rolls));
        o.insert("playerId".into(), jj::string_or_null(self.player_id.as_deref()));
        o.insert("skill".into(), SkillFactory::to_json_value_in(rules, self.re_roll_skill)?);
        o.insert(
            "reRollSourceSingleUse".into(),
            jj::string_or_null(self.single_use_re_roll_source.as_ref().map(|s| s.name.as_str())),
        );
        o.insert("consummateOption".into(), Value::Bool(self.consummate_available));
        if let Some(properties) = &self.re_roll_properties {
            o.insert("reRollProperties".into(), crate::enums::ReRollProperty::list_to_json(properties)?);
        }
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod json_tests {
    use crate::dialog::dialog_parameter_factory::DialogParameterFactory;
    use crate::enums::Rules;
    use serde_json::json;

    /// Java initFrom + toJsonValue (:103-135) round trip.
    #[test]
    fn json_round_trip() {
        let input = json!({"dialogId": "reRollForTargets", "playerIds": ["d1", "d2"], "reRolledAction": "dodge",
            "reRollAvailableFor": ["d1"], "proReRollOption": true, "teamReRollOption": false,
            "minimumRolls": {"d2": 4, "d1": 3}, "playerId": "a1", "skill": null, "reRollSourceSingleUse": null,
            "consummateOption": true});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "reRollForTargets",
            "playerIds": ["d1", "d2"], "reRolledAction": "Dodge", "reRollAvailableFor": ["d1"],
            "proReRollOption": true, "teamReRollOption": false, "minimumRolls": {"d1": 3, "d2": 4},
            "playerId": "a1", "skill": null, "reRollSourceSingleUse": null, "consummateOption": true}));
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n328 / n329): 1121
    /// DialogReRollForTargetsPropertiesParameter (dialog id reRollForTargetsProperties,
    /// DialogId.java:13) carries the reRollProperties list after the 3.2.0 fields
    /// (toJsonValue / initFrom); its legacy SHOW_STAR name reads as DRIVE_BONUS
    /// (ReRollPropertyFactory.java:19-28).
    #[test]
    fn properties_form_json_round_trip() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        let _rev = LoadingRevision::set(ServerRevision::at("1121").unwrap());
        let input = json!({"dialogId": "reRollForTargetsProperties", "playerIds": ["d1"], "reRolledAction": "dodge",
            "reRollAvailableFor": ["d1"], "proReRollOption": false, "teamReRollOption": true,
            "minimumRolls": {"d1": 3}, "playerId": "a1", "skill": null, "reRollSourceSingleUse": null,
            "consummateOption": false, "reRollProperties": ["MASCOT", "TRR", "SHOW_STAR", "LEADER"]});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.get_id(), crate::dialog::dialog_id::DialogId::RE_ROLL_FOR_TARGETS_PROPERTIES);
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "reRollForTargetsProperties",
            "playerIds": ["d1"], "reRolledAction": "Dodge", "reRollAvailableFor": ["d1"],
            "proReRollOption": false, "teamReRollOption": true, "minimumRolls": {"d1": 3},
            "playerId": "a1", "skill": null, "reRollSourceSingleUse": null, "consummateOption": false,
            "reRollProperties": ["MASCOT", "TRR", "DRIVE_BONUS", "LEADER"]}));
    }
}
