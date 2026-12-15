//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.CatchModifierSelectionService`
//! (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS n251 e8f51dc98; 1121
//! `ffb-server/.../util/bb2025/CatchModifierSelectionService.java`).
use ffb_model::enums::SkillId;
use ffb_model::model::CatchScatterThrowInMode;
use ffb_model::model::Game;
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use ffb_mechanics::modifiers::catch_context::CatchContext;
use ffb_mechanics::modifiers::catch_modifier_factory::CatchModifierFactory;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;
use crate::util::optional_roll_modifier_service as orm;

/// Java `CatchModifierFactory.findModifiers(new CatchContext(game, catcher, mode, usingBlastIt,
/// selectedSkills))` and `minimumRollCatch(catcher, modifiers)`: the modifier names (factory, skill
/// and the selected optional ones) and the minimum roll.
pub fn find_modifiers(game: &Game, player_id: &str, mode: CatchScatterThrowInMode, using_blast_it: Option<bool>,
    selected: &[SkillId]) -> (i32, Vec<String>)
{
    let Some(player) = game.player(player_id) else { return (2, Vec::new()) };
    let factory = CatchModifierFactory::for_rules(game.rules);
    let ctx = CatchContext::new(game, Some(player), mode, using_blast_it);
    let mods = factory.find_applicable(&ctx);
    let skill_mods = factory.find_skill_modifiers(&ctx);
    let all: Vec<&ffb_mechanics::modifiers::catch_modifier::CatchModifier> = mods.iter().copied().chain(skill_mods.iter()).collect();
    let mut names: Vec<String> = all.iter().map(|m| m.get_name().to_string()).collect();
    let optional = orm::optional_modifiers(game, player_id, selected);
    names.extend(optional.iter().map(|m| m.name.to_string()));
    let extra: i32 = optional.iter().map(|m| m.modifier).sum();
    let base = CatchModifierFactory::minimum_roll_catch(player, &all);
    let total: i32 = all.iter().map(|m| m.get_modifier()).sum();
    // minimumRollCatch = max(2, agility + all modifiers): the optional ones join the sum.
    let minimum = if extra == 0 { base } else { 2_i32.max(player.agility_with_modifiers() + total + extra) };
    (minimum, names)
}

fn evaluate(game: &Game, player_id: &str, mode: CatchScatterThrowInMode, using_blast_it: Option<bool>,
    skills: &[SkillId]) -> ModifierChoiceOption
{
    let (minimum, _) = find_modifiers(game, player_id, mode, using_blast_it, skills);
    ModifierChoiceOption::new(game.rules, skills.to_vec(), orm::bonus(game, player_id, skills), minimum)
}

/// Java `findOptions(game, player, catchMode, usingBlastIt, roll)` (:24-28).
pub fn find_options(game: &Game, player_id: &str, mode: CatchScatterThrowInMode, using_blast_it: Option<bool>,
    roll: i32) -> Vec<ModifierChoiceOption>
{
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, mode, using_blast_it, s);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// Java `findCombinations(game, player, catchMode, usingBlastIt)` (:30-34).
pub fn find_combinations(game: &Game, player_id: &str, mode: CatchScatterThrowInMode, using_blast_it: Option<bool>)
    -> Vec<ModifierChoiceOption>
{
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, mode, using_blast_it, s);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}
