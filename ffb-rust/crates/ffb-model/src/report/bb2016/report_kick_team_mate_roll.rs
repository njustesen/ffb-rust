use crate::report::i_report::IReport;
use crate::report::report_id::ReportId;

/// 1:1 translation of `ReportKickTeamMateRoll.java`.
#[derive(Debug, Clone)]
pub struct ReportKickTeamMateRoll {
    pub kicking_player_id: String,
    pub kicked_player_id: String,
    pub kick_distance: i32,
    pub successful: bool,
    pub re_rolled: bool,
    pub roll: Vec<i32>,
}

impl ReportKickTeamMateRoll {
    pub fn new(
        kicking_player_id: String,
        kicked_player_id: String,
        successful: bool,
        roll: Vec<i32>,
        re_rolled: bool,
        kick_distance: i32,
    ) -> Self {
        Self { kicking_player_id, kicked_player_id, kick_distance, successful, re_rolled, roll }
    }

    pub fn get_kicking_player_id(&self) -> &str { &self.kicking_player_id }
    pub fn get_kicked_player_id(&self) -> &str { &self.kicked_player_id }
    pub fn get_kick_distance(&self) -> i32 { self.kick_distance }
    pub fn is_successful(&self) -> bool { self.successful }
    pub fn is_re_rolled(&self) -> bool { self.re_rolled }
    pub fn get_roll(&self) -> &[i32] { &self.roll }

    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "reportId": self.get_id().get_name(),
            "playerId": self.kicking_player_id,
            "defenderId": self.kicked_player_id,
            "distance": self.kick_distance,
            "successful": self.successful,
            "reRolled": self.re_rolled,
            "rolls": self.roll,
        })
    }

    pub fn from_json(json: &serde_json::Value) -> Self {
        Self {
            kicking_player_id: json["playerId"].as_str().unwrap_or("").to_string(),
            kicked_player_id: json["defenderId"].as_str().unwrap_or("").to_string(),
            kick_distance: json["distance"].as_i64().unwrap_or(0) as i32,
            successful: json["successful"].as_bool().unwrap_or(false),
            re_rolled: json["reRolled"].as_bool().unwrap_or(false),
            roll: json["rolls"].as_array().map(|a| a.iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect()).unwrap_or_default(),
        }
    }
}

impl IReport for ReportKickTeamMateRoll {
    fn to_json(&self) -> Option<serde_json::Value> { Some(self.to_json_value()) }
    fn get_id(&self) -> ReportId { ReportId::KICK_TEAM_MATE_ROLL }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make() -> ReportKickTeamMateRoll {
        ReportKickTeamMateRoll::new("kicker".into(), "kicked".into(), true, vec![3, 4], false, 3)
    }

    /// Java ReportKickTeamMateRoll.toJsonValue :93 writes the kicked player as
    /// IJsonOption.DEFENDER_ID ("defenderId"), which the client reads back (:106).
    #[test]
    fn the_kicked_player_is_written_as_defender_id() {
        let json = make().to_json_value();
        assert_eq!(json["defenderId"], "kicked");
        assert!(json.get("kickedPlayerId").is_none());
    }

    #[test]
    fn serialization_round_trip() {
        let original = make();
        let json = original.to_json_value();
        let restored = ReportKickTeamMateRoll::from_json(&json);
        assert_eq!(restored.kicking_player_id, original.kicking_player_id);
        assert_eq!(restored.kicked_player_id, original.kicked_player_id);
        assert_eq!(restored.kick_distance, original.kick_distance);
        assert_eq!(restored.successful, original.successful);
        assert_eq!(restored.roll, original.roll);
    }

    #[test]
    fn to_json_value_has_report_id() {
        let json = make().to_json_value();
        assert_eq!(json["reportId"].as_str(), Some("kickTeamMateRoll"));
    }
}
