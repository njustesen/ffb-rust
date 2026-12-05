/// 1:1 translation of com.fumbbl.ffb.skill.bb2020::FrenziedRush.
// Java postConstruct's enhancement (a temporary Frenzy) is applied by the engine when the skill is
// used (`ffb-engine` `step_select_blitz_target`, `util_server_game`); this struct only carries the
// name and category, the live tables key on `SkillId`.
use crate::model::skill::skill::Skill;
use crate::enums::{SkillCategory, SkillUsageType};

pub struct FrenziedRush {
    pub base: Skill,
}

impl FrenziedRush {
    pub fn new() -> Self {
        let base = Skill::with_usage_type("Frenzied Rush", SkillCategory::Trait, SkillUsageType::OncePerGame);
        Self { base }
    }
}

impl Default for FrenziedRush {
    fn default() -> Self { Self::new() }
}

impl std::ops::Deref for FrenziedRush {
    type Target = Skill;
    fn deref(&self) -> &Self::Target { &self.base }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::SkillId;

    #[test]
    fn name_is_frenzied_rush() {
        assert_eq!(FrenziedRush::new().get_name(), "Frenzied Rush");
    }

    #[test]
    fn category_is_trait() {
        assert_eq!(FrenziedRush::new().get_category(), SkillCategory::Trait);
    }

    #[test]
    fn has_can_gain_frenzy_for_blitz_property() {
        assert!(SkillId::FrenziedRush.properties().contains(&"canGainFrenzyForBlitz"));
    }

    #[test]
    fn usage_type_is_correct() {
        assert_eq!(FrenziedRush::new().get_skill_usage_type(), SkillUsageType::OncePerGame);
    }
}
