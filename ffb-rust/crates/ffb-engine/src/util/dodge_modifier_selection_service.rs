//! 1:1 translation of `com.fumbbl.ffb.server.util.bb2025.DodgeModifierSelectionService` with the
//! common helpers it builds on (upstream after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS; 1121):
//! - `OptionalRollModifierService.availableSkills` (ffb-common modifiers, :16-32),
//! - `DivingTackleModifierService.dodgeModifiers` (ffb-common modifiers, :43-52),
//! - bb2025 `AgilityMechanic.minimumRollDodge` / `minimumRollDodgePreview` (:52-93) with
//!   `OptionalDodgeModifierService.availableFor`.
//!
//! Java's `Set<DodgeModifier>` becomes a `Vec<DodgeModifierEntry>`: `DodgeModifier` holds its
//! predicate and is not `Clone`, and the services only need name, value, `optional` and the skill
//! that registered it (`skill.getDodgeModifiers().contains(modifier)`).
use ffb_model::enums::SkillId;
use ffb_model::model::{ActingPlayer, Game};
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_mechanics::modifiers::dodge_context::DodgeContext;
use ffb_mechanics::modifiers::dodge_modifier_factory::DodgeModifierFactory;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;

/// One element of Java's `Set<DodgeModifier>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DodgeModifierEntry {
    pub name: String,
    pub modifier: i32,
    pub optional: bool,
    /// The skill whose `getDodgeModifiers()` holds the modifier (None for the factory's own
    /// tacklezone / prehensile tail modifiers and the Diving Tackle modifier).
    pub skill: Option<SkillId>,
}

impl DodgeModifierEntry {
    /// Java `modifierFactory.forType(ModifierType.DIVING_TACKLE)`: the one DIVING_TACKLE modifier
    /// (`mixed/DivingTackle.java:39`, +2).
    pub fn diving_tackle() -> Self {
        Self { name: "Diving Tackle".into(), modifier: 2, optional: false, skill: None }
    }
}

/// Java `Set.addAll`: a modifier already in the set (same name) is not added again.
pub fn add_all(set: &mut Vec<DodgeModifierEntry>, extra: &[DodgeModifierEntry]) {
    for m in extra {
        if !set.iter().any(|e| e.name == m.name) {
            set.push(m.clone());
        }
    }
}

/// Java `DodgeModifierFactory.findModifiers(new DodgeContext(game, actingPlayer, from, to,
/// selectedSkills))`: the factory's own modifiers plus every skill's applicable ones.
pub fn find_modifiers(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
    selected: &[SkillId],
) -> Vec<DodgeModifierEntry> {
    let factory = DodgeModifierFactory::for_rules(game.rules);
    let ctx = DodgeContext::new_with_selected_skills(game, acting, from, to, selected.to_vec());
    let mut result: Vec<DodgeModifierEntry> = factory.find_applicable(&ctx).into_iter()
        .map(|m| DodgeModifierEntry { name: m.get_name().to_string(), modifier: m.get_modifier(),
            optional: m.is_optional(), skill: None })
        .collect();
    if let Some(player) = acting.player_id.as_deref().and_then(|id| game.player(id)) {
        for skill in player.all_skill_ids() {
            for m in factory.skill_dodge_modifiers(&ctx, player, skill) {
                let entry = DodgeModifierEntry { name: m.get_name().to_string(), modifier: m.get_modifier(),
                    optional: m.is_optional(), skill: Some(skill) };
                add_all(&mut result, &[entry]);
            }
        }
    }
    result
}

/// bb2025 `AgilityMechanic.minimumRollDodge(game, player, modifiers)`:
/// `max(2, agilityWithModifiers + sum)`.
pub fn minimum_roll_dodge(game: &Game, acting: &ActingPlayer, modifiers: &[DodgeModifierEntry]) -> i32 {
    let agility = acting.player_id.as_deref().and_then(|id| game.player(id))
        .map(|p| p.agility_with_modifiers()).unwrap_or(0);
    (agility + modifiers.iter().map(|m| m.modifier).sum::<i32>()).max(2)
}

