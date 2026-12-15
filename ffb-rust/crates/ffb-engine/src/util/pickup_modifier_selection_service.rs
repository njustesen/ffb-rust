//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.PickupModifierSelectionService`
//! (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS n239 2717f2c61; 1121
//! `ffb-server/.../util/bb2025/PickupModifierSelectionService.java`).
//!
//! Java's `Set<PickupModifier>` becomes a `Vec<(name, modifier)>`.
use ffb_model::enums::SkillId;
use ffb_model::model::Game;
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use ffb_mechanics::modifiers::pickup_context::PickupContext;
use ffb_mechanics::modifiers::pickup_modifier_factory::PickupModifierFactory;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;
use crate::util::optional_roll_modifier_service as orm;

/// One element of Java's `Set<PickupModifier>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickupModifierEntry {
    pub name: String,
    pub modifier: i32,
}

/// Java `PickupModifierFactory.findModifiers(new PickupContext(game, player, selectedSkills))`:
/// the factory's own and the skills' modifiers (as the 3.2.0 Rust step computes them) plus the
/// optional ones of the selected skills.
pub fn find_modifiers(game: &Game, player_id: &str, selected: &[SkillId]) -> Vec<PickupModifierEntry> {
    let Some(player) = game.player(player_id) else { return Vec::new() };
    let factory = PickupModifierFactory::for_rules(game.rules);
    let ctx = PickupContext::new(game, player);
    let mut result: Vec<PickupModifierEntry> = factory.find_applicable(&ctx).into_iter()
        .map(|m| PickupModifierEntry { name: m.get_name().to_string(), modifier: m.get_modifier() })
        .chain(factory.find_skill_modifiers(&ctx).iter()
            .map(|m| PickupModifierEntry { name: m.get_name().to_string(), modifier: m.get_modifier() }))
        .collect();
    for m in orm::optional_modifiers(game, player_id, selected) {
        result.push(PickupModifierEntry { name: m.name.to_string(), modifier: m.modifier });
    }
    result
}

/// Java `AgilityMechanic.minimumRollPickup(player, modifiers)` / Secure the Ball's
/// `minimumRoll(2, modifiers)`, with the agility the 3.2.0 Rust step uses.
pub fn minimum_roll(game: &Game, player_id: &str, secure_the_ball: bool, modifiers: &[PickupModifierEntry]) -> i32 {
    let agility = if secure_the_ball { 2 } else { game.player(player_id).map(|p| p.agility as i32).unwrap_or(0) };
    (agility + modifiers.iter().map(|m| m.modifier).sum::<i32>()).max(2)
}

/// Java `evaluator(game, player)` (:37-48).
fn evaluate(game: &Game, player_id: &str, skills: &[SkillId]) -> ModifierChoiceOption {
    let modifiers = find_modifiers(game, player_id, skills);
    ModifierChoiceOption::new(game.rules, skills.to_vec(), orm::bonus(game, player_id, skills),
        minimum_roll(game, player_id, false, &modifiers))
}

/// Java `findOptions(game, player, roll)` (:23-25).
pub fn find_options(game: &Game, player_id: &str, roll: i32) -> Vec<ModifierChoiceOption> {
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, s);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// Java `findCombinations(game, player)` (:27-29).
pub fn find_combinations(game: &Game, player_id: &str) -> Vec<ModifierChoiceOption> {
    let skills = orm::available_skills(game, player_id);
    let e = |s: &[SkillId]| evaluate(game, player_id, s);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}
