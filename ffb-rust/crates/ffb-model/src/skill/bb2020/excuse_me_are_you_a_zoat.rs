/// 1:1 translation of com.fumbbl.ffb.skill.bb2020::ExcuseMeAreYouAZoat.
// Java postConstruct's enhancement (a temporary Hypnotic Gaze) is applied by the engine where the
// skill is used (`ffb-engine` bb2025 `step_auto_gaze_zoat`, `util_server_game`); this struct only
// carries the name and category, the live tables key on `SkillId`.
use crate::model::skill::skill::Skill;
use crate::enums::{SkillCategory, SkillUsageType};

pub struct ExcuseMeAreYouAZoat {
    pub base: Skill,
}

impl ExcuseMeAreYouAZoat {
    pub fn new() -> Self {
        let base = Skill::with_usage_type("\"Excuse Me, Are You a Zoat?\"", SkillCategory::Trait, SkillUsageType::OncePerGame);
        Self { base }
    }
}

impl Default for ExcuseMeAreYouAZoat {
    fn default() -> Self { Self::new() }
}

impl std::ops::Deref for ExcuseMeAreYouAZoat {
    type Target = Skill;
    fn deref(&self) -> &Self::Target { &self.base }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::SkillId;

    #[test]
    fn name_contains_zoat() {
        assert!(ExcuseMeAreYouAZoat::new().get_name().contains("Zoat"));
    }

    #[test]
    fn category_is_trait() {
        assert_eq!(ExcuseMeAreYouAZoat::new().get_category(), SkillCategory::Trait);
    }

    #[test]
    fn has_can_gain_gaze_property() {
        assert!(SkillId::ExcuseMeAreYouAZoat.properties().contains(&"canGainGaze"));
    }

    #[test]
    fn usage_type_is_correct() {
        assert_eq!(ExcuseMeAreYouAZoat::new().get_skill_usage_type(), SkillUsageType::OncePerGame);
    }
}
