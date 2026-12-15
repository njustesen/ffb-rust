//! §U1.5 OPTIONAL_DODGE_MODIFIERS, the bb2025 jump rework (n250 6124c73a1, n255 1a9a8aba5, n256
//! 92ffc6710, n257 34e36f1e9, n263 2934cf180, n264 f728404b6, n266 555aceab7; all on master 10-23):
//! 1:1 translations of
//! - `com.fumbbl.ffb.factory.bb2025.JumpModifierFactory` (1121, ffb-common): `findModifiers`
//!   (:94-100), `findDeclaredModifiers` (:102-126), `findUndeclaredModifiers` (:134-147),
//!   `preventsFreeSkillEffect` (:153-156), the tackle-zone count `numberOfTacklezones` (:180-191);
//! - `com.fumbbl.ffb.modifiers.DivingTackleModifierService.jumpModifiers` (1121, ffb-common :27-39);
//! - `com.fumbbl.ffb.server.util.bb2025.JumpModifierSelectionService` (1121, ffb-server).
//!
//! Java's `Set<JumpModifier>` becomes a `Vec<JumpMod>` (name, value). bb2025 only; the 3.2.0 jump
//! keeps `ffb_mechanics::modifiers::jump_modifier_factory`.
use ffb_model::enums::{Rules, SkillId, SkillUsageType};
use ffb_model::model::Game;
use ffb_model::model::modifier_choice_option::ModifierChoiceOption;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::util_player::UtilPlayer;
use crate::dice_interpreter::DiceInterpreter;
use crate::util::agility_modifier_selection_service::AgilityModifierSelectionService;
use crate::util::optional_roll_modifier_service as orm;

/// One element of Java's `Set<JumpModifier>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpMod {
    pub name: String,
    pub modifier: i32,
}

impl JumpMod {
    fn new(name: impl Into<String>, modifier: i32) -> Self { Self { name: name.into(), modifier } }

    /// `mixed.DivingTackle`'s JumpModifier("Diving Tackle", 2, DIVING_TACKLE).
    pub fn diving_tackle() -> Self { Self::new("Diving Tackle", 2) }
}

pub fn sum(mods: &[JumpMod]) -> i32 { mods.iter().map(|m| m.modifier).sum() }

fn has(game: &Game, player_id: &str, skill: SkillId) -> bool {
    game.player(player_id).is_some_and(|p| p.all_skill_ids().any(|s| s == skill))
}

/// The jumper's skill carrying `property` (Java `getSkillWithProperty`).
fn skill_with_property(game: &Game, player_id: &str, property: &str) -> Option<SkillId> {
    game.player(player_id).and_then(|p| p.all_skill_ids().find(|s| s.properties_for(game.rules).contains(&property)))
}

/// Java `UtilCards.getSkillToCancelProperty(player, property)` (1121 UtilCards, n256).
fn skill_to_cancel_property(game: &Game, player_id: &str, property: &str) -> Option<SkillId> {
    let cancel = format!("cancels{}{}", property[..1].to_uppercase(), &property[1..]);
    game.player(player_id).and_then(|p| p.all_skill_ids().find(|s| s.properties_for(game.rules).contains(&cancel.as_str())))
}

/// `preventsFreeSkillEffect` (:153-156): the free skill is absent, or it is optional and not selected.
fn prevents_free_skill_effect(skill: Option<SkillId>, free_optional: bool, selected: &[SkillId]) -> bool {
    match skill {
        None => true,
        Some(s) => free_optional && !selected.contains(&s),
    }
}

