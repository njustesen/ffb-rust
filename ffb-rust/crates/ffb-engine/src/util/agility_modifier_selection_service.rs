//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.AgilityModifierSelectionService`
//! (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS: 02ec68aa9, 0c6486691, beeff0090; 1121
//! `ffb-server/.../util/bb2025/AgilityModifierSelectionService.java`).
//!
//! Enumerates and ranks optional modifier combinations independently of the agility test.
use ffb_model::enums::{Rules, SkillId, SkillUsageType};
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use crate::dice_interpreter::DiceInterpreter;

/// Java `MAX_OPTIONAL_MODIFIERS`: keeps the subset enumeration (2^n) safe.
const MAX_OPTIONAL_MODIFIERS: usize = 5;

pub struct AgilityModifierSelectionService {
    rules: Rules,
}

impl AgilityModifierSelectionService {
    pub fn new(rules: Rules) -> Self { Self { rules } }

    /// Java `findOptions(skills, evaluator, roll)` (:31-58): the combinations that would turn the
    /// roll into a success, minimal ones only, sorted by size, usage cost, label.
    pub fn find_options(
        &self,
        skills: &[SkillId],
        evaluator: &dyn Fn(&[SkillId]) -> ModifierChoiceOption,
        roll: i32,
    ) -> Vec<ModifierChoiceOption> {
        if roll <= 0 {
            return Vec::new();
        }
        let mut options: Vec<ModifierChoiceOption> = Vec::new();
        let mut successful: Vec<Vec<SkillId>> = Vec::new();
        for combination in self.evaluate_combinations(skills, evaluator) {
            if !DiceInterpreter::is_skill_roll_successful(roll, combination.get_minimum_roll()) {
                continue;
            }
            let selected = combination.get_skills().to_vec();
            if successful.iter().any(|s| s.iter().all(|k| selected.contains(k))) {
                continue;
            }
            successful.push(selected);
            options.push(combination);
        }
        // Java List.sort is stable.
        options.sort_by(|a, b| a.get_skills().len().cmp(&b.get_skills().len())
            .then(self.usage_cost(a).cmp(&self.usage_cost(b)))
            .then(a.get_label().cmp(b.get_label())));
        options
    }

    /// Java `findCombinations(skills, evaluator)` (:64-74): every combination with its roll, minus
    /// redundant supersets, sorted by minimum roll, size, usage cost, label.
    pub fn find_combinations(
        &self,
        skills: &[SkillId],
        evaluator: &dyn Fn(&[SkillId]) -> ModifierChoiceOption,
    ) -> Vec<ModifierChoiceOption> {
        let mut combinations = Self::remove_redundant_supersets(self.evaluate_combinations(skills, evaluator));
        combinations.sort_by(|a, b| a.get_minimum_roll().cmp(&b.get_minimum_roll())
            .then(a.get_skills().len().cmp(&b.get_skills().len()))
            .then(self.usage_cost(a).cmp(&self.usage_cost(b)))
            .then(a.get_label().cmp(b.get_label())));
        combinations
    }

    /// Java `evaluateCombinations` (:80-97).
    fn evaluate_combinations(
        &self,
        skills: &[SkillId],
        evaluator: &dyn Fn(&[SkillId]) -> ModifierChoiceOption,
    ) -> Vec<ModifierChoiceOption> {
        if skills.is_empty() {
            return Vec::new();
        }
        let skills = &skills[..skills.len().min(MAX_OPTIONAL_MODIFIERS)];
        let combinations: Vec<ModifierChoiceOption> =
            Self::combinations(skills).iter().map(|c| evaluator(c)).collect();
        self.remove_redundant_single_skills(combinations)
    }

    /// Java `removeRedundantSupersets` (:104-117).
    fn remove_redundant_supersets(combinations: Vec<ModifierChoiceOption>) -> Vec<ModifierChoiceOption> {
        let mut kept: Vec<ModifierChoiceOption> = Vec::new();
        for combination in combinations {
            let skills = combination.get_skills();
            let redundant = kept.iter().any(|other| other.get_minimum_roll() == combination.get_minimum_roll()
                && other.get_skills().len() < skills.len()
                && other.get_skills().iter().all(|s| skills.contains(s)));
            if !redundant {
                kept.push(combination);
            }
        }
        kept
    }

