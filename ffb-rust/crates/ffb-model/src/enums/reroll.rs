use serde::{Deserialize, Serialize};

/// Properties a re-roll source may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReRollProperty {
    /// Team re-roll token.
    Trr,
    BrilliantCoaching,
    /// Mascot (counts as actual re-roll).
    Mascot,
    /// Pro skill re-roll.
    Pro,
    /// Loner — must roll to use.
    Loner,
    PumpUpTheCrowd,
    ShowStar,
    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n321/n322/n325, 1121 `ReRollProperty.java`): one
    /// property for the drive bonus re-rolls (Brilliant Coaching, Pump Up The Crowd, Star of the
    /// Show), not an actual re-roll.
    DriveBonus,
    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n321): Leader is on offer, not an actual re-roll.
    Leader,
}

impl ReRollProperty {
    pub fn name(self) -> &'static str {
        match self {
            ReRollProperty::Trr => "TRR",
            ReRollProperty::BrilliantCoaching => "BRILLIANT_COACHING",
            ReRollProperty::Mascot => "MASCOT",
            ReRollProperty::Pro => "PRO",
            ReRollProperty::Loner => "LONER",
            ReRollProperty::PumpUpTheCrowd => "PUMP_UP_THE_CROWD",
            ReRollProperty::ShowStar => "SHOW_STAR",
            ReRollProperty::DriveBonus => "DRIVE_BONUS",
            ReRollProperty::Leader => "LEADER",
        }
    }

    /// Java `ReRollPropertyFactory.forName`: the first value (declaration order) whose name
    /// `equalsIgnoreCase` the input, else null.
    ///
    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n323 / n325, 1121 `ReRollPropertyFactory.java:22-28`):
    /// from the switch on (the loading revision) the values are TRR, DRIVE_BONUS, MASCOT, PRO,
    /// LONER, LEADER and the legacy names BRILLIANT_COACHING / PUMP_UP_THE_CROWD / SHOW_STAR
    /// (:19-20) read as DRIVE_BONUS.
    pub fn for_name_ignore_case(name: &str) -> Option<Self> {
        use crate::model::server_revision::{loading_revision, sw};
        if loading_revision().is_on(sw::EXPLICIT_TEAM_RE_ROLL_SOURCES) {
            let eq = |a: &str| crate::util::java_json::java_equals_ignore_case(a, name);
            if ["BRILLIANT_COACHING", "PUMP_UP_THE_CROWD", "SHOW_STAR"].into_iter().any(eq) {
                return Some(ReRollProperty::DriveBonus);
            }
            return [
                ReRollProperty::Trr, ReRollProperty::DriveBonus, ReRollProperty::Mascot,
                ReRollProperty::Pro, ReRollProperty::Loner, ReRollProperty::Leader,
            ]
            .into_iter()
            .find(|p| eq(p.name()));
        }
        [
            ReRollProperty::Trr, ReRollProperty::BrilliantCoaching, ReRollProperty::Mascot,
            ReRollProperty::Pro, ReRollProperty::Loner, ReRollProperty::PumpUpTheCrowd,
            ReRollProperty::ShowStar,
        ]
        .into_iter()
        .find(|p| crate::util::java_json::java_equals_ignore_case(p.name(), name))
    }

    /// Java (the dialog / `BlockRollProperties` decoders, BACKLOG §O):
    /// `ReRollPropertyFactory factory = source.getFactory(RE_ROLL_PROPERTY);`
    /// `Arrays.stream(RE_ROLL_PROPERTIES.getFrom(source, obj)).map(factory::forName)`.
    /// The factory is `@RulesCollection(BB2025)` only, so in any other ruleset it is null and the
    /// bound method reference `factory::forName` throws even for an empty array; an absent or null
    /// array throws too (`Arrays.stream(null)`); a JSON-null element or an unknown name is a null
    /// list entry (`None`).
    pub fn list_from_json(
        rules: crate::enums::Rules,
        obj: &crate::util::java_json::JsonObject,
    ) -> Result<Vec<Option<Self>>, String> {
        let names = crate::util::java_json::get_string_array(obj, "reRollProperties")?
            .ok_or("reRollProperties: NullPointerException (Arrays.stream(null))")?;
        if rules != crate::enums::Rules::Bb2025 {
            return Err(format!("no ReRollPropertyFactory for {rules:?} (factory::forName on null)"));
        }
        Ok(names.iter().map(|n| n.as_deref().and_then(Self::for_name_ignore_case)).collect())
    }

    /// Java `IJsonOption.RE_ROLL_PROPERTIES.addTo(obj, props.stream().map(ReRollProperty::getName)..)`:
    /// a null entry throws (NPE in `getName`).
    pub fn list_to_json(properties: &[Option<Self>]) -> Result<serde_json::Value, String> {
        properties
            .iter()
            .map(|p| p.map(|p| serde_json::Value::from(p.name())).ok_or_else(|| "ReRollProperty::getName on null".to_string()))
            .collect::<Result<Vec<_>, _>>()
            .map(serde_json::Value::Array)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [
            ReRollProperty::Trr, ReRollProperty::BrilliantCoaching, ReRollProperty::Mascot,
            ReRollProperty::Pro, ReRollProperty::Loner, ReRollProperty::PumpUpTheCrowd,
            ReRollProperty::ShowStar, ReRollProperty::DriveBonus, ReRollProperty::Leader,
        ]
        .iter().copied().find(|v| v.name().eq_ignore_ascii_case(name))
    }

    /// Whether this source consumes a physical re-roll token.
    pub fn is_actual_reroll(self) -> bool {
        matches!(self, ReRollProperty::Trr | ReRollProperty::Mascot | ReRollProperty::Pro)
    }
}

