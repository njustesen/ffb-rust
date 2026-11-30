use serde::{Deserialize, Serialize};
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogPilingOnParameter.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogPilingOnParameter {
    pub player_id: Option<String>,
    pub re_roll_injury: bool,
    pub uses_a_team_reroll: bool,
}

impl DialogPilingOnParameter {
    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn is_re_roll_injury(&self) -> bool { self.re_roll_injury }
    pub fn is_uses_a_team_reroll(&self) -> bool { self.uses_a_team_reroll }
}

impl IDialogParameter for DialogPilingOnParameter {
    fn get_id(&self) -> DialogId { DialogId::PILING_ON }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogPilingOnParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, _rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::PILING_ON, obj)?;
        self.player_id = jj::get_string(obj, "playerId")?;
        self.re_roll_injury = jj::get_boolean(obj, "reRollInjury")?;
        // Java: `Boolean usesATeamReroll = ...; fUsesATeamReroll = (usesATeamReroll != null) ? usesATeamReroll : false`
        // (replays from before the option existed have no such key).
        self.uses_a_team_reroll = jj::get_boolean_object(obj, "usesATeamReroll")?.unwrap_or(false);
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, _rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".into(), Value::from(DialogId::PILING_ON.get_name()));
        o.insert("playerId".into(), jj::string_or_null(self.player_id.as_deref()));
        o.insert("reRollInjury".into(), Value::from(self.re_roll_injury));
        o.insert("usesATeamReroll".into(), Value::from(self.uses_a_team_reroll));
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;
    use serde_json::json;

    #[test]
    fn json_round_trip_matches_java() {
        let input = json!({"dialogId": "pilingOn", "playerId": "p1", "reRollInjury": true, "usesATeamReroll": true});
        let mut d = DialogPilingOnParameter::default();
        d.init_from(Rules::Bb2016, &input).unwrap();
        assert_eq!(d.to_json_value(Rules::Bb2016).unwrap(), input);
        // An old replay has no usesATeamReroll: Java reads null and stores false.
        let mut old = DialogPilingOnParameter::default();
        old.init_from(Rules::Bb2016, &json!({"dialogId": "pilingOn", "playerId": "p1", "reRollInjury": false})).unwrap();
        assert!(!old.uses_a_team_reroll);
        assert_eq!(old.to_json_value(Rules::Bb2016).unwrap()["usesATeamReroll"], json!(false));
    }
}
