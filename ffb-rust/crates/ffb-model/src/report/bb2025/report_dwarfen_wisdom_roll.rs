use crate::report::i_report::IReport;
use crate::report::report_id::ReportId;

/// 1:1 translation of upstream `com.fumbbl.ffb.report.bb2025.ReportDwarfenWisdomRoll` (§U1.5
/// dwarfen wisdom, upstream `6de4a3ebb`, unchanged at 0909 `b53c68235` and the head; not in 3.2.0).
/// JSON (`toJsonValue`): REPORT_ID, NR_OF_PLAYERS (`amount`), TEAM_ID, ROLL.
#[derive(Debug, Clone)]
pub struct ReportDwarfenWisdomRoll {
    pub team_id: String,
    pub amount: i32,
    pub roll: i32,
}

impl ReportDwarfenWisdomRoll {
    /// Java `ReportDwarfenWisdomRoll(String teamId, int roll, int amount)`.
    pub fn new(team_id: String, roll: i32, amount: i32) -> Self {
        Self { team_id, amount, roll }
    }

    pub fn get_team_id(&self) -> &str { &self.team_id }
    pub fn get_amount(&self) -> i32 { self.amount }
    pub fn get_roll(&self) -> i32 { self.roll }

    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "reportId": self.get_id().get_name(),
            "nrOfPlayers": self.amount,
            "teamId": self.team_id,
            "roll": self.roll,
        })
    }

    pub fn from_json(json: &serde_json::Value) -> Self {
        Self {
            team_id: json["teamId"].as_str().unwrap_or("").to_string(),
            amount: json["nrOfPlayers"].as_i64().unwrap_or(0) as i32,
            roll: json["roll"].as_i64().unwrap_or(0) as i32,
        }
    }
}

impl IReport for ReportDwarfenWisdomRoll {
    fn to_json(&self) -> Option<serde_json::Value> { Some(self.to_json_value()) }
    fn get_id(&self) -> ReportId { ReportId::DWARFEN_WISDOM_ROLL }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java `toJsonValue` / `initFrom`: NR_OF_PLAYERS carries the amount, ROLL the d3.
    #[test]
    fn serialization_round_trip() {
        let original = ReportDwarfenWisdomRoll::new("t1".into(), 3, 2);
        let json = original.to_json_value();
        assert_eq!(json["reportId"].as_str(), Some("dwarfenWisdomRoll"));
        assert_eq!(json["nrOfPlayers"].as_i64(), Some(2));
        assert_eq!(json["roll"].as_i64(), Some(3));
        let restored = ReportDwarfenWisdomRoll::from_json(&json);
        assert_eq!((restored.team_id.as_str(), restored.roll, restored.amount), ("t1", 3, 2));
    }
}
