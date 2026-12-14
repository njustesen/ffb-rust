use std::collections::HashMap;
use crate::enums::ReRollSource;

/// 1:1 translation of com.fumbbl.ffb.ReRollSources.
/// Java uses reflection to populate the map; Rust enumerates all constants directly.
pub struct ReRollSources {
    values: HashMap<String, ReRollSource>,
}

impl ReRollSources {
    pub fn new() -> Self {
        let all = Self::all_sources();
        let mut values = HashMap::new();
        for source in all {
            values.insert(source.name.to_lowercase(), source);
        }
        ReRollSources { values }
    }

    pub fn values(&self) -> &HashMap<String, ReRollSource> {
        &self.values
    }

    pub fn for_name(&self, name: &str) -> Option<&ReRollSource> {
        self.values.get(&name.to_lowercase())
    }

    fn all_sources() -> Vec<ReRollSource> {
        vec![
            ReRollSource::new("Team ReRoll"),
            ReRollSource::new("Brilliant Coaching ReRoll"),
            ReRollSource::new("Dodge"),
            ReRollSource::new("Pro"),
            ReRollSource::new("Sure Feet"),
            ReRollSource::new("Sure Hands"),
            ReRollSource::new("Catch"),
            ReRollSource::new("Pass"),
            ReRollSource::new("Winnings"),
            ReRollSource::new("Loner"),
            ReRollSource::new("Leader"),
            ReRollSource::new("Monstrous Mouth"),
            ReRollSource::new("Brawler"),
            ReRollSource::new("Bribery and Corruption"),
            ReRollSource::new("Blind Rage"),
            ReRollSource::with_priority("The Ballista", 2),
            ReRollSource::new("Mesmerising Dance"),
            ReRollSource::new("Mesmerizing Dance"),
            ReRollSource::new("Lord of Chaos"),
            ReRollSource::new("Consummate Professional"),
            ReRollSource::new("Pump up the Crowd"),
            ReRollSource::new("Star of the Show"),
            ReRollSource::new("Whirling Dervish"),
            ReRollSource::new("Thinking Man's Troll"),
            ReRollSource::new("Halfling Luck"),
            ReRollSource::new("Bounding Leap"),
            ReRollSource::new("Unstoppable Momentum"),
            ReRollSource::new("Savage Blow"),
            ReRollSource::new("Team Mascot"),
            ReRollSource::new("Mascot TRR"),
            ReRollSource::with_superior("Pro Mascot", ReRollSource::new("Pro")),
            ReRollSource::with_superior("Pro Mascot TRR", ReRollSource::new("Pro")),
            ReRollSource::with_superior("Pro TRR", ReRollSource::new("Pro")),
            ReRollSource::new("Swoop"),
            ReRollSource::new("Hatred"),
            ReRollSource::new("Working in Tandem"),
            ReRollSource::new("Woodland Fury"),
            ReRollSource::new("Kick"),
        ]
    }
}

impl Default for ReRollSources {
    fn default() -> Self { Self::new() }
}

/// Java `ReRollSources.java:9-46`: each constant's field name with its name.
pub const JAVA_CONSTANTS: [(&str, &str); 38] = [
    ("TEAM_RE_ROLL", "Team ReRoll"), ("BRILLIANT_COACHING", "Brilliant Coaching ReRoll"),
    ("DODGE", "Dodge"), ("PRO", "Pro"), ("SURE_FEET", "Sure Feet"), ("SURE_HANDS", "Sure Hands"),
    ("CATCH", "Catch"), ("PASS", "Pass"), ("WINNINGS", "Winnings"), ("LONER", "Loner"),
    ("LEADER", "Leader"), ("MONSTROUS_MOUTH", "Monstrous Mouth"), ("BRAWLER", "Brawler"),
    ("BRIBERY_AND_CORRUPTION", "Bribery and Corruption"), ("BLIND_RAGE", "Blind Rage"),
    ("THE_BALLISTA", "The Ballista"), ("MESMERISING_DANCE", "Mesmerising Dance"),
    ("MESMERIZING_DANCE", "Mesmerizing Dance"), ("LORD_OF_CHAOS", "Lord of Chaos"),
    ("CONSUMMATE_PROFESSIONAL", "Consummate Professional"),
    ("PUMP_UP_THE_CROWD", "Pump up the Crowd"), ("SHOW_STAR", "Star of the Show"),
    ("WHIRLING_DERVISH", "Whirling Dervish"), ("THINKING_MANS_TROLL", "Thinking Man's Troll"),
    ("HALFLING_LUCK", "Halfling Luck"), ("BOUNDING_LEAP", "Bounding Leap"),
    ("UNSTOPPABLE_MOMENTUM", "Unstoppable Momentum"), ("SAVAGE_BLOW", "Savage Blow"),
    ("MASCOT", "Team Mascot"), ("MASCOT_TRR", "Mascot TRR"), ("PRO_MASCOT", "Pro Mascot"),
    ("PRO_MASCOT_TRR", "Pro Mascot TRR"), ("PRO_TRR", "Pro TRR"), ("SWOOP", "Swoop"),
    ("HATRED", "Hatred"), ("WORKING_IN_TANDEM", "Working in Tandem"),
    ("WOODLAND_FURY", "Woodland Fury"), ("KICK", "Kick"),
];

