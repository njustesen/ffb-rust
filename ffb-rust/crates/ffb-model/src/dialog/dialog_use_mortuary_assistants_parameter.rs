use serde::{Deserialize, Serialize};
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogUseMortuaryAssistantsParameter.
/// Each InjuryDescription is held as its JSON (`InjuryDescription::to_json_value`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogUseMortuaryAssistantsParameter {
    pub team_id: Option<String>,
    pub injury_descriptions: Vec<serde_json::Value>,
    pub max_mortuary_assistants: i32,
}

impl DialogUseMortuaryAssistantsParameter {
    pub fn get_team_id(&self) -> Option<&str> { self.team_id.as_deref() }
    pub fn get_injury_descriptions(&self) -> &[serde_json::Value] { &self.injury_descriptions }
    pub fn get_max_mortuary_assistants(&self) -> i32 { self.max_mortuary_assistants }
}

impl IDialogParameter for DialogUseMortuaryAssistantsParameter {
    fn get_id(&self) -> DialogId { DialogId::USE_MORTUARY_ASSISTANTS }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogUseMortuaryAssistantsParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::USE_MORTUARY_ASSISTANTS, obj)?;
        // Each entry through `new InjuryDescription().initFrom(source, value)` (held as its JSON).
        if let Some(values) = jj::get_array(obj, "injuryDescriptions")? {
            for value in values {
                let mut d = crate::bb2020::InjuryDescription::new();
                d.init_from(rules, value)?;
                self.injury_descriptions.push(d.to_json_value());
            }
        }
        self.team_id = jj::get_string(obj, "teamId")?;
        self.max_mortuary_assistants = jj::get_int(obj, "maxSelects")?;
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, _rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".to_string(), Value::String(DialogId::USE_MORTUARY_ASSISTANTS.get_name().to_string()));
        o.insert("injuryDescriptions".to_string(), Value::Array(self.injury_descriptions.clone()));
        o.insert("teamId".to_string(), jj::string_or_null(self.team_id.as_deref()));
        o.insert("maxSelects".to_string(), Value::from(self.max_mortuary_assistants));
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stores_team_id_and_injury_descriptions() {
        let p = DialogUseMortuaryAssistantsParameter {
            team_id: Some("home".into()),
            injury_descriptions: vec![serde_json::json!({"player": "p2"})],
            ..Default::default()
        };
        assert_eq!(p.get_team_id(), Some("home"));
        assert_eq!(p.get_injury_descriptions().len(), 1);
    }
}

#[cfg(test)]
mod json_tests {
    use crate::dialog::dialog_parameter_factory::DialogParameterFactory;
    use crate::enums::Rules;
    use serde_json::json;

    /// Java initFrom + toJsonValue round trip, the descriptions through InjuryDescription.
    #[test]
    fn json_round_trip() {
        let input = json!({"dialogId": "useMortuaryAssistants", "teamId": "t1", "maxSelects": 1,
            "injuryDescriptions": [{"playerId": "p1", "playerState": 6, "apothecaryTypes": ["TEAM"]}]});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "useMortuaryAssistants",
            "injuryDescriptions": [{"playerId": "p1", "playerState": 6, "seriousInjury": null, "apothecaryTypes": ["TEAM"]}],
            "teamId": "t1", "maxSelects": 1}));
    }
}