/// `findDeclaredModifiers` (:102-126) for a context with `selected` skills, `free_optional` and
/// the accumulated value / count the caller added before (`context.addModifierValue`: Diving
/// Tackle, extra modifiers).
pub fn find_declared(
    game: &Game,
    player_id: &str,
    from: FieldCoordinate,
    to: FieldCoordinate,
    selected: &[SkillId],
    free_optional: bool,
    prior_value: i32,
    prior_count: i32,
) -> Vec<JumpMod> {
    let mut mods: Vec<JumpMod> = Vec::new();
    let Some(player) = game.player(player_id) else { return mods };
    let other_team = if game.team_home.has_player(player_id) { &game.team_away } else { &game.team_home };
    // :104-108 tackle zones, unless Pogo (ignoreTacklezonesWhenJumping) applies
    if prevents_free_skill_effect(skill_with_property(game, player_id, NamedProperties::IGNORE_TACKLEZONES_WHEN_JUMPING),
        free_optional, selected)
    {
        // numberOfTacklezones (:180-191): max(from, to)
        let from_tz = UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, from, false).len() as i32;
        let to_tz = UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, to, false).len() as i32;
        let n = from_tz.max(to_tz);
        if (1..=8).contains(&n) {
            mods.push(JumpMod::new(if n == 1 { "1 Tacklezone".to_string() } else { format!("{n} Tacklezones") }, n));
        }
    }
    // :110-114 Prehensile Tail, unless the jumper cancels it
    if prevents_free_skill_effect(skill_to_cancel_property(game, player_id, NamedProperties::MAKES_JUMPING_HARDER),
        free_optional, selected)
    {
        let n = UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, from, true).iter()
            .filter(|id| game.player(id.as_str())
                .is_some_and(|p| p.has_skill_property_in(game.rules, NamedProperties::MAKES_JUMPING_HARDER)))
            .count() as i32;
        if (1..=8).contains(&n) {
            mods.push(JumpMod::new(if n == 1 { "1 Prehensile Tail".to_string() } else { format!("{n} Prehensile Tails") }, 1));
        }
    }
    // :116 super.findModifiers: the REGULAR skill modifiers. bb2025 Very Long Legs (optional,
    // `!areFreeModifiersOptional() || isSkillSelected`), Consummate Professional (selected).
    if has(game, player_id, SkillId::VeryLongLegs) && (!free_optional || selected.contains(&SkillId::VeryLongLegs)) {
        mods.push(JumpMod::new("Very Long Legs", -1));
    }
    for m in orm::optional_modifiers(game, player_id, selected) {
        mods.push(JumpMod::new(m.name, m.modifier));
    }
    // :118-125 the sum and count, then DEPENDS_ON_SUM_OF_OTHERS (bb2025 Leap)
    let mut acc = prior_value + sum(&mods);
    let count = prior_count + mods.len() as i32;
    if player.all_skill_ids().any(|s| s == SkillId::Leap)
        && !(free_optional && !selected.contains(&SkillId::Leap))
        && (acc > 1 || (acc > 0 && count > 1))
    {
        mods.push(JumpMod::new("Leap", -1));
        acc -= 1;
    }
    let _ = acc;
    mods
}

/// `DivingTackleModifierService.jumpModifiers` (1121 :27-39): Diving Tackle's modifier when an
/// eligible tackler could still declare it.
pub fn diving_tackle_jump_modifiers(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate) -> Vec<JumpMod> {
    if game.player(player_id).is_some_and(|p|
        p.has_skill_to_cancel_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER))
    {
        return Vec::new();
    }
    let tacklers = UtilPlayer::find_eligible_jump_tacklers(game, from, to);
    let Some(first) = tacklers.first() else { return Vec::new() };
    match game.player(first).and_then(|p|
        p.skill_id_with_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER))
    {
        Some(_) => vec![JumpMod::diving_tackle()],
        None => Vec::new(),
    }
}

/// `findUndeclaredModifiers` (:134-147), the move-square preview: every optional modifier of a
/// skill usable in every turn, and the Diving Tackle an opponent could still declare (accumulated
/// before Leap is evaluated).
pub fn find_undeclared(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate) -> Vec<JumpMod> {
    let rules = game.rules;
    let available: Vec<SkillId> = optional_jump_skills(game, player_id).into_iter()
        .filter(|s| s.usage_type_for(rules).is_usable_every_turn())
        .collect();
    let dt = diving_tackle_jump_modifiers(game, player_id, from, to);
    let mut mods = find_declared(game, player_id, from, to, &available, false, sum(&dt), dt.len() as i32);
    mods.extend(dt);
    mods
}

