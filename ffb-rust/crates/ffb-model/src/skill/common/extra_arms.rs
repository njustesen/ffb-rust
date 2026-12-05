/// 1:1 translation of com.fumbbl.ffb.skill.common::ExtraArms.
///
/// Java's postConstruct Pickup / Interception / Catch modifiers ("Extra Arms", -1, REGULAR) are
/// the `ffb-mechanics` pickup, interception and catch modifier factories (by `SkillId`). This
/// struct only carries the name and category.
use crate::model::skill::skill::Skill;
use crate::enums::SkillCategory;

pub struct ExtraArms {
    pub base: Skill,
}

impl ExtraArms {
    pub fn new() -> Self {
        let base = Skill::new("Extra Arms", SkillCategory::Mutation);
        Self { base }
    }
}

impl Default for ExtraArms {
    fn default() -> Self { Self::new() }
}

impl std::ops::Deref for ExtraArms {
    type Target = Skill;
    fn deref(&self) -> &Self::Target { &self.base }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_extra_arms() {
        assert_eq!(ExtraArms::new().get_name(), "Extra Arms");
    }

    #[test]
    fn category_is_mutation() {
        assert_eq!(ExtraArms::new().get_category(), SkillCategory::Mutation);
    }

    #[test]
    fn skill_properties_are_not_null() {
        // Java asserts getSkillProperties() is not null; the live Rust mechanism
        // always returns a slice (empty here — ExtraArms registers only modifiers, no NamedProperties).
        assert!(crate::enums::SkillId::ExtraArms.properties().is_empty());
    }
}
