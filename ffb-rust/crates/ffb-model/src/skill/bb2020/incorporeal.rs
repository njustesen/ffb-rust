/// 1:1 translation of com.fumbbl.ffb.skill.bb2020::Incorporeal.
// Java (bb2020) postConstruct's StatBasedRollModifierFactory(ST) — add Strength to a failed dodge — is
// applied by the dodge step (`ReportDodgeRoll::with_stat_value`); this struct only carries the name
// and category, the live tables key on `SkillId`.
use crate::model::skill::skill::Skill;
use crate::enums::{SkillCategory, SkillUsageType};

pub struct Incorporeal {
    pub base: Skill,
}

impl Incorporeal {
    pub fn new() -> Self {
        let base = Skill::with_usage_type("Incorporeal", SkillCategory::Trait, SkillUsageType::OncePerGame);
        Self { base }
    }
}

impl Default for Incorporeal {
    fn default() -> Self { Self::new() }
}

impl std::ops::Deref for Incorporeal {
    type Target = Skill;
    fn deref(&self) -> &Self::Target { &self.base }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::SkillId;

    #[test]
    fn name_is_incorporeal() {
        assert_eq!(Incorporeal::new().get_name(), "Incorporeal");
    }

    #[test]
    fn category_is_trait() {
        assert_eq!(Incorporeal::new().get_category(), SkillCategory::Trait);
    }

    #[test]
    fn has_can_add_strength_to_dodge_property() {
        assert!(SkillId::Incorporeal.properties().contains(&"canAddStrengthToDodge"));
    }

    #[test]
    fn usage_type_is_correct() {
        assert_eq!(Incorporeal::new().get_skill_usage_type(), SkillUsageType::OncePerGame);
    }
}
