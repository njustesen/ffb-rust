use std::collections::HashMap;
use super::re_rolled_action::ReRolledAction;

/// 1:1 translation of com.fumbbl.ffb.ReRolledActions.
/// Java uses reflection to populate; Rust enumerates all constants directly.
pub struct ReRolledActions {
    values: HashMap<String, ReRolledAction>,
}

impl ReRolledActions {
    pub fn new() -> Self {
        let all = Self::all_actions();
        let mut values = HashMap::new();
        for action in all {
            values.insert(action.name.to_lowercase(), action);
        }
        ReRolledActions { values }
    }

    pub fn values(&self) -> &HashMap<String, ReRolledAction> {
        &self.values
    }

    pub fn for_name(&self, name: &str) -> Option<&ReRolledAction> {
        self.values.get(&name.to_lowercase())
    }

    /// Java `ReRolledActionFactory.forName(name)` (`values().get(name.toLowerCase())`) on the one
    /// shared registry -- for the dialog JSON decoders (BACKLOG §O), which must not rebuild the map.
    pub fn for_name_shared(name: &str) -> Option<&'static ReRolledAction> {
        static REGISTRY: std::sync::OnceLock<ReRolledActions> = std::sync::OnceLock::new();
        REGISTRY.get_or_init(ReRolledActions::new).for_name(name)
    }

    /// [`Self::for_name_shared`] of the Java server at `revision`: an action its `ReRolledActions`
    /// does not have yet is unknown (`None` = `ReRolledActionFactory.forName` null).
    pub fn for_name_shared_at(name: &str, revision: crate::model::server_revision::ServerRevision) -> Option<&'static ReRolledAction> {
        Self::for_name_shared(name).filter(|a| is_known_at(a.get_name(), revision))
    }

    fn all_actions() -> Vec<ReRolledAction> {
        vec![
            ReRolledAction::new("Go For It"),
            ReRolledAction::new("Rush"),
            ReRolledAction::new("Dodge"),
            ReRolledAction::new("Catch"),
            ReRolledAction::new("Pick Up"),
            ReRolledAction::new("com.fumbbl.ffb.skill.common.Pass"),
            ReRolledAction::new("com.fumbbl.ffb.skill.common.Dauntless"),
            ReRolledAction::new("Jump"),
            ReRolledAction::new("com.fumbbl.ffb.skill.common.FoulAppearance"),
            ReRolledAction::new("Block"),
            ReRolledAction::new("Really Stupid"),
            ReRolledAction::new("Bone Head"),
            ReRolledAction::new("Bone-Head"),
            ReRolledAction::new("com.fumbbl.ffb.skill.bb2016.WildAnimal"),
            ReRolledAction::new("com.fumbbl.ffb.skill.mixed.AnimalSavagery"),
            ReRolledAction::new("Take Root"),
            ReRolledAction::new("Winnings"),
            ReRolledAction::new("Always Hungry"),
            ReRolledAction::new("Throw Team-Mate"),
            ReRolledAction::new("Kick Team-Mate"),
            ReRolledAction::new("Right Stuff"),
            ReRolledAction::new("Shadowing"),
            ReRolledAction::new("Shadowing Escape"),
            ReRolledAction::new("Tentacles"),
            ReRolledAction::new("Tentacles Escape"),
            ReRolledAction::new("Escape"),
            ReRolledAction::new("Safe Throw"),
            ReRolledAction::new("Interception"),
            ReRolledAction::new("com.fumbbl.ffb.skill.common.JumpUp"),
            ReRolledAction::new("standUp"),
            ReRolledAction::new("Chainsaw"),
            ReRolledAction::new("Chomp"),
            ReRolledAction::new("Bloodlust"),
            // upstream d97d0232f (§U1.5 SQUIG_RAGE): SQUIG_RAGE = new ReRolledAction("Squig Rage")
            ReRolledAction::new("Squig Rage"),
            ReRolledAction::new("Hypnotic Gaze"),
            ReRolledAction::new("Animosity"),
            ReRolledAction::new("com.fumbbl.ffb.skill.mixed.UnchannelledFury"),
            ReRolledAction::new("Projectile Vomit"),
            ReRolledAction::new("Breathe Fire"),
            ReRolledAction::new("Trapdoor"),
            ReRolledAction::new("Argue the Call"),
            ReRolledAction::new("Old Pro"),
            ReRolledAction::new("Throw Keg"),
            ReRolledAction::new("Direction"),
            ReRolledAction::new("Look Into My Eyes"),
            ReRolledAction::new("Baleful Hex"),
            ReRolledAction::new("Single Die"),
            ReRolledAction::new("All You Can Eat"),
            ReRolledAction::new("com.fumbbl.ffb.skill.mixed.special.CatchOfTheDay"),
            ReRolledAction::new("Single Block Die"),
            ReRolledAction::new("com.fumbbl.ffb.skill.bb2020.special.ThenIStartedBlastin"),
            ReRolledAction::new("Multi Block Dice"),
            ReRolledAction::new("Steady Footing"),
            ReRolledAction::new("Single BothDown"),
            ReRolledAction::new("Single Die Per Activation"),
            ReRolledAction::new("Getting Even"),
            ReRolledAction::new("Single Skull"),
            ReRolledAction::new("Regeneration"),
            ReRolledAction::new("com.fumbbl.ffb.skill.bb2025.special.BlastinSolvesEverything"),
            ReRolledAction::new("Punt Direction"),
            ReRolledAction::new("Punt Distance"),
            ReRolledAction::new("Swoop Direction"),
            ReRolledAction::new("Swoop Distance"),
        ]
    }
}

