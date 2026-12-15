//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.RightStuffModifierSelectionService`
//! (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS n248 9e238e2e1; 1121
//! `ffb-server/.../util/bb2025/RightStuffModifierSelectionService.java`).
use ffb_model::enums::SkillId;
use ffb_model::model::Game;
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use ffb_mechanics::modifiers::right_stuff_context::RightStuffContext;
use ffb_mechanics::modifiers::right_stuff_modifier_factory::RightStuffModifierFactory;
use ffb_mechanics::pass_result::PassResult;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;
use crate::util::optional_roll_modifier_service as orm;

/// Java `RightStuffModifierFactory.findModifiers(new RightStuffContext(game, thrownPlayer,
/// passResult, selectedSkills))` and `minimumRollRightStuff(thrownPlayer, modifiers)`.
pub fn find_modifiers(game: &Game, player_id: &str, pass_result: Option<PassResult>, selected: &[SkillId]) -> (i32, Vec<String>) {
    let Some(player) = game.player(player_id) else { return (4, Vec::new()) };
    let factory = RightStuffModifierFactory::for_rules(game.rules);
    let ctx = RightStuffContext::new_full(game, player, pass_result, None);
    let mods = factory.find_applicable(&ctx);
    let mut names: Vec<String> = mods.iter().map(|m| m.get_name().to_string()).collect();
    let optional = orm::optional_modifiers(game, player_id, selected);
    names.extend(optional.iter().map(|m| m.name.to_string()));
    let extra: i32 = optional.iter().map(|m| m.modifier).sum();
    // minimumRollRightStuff = max(2, agility + modifiers): the optional ones join the sum.
    (RightStuffModifierFactory::minimum_roll(player.agility_with_modifiers() + extra, &mods), names)
}

fn evaluate(game: &Game, player_id: &str, pass_result: Option<PassResult>, skills: &[SkillId]) -> ModifierChoiceOption {
    let (minimum, _) = find_modifiers(game, player_id, pass_result, skills);
    ModifierChoiceOption::new(game.rules, skills.to_vec(), orm::bonus(game, player_id, skills), minimum)
}

/// Java `findOptions(game, thrownPlayer, passResult, roll)`.
pub fn find_options(game: &Game, player_id: &str, pass_result: Option<PassResult>, roll: i32) -> Vec<ModifierChoiceOption> {
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, pass_result, s);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// Java `findCombinations(game, thrownPlayer, passResult)`.
pub fn find_combinations(game: &Game, player_id: &str, pass_result: Option<PassResult>) -> Vec<ModifierChoiceOption> {
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, pass_result, s);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}
