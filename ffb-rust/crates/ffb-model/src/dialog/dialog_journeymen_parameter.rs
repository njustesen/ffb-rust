use serde::{Deserialize, Serialize};
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogJourneymenParameter.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogJourneymenParameter {
    pub team_id: Option<String>,
    pub nr_of_slots: i32,
    pub position_ids: Vec<String>,
}

impl DialogJourneymenParameter {
    pub fn get_team_id(&self) -> Option<&str> { self.team_id.as_deref() }
    pub fn get_nr_of_slots(&self) -> i32 { self.nr_of_slots }
    pub fn get_position_ids(&self) -> &[String] { &self.position_ids }
    pub fn add_position_id(&mut self, id: impl Into<String>) {
        let s = id.into();
        if !s.is_empty() { self.position_ids.push(s); }
    }
}

impl IDialogParameter for DialogJourneymenParameter {
    fn get_id(&self) -> DialogId { DialogId::JOURNEYMEN }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogJourneymenParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, _rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::JOURNEYMEN, obj)?;
        self.team_id = jj::get_string(obj, "teamId")?;
        self.nr_of_slots = jj::get_int(obj, "nrOfSlots")?;
        // Java addPositionIds: only provided (non-empty) ids are kept.
        for id in jj::get_string_array(obj, "positionIds")?.unwrap_or_default().into_iter().flatten() {
            if !id.is_empty() { self.position_ids.push(id); }
        }
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, _rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".to_string(), Value::String(DialogId::JOURNEYMEN.get_name().to_string()));
        o.insert("teamId".to_string(), jj::string_or_null(self.team_id.as_deref()));
        o.insert("nrOfSlots".to_string(), Value::from(self.nr_of_slots));
        o.insert("positionIds".to_string(), jj::string_array(&self.position_ids));
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod json_tests {
    use crate::dialog::dialog_parameter_factory::DialogParameterFactory;
    use crate::enums::Rules;
    use serde_json::json;

    /// Java initFrom + toJsonValue round trip.
    #[test]
    fn json_round_trip() {
        let input = json!({"dialogId": "journeymen", "teamId": "t1", "nrOfSlots": 2, "positionIds": ["a", "", "b"]});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "journeymen", "teamId": "t1", "nrOfSlots": 2, "positionIds": ["a", "b"]}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_position_id_appends_nonempty_strings() {
        let mut p = DialogJourneymenParameter::default();
        p.add_position_id("pos1");
        p.add_position_id("");
        assert_eq!(p.get_position_ids(), &["pos1"]);
    }

}