/// The ReRollSources constants upstream added after 3.2.0 (§U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES,
/// `b6fedf466`; 1121 `ReRollSources.java:39-42`): DRIVE_BONUS_RE_ROLL, MASCOT_DRIVE_BONUS,
/// PRO_DRIVE_BONUS, PRO_MASCOT_DRIVE_BONUS. A 3.2.0 server reads none of them
/// (`ReRollSources.forName` -> null), so they stay out of [`ReRollSources`]; a command naming one
/// reaches the engine only at a revision with the switch.
pub const UPSTREAM_SOURCES: [&str; 4] = ["Drive Bonus ReRoll", "Mascot Drive Bonus", "Pro Drive Bonus", "Pro Mascot Drive Bonus"];

/// Whether `name` is one of [`UPSTREAM_SOURCES`] (case-insensitive, as `ReRollSources.forName`).
pub fn is_upstream_source(name: &str) -> bool {
    UPSTREAM_SOURCES.iter().any(|s| s.eq_ignore_ascii_case(name))
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// The Rust engine's name of a re-roll source read from Java's JSON (the inverse of `java_name`,
/// FINISH_BACKLOG R5.4c): "Team ReRoll" -> "TRR"; a source named after a skill -> the skill's
/// `SkillId` debug name, which is what `find_skill_reroll_source` stores ("Savage Blow" ->
/// "SavageBlow"); any other source keeps its Java name ("Team Mascot", "Pro TRR").
pub fn engine_name(java_value: &str) -> String {
    if java_value == "Team ReRoll" {
        return "TRR".into();
    }
    crate::enums::SkillId::from_class_name(java_value)
        .map(|id| format!("{id:?}"))
        .unwrap_or_else(|| java_value.to_string())
}

/// The Java name of a re-roll source as the Rust engine names it, for the JSON Java writes
/// (`IServerJsonOption.RE_ROLL_SOURCE`, FINISH_BACKLOG R5.4). The engine uses "TRR" for the team
/// re-roll, a skill's debug name ("SavageBlow"), a Java constant ("LORD_OF_CHAOS") or the Java
/// name; all are matched without case or punctuation against the constant and the name.
pub fn java_name(engine_name: &str) -> Option<&'static str> {
    let key = squash(engine_name);
    if key == "trr" {
        return Some("Team ReRoll");
    }
    JAVA_CONSTANTS.iter().find(|(constant, value)| squash(constant) == key || squash(value) == key)
        .map(|(_, value)| *value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn for_name_finds_known_source() {
        let r = ReRollSources::new();
        assert!(r.for_name("Pro").is_some());
        assert_eq!(r.for_name("pro").unwrap().name, "Pro");
    }
    #[test]
    fn for_name_unknown_returns_none() {
        assert!(ReRollSources::new().for_name("NOT_VALID").is_none());
    }
    #[test]
    fn default_impl_produces_same_registry_as_new() {
        let via_new = ReRollSources::new();
        let via_default = ReRollSources::default();
        assert_eq!(via_new.values().len(), via_default.values().len());
        // Spot-check that both agree on a known entry
        assert_eq!(
            via_new.for_name("Pro").map(|s| &s.name),
            via_default.for_name("Pro").map(|s| &s.name),
        );
    }

    #[test]
    fn the_ballista_is_registered_with_priority_two() {
        let r = ReRollSources::new();
        let ballista = r.for_name("The Ballista").expect("The Ballista must be in the registry");
        assert_eq!(ballista.name, "The Ballista");
        assert_eq!(ballista.priority, 2);
    }

    /// Java's JSON name of the team re-roll is "Team ReRoll" (ReRollSources.java:9, the dumps).
    #[test]
    fn engine_names_map_to_the_java_names() {
        assert_eq!(java_name("TRR"), Some("Team ReRoll"));
        assert_eq!(java_name("SavageBlow"), Some("Savage Blow"));
        assert_eq!(java_name("TheBallista"), Some("The Ballista"));
        assert_eq!(java_name("LORD_OF_CHAOS"), Some("Lord of Chaos"));
        assert_eq!(java_name("Team Mascot"), Some("Team Mascot"));
        assert_eq!(java_name("MonstrousMouth"), Some("Monstrous Mouth"));
        assert_eq!(java_name("Nothing"), None);
        assert_eq!(JAVA_CONSTANTS.len(), ReRollSources::new().values().len());
    }

    /// Reading a Java name back gives the engine's spelling, which writes back as the Java name.
    #[test]
    fn java_names_read_back_as_engine_names() {
        assert_eq!(engine_name("Team ReRoll"), "TRR");
        assert_eq!(engine_name("Savage Blow"), "SavageBlow");
        assert_eq!(engine_name("Pro"), "Pro");
        for (_, value) in JAVA_CONSTANTS.iter() {
            assert_eq!(java_name(&engine_name(value)), Some(*value), "{value}");
        }
    }
}
