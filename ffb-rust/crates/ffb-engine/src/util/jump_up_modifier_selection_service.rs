//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.JumpUpModifierSelectionService`
//! (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS n241 b8da8b8b3 / n245 9c8c8060c; 1121
//! `ffb-server/.../util/bb2025/JumpUpModifierSelectionService.java`). The service works on the
//! acting player.
use ffb_mechanics::mechanics::minimum_roll_jump_up;
use ffb_mechanics::modifiers::{Modifier, jump_up_context::JumpUpContext, jump_up_modifier_factory::JumpUpModifierFactory};
use ffb_model::enums::SkillId;
use ffb_model::model::Game;
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;
use crate::util::optional_roll_modifier_service as orm;

/// Java `JumpUpModifierFactory.findModifiers(new JumpUpContext(actingPlayer, game, selectedSkills))`
/// and `AgilityMechanic.minimumRollJumpUp(player, modifiers)`: the minimum roll and the modifier
/// names (the factory's and the selected optional ones).
pub fn find_modifiers(game: &Game, selected: &[SkillId]) -> (i32, Vec<String>) {
    let Some(player_id) = game.acting_player.player_id.clone() else { return (2, Vec::new()) };
    let agility = game.player(&player_id).map(|p| p.agility_with_modifiers()).unwrap_or(3);
    let factory = JumpUpModifierFactory::for_rules(game.rules);
    let ctx = JumpUpContext::new(game, &game.acting_player);
    let mut found: Vec<(String, i32)> = factory.find_modifiers(&ctx).iter()
        .map(|m| (m.get_name().to_string(), m.get_modifier()))
        .collect();
    for m in orm::optional_modifiers(game, &player_id, selected) {
        found.push((m.name.to_string(), m.modifier));
    }
    // as the 3.2.0 Rust hook: only the values feed minimumRollJumpUp, the names go to the report
    let modifiers: Vec<Modifier> = found.iter().map(|(_, v)| Modifier::new("Jump Up", *v, game.rules)).collect();
    (minimum_roll_jump_up(agility, &modifiers), found.into_iter().map(|(n, _)| n).collect())
}

/// Java `evaluator(game)` (:35-46).
fn evaluate(game: &Game, player_id: &str, skills: &[SkillId]) -> ModifierChoiceOption {
    let (minimum, _) = find_modifiers(game, skills);
    ModifierChoiceOption::new(game.rules, skills.to_vec(), orm::bonus(game, player_id, skills), minimum)
}

/// Java `findOptions(game, roll)` (:22-24).
pub fn find_options(game: &Game, roll: i32) -> Vec<ModifierChoiceOption> {
    let Some(pid) = game.acting_player.player_id.clone() else { return Vec::new() };
    let skills = orm::available_skills(game, &pid);
    let e = |s: &[SkillId]| evaluate(game, &pid, s);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// Java `findCombinations(game)` (:26-28).
pub fn find_combinations(game: &Game) -> Vec<ModifierChoiceOption> {
    let Some(pid) = game.acting_player.player_id.clone() else { return Vec::new() };
    let skills = orm::available_skills(game, &pid);
    let e = |s: &[SkillId]| evaluate(game, &pid, s);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}
