//! 1:1 translation of `com.fumbbl.ffb.model.ModifierChoiceOption` (upstream after 3.2.0, §U1.5
//! OPTIONAL_DODGE_MODIFIERS: 02ec68aa9 as DodgeModifierOption, renamed in 7b173dbad; 1121
//! `ffb-common/.../model/ModifierChoiceOption.java`).
use crate::enums::{Rules, SkillId};

/// One combination of optional modifier skills that would make a roll succeed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModifierChoiceOption {
    pub skills: Vec<SkillId>,
    pub total_modifier: i32,
    pub minimum_roll: i32,
    pub label: Option<String>,
}

impl ModifierChoiceOption {
    /// Java `ModifierChoiceOption(List<Skill>, int, int)` (:31-38): the label joins the skill
    /// names with " + ".
    pub fn new(rules: Rules, skills: Vec<SkillId>, total_modifier: i32, minimum_roll: i32) -> Self {
        let label = skills.iter().map(|s| s.category_and_name_for(rules).1.to_string()).collect::<Vec<_>>().join(" + ");
        Self { skills, total_modifier, minimum_roll, label: Some(label) }
    }

    pub fn get_skills(&self) -> &[SkillId] { &self.skills }
    pub fn get_total_modifier(&self) -> i32 { self.total_modifier }
    pub fn get_minimum_roll(&self) -> i32 { self.minimum_roll }
    pub fn get_label(&self) -> &str { self.label.as_deref().unwrap_or("") }

    /// Java `toJsonValue()` (:58-69).
    pub fn to_json_value(&self, rules: Rules) -> Result<serde_json::Value, String> {
        use crate::factory::skill_factory::SkillFactory;
        use serde_json::Value;
        let mut o = serde_json::Map::new();
        let skills = self.skills.iter().map(|s| SkillFactory::to_json_value_in(rules, Some(*s)))
            .collect::<Result<Vec<_>, _>>()?;
        o.insert("skillArray".into(), Value::Array(skills));
        o.insert("modifier".into(), Value::from(self.total_modifier));
        o.insert("minimumRoll".into(), Value::from(self.minimum_roll));
        o.insert("name".into(), crate::util::java_json::string_or_null(self.label.as_deref()));
        Ok(Value::Object(o))
    }

    /// Java `initFrom(IFactorySource, JsonValue)` (:71-86).
    pub fn init_from(&mut self, rules: Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        self.skills.clear();
        if let Some(serde_json::Value::Array(items)) = obj.get("skillArray") {
            for item in items {
                if let Some(skill) = SkillFactory::from_json_value_in(rules, Some(item))? {
                    self.skills.push(skill);
                }
            }
        }
        self.total_modifier = jj::get_int(obj, "modifier")?;
        self.minimum_roll = jj::get_int(obj, "minimumRoll")?;
        self.label = jj::get_string(obj, "name")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1121 ModifierChoiceOption.java:31-38 and :58-86: the label and the JSON round trip.
    #[test]
    fn label_joins_the_skill_names_and_json_round_trips() {
        let o = ModifierChoiceOption::new(Rules::Bb2025, vec![SkillId::BreakTackle, SkillId::SwiftAsTheBreeze], -3, 2);
        assert_eq!(o.get_label(), "Break Tackle + Swift As The Breeze");
        let json = o.to_json_value(Rules::Bb2025).unwrap();
        assert_eq!(json, serde_json::json!({"skillArray": ["Break Tackle", "Swift As The Breeze"],
            "modifier": -3, "minimumRoll": 2, "name": "Break Tackle + Swift As The Breeze"}));
        let mut back = ModifierChoiceOption::default();
        back.init_from(Rules::Bb2025, &json).unwrap();
        assert_eq!(back, o);
    }
}
