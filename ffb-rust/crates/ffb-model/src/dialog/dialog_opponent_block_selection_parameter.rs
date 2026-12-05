use serde::{Deserialize, Serialize};
use super::dialog_id::DialogId;
use super::i_dialog_parameter::IDialogParameter;

/// 1:1 translation of com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionParameter.
/// Each BlockRoll is held as its JSON (`BlockRoll::to_json_value`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DialogOpponentBlockSelectionParameter {
    pub team_id: Option<String>,
    /// Serialized BlockRoll entries.
    pub block_rolls: Vec<serde_json::Value>,
}

impl DialogOpponentBlockSelectionParameter {
    pub fn get_team_id(&self) -> Option<&str> { self.team_id.as_deref() }
    pub fn get_block_rolls(&self) -> &[serde_json::Value] { &self.block_rolls }
}

impl IDialogParameter for DialogOpponentBlockSelectionParameter {
    fn get_id(&self) -> DialogId { DialogId::OPPONENT_BLOCK_SELECTION }
    fn transform(&self) -> Box<dyn IDialogParameter> { Box::new(self.clone()) }
}

// JSON serialization (BACKLOG §O).
impl DialogOpponentBlockSelectionParameter {
    /// Java `initFrom(IFactorySource, JsonValue)`.
    pub fn init_from(&mut self, _rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        super::util_dialog_parameter::validate_dialog_id_json(DialogId::OPPONENT_BLOCK_SELECTION, obj)?;
        // Each entry through `new BlockRoll().initFrom(source, roll)` (held as its JSON).
        self.block_rolls = jj::get_json_array_option(obj, "blockRolls")?
            .iter()
            .map(|v| {
                let mut roll = crate::model::block_roll::BlockRoll::default();
                roll.init_from(v).map(|_| roll.to_json_value())
            })
            .collect::<Result<_, _>>()?;
        // Java reads the id from IJsonOption.PLAYER_ID ("playerId").
        self.team_id = jj::get_string(obj, "playerId")?;
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self, _rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::util::java_json as jj;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        o.insert("dialogId".to_string(), Value::String(DialogId::OPPONENT_BLOCK_SELECTION.get_name().to_string()));
        o.insert("blockRolls".to_string(), Value::Array(self.block_rolls.clone()));
        o.insert("playerId".to_string(), jj::string_or_null(self.team_id.as_deref()));
        Ok(Value::Object(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_rolls_stored_correctly() {
        let roll = serde_json::json!({"die": "skull"});
        let p = DialogOpponentBlockSelectionParameter { team_id: None, block_rolls: vec![roll.clone()] };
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
        let input = json!({"dialogId": "opponentBlockSelection", "blockRolls": [roll.clone()], "playerId": "x1"});
        let p = DialogParameterFactory::new().for_json_value(Rules::Bb2025, &input).unwrap().expect("parameter");
        assert_eq!(p.to_json_value(Rules::Bb2025).unwrap(), json!({"dialogId": "opponentBlockSelection", "blockRolls": [roll], "playerId": "x1"}));
    }
}