/// `OptionalRollModifierService.availableSkills(game, player, skills -> new JumpContext(.., skills),
/// Skill::getJumpModifiers)`: the unused skills with an optional jump modifier applying when only
/// that skill is selected in a fresh context. bb2025 Very Long Legs always applies; Leap needs a sum
/// a fresh context does not have; Consummate Professional applies when selected.
fn optional_jump_skills(game: &Game, player_id: &str) -> Vec<SkillId> {
    let Some(player) = game.player(player_id) else { return Vec::new() };
    let acting = game.acting_player.player_id.as_deref() == Some(player_id);
    player.all_skill_ids()
        .filter(|s| !(player.used_skills.contains(s) || (acting && game.acting_player.used_skills.contains(s))))
        .filter(|s| *s == SkillId::VeryLongLegs || orm::optional_modifier(game, *s, &[*s]).is_some())
        .collect()
}

/// The 1121 bb2025 AgilityMechanic `minimumRollJump`: max(2, agility + modifiers).
pub fn minimum_roll_jump(game: &Game, player_id: &str, mods: &[JumpMod]) -> i32 {
    let agility = game.player(player_id).map(|p| p.agility_with_modifiers()).unwrap_or(3);
    (agility + sum(mods)).max(2)
}

fn is_free_skill(game: &Game, skill: SkillId) -> bool {
    skill.usage_type_for(game.rules) == SkillUsageType::Regular
}

/// `isModifierIgnoringSkill`: canChooseToIgnoreJumpModifierAfterRoll (Swift As The Breeze).
pub fn is_modifier_ignoring_skill(game: &Game, skill: SkillId) -> bool {
    skill.properties_for(game.rules).contains(&NamedProperties::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL)
}

/// `isCandidate`: an optional jump modifier, the after-roll ignoring skill, or (free modifiers
/// optional) the skill ignoring tackle zones when jumping.
fn is_candidate(game: &Game, skill: SkillId, free_optional: bool) -> bool {
    let optional_jump = matches!(skill, SkillId::VeryLongLegs | SkillId::Leap)
        || orm::optional_modifier(game, skill, &[skill]).is_some();
    if optional_jump || is_modifier_ignoring_skill(game, skill) {
        return true;
    }
    free_optional && skill.properties_for(game.rules).contains(&NamedProperties::IGNORE_TACKLEZONES_WHEN_JUMPING)
}

/// `minimumRoll(game, actingPlayer, from, to, skills, extraModifiers, freeModifiersOptional)`.
#[allow(clippy::too_many_arguments)]
pub fn minimum_roll(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate,
    skills: &[SkillId], extra: &[JumpMod], free_optional: bool) -> i32
{
    if skills.iter().any(|s| is_modifier_ignoring_skill(game, *s)) {
        return minimum_roll_jump(game, player_id, &[]);
    }
    let mut mods = find_declared(game, player_id, from, to, skills, free_optional, sum(extra), extra.len() as i32);
    mods.extend(extra.iter().cloned());
    minimum_roll_jump(game, player_id, &mods)
}

/// `availableSkills` (:107-127): the unused candidates that lower the needed roll when added.
#[allow(clippy::too_many_arguments)]
fn available_skills(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate,
    selected: &[SkillId], extra: &[JumpMod], free_optional: bool, filter: &dyn Fn(SkillId) -> bool) -> Vec<SkillId>
{
    let mut available = Vec::new();
    let Some(player) = game.player(player_id) else { return available };
    let base = minimum_roll(game, player_id, from, to, selected, extra, free_optional);
    for skill in player.all_skill_ids() {
        let used = player.used_skills.contains(&skill) || game.acting_player.used_skills.contains(&skill);
        if used || !filter(skill) || !is_candidate(game, skill, free_optional) {
            continue;
        }
        let mut candidate = selected.to_vec();
        if !candidate.contains(&skill) {
            candidate.push(skill);
        }
        if minimum_roll(game, player_id, from, to, &candidate, extra, free_optional) < base {
            available.push(skill);
        }
    }
    available
}

#[allow(clippy::too_many_arguments)]
fn evaluator<'a>(game: &'a Game, player_id: &'a str, from: FieldCoordinate, to: FieldCoordinate,
    selected: &'a [SkillId], extra: &'a [JumpMod], free_optional: bool) -> impl Fn(&[SkillId]) -> ModifierChoiceOption + 'a
{
    let base = minimum_roll(game, player_id, from, to, selected, extra, free_optional);
    move |skills: &[SkillId]| {
        let mut combination = selected.to_vec();
        for s in skills {
            if !combination.contains(s) {
                combination.push(*s);
            }
        }
        let minimum = minimum_roll(game, player_id, from, to, &combination, extra, free_optional);
        ModifierChoiceOption::new(game.rules, skills.to_vec(), minimum - base, minimum)
    }
}