    /// Java `removeRedundantSingleSkills` (:123-132).
    fn remove_redundant_single_skills(&self, combinations: Vec<ModifierChoiceOption>) -> Vec<ModifierChoiceOption> {
        let mut cheapest: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
        for option in combinations.iter().filter(|o| o.get_skills().len() == 1) {
            let cost = self.usage_cost(option);
            cheapest.entry(option.get_total_modifier()).and_modify(|c| *c = (*c).min(cost)).or_insert(cost);
        }
        combinations.into_iter()
            .filter(|o| o.get_skills().len() != 1
                || self.usage_cost(o) <= *cheapest.get(&o.get_total_modifier()).unwrap_or(&0))
            .collect()
    }

    /// Java `usageCost(ModifierChoiceOption)` (:138-140).
    pub fn usage_cost(&self, option: &ModifierChoiceOption) -> i32 {
        option.get_skills().iter().map(|s| Self::usage_cost_of(s.usage_type_for(self.rules))).sum()
    }

    /// Java `usageCost(SkillUsageType)` (:142-156).
    pub fn usage_cost_of(usage_type: SkillUsageType) -> i32 {
        match usage_type {
            SkillUsageType::OncePerDrive => 1,
            SkillUsageType::OncePerHalf => 2,
            SkillUsageType::OncePerGame | SkillUsageType::Special => 3,
            _ => 0,
        }
    }

    /// Java `combinations` (:161-174): all non empty subsets by ascending size (stable sort of
    /// the mask order).
    fn combinations(skills: &[SkillId]) -> Vec<Vec<SkillId>> {
        let mut combinations: Vec<Vec<SkillId>> = Vec::new();
        for mask in 1u32..(1u32 << skills.len()) {
            let combination: Vec<SkillId> = skills.iter().enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, s)| *s)
                .collect();
            combinations.push(combination);
        }
        combinations.sort_by_key(|c| c.len());
        combinations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(rules: Rules) -> impl Fn(&[SkillId]) -> ModifierChoiceOption {
        // Break Tackle -2, Swift As The Breeze -1 (illustrative), base minimum 5.
        move |skills: &[SkillId]| {
            let bonus: i32 = skills.iter().map(|s| if *s == SkillId::BreakTackle { -2 } else { -1 }).sum();
            ModifierChoiceOption::new(rules, skills.to_vec(), bonus, (5 + bonus).max(2))
        }
    }

    /// 1121 AgilityModifierSelectionService.java:31-58: a roll of 3 is rescued by Break Tackle
    /// alone (min 3); the pair is not minimal; Swift alone (min 4) does not succeed.
    #[test]
    fn find_options_keeps_only_minimal_successful_combinations() {
        let s = AgilityModifierSelectionService::new(Rules::Bb2025);
        let e = eval(Rules::Bb2025);
        let options = s.find_options(&[SkillId::BreakTackle, SkillId::SwiftAsTheBreeze], &e, 3);
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].get_skills(), &[SkillId::BreakTackle]);
        assert!(s.find_options(&[SkillId::BreakTackle], &e, 0).is_empty());
    }

    /// 1121 AgilityModifierSelectionService.java:64-74: every combination sorted by minimum roll.
    #[test]
    fn find_combinations_lists_every_combination_by_minimum_roll() {
        let s = AgilityModifierSelectionService::new(Rules::Bb2025);
        let e = eval(Rules::Bb2025);
        let c = s.find_combinations(&[SkillId::BreakTackle, SkillId::SwiftAsTheBreeze], &e);
        let rolls: Vec<i32> = c.iter().map(|o| o.get_minimum_roll()).collect();
        assert_eq!(rolls, vec![2, 3, 4]);
    }
}
