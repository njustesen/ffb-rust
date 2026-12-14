//! Upstream `com.fumbbl.ffb.report.bb2025.ReportSquigRage` (d97d0232f, §U1.5 switch SQUIG_RAGE;
//! unchanged up to the head 25e2eec3e). Not in the 3.2.0 jar: only the switch-gated StepSquigRage
//! writes it, and `report_factory::init_from` decodes it only at a loading revision with the switch.
use crate::report::i_report::IReport;
use crate::report::report_id::ReportId;

/// Java `ReportSquigRage.Outcome`.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SquigRageOutcome {
    MUST_BLOCK,
    KNOCKS_DOWN_TEAM_MATE,
    DISTRACTED,
}

impl SquigRageOutcome {
    /// Java `outcome.name()`.
    pub fn name(self) -> &'static str {
        match self {
            SquigRageOutcome::MUST_BLOCK => "MUST_BLOCK",
            SquigRageOutcome::KNOCKS_DOWN_TEAM_MATE => "KNOCKS_DOWN_TEAM_MATE",
            SquigRageOutcome::DISTRACTED => "DISTRACTED",
        }
    }

    /// Java `Outcome.valueOf(status)` (an unknown name throws there; `None` here).
    pub fn value_of(name: &str) -> Option<Self> {
        [SquigRageOutcome::MUST_BLOCK, SquigRageOutcome::KNOCKS_DOWN_TEAM_MATE, SquigRageOutcome::DISTRACTED]
            .into_iter().find(|o| o.name() == name)
    }
}

/// Java `ReportSquigRage(playerId, outcome, teamMateId)`.
#[derive(Debug, Clone)]
pub struct ReportSquigRage {
    pub player_id: Option<String>,
    pub team_mate_id: Option<String>,
    pub outcome: Option<SquigRageOutcome>,
}

impl ReportSquigRage {
    pub fn new(player_id: Option<String>, outcome: SquigRageOutcome, team_mate_id: Option<String>) -> Self {
        Self { player_id, team_mate_id, outcome: Some(outcome) }
    }

    /// Java `toJsonValue`: REPORT_ID, PLAYER_ID, DEFENDER_ID (the team-mate), STATUS (the
    /// outcome's name, null without one).
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "reportId": ReportId::SQUIG_RAGE.get_name(),
            "playerId": self.player_id,
            "defenderId": self.team_mate_id,
            "status": self.outcome.map(SquigRageOutcome::name),
        })
    }

    /// Java `initFrom`.
    pub fn from_json(json: &serde_json::Value) -> Self {
        Self {
            player_id: json["playerId"].as_str().map(str::to_string),
            team_mate_id: json["defenderId"].as_str().map(str::to_string),
            outcome: json["status"].as_str().and_then(SquigRageOutcome::value_of),
        }
    }
}

impl IReport for ReportSquigRage {
    fn to_json(&self) -> Option<serde_json::Value> { Some(self.to_json_value()) }
    fn get_id(&self) -> ReportId { ReportId::SQUIG_RAGE }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream ReportSquigRage.toJsonValue / initFrom (d97d0232f :52-70).
    #[test]
    fn json_round_trips_with_the_outcome_as_status() {
        let r = ReportSquigRage::new(Some("p1".into()), SquigRageOutcome::KNOCKS_DOWN_TEAM_MATE, Some("p2".into()));
        let j = r.to_json_value();
        assert_eq!(j["reportId"], "squigRage");
        assert_eq!(j["defenderId"], "p2");
        assert_eq!(j["status"], "KNOCKS_DOWN_TEAM_MATE");
        let back = ReportSquigRage::from_json(&j);
        assert_eq!(back.outcome, Some(SquigRageOutcome::KNOCKS_DOWN_TEAM_MATE));
        assert_eq!(back.player_id.as_deref(), Some("p1"));
        assert_eq!(back.team_mate_id.as_deref(), Some("p2"));
    }
}
