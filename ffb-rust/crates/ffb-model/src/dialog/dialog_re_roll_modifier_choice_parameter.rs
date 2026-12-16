//! 1:1 translation of `com.fumbbl.ffb.dialog.DialogReRollModifierChoiceParameter` (upstream after
//! 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS: 02ec68aa9 as DialogDodgeModifierChoiceParameter, renamed
//! in 7b173dbad, `modifierCombinations` from 0c6486691; 1121
//! `ffb-common/.../dialog/DialogReRollModifierChoiceParameter.java`).
use crate::enums::{ReRollProperty, SkillId};
use crate::model::modifier_choice_option::ModifierChoiceOption;
use super::dialog_id::DialogId;
use super::has_re_roll_properties::HasReRollProperties;

/// Asks the coach whether they want to spend optional roll modifiers or a re-roll to rescue a
/// failed roll.
#[derive(Debug, Clone, Default)]
pub struct DialogReRollModifierChoiceParameter {
    pub player_id: Option<String>,
    pub default_value_key: Option<String>,
    /// ReRolledAction serialized by name.
    pub re_rolled_action: Option<String>,
    pub minimum_roll: i32,
    pub roll: i32,
    pub fumble: bool,
    pub re_roll_skill: Option<SkillId>,
    /// CommonProperty serialized by key.
    pub menu_property: Option<String>,
    pub messages: Vec<Option<String>>,
    pub re_roll_properties: Vec<Option<ReRollProperty>>,
    pub modifier_options: Vec<ModifierChoiceOption>,
    pub modifier_combinations: Vec<ModifierChoiceOption>,
}

impl DialogReRollModifierChoiceParameter {
    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_re_rolled_action(&self) -> Option<&str> { self.re_rolled_action.as_deref() }
    pub fn get_minimum_roll(&self) -> i32 { self.minimum_roll }
    pub fn get_roll(&self) -> i32 { self.roll }
    pub fn get_re_roll_skill(&self) -> Option<SkillId> { self.re_roll_skill }
    pub fn get_modifier_options(&self) -> &[ModifierChoiceOption] { &self.modifier_options }
    pub fn get_modifier_combinations(&self) -> &[ModifierChoiceOption] { &self.modifier_combinations }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".into(), Value::from(DialogId::RE_ROLL_MODIFIER_CHOICE.get_name()));
        o.insert("playerId".into(), jj::string_or_null(self.player_id.as_deref()));
        o.insert("reRolledAction".into(), jj::string_or_null(self.re_rolled_action.as_deref()));
        o.insert("minimumRoll".into(), Value::from(self.minimum_roll));
        o.insert("roll".into(), Value::from(self.roll));
        o.insert("reRollProperties".into(), ReRollProperty::list_to_json(&self.re_roll_properties)?);
        o.insert("fumble".into(), Value::Bool(self.fumble));
        o.insert("skill".into(), SkillFactory::to_json_value_in(rules, self.re_roll_skill)?);
        o.insert("defaultValueKey".into(), jj::string_or_null(self.default_value_key.as_deref()));
        if let Some(key) = &self.menu_property {
            o.insert("menuProperty".into(), Value::from(key.as_str()));
        }
        o.insert("messageArray".into(), jj::string_array_or_null(Some(&self.messages)));
        let options = self.modifier_options.iter().map(|m| m.to_json_value(rules)).collect::<Result<Vec<_>, _>>()?;
        o.insert("modifierOptions".into(), Value::Array(options));
        let combinations =
            self.modifier_combinations.iter().map(|m| m.to_json_value(rules)).collect::<Result<Vec<_>, _>>()?;
        o.insert("modifierCombinations".into(), Value::Array(combinations));
        Ok(Value::Object(o))
    }

    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::model::common_property::CommonProperty;
        use crate::model::re_rolled_actions::ReRolledActions;
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::RE_ROLL_MODIFIER_CHOICE, obj)?;
        self.player_id = jj::get_string(obj, "playerId")?;
        self.re_rolled_action = jj::get_enum_name(obj, "reRolledAction")?
            .and_then(|n| ReRolledActions::for_name_shared_at(n, crate::model::server_revision::loading_revision()))
            .map(|a| a.get_name().to_string());
        self.minimum_roll = jj::get_int(obj, "minimumRoll")?;
        self.roll = jj::get_int(obj, "roll")?;
        self.fumble = jj::get_boolean(obj, "fumble")?;
        self.re_roll_skill = SkillFactory::from_json_value_in(rules, obj.get("skill"))?;
        self.menu_property =
            CommonProperty::for_key_java(jj::get_string(obj, "menuProperty")?.as_deref()).map(|p| p.get_key().to_string());
        self.default_value_key = jj::get_string(obj, "defaultValueKey")?;
        self.messages.clear();
        self.messages
            .extend(jj::get_string_array(obj, "messageArray")?.ok_or("messageArray: NullPointerException (Arrays.asList(null))")?);
        self.re_roll_properties.clear();
        self.re_roll_properties.extend(ReRollProperty::list_from_json(rules, obj)?);
        self.modifier_options = read_options(rules, obj.get("modifierOptions"))?;
        self.modifier_combinations = read_options(rules, obj.get("modifierCombinations"))?;
        Ok(())
    }
}

/// Java `readOptions` (null array -> nothing).
fn read_options(rules: crate::enums::Rules, value: Option<&serde_json::Value>) -> Result<Vec<ModifierChoiceOption>, String> {
    let mut options = Vec::new();
    if let Some(serde_json::Value::Array(items)) = value {
        for item in items {
            let mut option = ModifierChoiceOption::default();
            option.init_from(rules, item)?;
            options.push(option);
        }
    }
    Ok(options)
}

impl HasReRollProperties for DialogReRollModifierChoiceParameter {
    fn has_property(&self, property: ReRollProperty) -> bool {
        self.re_roll_properties.contains(&Some(property))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;

    /// 1121 DialogReRollModifierChoiceParameter.java toJsonValue / initFrom: the round trip.
    #[test]
    fn json_round_trip() {
        let p = DialogReRollModifierChoiceParameter {
            player_id: Some("p1".into()),
            re_rolled_action: Some("Dodge".into()),
            minimum_roll: 5,
            roll: 3,
            re_roll_properties: vec![Some(ReRollProperty::Trr)],
            messages: vec![Some("Diving Tackle can make this dodge fail.".into())],
            modifier_options: vec![ModifierChoiceOption::new(Rules::Bb2025, vec![SkillId::BreakTackle], -2, 3)],
            modifier_combinations: vec![ModifierChoiceOption::new(Rules::Bb2025, vec![SkillId::BreakTackle], -2, 3)],
            ..Default::default()
        };
        let json = p.to_json_value(Rules::Bb2025).unwrap();
        assert_eq!(json["dialogId"], "reRollModifierChoice");
        let mut back = DialogReRollModifierChoiceParameter::default();
        back.init_from(Rules::Bb2025, &json).unwrap();
        assert_eq!(back.to_json_value(Rules::Bb2025).unwrap(), json);
    }
}
