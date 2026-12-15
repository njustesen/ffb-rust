use crate::report::i_report::IReport;
use crate::report::report_id::ReportId;

/// Knockout recovery entry — mirrors `KnockoutRecovery` from Java.
#[derive(Debug, Clone)]
pub struct KnockoutRecovery {
    pub player_id: String,
    pub recovered: bool,
    /// Java: fRoll — the recovery die.
    pub roll: i32,
    /// Java: fBloodweiserBabes — kegs applied to the roll.
    pub bloodweiser_babes: i32,
    /// Java: reRollReason (null unless a re-roll was involved).
    pub re_roll_reason: Option<String>,
    /// Upstream f25ace7e0 (§U1.5 BUGMANS_KO_RECOVERY_MODIFIER): `fBugmansXXXXXXModifier`, written
    /// as `bugmansXXXXXXModifier`. None = the 3.2.0 class, which has no such field.
    pub bugmans_xxxxxx_modifier: Option<i32>,
}

impl KnockoutRecovery {
    pub fn new(player_id: String, recovered: bool) -> Self {
        Self { player_id, recovered, roll: 0, bloodweiser_babes: 0, re_roll_reason: None, bugmans_xxxxxx_modifier: None }
    }

    /// Java: `new KnockoutRecovery(playerId, recovering, roll, bloodweiserBabes, null)`.
    pub fn with_roll(player_id: String, recovered: bool, roll: i32, bloodweiser_babes: i32) -> Self {
        Self { player_id, recovered, roll, bloodweiser_babes, re_roll_reason: None, bugmans_xxxxxx_modifier: None }
    }

    pub fn to_json_value(&self) -> serde_json::Value {
        let mut json = serde_json::json!({
            "playerId": self.player_id,
            "recovering": self.recovered,
            "roll": self.roll,
            "bloodweiserBabes": self.bloodweiser_babes,
            "reason": self.re_roll_reason,
        });
        if let Some(modifier) = self.bugmans_xxxxxx_modifier {
            json["bugmansXXXXXXModifier"] = serde_json::json!(modifier);
        }
        json
    }

    pub fn from_json(json: &serde_json::Value) -> Self {
        Self {
            player_id: json["playerId"].as_str().unwrap_or("").to_string(),
            recovered: json["recovering"].as_bool().unwrap_or(false),
            roll: json["roll"].as_i64().unwrap_or(0) as i32,
            bloodweiser_babes: json["bloodweiserBabes"].as_i64().unwrap_or(0) as i32,
            re_roll_reason: json["reason"].as_str().map(str::to_string),
            bugmans_xxxxxx_modifier: json.get("bugmansXXXXXXModifier").and_then(|v| v.as_i64()).map(|v| v as i32),
        }
    }
}

/// Heat exhaustion entry — mirrors `HeatExhaustion` from Java.
#[derive(Debug, Clone)]
pub struct HeatExhaustion {
    pub player_id: String,
    pub roll: i32,
    /// Java `HeatExhaustion.isExhausted()`. bb2020/bb2025 only ever list fainted players
    /// (`new HeatExhaustion(id, true, 0)`); bb2016 lists EVERY rolled player with the real flag.
    pub exhausted: bool,
}

impl HeatExhaustion {
    pub fn new(player_id: String, roll: i32) -> Self {
        Self { player_id, roll, exhausted: true }
    }

    /// Java `new HeatExhaustion(playerId, isExhausted, exhaustionRoll)` (bb2016 heatExhaust).
    pub fn with_exhausted(player_id: String, exhausted: bool, roll: i32) -> Self {
        Self { player_id, roll, exhausted }
    }

    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "playerId": self.player_id,
            "exhausted": self.exhausted,
            "roll": self.roll,
        })
    }

    pub fn from_json(json: &serde_json::Value) -> Self {
        Self {
            player_id: json["playerId"].as_str().unwrap_or("").to_string(),
            roll: json["roll"].as_i64().unwrap_or(0) as i32,
            exhausted: json["exhausted"].as_bool().unwrap_or(true),
        }
    }
}

/// 1:1 translation of `ReportTurnEnd.java`.
#[derive(Debug, Clone)]
pub struct ReportTurnEnd {
    /// `fPlayerIdTouchdown`
    pub player_id_touchdown: Option<String>,
    /// `fKnockoutRecoveries`
    pub knockout_recoveries: Vec<KnockoutRecovery>,
    /// `fHeatExhaustions`
    pub heat_exhaustions: Vec<HeatExhaustion>,
    /// `unzappedPlayers` — Java holds the `Player<?>` objects and `toJsonValue` writes each one
    /// whole (`unzappedArray.add(unzappedPlayer.toJsonValue())`, mixed/ReportTurnEnd.java:126-130).
    /// Rust keeps each player as that serialized value (`Player::to_json_value`, i.e.
    /// `RosterPlayer.toJsonValue()`), taken when the step builds the report.
    pub unzapped_players: Vec<serde_json::Value>,
    /// `heatRoll`
    pub heat_roll: i32,
}

