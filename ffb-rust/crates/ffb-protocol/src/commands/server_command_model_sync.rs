use ffb_model::model::animation::Animation;
use ffb_model::model::change::ModelChangeList;
use ffb_model::model::report_list::ReportList;
use ffb_model::model::SoundId;
use ffb_model::enums::NetCommandId;
use crate::commands::server_command::ServerCommand;
use crate::net_command::NetCommand;

/// 1:1 translation of `com.fumbbl.ffb.net.commands.ServerCommandModelSync`.
/// Sends a batch of model changes, reports, an animation, and sound to the client.
#[derive(Debug)]
pub struct ServerCommandModelSync {
    /// Java: base-class `ServerCommand.fCommandNr`.
    pub command_nr: i32,
    /// Java: `fModelChanges` — list of model state deltas.
    pub model_changes: ModelChangeList,
    /// Java: `fReportList` — list of game reports to display.
    pub report_list: ReportList,
    /// Java: `fAnimation` — animation to play on the client (null: none, and no JSON key).
    pub animation: Option<Animation>,
    /// Java: `fSound` — sound to play (null: none).
    pub sound: Option<SoundId>,
    /// Java: `fGameTime` — elapsed game clock in ms.
    pub game_time: i64,
    /// Java: `fTurnTime` — elapsed turn clock in ms.
    pub turn_time: i64,
}

impl ServerCommandModelSync {
    pub fn new(
        model_changes: ModelChangeList,
        report_list: ReportList,
        animation: Option<Animation>,
        sound: Option<SoundId>,
        game_time: i64,
        turn_time: i64,
    ) -> Self {
        Self { command_nr: 0, model_changes, report_list, animation, sound, game_time, turn_time }
    }
    pub fn get_model_changes(&self) -> &ModelChangeList { &self.model_changes }
    pub fn get_report_list(&self) -> &ReportList { &self.report_list }
    pub fn get_animation(&self) -> Option<&Animation> { self.animation.as_ref() }
    pub fn get_sound(&self) -> Option<SoundId> { self.sound }
    pub fn get_game_time(&self) -> i64 { self.game_time }
    pub fn get_turn_time(&self) -> i64 { self.turn_time }

    /// Java: `ServerCommandModelSync.toJsonValue()`; the report list as Java's
    /// `ReportList.toJsonValue()` (`{"reports": [...]}`).
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ServerCommand { command_nr: self.command_nr };
        let mut map = base.base_json_fields(self.get_id());
        // Java `ModelChangeList.toJsonValue()`: `{"modelChangeArray": [...]}`.
        map.insert(
            "modelChangeList".to_string(),
            ffb_model::model::change::model_change_diff::list_to_json_value(&self.model_changes),
        );
        map.insert("reportList".to_string(), self.report_list.to_json_value());
        // Java :93-96: the animation only when there is one; the sound by name, null when none.
        if let Some(animation) = &self.animation {
            map.insert("animation".to_string(), animation.to_json_value());
        }
        map.insert("sound".to_string(), serde_json::json!(self.sound.map(|s| s.get_name())));
        map.insert("gameTime".to_string(), serde_json::json!(self.game_time));
        map.insert("turnTime".to_string(), serde_json::json!(self.turn_time));
        serde_json::Value::Object(map)
    }

    /// `init_from` with no factory source: the report list stays empty (a report is built by
    /// the game's `ReportFactory`, which needs the game's rules).
    pub fn from_json(json: &serde_json::Value) -> Self {
        Self::init_from(None, json)
    }

    /// Java: `ServerCommandModelSync.initFrom(source, jsonValue)`; `rules` stands for the
    /// source's (the game's) `ReportFactory` that `ReportList.initFrom` uses. A report list Java
    /// could not read throws there; here it stays as far as it was read (no error channel).
    pub fn init_from(rules: Option<ffb_model::enums::Rules>, json: &serde_json::Value) -> Self {
        let base = ServerCommand::base_from_json(json);
        let mut report_list = ReportList::new();
        if let (Some(rules), Some(list)) = (rules, json.get("reportList").filter(|v| !v.is_null())) {
            let _ = report_list.init_from(rules, list);
        }
        // Java: `fModelChanges = new ModelChangeList(); if (object != null) initFrom(..)`.
        let mut model_changes = ModelChangeList::default();
        if let Some(list) = json.get("modelChangeList").filter(|v| !v.is_null()) {
            // A list Java could not read throws there; here it stays empty (from_json has no
            // error channel).
            let _ = model_changes.init_from(list);
        }
        // Java :116-121: an animation object when present (Animation.initFrom), the sound by name.
        let animation = json.get("animation").filter(|v| v.is_object()).map(Animation::from_json);
        let sound = json.get("sound").and_then(|v| v.as_str()).and_then(SoundId::for_name);
        Self {
            command_nr: base.command_nr,
            model_changes,
            report_list,
            animation,
            sound,
            game_time: json.get("gameTime").and_then(|v| v.as_i64()).unwrap_or(0),
            turn_time: json.get("turnTime").and_then(|v| v.as_i64()).unwrap_or(0),
        }
    }
}