/// A re-roll source: named string + priority.
/// The Java class is not an enum but a plain data class; we model it the same way.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReRollSource {
    pub name: String,
    pub priority: i32,
    /// Optional superior source (if this skill is unavailable, fall back to superior's skill).
    pub superior: Option<Box<ReRollSource>>,
}

impl ReRollSource {
    pub fn new(name: impl Into<String>) -> Self {
        ReRollSource { name: name.into(), priority: 1, superior: None }
    }

    pub fn with_priority(name: impl Into<String>, priority: i32) -> Self {
        ReRollSource { name: name.into(), priority, superior: None }
    }

    pub fn with_superior(name: impl Into<String>, superior: ReRollSource) -> Self {
        ReRollSource {
            name: name.into(),
            priority: 1,
            superior: Some(Box::new(superior)),
        }
    }
}

/// Leader re-roll state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeaderState {
    None,
    Available,
    Used,
}

impl LeaderState {
    pub fn name(self) -> &'static str {
        match self {
            LeaderState::None => "none",
            LeaderState::Available => "available",
            LeaderState::Used => "used",
        }
    }

    pub fn from_name(name: &str) -> Option<LeaderState> {
        match name {
            "none" => Some(LeaderState::None),
            "available" => Some(LeaderState::Available),
            "used" => Some(LeaderState::Used),
            _ => None,
        }
    }
}

/// Wrapper holding available re-roll properties for a given action offer.
/// Mirrors Java `ReRollOptions` — determines if an actual team re-roll is available.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReRollOptions {
    pub properties: Vec<ReRollProperty>,
    /// Java `reRollSkill` (upstream `com.fumbbl.ffb.ReRollOptions`, 0909 :20).
    #[serde(default)]
    pub re_roll_skill: Option<crate::enums::SkillId>,
}

impl ReRollOptions {
    pub fn new(properties: Vec<ReRollProperty>) -> Self {
        ReRollOptions { properties, re_roll_skill: None }
    }

    /// Java `ReRollOptions(properties, reRollSkill)`.
    pub fn with_skill(properties: Vec<ReRollProperty>, re_roll_skill: Option<crate::enums::SkillId>) -> Self {
        ReRollOptions { properties, re_roll_skill }
    }

    /// Java `canActuallyReRoll`: an actual re-roll property, or a re-roll skill (0909
    /// `ReRollOptions.java:29`).
    pub fn can_actually_reroll(&self) -> bool {
        self.properties.iter().any(|p| p.is_actual_reroll()) || self.re_roll_skill.is_some()
    }

    /// Java `toJsonValue()` (0909 `ReRollOptions.java:63-71`): reRollProperties (names) and skill.
    pub fn to_json_value(&self, rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        let mut o = serde_json::Map::new();
        o.insert("reRollProperties".into(), serde_json::Value::Array(
            self.properties.iter().map(|p| serde_json::Value::from(p.name())).collect()));
        o.insert("skill".into(), crate::factory::skill_factory::SkillFactory::to_json_value_in(rules, self.re_roll_skill)?);
        Ok(serde_json::Value::Object(o))
    }

