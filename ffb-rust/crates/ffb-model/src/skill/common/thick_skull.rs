/// 1:1 translation of com.fumbbl.ffb.skill.common::ThickSkull.
// Java's postConstruct registers StaticInjuryModifier("Thick Skull", 0) whose appliesToContext
// always returns false: it never applies, so there is nothing to port. Thick Skull's effect is
// its property, read by the injury interpretation.
use crate::model::skill::skill::Skill;
use crate::enums::SkillCategory;
use crate::model::property::{NamedProperties, NamedProperty};

pub struct ThickSkull {
    pub base: Skill,
}

impl ThickSkull {
    pub fn new() -> Self {
        let mut base = Skill::new("Thick Skull", SkillCategory::Strength);
        // Java postConstruct(): registerProperty(NamedProperties.convertKOToStunOn8);
        base.register_property(Box::new(NamedProperty::new(NamedProperties::CONVERT_KO_TO_STUN_ON_8)));
        Self { base }
    }
}

impl Default for ThickSkull {
    fn default() -> Self { Self::new() }
}

impl std::ops::Deref for ThickSkull {
    type Target = Skill;
    fn deref(&self) -> &Self::Target { &self.base }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_thick_skull() {
        assert_eq!(ThickSkull::new().get_name(), "Thick Skull");
    }

    #[test]
    fn category_is_strength() {
        assert_eq!(ThickSkull::new().get_category(), SkillCategory::Strength);
    }

    #[test]
    fn has_convert_ko_to_stun_on_8_property() {
        assert!(crate::enums::SkillId::ThickSkull.properties().contains(&"convertKOToStunOn8"));
    }
}
