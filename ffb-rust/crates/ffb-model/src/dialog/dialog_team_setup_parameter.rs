use serde::{Deserialize, Serialize};
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogTeamSetupParameter.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogTeamSetupParameter {
    pub load_dialog: bool,
    pub setup_names: Vec<String>,
}

impl DialogTeamSetupParameter {
    pub fn is_load_dialog(&self) -> bool { self.load_dialog }
    pub fn get_setup_names(&self) -> &[String] { &self.setup_names }
    pub fn add_setup_name(&mut self, name: impl Into<String>) {
        let s = name.into();
        if !s.is_empty() { self.setup_names.push(s); }
    }
}

impl IDialogParameter for DialogTeamSetupParameter {
    fn get_id(&self) -> DialogId { DialogId::TEAM_SETUP }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogTeamSetupParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, _rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::TEAM_SETUP, obj)?;
        self.load_dialog = jj::get_boolean(obj, "loadDialog")?;
        // Java add(String[]): only provided names are kept.
        for name in jj::get_string_array(obj, "setupNames")?.unwrap_or_default().into_iter().flatten() {
            if !name.is_empty() { self.setup_names.push(name); }
        }
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, _rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".to_string(), Value::String(DialogId::TEAM_SETUP.get_name().to_string()));
        o.insert("loadDialog".to_string(), Value::Bool(self.load_dialog));
        o.insert("setupNames".to_string(), jj::string_array(&self.setup_names));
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
        let input = json!({"dialogId": "teamSetup", "loadDialog": true, "setupNames": ["s1"]});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "teamSetup", "loadDialog": true, "setupNames": ["s1"]}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn add_setup_name_filters_empty() {
        let mut p = DialogTeamSetupParameter::default();
        p.add_setup_name("MySetup");
        p.add_setup_name("");
        assert_eq!(p.get_setup_names().len(), 1);
        assert_eq!(p.get_setup_names()[0], "MySetup");
    }
}