    /// Java `initFrom` (0909 `ReRollOptions.java:46-60`): unknown property names are dropped
    /// (Rust holds no null entries).
    pub fn from_json_value(rules: crate::enums::Rules, json: &serde_json::Value) -> Result<Self, String> {
        let obj = crate::util::java_json::to_json_object(json)?;
        let names = crate::util::java_json::get_string_array(obj, "reRollProperties")?.unwrap_or_default();
        let properties = names.iter().filter_map(|n| n.as_deref().and_then(ReRollProperty::for_name_ignore_case)).collect();
        let re_roll_skill = crate::factory::skill_factory::SkillFactory::from_json_value_in(rules, obj.get("skill"))?;
        Ok(ReRollOptions { properties, re_roll_skill })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n323 / n325): 1121 `ReRollPropertyFactory.forName`
    /// (:19-28) reads the legacy BRILLIANT_COACHING / PUMP_UP_THE_CROWD / SHOW_STAR as
    /// DRIVE_BONUS and knows LEADER; 3.2.0's factory knows the legacy names only.
    #[test]
    fn legacy_drive_bonus_names_read_as_drive_bonus_from_the_switch_on() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        assert_eq!(ReRollProperty::for_name_ignore_case("show_star"), Some(ReRollProperty::ShowStar));
        assert_eq!(ReRollProperty::for_name_ignore_case("DRIVE_BONUS"), None);
        assert_eq!(ReRollProperty::for_name_ignore_case("LEADER"), None);
        let _rev = LoadingRevision::set(ServerRevision::at("1121").unwrap());
        for legacy in ["BRILLIANT_COACHING", "pump_up_the_crowd", "SHOW_STAR", "DRIVE_BONUS"] {
            assert_eq!(ReRollProperty::for_name_ignore_case(legacy), Some(ReRollProperty::DriveBonus), "{legacy}");
        }
        assert_eq!(ReRollProperty::for_name_ignore_case("leader"), Some(ReRollProperty::Leader));
        assert_eq!(ReRollProperty::for_name_ignore_case("TRR"), Some(ReRollProperty::Trr));
        assert!(!ReRollProperty::DriveBonus.is_actual_reroll() && !ReRollProperty::Leader.is_actual_reroll());
    }

    // ── ReRollEnumTest mirrors ───────────────────────────────────────────────

    #[test]
    fn reroll_property_trr_is_actual_reroll() {
        assert!(ReRollProperty::Trr.is_actual_reroll());
    }

    #[test]
    fn reroll_property_mascot_is_actual_reroll() {
        assert!(ReRollProperty::Mascot.is_actual_reroll());
    }

    #[test]
    fn reroll_property_pro_is_actual_reroll() {
        assert!(ReRollProperty::Pro.is_actual_reroll());
    }

    #[test]
    fn reroll_property_brilliant_coaching_is_not_actual_reroll() {
        assert!(!ReRollProperty::BrilliantCoaching.is_actual_reroll());
    }

    #[test]
    fn reroll_property_loner_is_not_actual_reroll() {
        assert!(!ReRollProperty::Loner.is_actual_reroll());
    }

    #[test]
    fn reroll_property_name_matches_enum_name() {
        // Java: p.name() == p.getName() for every ReRollProperty.
        for (p, java_enum_name) in [
            (ReRollProperty::Trr, "TRR"),
            (ReRollProperty::BrilliantCoaching, "BRILLIANT_COACHING"),
            (ReRollProperty::Mascot, "MASCOT"),
            (ReRollProperty::Pro, "PRO"),
            (ReRollProperty::Loner, "LONER"),
            (ReRollProperty::PumpUpTheCrowd, "PUMP_UP_THE_CROWD"),
            (ReRollProperty::ShowStar, "SHOW_STAR"),
        ] {
            assert_eq!(p.name(), java_enum_name);
        }
    }

    #[test]
    fn leader_state_round_trip() {
        for s in &[LeaderState::None, LeaderState::Available, LeaderState::Used] {
            assert_eq!(LeaderState::from_name(s.name()), Some(*s));
        }
    }

    #[test]
    fn serde_leader_state() {
        let s = LeaderState::Available;
        let json = serde_json::to_string(&s).unwrap();
        let back: LeaderState = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn reroll_property_count_is_seven() {
        let all = [
            ReRollProperty::Trr, ReRollProperty::BrilliantCoaching, ReRollProperty::Mascot,
            ReRollProperty::Pro, ReRollProperty::Loner, ReRollProperty::PumpUpTheCrowd,
            ReRollProperty::ShowStar,
        ];
        assert_eq!(all.len(), 7);
    }

    #[test]
    fn reroll_property_all_have_non_null_name() {
        for p in [
            ReRollProperty::Trr, ReRollProperty::BrilliantCoaching, ReRollProperty::Mascot,
            ReRollProperty::Pro, ReRollProperty::Loner, ReRollProperty::PumpUpTheCrowd,
            ReRollProperty::ShowStar,
        ] {
            assert!(!p.name().is_empty());
        }
    }

    #[test]
    fn reroll_property_trr_name() {
        assert_eq!(ReRollProperty::Trr.name(), "TRR");
    }

    #[test]
    fn leader_state_count_is_three() {
        let all = [LeaderState::None, LeaderState::Available, LeaderState::Used];
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn leader_state_none_name() {
        assert_eq!(LeaderState::None.name(), "none");
    }

    #[test]
    fn leader_state_available_name() {
        assert_eq!(LeaderState::Available.name(), "available");
    }

    // ── ReRollOptionsTest mirrors ────────────────────────────────────────────

    #[test]
    fn reroll_options_can_actually_reroll_when_trr_property() {
        let options = ReRollOptions::new(vec![ReRollProperty::Trr]);
        assert!(options.can_actually_reroll());
    }

    #[test]
    fn reroll_options_cannot_reroll_when_empty() {
        let options = ReRollOptions::new(vec![]);
        assert!(!options.can_actually_reroll());
    }

    #[test]
    fn reroll_options_property_list_not_empty_when_set() {
        let options = ReRollOptions::new(vec![ReRollProperty::Trr, ReRollProperty::Loner]);
        assert!(!options.properties.is_empty());
    }

    #[test]
    fn reroll_options_loner_cannot_actually_reroll_alone() {
        let options = ReRollOptions::new(vec![ReRollProperty::Loner]);
        assert!(!options.can_actually_reroll());
    }
}