impl Default for ReRolledActions {
    fn default() -> Self { Self::new() }
}

/// Java `ReRolledActions.java:21-82`: each constant's field name with its `getName()` (a class
/// constructor's name is the class's full name).
pub const JAVA_CONSTANTS: [(&str, &str); 63] = [
    ("GO_FOR_IT", "Go For It"), ("RUSH", "Rush"), ("DODGE", "Dodge"), ("CATCH", "Catch"),
    ("PICK_UP", "Pick Up"), ("PASS", "com.fumbbl.ffb.skill.common.Pass"),
    ("DAUNTLESS", "com.fumbbl.ffb.skill.common.Dauntless"), ("JUMP", "Jump"),
    ("FOUL_APPEARANCE", "com.fumbbl.ffb.skill.common.FoulAppearance"), ("BLOCK", "Block"),
    ("REALLY_STUPID", "Really Stupid"), ("BONE_HEAD", "Bone Head"), ("BONEHEAD", "Bone-Head"),
    ("WILD_ANIMAL", "com.fumbbl.ffb.skill.bb2016.WildAnimal"),
    ("ANIMAL_SAVAGERY", "com.fumbbl.ffb.skill.mixed.AnimalSavagery"), ("TAKE_ROOT", "Take Root"),
    ("WINNINGS", "Winnings"), ("ALWAYS_HUNGRY", "Always Hungry"),
    ("THROW_TEAM_MATE", "Throw Team-Mate"), ("KICK_TEAM_MATE", "Kick Team-Mate"),
    ("RIGHT_STUFF", "Right Stuff"), ("SHADOWING", "Shadowing"),
    ("SHADOWING_ESCAPE", "Shadowing Escape"), ("TENTACLES", "Tentacles"),
    ("TENTACLES_ESCAPE", "Tentacles Escape"), ("ESCAPE", "Escape"), ("SAFE_THROW", "Safe Throw"),
    ("INTERCEPTION", "Interception"), ("JUMP_UP", "com.fumbbl.ffb.skill.common.JumpUp"),
    ("STAND_UP", "standUp"), ("CHAINSAW", "Chainsaw"), ("CHOMP", "Chomp"),
    ("BLOOD_LUST", "Bloodlust"), ("SQUIG_RAGE", "Squig Rage"), ("HYPNOTIC_GAZE", "Hypnotic Gaze"), ("ANIMOSITY", "Animosity"),
    ("UNCHANNELED_FURY", "com.fumbbl.ffb.skill.mixed.UnchannelledFury"),
    ("PROJECTILE_VOMIT", "Projectile Vomit"), ("BREATHE_FIRE", "Breathe Fire"),
    ("TRAP_DOOR", "Trapdoor"), ("ARGUE_THE_CALL", "Argue the Call"), ("OLD_PRO", "Old Pro"),
    ("THROW_KEG", "Throw Keg"), ("DIRECTION", "Direction"),
    ("LOOK_INTO_MY_EYES", "Look Into My Eyes"), ("BALEFUL_HEX", "Baleful Hex"),
    ("SINGLE_DIE", "Single Die"), ("ALL_YOU_CAN_EAT", "All You Can Eat"),
    ("CATCH_OF_THE_DAY", "com.fumbbl.ffb.skill.mixed.special.CatchOfTheDay"),
    ("SINGLE_BLOCK_DIE", "Single Block Die"),
    ("THEN_I_STARTED_BLASTIN", "com.fumbbl.ffb.skill.bb2020.special.ThenIStartedBlastin"),
    ("MULTI_BLOCK_DICE", "Multi Block Dice"), ("STEADY_FOOTING", "Steady Footing"),
    ("SINGLE_BOTH_DOWN", "Single BothDown"),
    ("SINGLE_DIE_PER_ACTIVATION", "Single Die Per Activation"), ("GETTING_EVEN", "Getting Even"),
    ("SINGLE_SKULL", "Single Skull"), ("REGENERATION", "Regeneration"),
    ("BLASTIN_SOLVES_EVERYTHING", "com.fumbbl.ffb.skill.bb2025.special.BlastinSolvesEverything"),
    ("PUNT_DIRECTION", "Punt Direction"), ("PUNT_DISTANCE", "Punt Distance"),
    ("SWOOP_DIRECTION", "Swoop Direction"), ("SWOOP_DISTANCE", "Swoop Distance"),
];

