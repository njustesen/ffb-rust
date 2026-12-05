use serde::{Deserialize, Serialize};
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsParameter.
/// Each BlockRoll is held as its JSON (`BlockRoll::to_json_value`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogReRollBlockForTargetsParameter {
    pub player_id: Option<String>,
    pub block_rolls: Vec<serde_json::Value>,
}

impl DialogReRollBlockForTargetsParameter {
    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_block_rolls(&self) -> &[serde_json::Value] { &self.block_rolls }
}

impl IDialogParameter for DialogReRollBlockForTargetsParameter {
    fn get_id(&self) -> DialogId { DialogId::RE_ROLL_BLOCK_FOR_TARGETS }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogReRollBlockForTargetsParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, _rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::RE_ROLL_BLOCK_FOR_TARGETS, obj)?;
        // Each entry through `new BlockRoll().initFrom(source, roll)` (held as its JSON).
        self.block_rolls = jj::get_json_array_option(obj, "blockRolls")?
            .iter()
            .map(|v| {
                let mut roll = crate::model::block_roll::BlockRoll::default();
                roll.init_from(v).map(|_| roll.to_json_value())
            })
            .collect::<Result<_, _>>()?;
        // Java reads the id from IJsonOption.PLAYER_ID ("playerId").
        self.player_id = jj::get_string(obj, "playerId")?;
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, _rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".to_string(), Value::String(DialogId::RE_ROLL_BLOCK_FOR_TARGETS.get_name().to_string()));
        o.insert("blockRolls".to_string(), Value::Array(self.block_rolls.clone()));
        o.insert("playerId".to_string(), jj::string_or_null(self.player_id.as_deref()));
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_rolls_stored_correctly() {
        let roll = serde_json::json!({"result": "both_down"});
        let p = DialogReRollBlockForTargetsParameter { player_id: None, block_rolls: vec![roll.clone()] };
        assert_eq!(p.get_block_rolls().len(), 1);
        assert_eq!(p.get_block_rolls()[0], roll);
    }

}

#[cfg(test)]
mod json_tests {
    use crate::dialog::dialog_parameter_factory::DialogParameterFactory;
    use crate::enums::Rules;
    use serde_json::json;

    /// Java initFrom + toJsonValue round trip, each roll through BlockRoll (:167-208).
    #[test]
    fn json_round_trip() {
        let roll = json!({"playerId": "d1", "successfulDauntless": false, "nrOfDice": 2, "blockRoll": [1, 6],
            "selectedIndex": -1, "isOwnChoice": true, "playerStateOld": 1, "blockRollId": 3,
            "reRollSources": ["Pro"], "reRolledDice": [], "proIndex": 0, "doubleTargetStrength": false});
        let input = json!({"dialogId": "reRollBlockForTargets", "blockRolls": [roll.clone()], "playerId": "x1"});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "reRollBlockForTargets", "blockRolls": [roll], "playerId": "x1"}));
    }
}