/// Java `ActingPlayer.isSkillUsed(skill)`: the activation set or `Player.isUsed`.
fn is_skill_used(game: &Game, acting: &ActingPlayer, skill: SkillId) -> bool {
    acting.used_skills.contains(&skill)
        || acting.player_id.as_deref().and_then(|id| game.player(id))
            .map(|p| p.used_skills.contains(&skill)).unwrap_or(false)
}

/// The skills with an optional dodge modifier that applies when only that skill is selected,
/// unused (`OptionalRollModifierService.availableSkills`; the acting player reads
/// `ActingPlayer.isSkillUsed`). Each with the modifiers it would add.
fn optional_modifier_skills(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
) -> Vec<(SkillId, Vec<DodgeModifierEntry>)> {
    let mut available = Vec::new();
    let Some(player) = acting.player_id.as_deref().and_then(|id| game.player(id)) else { return available };
    let factory = DodgeModifierFactory::for_rules(game.rules);
    for skill in player.all_skill_ids() {
        if is_skill_used(game, acting, skill) {
            continue;
        }
        let ctx = DodgeContext::new_with_selected_skills(game, acting, from, to, vec![skill]);
        let optional: Vec<DodgeModifierEntry> = factory.skill_dodge_modifiers(&ctx, player, skill).into_iter()
            .filter(|m| m.is_optional())
            .map(|m| DodgeModifierEntry { name: m.get_name().to_string(), modifier: m.get_modifier(),
                optional: true, skill: Some(skill) })
            .collect();
        if !optional.is_empty() {
            available.push((skill, optional));
        }
    }
    available
}

/// Java `DodgeModifierSelectionService.isModifierIgnoringSkill`: Swift As The Breeze
/// (`canChooseToIgnoreDodgeModifierAfterRoll`).
pub fn is_modifier_ignoring_skill(game: &Game, skill: SkillId) -> bool {
    skill.properties_for(game.rules).contains(&NamedProperties::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL)
}

/// Java `availableSkills(game, actingPlayer, from, to)` (:47-60).
pub fn available_skills(game: &Game, acting: &ActingPlayer, from: FieldCoordinate, to: FieldCoordinate) -> Vec<SkillId> {
    let mut available: Vec<SkillId> = optional_modifier_skills(game, acting, from, to).into_iter().map(|(s, _)| s).collect();
    if let Some(player) = acting.player_id.as_deref().and_then(|id| game.player(id)) {
        for skill in player.all_skill_ids() {
            if is_modifier_ignoring_skill(game, skill) && !is_skill_used(game, acting, skill) && !available.contains(&skill) {
                available.push(skill);
            }
        }
    }
    available
}

/// Java `modifiers(game, actingPlayer, from, to, skills, extraModifiers)` (:75-86): none at all
/// with an ignoring skill selected.
pub fn modifiers(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
    skills: &[SkillId],
    extra: &[DodgeModifierEntry],
) -> Vec<DodgeModifierEntry> {
    if skills.iter().any(|s| is_modifier_ignoring_skill(game, *s)) {
        return Vec::new();
    }
    let mut result = find_modifiers(game, acting, from, to, skills);
    add_all(&mut result, extra);
    result
}

/// Java `minimumRoll(...)` (:91-95).
pub fn minimum_roll(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
    skills: &[SkillId],
    extra: &[DodgeModifierEntry],
) -> i32 {
    minimum_roll_dodge(game, acting, &modifiers(game, acting, from, to, skills, extra))
}

