//! 1:1 translation of `com.fumbbl.ffb.modifiers.OptionalRollModifierService` (ffb-common, upstream
//! after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS; 1121 `OptionalRollModifierService.java:16-32`), with
//! the optional agility-test modifiers upstream registers on a skill: bb2025 Consummate
//! Professional (1121 `skill/bb2025/special/ConsummateProfessional.java:34-80`, -1 on Pickup,
//! JumpUp, Interception, RightStuff, Catch and Jump, applying when the skill is selected). The
//! dodge one lives in the dodge port (DodgeModifierFactory).
//!
//! Rust carries no per-skill modifier registry for these rolls; the optional modifiers are looked
//! up here by skill, edition and switch.
use ffb_model::enums::{Rules, SkillId};
use ffb_model::model::Game;

/// One optional modifier: Java's `XxxModifier(name, modifier, REGULAR, optional = true)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionalModifier {
    pub name: &'static str,
    pub modifier: i32,
    pub skill: SkillId,
}

/// The optional modifier `skill` registers for an agility test, applying with `selected`
/// (`appliesToContext` = `context.isSkillSelected(skill)`); bb2025 from the switch on only.
pub fn optional_modifier(game: &Game, skill: SkillId, selected: &[SkillId]) -> Option<OptionalModifier> {
    if game.rules != Rules::Bb2025
        || !game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
    {
        return None;
    }
    match skill {
        SkillId::ConsummateProfessional if selected.contains(&skill) =>
            Some(OptionalModifier { name: "Consummate Professional", modifier: -1, skill }),
        _ => None,
    }
}

/// The optional modifiers of `player_id`'s skills that apply with `selected`.
pub fn optional_modifiers(game: &Game, player_id: &str, selected: &[SkillId]) -> Vec<OptionalModifier> {
    let Some(player) = game.player(player_id) else { return Vec::new() };
    let mut out: Vec<OptionalModifier> = Vec::new();
    for skill in player.all_skill_ids() {
        if let Some(m) = optional_modifier(game, skill, selected) {
            if !out.iter().any(|o| o.name == m.name) {
                out.push(m);
            }
        }
    }
    out
}

/// Java `availableSkills(game, player, contextFactory, modifiers)` (:16-32): the player's unused
/// skills with an optional modifier that applies when only that skill is selected (the acting
/// player reads `ActingPlayer.isSkillUsed`).
pub fn available_skills(game: &Game, player_id: &str) -> Vec<SkillId> {
    let Some(player) = game.player(player_id) else { return Vec::new() };
    let acting = game.acting_player.player_id.as_deref() == Some(player_id);
    player.all_skill_ids()
        .filter(|s| !(player.used_skills.contains(s) || (acting && game.acting_player.used_skills.contains(s))))
        .filter(|s| optional_modifier(game, *s, &[*s]).is_some())
        .collect()
}

/// The `bonus` of an evaluator: the sum of the optional modifiers of the selected skills.
pub fn bonus(game: &Game, player_id: &str, selected: &[SkillId]) -> i32 {
    optional_modifiers(game, player_id, selected).iter()
        .filter(|m| selected.contains(&m.skill))
        .map(|m| m.modifier)
        .sum()
}
