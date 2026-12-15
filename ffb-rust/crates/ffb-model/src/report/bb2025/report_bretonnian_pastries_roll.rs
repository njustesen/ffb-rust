use crate::report::i_report::IReport;
use crate::report::report_id::ReportId;

/// 1:1 translation of upstream `com.fumbbl.ffb.report.bb2025.ReportBretonnianPastriesRoll`
/// (§U1.5 BRETONNIAN_PASTRIES, 1f850a9cb; unchanged at the head 25e2eec3e; not in 3.2.0).
/// JSON (`toJsonValue`): REPORT_ID, TEAM_ID, PLAYER_ID, ROLL, SUCCESSFUL. Java's `addStats`
/// (a single D6 die stat with MINIMUM_ROLL) has no Rust counterpart: Rust keeps no dice stats.
#[derive(Debug, Clone)]
pub struct ReportBretonnianPastriesRoll {
    pub team_id: Option<String>,
    pub player_id: Option<String>,
    pub roll: i32,
    pub successful: bool,
}

impl ReportBretonnianPastriesRoll {
    /// Java `MINIMUM_ROLL = 2`.
    pub const MINIMUM_ROLL: i32 = 2;

    /// Java `ReportBretonnianPastriesRoll(String teamId, String playerId, int roll, boolean successful)`.
    pub fn new(team_id: Option<String>, player_id: Option<String>, roll: i32, successful: bool) -> Self {
        Self { team_id, player_id, roll, successful }
    }

    pub fn get_team_id(&self) -> Option<&str> { self.team_id.as_deref() }
    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_roll(&self) -> i32 { self.roll }
    pub fn is_successful(&self) -> bool { self.successful }

    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "reportId": self.get_id().get_name(),
            "teamId": self.team_id,
            "playerId": self.player_id,
            "roll": self.roll,
            "successful": self.successful,
        })
    }

    pub fn from_json(json: &serde_json::Value) -> Self {
        Self {
            team_id: json["teamId"].as_str().map(str::to_string),
            player_id: json["playerId"].as_str().map(str::to_string),
            roll: json["roll"].as_i64().unwrap_or(0) as i32,
            successful: json["successful"].as_bool().unwrap_or(false),
        }
    }
}

impl IReport for ReportBretonnianPastriesRoll {
    fn to_json(&self) -> Option<serde_json::Value> { Some(self.to_json_value()) }
    fn get_id(&self) -> ReportId { ReportId::BRETONNIAN_PASTRIES_ROLL }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;

    fn round_trip(r: &ReportBretonnianPastriesRoll) -> ReportBretonnianPastriesRoll {
        let text = r.to_json_value().to_string();
        ReportBretonnianPastriesRoll::from_json(&serde_json::from_str(&text).unwrap())
    }

    /// u14head ReportBretonnianPastriesRollTest.successfulRollSurvivesJsonRoundTrip /
    /// failedRollSurvivesJsonRoundTrip.
    #[test]
    fn rolls_survive_a_json_round_trip() {
        let r = round_trip(&ReportBretonnianPastriesRoll::new(Some("team1".into()), Some("player1".into()), 4, true));
        assert_eq!(r.get_id(), ReportId::BRETONNIAN_PASTRIES_ROLL);
        assert_eq!((r.get_team_id(), r.get_player_id(), r.get_roll(), r.is_successful()),
                   (Some("team1"), Some("player1"), 4, true));
        let r = round_trip(&ReportBretonnianPastriesRoll::new(Some("team2".into()), Some("player2".into()), 1, false));
        assert_eq!((r.get_team_id(), r.get_player_id(), r.get_roll(), r.is_successful()),
                   (Some("team2"), Some("player2"), 1, false));
    }

    /// u14head ReportBretonnianPastriesRollTest.jsonUsesExpectedKeys.
    #[test]
    fn json_uses_the_java_keys() {
        let j = ReportBretonnianPastriesRoll::new(Some("team1".into()), Some("player1".into()), 6, true).to_json_value();
        assert_eq!(j["reportId"], "bretonnianPastriesRoll");
        assert_eq!(j["teamId"], "team1");
        assert_eq!(j["playerId"], "player1");
        assert_eq!(j["roll"], 6);
        assert_eq!(j["successful"], true);
        assert_eq!(ReportBretonnianPastriesRoll::MINIMUM_ROLL, 2);
    }

    /// u14head ReportBretonnianPastriesRollTest.reportIsRegisteredForBb2025Only.
    #[test]
    fn the_report_is_registered_for_bb2025_only() {
        let j = ReportBretonnianPastriesRoll::new(Some("t".into()), Some("p".into()), 3, true).to_json_value();
        let id = ReportId::BRETONNIAN_PASTRIES_ROLL;
        assert!(crate::report::report_factory::init_from(Rules::Bb2025, id, &j).is_ok());
        assert!(crate::report::report_factory::init_from(Rules::Bb2020, id, &j).is_err());
    }
}
