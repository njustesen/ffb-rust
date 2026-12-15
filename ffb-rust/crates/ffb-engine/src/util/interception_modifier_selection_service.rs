//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.InterceptionModifierSelectionService`
//! (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS n249 26f0b80dd; 1121
//! `ffb-server/.../util/bb2025/InterceptionModifierSelectionService.java`).
use ffb_model::enums::SkillId;
use ffb_model::model::Game;
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use ffb_mechanics::modifiers::interception_modifier_factory::InterceptionModifierFactory;
use ffb_mechanics::pass_result::PassResult;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;
use crate::util::optional_roll_modifier_service as orm;

/// Java `InterceptionModifierFactory.findModifiers(new InterceptionContext(game, interceptor,
/// passResult, isBomb, selectedSkills))` and `minimumRollInterception(interceptor, modifiers)`:
/// the minimum roll and the modifier names (factory, skill, card and the selected optional ones).
pub fn find_modifiers(game: &Game, player_id: &str, pass_result: PassResult, is_bomb: bool, selected: &[SkillId])
    -> (i32, Vec<String>)
{
    let Some(interceptor) = game.player(player_id) else { return (2, Vec::new()) };
    let factory = InterceptionModifierFactory::for_rules(game.rules);
    let mods = factory.find_applicable(game, interceptor, pass_result, is_bomb);
    let skill_mods = factory.find_skill_modifiers(game, interceptor);
    let card_mods = factory.find_card_modifiers(game, interceptor);
    let all: Vec<&ffb_mechanics::modifiers::interception_modifier::InterceptionModifier> =
        mods.iter().copied().chain(skill_mods.iter()).chain(card_mods.iter()).collect();
    let mut names: Vec<String> = all.iter().map(|m| m.get_name().to_string()).collect();
    let optional = orm::optional_modifiers(game, player_id, selected);
    names.extend(optional.iter().map(|m| m.name.to_string()));
    let total: i32 = all.iter().map(|m| m.get_modifier()).sum::<i32>() + optional.iter().map(|m| m.modifier).sum::<i32>();
    // bb2020 / bb2025 minimumRollInterception: max(2, agility + modifiers).
    ((interceptor.agility_with_modifiers() + total).max(2), names)
}

fn evaluate(game: &Game, player_id: &str, pass_result: PassResult, is_bomb: bool, skills: &[SkillId]) -> ModifierChoiceOption {
    let (minimum, _) = find_modifiers(game, player_id, pass_result, is_bomb, skills);
    ModifierChoiceOption::new(game.rules, skills.to_vec(), orm::bonus(game, player_id, skills), minimum)
}

/// Java `findOptions(game, interceptor, passResult, isBomb, roll)`.
pub fn find_options(game: &Game, player_id: &str, pass_result: PassResult, is_bomb: bool, roll: i32) -> Vec<ModifierChoiceOption> {
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, pass_result, is_bomb, s);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// Java `findCombinations(game, interceptor, passResult, isBomb)`.
pub fn find_combinations(game: &Game, player_id: &str, pass_result: PassResult, is_bomb: bool) -> Vec<ModifierChoiceOption> {
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, pass_result, is_bomb, s);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}
