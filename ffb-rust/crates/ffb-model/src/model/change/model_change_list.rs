use serde::{Deserialize, Serialize};
use super::model_change::ModelChange;

/// 1:1 translation of com.fumbbl.ffb.model.change.ModelChangeList.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelChangeList {
    pub changes: Vec<ModelChange>,
}

impl ModelChangeList {
    pub fn add(&mut self, change: ModelChange) { self.changes.push(change); }
    pub fn len(&self) -> usize { self.changes.len() }
    pub fn is_empty(&self) -> bool { self.changes.is_empty() }
    pub fn iter(&self) -> impl Iterator<Item = &ModelChange> { self.changes.iter() }

    /// Java `getChanges()`.
    pub fn get_changes(&self) -> &[ModelChange] { &self.changes }

    /// Java `clear()`.
    pub fn clear(&mut self) { self.changes.clear(); }

    /// Java `applyTo(Game, Set<ModelChangeId> ignore)` (ModelChangeList.java:71-79): every change
    /// not in `ignore`, in order, through one `ModelChangeProcessor`. Java's processor throws on a
    /// value it cannot read; the first such error ends the walk here too.
    pub fn apply_to(&self, game: &mut crate::model::game::Game, ignore: &[crate::enums::ModelChangeId]) -> Result<(), String> {
        use super::model_change_processor::{DecodedModelChange, ModelChangeProcessor};
        let processor = ModelChangeProcessor::new();
        for change in self.get_changes() {
            if ignore.contains(&change.change_id) {
                continue;
            }
            let decoded = DecodedModelChange::decode(game, change)?;
            processor.apply(game, &decoded)?;
        }
        Ok(())
    }

    /// Java `ModelChangeList.initFrom`: clear, then one `ModelChange.initFrom` per element of
    /// `modelChangeArray` (absent/null -> JsonArrayOption's empty array).
    pub fn init_from(&mut self, json: &serde_json::Value) -> Result<(), String> {
        self.clear();
        let obj = json.as_object().ok_or_else(|| "modelChangeList: not an object".to_string())?;
        match obj.get("modelChangeArray") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::Array(arr)) => {
                for mc in arr {
                    self.add(ModelChange::init_from(mc)?);
                }
            }
            Some(other) => return Err(format!("modelChangeArray: not an array: {other}")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{ModelChangeId, ModelChangeDataType};

    #[test]
    fn add_increases_len() {
        let mut list = ModelChangeList::default();
        list.add(ModelChange::new(ModelChangeId::GameSetHomePlaying, ModelChangeDataType::String, serde_json::Value::Null));
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn init_from_clears_and_reads_in_order() {
        let mut list = ModelChangeList::default();
        list.add(ModelChange::new(ModelChangeId::GameSetHomePlaying, ModelChangeDataType::Boolean, serde_json::Value::Null));
        list.init_from(&serde_json::json!({"modelChangeArray": [
            {"modelChangeId": "gameSetHalf", "modelChangeValue": 1},
            {"modelChangeId": "turnDataSetTurnNr", "modelChangeKey": "home", "modelChangeValue": 3}]})).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list.get_changes()[0].change_id, ModelChangeId::GameSetHalf);
        assert_eq!(list.get_changes()[1].get_key(), Some("home"));
        list.init_from(&serde_json::json!({})).unwrap();
        assert!(list.is_empty());
    }

    /// Java `applyTo` (ModelChangeList.java:71-79): changes apply in order, ignored ids are skipped.
    #[test]
    fn apply_to_applies_in_order_and_skips_ignored_ids() {
        use crate::enums::Rules;
        use crate::model::game::Game;
        use crate::model::team::Team;
        let team = |id: &str| Team { id: id.into(), ..Team::default() };
        let mut game = Game::new(team("home"), team("away"), Rules::Bb2025);
        let mut list = ModelChangeList::default();
        list.init_from(&serde_json::json!({"modelChangeArray": [
            {"modelChangeId": "gameSetHalf", "modelChangeValue": 1},
            {"modelChangeId": "gameSetHalf", "modelChangeValue": 2},
            {"modelChangeId": "turnDataSetTurnNr", "modelChangeKey": "home", "modelChangeValue": 3}]})).unwrap();
        list.apply_to(&mut game, &[ModelChangeId::TurnDataSetTurnNr]).unwrap();
        assert_eq!(game.half, 2);
        assert_eq!(game.turn_data_home.turn_nr, 0);
        list.apply_to(&mut game, &[]).unwrap();
        assert_eq!(game.turn_data_home.turn_nr, 3);
    }
}