/// The [`sw`](crate::model::server_revision::sw) switch whose upstream commit added the constant
/// with this `getName()` to `ReRolledActions`; `None` for the 62 constants of 3.2.0
/// (`ffb-common/.../ReRolledActions.java:21-82`, no SQUIG_RAGE between BLOOD_LUST :53 and
/// HYPNOTIC_GAZE :54).
pub fn introduced_by(java_value: &str) -> Option<usize> {
    if java_value.eq_ignore_ascii_case("Squig Rage") {
        Some(crate::model::server_revision::sw::SQUIG_RAGE)
    } else {
        None
    }
}

/// Whether the `ReRolledActions` of the Java server at `revision` has a constant named `java_value`
/// (an unknown name is not upstream, so it stays as the caller treats it).
pub fn is_known_at(java_value: &str, revision: crate::model::server_revision::ServerRevision) -> bool {
    introduced_by(java_value).map_or(true, |s| revision.is_on(s))
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// The Rust engine's name of a re-rolled action read from Java's JSON (the inverse of
/// `java_name`, FINISH_BACKLOG R5.4c): the Java constant name ("Bone Head" -> "BONE_HEAD"), except
/// the engine's three aliases, GO_FOR_IT and RUSH -> "GFI", PICK_UP -> "PICKUP",
/// UNCHANNELED_FURY -> "UNCHANNELLED_FURY". `None` for a name Java does not have.
pub fn engine_name(java_value: &str) -> Option<&'static str> {
    let constant = JAVA_CONSTANTS.iter().find(|(_, v)| *v == java_value).map(|(c, _)| *c)?;
    Some(match constant {
        "GO_FOR_IT" | "RUSH" => "GFI",
        "PICK_UP" => "PICKUP",
        "UNCHANNELED_FURY" => "UNCHANNELLED_FURY",
        other => other,
    })
}

