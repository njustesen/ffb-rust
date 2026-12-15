use serde::{Deserialize, Serialize};
use crate::enums::ReRollOptions;
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogReRollRegenerationMultipleParameter.
/// Note: InducementType serialized as String name (stub not yet translated).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogReRollRegenerationMultipleParameter {
    pub player_ids: Vec<String>,
    /// InducementType serialized by name.
    pub inducement_type: Option<String>,
    pub re_roll_options: Vec<ReRollOptions>,
    /// §U1.5 REGENERATION_RE_ROLL_SOURCES (upstream 886021cf1 / 6c62238f5 / 063cfd3bb, rows
    /// n6 / n10 / n11): the dialog is written in the 0909 form -- `inducementType` only when set,
    /// `reRollOptions` always (0909 `DialogReRollRegenerationMultipleParameter.java:72-82`). Off: the
    /// 3.2.0 form (`inducementType` null or set, no `reRollOptions`). Set by the step from the
    /// game's revision, or by `init_from` when the key is on the wire.
    #[serde(default)]
    pub re_roll_options_on_wire: bool,
}

impl DialogReRollRegenerationMultipleParameter {
    pub fn get_player_ids(&self) -> &[String] { &self.player_ids }
    pub fn get_inducement_type(&self) -> Option<&str> { self.inducement_type.as_deref() }
    pub fn get_re_roll_options(&self) -> &[ReRollOptions] { &self.re_roll_options }
}

impl IDialogParameter for DialogReRollRegenerationMultipleParameter {
    fn get_id(&self) -> DialogId { DialogId::RE_ROLL_REGENERATION_MULTIPLE }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogReRollRegenerationMultipleParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::RE_ROLL_REGENERATION_MULTIPLE, obj)?;
        // `Arrays.asList(playerIds)` with no null check: absent -> NullPointerException.
        let ids = jj::get_string_array(obj, "playerIds")?
            .ok_or_else(|| "playerIds: null (NullPointerException)".to_string())?;
        self.player_ids = ids.into_iter().map(|id| id.unwrap_or_default()).collect();
        // JsonEnumWithNameOption over the ruleset's InducementTypeFactory; null or unknown -> null.
        self.inducement_type = jj::get_string(obj, "inducementType")?
            .and_then(|n| crate::factory::inducement_type_factory::for_name_in(rules, &n))
            .map(|t| t.id);
        // 0909 `initFrom` :92-96: `reRollOptions` read when present (3.2.0 never writes it).
        if let Some(serde_json::Value::Array(options)) = obj.get("reRollOptions") {
            self.re_roll_options_on_wire = true;
            self.re_roll_options = options.iter()
                .map(|v| ReRollOptions::from_json_value(rules, v))
                .collect::<Result<_, _>>()?;
        }
        Ok(())
    }

    /// Java `toJsonValue()`: 3.2.0 dialogId, playerIds, inducementType (no reRollOptions); from
    /// REGENERATION_RE_ROLL_SOURCES the 0909 form (:72-82), inducementType only when set and
    /// reRollOptions always (an empty array when there are none).
    pub fn to_json_value(&self, rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".to_string(), Value::String(DialogId::RE_ROLL_REGENERATION_MULTIPLE.get_name().to_string()));
        o.insert("playerIds".to_string(), jj::string_array(&self.player_ids));
        if !self.re_roll_options_on_wire {
            o.insert("inducementType".to_string(), jj::string_or_null(self.inducement_type.as_deref()));
            return Ok(Value::Object(o));
        }
        if let Some(t) = self.inducement_type.as_deref() {
            o.insert("inducementType".to_string(), Value::from(t));
        }
        o.insert("reRollOptions".to_string(), Value::Array(self.re_roll_options.iter()
            .map(|r| r.to_json_value(rules)).collect::<Result<_, _>>()?));
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_player_ids_edge_case() {
        let p = DialogReRollRegenerationMultipleParameter { player_ids: vec![], inducement_type: None, re_roll_options: vec![], ..Default::default() };
        assert!(p.get_player_ids().is_empty());
        assert_eq!(p.get_inducement_type(), None);
    }

    /// Java's DialogReRollRegenerationMultipleParameter carries a `reRollOptions` field
    /// (constructor, getter, transform pass-through, JSON round-trip). The Rust struct had
    /// dropped this field entirely — this test fails on that pre-fix behavior (field absent)
    /// and passes once the field is restored.
    #[test]
    fn re_roll_options_field_is_preserved() {
        use crate::enums::{ReRollOptions, ReRollProperty};
        let opts = ReRollOptions::new(vec![ReRollProperty::Trr]);
        let p = DialogReRollRegenerationMultipleParameter {
            player_ids: vec!["p1".into()],
            inducement_type: None,
            re_roll_options: vec![opts],
            ..Default::default()
        };
        assert_eq!(p.get_re_roll_options().len(), 1);
        assert!(p.get_re_roll_options()[0].can_actually_reroll());

        // Serde round-trip must preserve the field too.
        let json = serde_json::to_string(&p).unwrap();
        let back: DialogReRollRegenerationMultipleParameter = serde_json::from_str(&json).unwrap();
        assert_eq!(back.get_re_roll_options().len(), 1);
    }

    /// §U1.5 REGENERATION_RE_ROLL_SOURCES (n6 / n10 / n11): 3.2.0 writes `inducementType` (null
    /// too) and no `reRollOptions`; 0909 `toJsonValue` :72-82 omits a null `inducementType` and
    /// always writes `reRollOptions` ({reRollProperties, skill} per player), and `initFrom` reads it.
    #[test]
    fn re_roll_options_are_on_the_wire_from_the_switch_on() {
        use crate::enums::{ReRollOptions, ReRollProperty, Rules, SkillId};
        let base = DialogReRollRegenerationMultipleParameter { player_ids: vec!["p1".into()], ..Default::default() };
        let j = base.to_json_value(Rules::Bb2025).unwrap();
        assert_eq!(j.get("inducementType"), Some(&serde_json::Value::Null));
        assert!(j.get("reRollOptions").is_none());

        let new = DialogReRollRegenerationMultipleParameter {
            player_ids: vec!["p1".into()],
            re_roll_options: vec![ReRollOptions::with_skill(vec![ReRollProperty::Mascot], Some(SkillId::ThinkingMansTroll))],
            re_roll_options_on_wire: true,
            ..Default::default()
        };
        let j = new.to_json_value(Rules::Bb2025).unwrap();
        assert!(j.get("inducementType").is_none());
        assert_eq!(j["reRollOptions"][0]["reRollProperties"], serde_json::json!(["MASCOT"]));
        assert_eq!(j["reRollOptions"][0]["skill"], serde_json::json!("Thinking Man's Troll"));
        let mut back = DialogReRollRegenerationMultipleParameter::default();
        back.init_from(Rules::Bb2025, &j).unwrap();
        assert!(back.re_roll_options_on_wire);
        assert_eq!(back.re_roll_options[0].re_roll_skill, Some(SkillId::ThinkingMansTroll));
        assert!(back.re_roll_options[0].can_actually_reroll());
        assert_eq!(back.to_json_value(Rules::Bb2025).unwrap(), j);
    }
}
