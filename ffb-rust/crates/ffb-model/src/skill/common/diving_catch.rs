/// 1:1 translation of com.fumbbl.ffb.skill.common::DivingCatch.
///
/// Java's postConstruct CatchModifier("Diving Catch", -1, REGULAR, CatchScatterThrowInMode
/// predicate) is `ffb-mechanics` `catch_modifier_factory` (by `SkillId`); its properties are in
/// `SkillId::properties_for`. This struct only carries the name and category.
use crate::model::skill::skill::Skill;
use crate::enums::SkillCategory;

pub struct DivingCatch {
    pub base: Skill,
}

impl DivingCatch {
    pub fn new() -> Self {
        let base = Skill::new("Diving Catch", SkillCategory::Agility);
        Self { base }
    }
}

impl Default for DivingCatch {
    fn default() -> Self { Self::new() }
}

impl std::ops::Deref for DivingCatch {
    type Target = Skill;
    fn deref(&self) -> &Self::Target { &self.base }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_diving_catch() {
        assert_eq!(DivingCatch::new().get_name(), "Diving Catch");
    }

    #[test]
    fn category_is_agility() {
        assert_eq!(DivingCatch::new().get_category(), SkillCategory::Agility);
    }

    #[test]
    fn has_can_attempt_catch_in_adjacent_squares_property() {
        assert!(crate::enums::SkillId::DivingCatch.properties().contains(&"canAttemptCatchInAdjacentSquares"));
    }
}