/// The Java `getName()` of a re-rolled action as the Rust engine names it, for the JSON Java
/// writes (`IServerJsonOption.RE_ROLLED_ACTION`, FINISH_BACKLOG R5.4). The engine uses the Java
/// constant name ("BONE_HEAD"), a few aliases ("PICKUP", "UNCHANNELLED_FURY") or the Java value
/// itself; all are matched without case or punctuation against the constant, the value and a
/// class value's simple name. "GFI" is RUSH, the BB2020 / BB2025 constant; the bb2016 Go For It
/// step names GO_FOR_IT itself.
pub fn java_name(engine_name: &str) -> Option<&'static str> {
    let key = squash(engine_name);
    if key == "gfi" {
        return Some("Rush");
    }
    JAVA_CONSTANTS.iter().find(|(constant, value)| {
        squash(constant) == key || squash(value) == key
            || squash(value.rsplit('.').next().unwrap_or(value)) == key
    }).map(|(_, value)| *value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn for_name_case_insensitive() {
        let r = ReRolledActions::new();
        assert!(r.for_name("Go For It").is_some());
        assert!(r.for_name("go for it").is_some());
    }
    #[test]
    fn for_name_unknown_returns_none() {
        assert!(ReRolledActions::new().for_name("NOT_AN_ACTION").is_none());
    }
    #[test]
    fn for_name_returns_action_with_original_casing() {
        let r = ReRolledActions::new();
        // Keys are lowercased, but the stored action preserves the original name
        let action = r.for_name("DODGE").expect("should find Dodge case-insensitively");
        assert_eq!(action.get_name(), "Dodge");
    }

    /// Java's JSON names (ReRolledActions.java), seen in the game-state dumps: "Rush", "Block",
    /// "Pick Up", "Dodge", "com.fumbbl.ffb.skill.common.Pass".
    #[test]
    fn engine_names_map_to_the_java_names() {
        assert_eq!(java_name("GFI"), Some("Rush"));
        assert_eq!(java_name("GO_FOR_IT"), Some("Go For It"));
        assert_eq!(java_name("BLOCK"), Some("Block"));
        assert_eq!(java_name("PICKUP"), Some("Pick Up"));
        assert_eq!(java_name("DODGE"), Some("Dodge"));
        assert_eq!(java_name("PASS"), Some("com.fumbbl.ffb.skill.common.Pass"));
        assert_eq!(java_name("UNCHANNELLED_FURY"), Some("com.fumbbl.ffb.skill.mixed.UnchannelledFury"));
        assert_eq!(java_name("BONE_HEAD"), Some("Bone Head"));
        assert_eq!(java_name("BLOOD_LUST"), Some("Bloodlust"));
        assert_eq!(java_name("STAND_UP"), Some("standUp"));
        assert_eq!(java_name("Take Root"), Some("Take Root"));
        assert_eq!(java_name("NO_SUCH_ACTION"), None);
        assert_eq!(JAVA_CONSTANTS.len(), ReRolledActions::new().values().len());
    }

    /// The inverse returns the engine's spelling, and java_name of it is the Java value again
    /// (bb2016's "Go For It" reads as "GFI", which a bb2016 step writes back as "Go For It").
    #[test]
    fn java_names_read_back_as_engine_names() {
        assert_eq!(engine_name("Bone Head"), Some("BONE_HEAD"));
        assert_eq!(engine_name("Rush"), Some("GFI"));
        assert_eq!(engine_name("Go For It"), Some("GFI"));
        assert_eq!(engine_name("Pick Up"), Some("PICKUP"));
        assert_eq!(engine_name("com.fumbbl.ffb.skill.mixed.UnchannelledFury"), Some("UNCHANNELLED_FURY"));
        assert_eq!(engine_name("Nope"), None);
        for (_, value) in JAVA_CONSTANTS.iter().filter(|(c, _)| *c != "GO_FOR_IT" && *c != "BONEHEAD") {
            assert_eq!(java_name(engine_name(value).unwrap()), Some(*value), "{value}");
        }
    }

}