impl Default for ServerCommandModelSync {
    fn default() -> Self {
        Self {
            command_nr: 0,
            model_changes: ModelChangeList::default(),
            report_list: ReportList::default(),
            animation: None,
            sound: None,
            game_time: 0,
            turn_time: 0,
        }
    }
}

impl NetCommand for ServerCommandModelSync {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ServerModelSync
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_stored() {
        let cmd = ServerCommandModelSync::new(
            ModelChangeList::default(),
            ReportList::default(),
            None,
            Some(SoundId::TOUCHDOWN),
            5000,
            2000,
        );
        assert_eq!(cmd.get_sound(), Some(SoundId::TOUCHDOWN));
        assert_eq!(cmd.get_game_time(), 5000);
        assert_eq!(cmd.get_turn_time(), 2000);
    }

    #[test]
    fn default_zero_times() {
        let cmd = ServerCommandModelSync::default();
        assert_eq!(cmd.game_time, 0);
        assert_eq!(cmd.turn_time, 0);
    }

    #[test]
    fn size_of_is_at_least_zero() {
        let _ = std::mem::size_of::<ServerCommandModelSync>();
    }

    #[test]
    fn get_id_is_server_model_sync() {
        assert_eq!(ServerCommandModelSync::default().get_id(), NetCommandId::ServerModelSync);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_times() {
        let mut cmd = ServerCommandModelSync::default();
        cmd.command_nr = 4;
        cmd.game_time = 100;
        cmd.turn_time = 50;
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "serverModelSync");
        assert_eq!(json["commandNr"], 4);
        assert_eq!(json["gameTime"], 100);
        assert_eq!(json["turnTime"], 50);
        // Java :93-96: no animation key without one; a null sound.
        assert!(json["sound"].is_null());
        assert!(json.get("animation").is_none());
    }

    #[test]
    fn round_trip_with_times_and_sound() {
        let mut cmd = ServerCommandModelSync::new(
            ModelChangeList::default(),
            ReportList::default(),
            None,
            Some(SoundId::BLOCK),
            7000,
            3000,
        );
        cmd.command_nr = 9;
        let json = cmd.to_json_value();
        let restored = ServerCommandModelSync::from_json(&json);
        assert_eq!(restored.command_nr, 9);
        assert_eq!(restored.sound, Some(SoundId::BLOCK));
        assert_eq!(restored.game_time, 7000);
        assert_eq!(restored.turn_time, 3000);
    }

    /// ServerCommandModelSync.java:88, :106-110 with ModelChangeList.toJsonValue / initFrom: the
    /// changes travel as `modelChangeList.modelChangeArray`, which is what the Java server sends.
    #[test]
    fn model_changes_use_javas_model_change_array() {
        let java = serde_json::json!({"netCommandId": "serverModelSync", "commandNr": 3,
            "modelChangeList": {"modelChangeArray": [
                {"modelChangeId": "gameSetHalf", "modelChangeKey": null, "modelChangeValue": 2}]},
            "sound": "block", "gameTime": 1, "turnTime": 2});
        let cmd = ServerCommandModelSync::from_json(&java);
        assert_eq!(cmd.model_changes.len(), 1);
        assert_eq!(cmd.to_json_value()["modelChangeList"], java["modelChangeList"]);
    }

    #[test]
    fn round_trip_with_defaults() {
        let cmd = ServerCommandModelSync::default();
        let json = cmd.to_json_value();
        let restored = ServerCommandModelSync::from_json(&json);
        assert_eq!(restored.game_time, 0);
        assert_eq!(restored.turn_time, 0);
        assert!(restored.report_list.is_empty());
    }
}
