use crate::enums::{Rules, SkillId};
use crate::factory::skill_factory::SkillFactory;
use crate::model::re_rolled_action::ReRolledAction;
use crate::model::re_rolled_actions::ReRolledActions;

/// 1:1 translation of com.fumbbl.ffb.factory.ReRolledActionFactory: the shared
/// `ReRolledActions` registry, read by lower-case name.
pub struct ReRolledActionFactory;

impl Default for ReRolledActionFactory {
    fn default() -> Self { Self }
}

impl ReRolledActionFactory {
    /// Java `forName` (:28-30): `rerolledActions.values().get(pName.toLowerCase())`.
    pub fn for_name(&self, name: &str) -> Option<&'static ReRolledAction> {
        ReRolledActions::for_name_shared(name)
    }

    /// Java `forSkill(game, skill)` (:32-40): the action whose `getSkill(skillFactory)` is the
    /// skill. `ReRolledAction.getSkill` (:29-35) resolves an action made from a skill class by
    /// `skillFactory.forClass`, the others by `skillFactory.forName(name)`; Rust keeps the class
    /// in the name ("com.fumbbl.ffb.skill.mixed.UnchannelledFury"), so a qualified name is a class.
    pub fn for_skill(&self, rules: Rules, skill: SkillId) -> Option<&'static ReRolledAction> {
        static REGISTRY: std::sync::OnceLock<ReRolledActions> = std::sync::OnceLock::new();
        let registry = REGISTRY.get_or_init(ReRolledActions::new);
        let mut entries: Vec<&ReRolledAction> = registry.values().values().collect();
        entries.sort_by(|a, b| a.get_name().cmp(b.get_name()));
        entries.into_iter().find(|action| Self::skill_of(rules, action) == Some(skill))
    }

    fn skill_of(rules: Rules, action: &ReRolledAction) -> Option<SkillId> {
        let name = action.get_name();
        match name.strip_prefix("com.fumbbl.ffb.skill.") {
            // forClass: the class's skill when the edition has it.
            Some(qualified) => {
                let class = qualified.rsplit('.').next().unwrap_or(qualified);
                SkillId::from_class_name(class).filter(|id| SkillFactory::name_in(rules, *id).is_some())
            }
            None => SkillFactory::for_name_in(rules, name),
        }
    }

    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ReRolledActionFactory.forName :28-30 (lower-cased key).
    #[test]
    fn for_name_ignores_case() {
        assert_eq!(ReRolledActionFactory.for_name("DODGE").map(|a| a.get_name()), Some("Dodge"));
        assert!(ReRolledActionFactory.for_name("no such action").is_none());
    }

    /// ReRolledActionFactory.forSkill :32-40 with ReRolledAction.getSkill :29-35: a named action
    /// by skill name, a class action by its class.
    #[test]
    fn for_skill_finds_the_named_and_the_class_actions() {
        let f = ReRolledActionFactory;
        assert_eq!(f.for_skill(Rules::Bb2025, SkillId::Dodge).map(|a| a.get_name()), Some("Dodge"));
        assert_eq!(f.for_skill(Rules::Bb2025, SkillId::UnchannelledFury).map(|a| a.get_name()),
            Some("com.fumbbl.ffb.skill.mixed.UnchannelledFury"));
    }
}