/// Java `evaluator(...)` (:97-113).
fn evaluate(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
    extra: &[DodgeModifierEntry],
    skills: &[SkillId],
) -> ModifierChoiceOption {
    let min = minimum_roll(game, acting, from, to, skills, extra);
    let bonus = if skills.iter().any(|s| is_modifier_ignoring_skill(game, *s)) {
        min - minimum_roll(game, acting, from, to, &[], extra)
    } else {
        modifiers(game, acting, from, to, skills, extra).iter()
            .filter(|m| m.optional && m.skill.is_some_and(|s| skills.contains(&s)))
            .map(|m| m.modifier)
            .sum()
    };
    ModifierChoiceOption::new(game.rules, skills.to_vec(), bonus, min)
}

/// Java `findOptions(game, actingPlayer, from, to, extraModifiers, roll)` (:35-39).
pub fn find_options(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
    extra: &[DodgeModifierEntry],
    roll: i32,
) -> Vec<ModifierChoiceOption> {
    let skills = available_skills(game, acting, from, to);
    let e = |s: &[SkillId]| evaluate(game, acting, from, to, extra, s);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// Java `findCombinations(game, actingPlayer, from, to, extraModifiers)` (:41-45).
pub fn find_combinations(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
    extra: &[DodgeModifierEntry],
) -> Vec<ModifierChoiceOption> {
    let skills = available_skills(game, acting, from, to);
    let e = |s: &[SkillId]| evaluate(game, acting, from, to, extra, s);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}

/// Java `UtilPlayer.findEligibleDivingTacklers(game, from, to, canAttemptToTackleDodgingPlayer)`
/// (1121 UtilPlayer.java:666-681).
pub fn eligible_diving_tacklers(game: &Game, from: FieldCoordinate, to: FieldCoordinate) -> Vec<String> {
    let leaving_tz_only = ffb_model::option::util_game_option::is_option_enabled(
        game, ffb_model::option::game_option_id::DIVING_TACKLE_LEAVING_TZ_ONLY);
    ffb_model::util::util_player::UtilPlayer::find_eligible_diving_tacklers(game, from, to, leaving_tz_only)
        .into_iter().cloned().collect()
}

/// Java `DivingTackleModifierService.dodgeModifiers(game, from, to)` (:43-52): the first eligible
/// tackler's Diving Tackle dodge modifier, empty without one.
pub fn diving_tackle_dodge_modifiers(game: &Game, from: FieldCoordinate, to: FieldCoordinate) -> Vec<DodgeModifierEntry> {
    let tacklers = eligible_diving_tacklers(game, from, to);
    match tacklers.first().and_then(|id| game.player(id)) {
        Some(p) if p.all_skill_ids().any(|s| s.properties_for(game.rules)
            .contains(&NamedProperties::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER)) => vec![DodgeModifierEntry::diving_tackle()],
        _ => Vec::new(),
    }
}

/// bb2025 `AgilityMechanic.minimumRollDodgePreview(game, actingPlayer, from, to)` (1121 :57-93):
/// the move-square minimum with the optional bonuses of every-turn skills declared, the bonuses
/// of other skills dropped, and a pending Diving Tackle added.
pub fn minimum_roll_dodge_preview(game: &Game, acting: &ActingPlayer, from: FieldCoordinate, to: FieldCoordinate) -> i32 {
    let rules = game.rules;
    let every_turn = |s: SkillId| s.usage_type_for(rules).is_usable_every_turn();
    let mut selected: Vec<SkillId> = Vec::new();
    for (skill, mods) in optional_modifier_skills_by_acting(game, acting, from, to) {
        if mods.iter().any(|m| m.modifier < 0) && every_turn(skill) && !selected.contains(&skill) {
            selected.push(skill);
        }
    }
    let mut mods = find_modifiers(game, acting, from, to, &selected);
    if let Some(player) = acting.player_id.as_deref().and_then(|id| game.player(id)) {
        for skill in player.all_skill_ids() {
            if !every_turn(skill) {
                mods.retain(|m| !(m.modifier < 0 && m.skill == Some(skill)));
            }
        }
    }
    if !eligible_diving_tacklers(game, from, to).is_empty() {
        add_all(&mut mods, &[DodgeModifierEntry::diving_tackle()]);
    }
    minimum_roll_dodge(game, acting, &mods)
}

/// `OptionalDodgeModifierService.availableFor` (1121 :19-42): like
/// `OptionalRollModifierService.availableSkills` but skipping only `actingPlayer.isSkillUsed`.
fn optional_modifier_skills_by_acting(
    game: &Game,
    acting: &ActingPlayer,
    from: FieldCoordinate,
    to: FieldCoordinate,
) -> Vec<(SkillId, Vec<DodgeModifierEntry>)> {
    optional_modifier_skills(game, acting, from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PlayerAction, PS_STANDING, PlayerState, Rules};
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;

    fn game(rev: ServerRevision) -> Game {
        let mut game = Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        );
        game.server_revision = rev;
        let mut dodger = ffb_model::model::player::Player {
            id: "dodger".into(), name: "d".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 4, agility: 3, passing: 0, armour: 9, ..Default::default()
        };
        dodger.starting_skills.push(SkillWithValue { skill_id: SkillId::BreakTackle, value: None });
        game.team_home.players.push(dodger);
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "marker".into(), name: "m".into(), nr: 2, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        });
        game.field_model.set_player_coordinate("dodger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("dodger", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("marker", FieldCoordinate::new(7, 5));
        game.field_model.set_player_state("marker", PlayerState::new(PS_STANDING));
        game.home_playing = true;
        game.acting_player.set_player("dodger".into(), PlayerAction::Move);
        game
    }

    /// 1121 skill/bb2025/BreakTackle.java:34-38 + DodgeModifierSelectionService.java:75-95: Break
    /// Tackle (ST 4, -2) applies only when selected; at 3.2.0 (BreakTackle.java, no `optional`)
    /// it applies while unused, selected or not.
    #[test]
    fn break_tackle_applies_only_when_selected_from_the_switch_on() {
        let (from, to) = (FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        let g = game(ServerRevision::newest());
        let a = g.acting_player.clone();
        assert_eq!(minimum_roll(&g, &a, from, to, &[], &[]), 4);
        assert_eq!(minimum_roll(&g, &a, from, to, &[SkillId::BreakTackle], &[]), 2);
        assert_eq!(available_skills(&g, &a, from, to), vec![SkillId::BreakTackle]);
        let g = game(ServerRevision::base());
        let a = g.acting_player.clone();
        assert_eq!(minimum_roll(&g, &a, from, to, &[], &[]), 2);
        assert!(available_skills(&g, &a, from, to).is_empty());
    }

    /// 1121 DodgeModifierSelectionService.java:97-113: the option's bonus is the selected
    /// optional modifier (-2), its minimum roll includes the extra Diving Tackle modifier.
    #[test]
    fn options_carry_bonus_and_the_extra_modifiers() {
        let (from, to) = (FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        let g = game(ServerRevision::newest());
        let a = g.acting_player.clone();
        let o = find_options(&g, &a, from, to, &[DodgeModifierEntry::diving_tackle()], 4);
        assert_eq!(o.len(), 1);
        assert_eq!((o[0].get_total_modifier(), o[0].get_minimum_roll()), (-2, 4));
        assert!(find_options(&g, &a, from, to, &[DodgeModifierEntry::diving_tackle()], 3).is_empty());
    }

    /// 1121 bb2025 AgilityMechanic.java:57-82: the preview declares Break Tackle when its usage
    /// type is usable every turn and drops it otherwise.
    #[test]
    fn preview_declares_every_turn_bonuses_only() {
        let (from, to) = (FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        let g = game(ServerRevision::newest());
        let a = g.acting_player.clone();
        let every_turn = SkillId::BreakTackle.usage_type_for(Rules::Bb2025).is_usable_every_turn();
        assert_eq!(minimum_roll_dodge_preview(&g, &a, from, to), if every_turn { 2 } else { 4 });
    }
}