impl ReportTurnEnd {
    pub fn new(
        player_id_touchdown: Option<String>,
        knockout_recoveries: Vec<KnockoutRecovery>,
        heat_exhaustions: Vec<HeatExhaustion>,
        unzapped_players: Vec<serde_json::Value>,
        heat_roll: i32,
    ) -> Self {
        Self { player_id_touchdown, knockout_recoveries, heat_exhaustions, unzapped_players, heat_roll }
    }

    pub fn get_player_id_touchdown(&self) -> Option<&str> { self.player_id_touchdown.as_deref() }
    pub fn get_knockout_recoveries(&self) -> &[KnockoutRecovery] { &self.knockout_recoveries }
    pub fn get_heat_exhaustions(&self) -> &[HeatExhaustion] { &self.heat_exhaustions }
    pub fn get_unzapped_players(&self) -> &[serde_json::Value] { &self.unzapped_players }
    pub fn get_heat_roll(&self) -> i32 { self.heat_roll }

    pub fn to_json_value(&self) -> serde_json::Value {
        let knockout_array: Vec<serde_json::Value> = self.knockout_recoveries
            .iter()
            .map(|k| k.to_json_value())
            .collect();
        let heat_array: Vec<serde_json::Value> = self.heat_exhaustions
            .iter()
            .map(|h| h.to_json_value())
            .collect();
        let unzap_array: Vec<serde_json::Value> = self.unzapped_players.clone();
        serde_json::json!({
            "reportId": self.get_id().get_name(),
            "playerIdTouchdown": self.player_id_touchdown,
            "knockoutRecoveryArray": knockout_array,
            "heatExhaustionArray": heat_array,
            "unzapArray": unzap_array,
            "heatRoll": self.heat_roll,
        })
    }

    pub fn from_json(json: &serde_json::Value) -> Self {
        let knockout_recoveries = json["knockoutRecoveryArray"]
            .as_array()
            .map(|a| a.iter().map(KnockoutRecovery::from_json).collect())
            .unwrap_or_default();
        let heat_exhaustions = json["heatExhaustionArray"]
            .as_array()
            .map(|a| a.iter().map(HeatExhaustion::from_json).collect())
            .unwrap_or_default();
        let unzapped_players = json["unzapArray"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        Self {
            player_id_touchdown: json["playerIdTouchdown"].as_str().map(str::to_string),
            knockout_recoveries,
            heat_exhaustions,
            unzapped_players,
            heat_roll: json["heatRoll"].as_i64().unwrap_or(0) as i32,
        }
    }
}

impl IReport for ReportTurnEnd {
    fn to_json(&self) -> Option<serde_json::Value> { Some(self.to_json_value()) }
    fn get_id(&self) -> ReportId { ReportId::TURN_END }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2016 lists every rolled player with its real `exhausted` flag (dark_elf bb2016
    /// seed 2: Rust wrote `exhausted: true` for all 18).
    #[test]
    fn heat_exhaustion_serialises_the_real_flag() {
        let survivor = HeatExhaustion::with_exhausted("p1".into(), false, 4).to_json_value();
        assert_eq!(survivor["exhausted"], false);
        let fainted = HeatExhaustion::new("p2".into(), 0).to_json_value();
        assert_eq!(fainted["exhausted"], true);
        assert!(!HeatExhaustion::from_json(&survivor).exhausted);
    }

    fn make() -> ReportTurnEnd {
        ReportTurnEnd::new(
            Some("scorer".into()),
            vec![KnockoutRecovery::new("ko1".into(), true)],
            vec![],
            vec![],
            0,
        )
    }

    #[test]
    fn serialization_round_trip() {
        let original = ReportTurnEnd::new(
            Some("scorer".into()),
            vec![KnockoutRecovery::new("ko1".into(), true)],
            vec![HeatExhaustion::new("he1".into(), 3)],
            vec![serde_json::json!({"playerKind": "rosterPlayer", "playerId": "unzap1"})],
            5,
        );
        let json = original.to_json_value();
        let restored = ReportTurnEnd::from_json(&json);
        assert_eq!(restored.player_id_touchdown, original.player_id_touchdown);
        assert_eq!(restored.knockout_recoveries.len(), 1);
        assert_eq!(restored.knockout_recoveries[0].player_id, "ko1");
        assert!(restored.knockout_recoveries[0].recovered);
        assert_eq!(restored.heat_exhaustions.len(), 1);
        assert_eq!(restored.heat_exhaustions[0].player_id, "he1");
        assert_eq!(restored.heat_exhaustions[0].roll, 3);
        assert_eq!(restored.unzapped_players, original.unzapped_players);
        assert_eq!(restored.heat_roll, 5);
    }

    #[test]
    fn to_json_value_has_report_id() {
        let json = make().to_json_value();
        assert_eq!(json["reportId"].as_str(), Some("turnEnd"));
    }
}