/// `findOptions` (:41-48): the non-free skills only.
#[allow(clippy::too_many_arguments)]
pub fn find_options(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate,
    selected: &[SkillId], extra: &[JumpMod], free_optional: bool, roll: i32) -> Vec<ModifierChoiceOption>
{
    let skills = available_skills(game, player_id, from, to, selected, extra, free_optional, &|s| !is_free_skill(game, s));
    let e = evaluator(game, player_id, from, to, selected, extra, free_optional);
    AgilityModifierSelectionService::new(game.rules).find_options(&skills, &e, roll)
}

/// `findCombinations` (:50-56).
#[allow(clippy::too_many_arguments)]
pub fn find_combinations(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate,
    selected: &[SkillId], extra: &[JumpMod], free_optional: bool) -> Vec<ModifierChoiceOption>
{
    let skills = available_skills(game, player_id, from, to, selected, extra, free_optional, &|s| !is_free_skill(game, s));
    let e = evaluator(game, player_id, from, to, selected, extra, free_optional);
    AgilityModifierSelectionService::new(game.rules).find_combinations(&skills, &e)
}

/// `findFreeSkills` (:63-72): the free skills (Leap, Very Long Legs, Pogo), only when every
/// modifier still available could rescue the roll (`canSucceed` :78-88).
#[allow(clippy::too_many_arguments)]
pub fn find_free_skills(game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate,
    selected: &[SkillId], extra: &[JumpMod], free_optional: bool, roll: i32) -> Vec<SkillId>
{
    let free = available_skills(game, player_id, from, to, selected, extra, free_optional, &|s| is_free_skill(game, s));
    if free.is_empty() || roll <= 0 {
        return Vec::new();
    }
    let mut all = selected.to_vec();
    for s in available_skills(game, player_id, from, to, selected, extra, free_optional,
        &|s| !is_modifier_ignoring_skill(game, s))
    {
        if !all.contains(&s) {
            all.push(s);
        }
    }
    if !DiceInterpreter::is_skill_roll_successful(roll, minimum_roll(game, player_id, from, to, &all, extra, free_optional)) {
        return Vec::new();
    }
    free
}

/// Whether this module applies: bb2025 from the switch on.
pub fn rework_on(game: &Game) -> bool {
    game.rules == Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerState, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn add(game: &mut Game, home: bool, id: &str, skills: &[SkillId], at: FieldCoordinate) {
        let mut p = Player::default();
        p.id = id.into();
        p.agility = 3;
        for s in skills {
            p.starting_skills.push(SkillWithValue::new(*s));
        }
        if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
        game.field_model.set_player_coordinate(id, at);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
    }

    /// 1121 bb2025 JumpModifierFactory.findUndeclaredModifiers :134-147 (n255/n256/n263): the
    /// move-square preview adds the Diving Tackle a tackler next to the square left could declare,
    /// accumulated before Leap is evaluated, and the every-turn optional modifiers only.
    #[test]
    fn the_preview_counts_an_undeclared_diving_tackle_and_every_turn_skills_only() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        add(&mut game, true, "p1", &[SkillId::Leap, SkillId::ConsummateProfessional], FieldCoordinate::new(3, 3));
        add(&mut game, false, "dt", &[SkillId::DivingTackle], FieldCoordinate::new(2, 3));
        game.acting_player.player_id = Some("p1".into());
        let (from, to) = (FieldCoordinate::new(3, 3), FieldCoordinate::new(5, 3));
        let mods = find_undeclared(&game, "p1", from, to);
        let names: Vec<&str> = mods.iter().map(|m| m.name.as_str()).collect();
        // 1 tackle zone + Diving Tackle 2 = 3 > 1: Leap applies; Consummate Professional (once
        // per game) is not previewed
        assert_eq!(names, vec!["1 Tacklezone", "Leap", "Diving Tackle"]);
        assert_eq!(minimum_roll_jump(&game, "p1", &mods), 5);
        // without the tackler: one tackle zone alone does not trigger Leap
        game.team_away.players[0].starting_skills.clear();
        let mods = find_undeclared(&game, "p1", from, to);
        assert_eq!(mods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["1 Tacklezone"]);
    }
}
