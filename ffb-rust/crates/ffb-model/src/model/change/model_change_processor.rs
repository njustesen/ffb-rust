//! 1:1 translation of com.fumbbl.ffb.model.change.ModelChangeProcessor (`apply`), plus the
//! client-side model mutators it calls, ported here in their JAVA form (BACKLOG §O).
//!
//! The engine's own `FieldModel`/`ActingPlayer` methods carry server-side behaviour (the bb2025
//! `ChompRemovalObserver`, Rust-only bridge flags) that a replaying client does not have, so the
//! processor does NOT call them: each `java_*` helper below is the Java method it names, applied to
//! the fields the Java-JSON writers (`to_json_value`) read. A client-side Java `Game` has no
//! model-change observers, so `notifyObservers` is a no-op throughout.

use super::model_change::ModelChange;
use super::model_change_data_type::ModelChangeValue;
use crate::enums::{ModelChangeId, PlayerState, SkillId, TurnMode};
use crate::model::game::Game;
use crate::model::game_result::{PlayerResult, TeamResult};
use crate::model::inducement_set::InducementSet;
use crate::model::player::Player;
use crate::model::turn_data::TurnData;
use crate::types::FieldCoordinate;

/// A model change whose value has been decoded (`ModelChange.initFrom` decodes the value with
/// the change id's data type; see `ModelChangeDataType::from_json_value`).
#[derive(Debug, Clone)]
pub struct DecodedModelChange {
    pub change_id: ModelChangeId,
    pub key: Option<String>,
    pub value: ModelChangeValue,
}

impl DecodedModelChange {
    /// Java: `ModelChange.initFrom` -- the value decoded by `getDataType().fromJsonValue` with the
    /// game as the factory source.
    pub fn decode(game: &Game, change: &ModelChange) -> Result<Self, String> {
        let value = change
            .change_id
            .data_type()
            .from_json_value(game.rules, &game.options, &change.value)
            .map_err(|e| format!("{}: {e}", change.change_id.get_name()))?;
        Ok(Self { change_id: change.change_id, key: change.key.clone(), value })
    }
}

/// Java: `ModelChangeProcessor`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ModelChangeProcessor;

fn unbox_bool(change: &DecodedModelChange) -> Result<bool, String> {
    match &change.value {
        ModelChangeValue::Boolean(b) => Ok(*b),
        ModelChangeValue::Null => Err(format!("{}: null Boolean unboxed (NPE)", change.change_id.get_name())),
        other => Err(format!("{}: {other:?} is not a Boolean (ClassCastException)", change.change_id.get_name())),
    }
}

fn unbox_int(change: &DecodedModelChange) -> Result<i32, String> {
    match &change.value {
        ModelChangeValue::Integer(i) => Ok(*i),
        ModelChangeValue::Null => Err(format!("{}: null Integer unboxed (NPE)", change.change_id.get_name())),
        other => Err(format!("{}: {other:?} is not an Integer (ClassCastException)", change.change_id.get_name())),
    }
}

fn cast_err(change: &DecodedModelChange) -> String {
    format!("{}: unexpected value {:?} (ClassCastException)", change.change_id.get_name(), change.value)
}

fn opt_string(change: &DecodedModelChange) -> Result<Option<String>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::String(s) => Ok(Some(s.clone())),
        _ => Err(cast_err(change)),
    }
}

fn opt_coordinate(change: &DecodedModelChange) -> Result<Option<FieldCoordinate>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::FieldCoordinate(c) => Ok(Some(*c)),
        _ => Err(cast_err(change)),
    }
}

fn opt_player_state(change: &DecodedModelChange) -> Result<Option<PlayerState>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::PlayerState(s) => Ok(Some(*s)),
        _ => Err(cast_err(change)),
    }
}

fn opt_skill(change: &DecodedModelChange) -> Result<Option<SkillId>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::Skill(s) => Ok(Some(*s)),
        _ => Err(cast_err(change)),
    }
}

fn opt_player_action(change: &DecodedModelChange) -> Result<Option<crate::enums::PlayerAction>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::PlayerAction(a) => Ok(Some(*a)),
        _ => Err(cast_err(change)),
    }
}

fn opt_date(change: &DecodedModelChange) -> Result<Option<String>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::Date(d) => Ok(Some(d.clone())),
        _ => Err(cast_err(change)),
    }
}

fn opt_turn_mode(change: &DecodedModelChange) -> Result<Option<TurnMode>, String> {
    match &change.value {
        ModelChangeValue::Null => Ok(None),
        ModelChangeValue::TurnMode(m) => Ok(Some(*m)),
        _ => Err(cast_err(change)),
    }
}

/// Java: `Game.getPlayerById(id)` -- home team first, then away; null id -> null.
fn player_side(game: &Game, id: Option<&str>) -> Option<bool> {
    let id = id?;
    if game.team_home.has_player(id) {
        Some(true)
    } else if game.team_away.has_player(id) {
        Some(false)
    } else {
        None
    }
}

/// The Java `Player` object `getPlayerById(id)` returns, as far as the mutators reach it: for a
/// `ZappedPlayer` every mutator the processor calls (temporary maps / enhancements, markUsed,
/// markUnused) delegates to `originalPlayer`, which the Rust game keeps in `zapped_players`.
fn player_mut<'a>(game: &'a mut Game, id: &str) -> Option<&'a mut Player> {
    let side = player_side(game, Some(id))?;
    if let Some(z) = game.zapped_players.iter_mut().find(|z| z.original_player.id == id) {
        return Some(&mut z.original_player);
    }
    match side {
        true => game.team_home.player_mut(id),
        false => game.team_away.player_mut(id),
    }
}

/// `getPlayerById(key)` where Java goes on to dereference the player (NPE when absent).
fn require_player<'a>(game: &'a mut Game, change: &DecodedModelChange) -> Result<&'a mut Player, String> {
    let name = change.change_id.get_name();
    let key = change.key.clone();
    let id = key.as_deref().ok_or_else(|| format!("{name}: null player key (NPE)"))?;
    player_mut(game, id).ok_or_else(|| format!("{name}: no player {id} (NPE)"))
}

/// Java: `GameResult.getPlayerResult(game.getPlayerById(key))` -- the home result when the home
/// team holds the player, else the away team's; a player neither holds yields null (NPE on use).
fn player_result_mut<'a>(game: &'a mut Game, change: &DecodedModelChange) -> Result<&'a mut PlayerResult, String> {
    let name = change.change_id.get_name();
    let id = change.key.clone().ok_or_else(|| format!("{name}: null player key (NPE)"))?;
    let side = player_side(game, Some(&id)).ok_or_else(|| format!("{name}: no player {id} (NPE)"))?;
    Ok(game.game_result.team_result_mut(side).player_result_mut(&id))
}

/// Java: `ModelChange.HOME.equals(change.getKey())`.
fn is_home_data(change: &DecodedModelChange) -> bool {
    change.key.as_deref() == Some(ModelChange::HOME)
}

fn turn_data_mut<'a>(game: &'a mut Game, change: &DecodedModelChange) -> &'a mut TurnData {
    if is_home_data(change) { &mut game.turn_data_home } else { &mut game.turn_data_away }
}

fn team_result_mut<'a>(game: &'a mut Game, change: &DecodedModelChange) -> &'a mut TeamResult {
    game.game_result.team_result_mut(is_home_data(change))
}

fn inducement_set_mut<'a>(game: &'a mut Game, change: &DecodedModelChange) -> &'a mut InducementSet {
    &mut turn_data_mut(game, change).inducement_set
}

// ── ActingPlayer (Java setters) ─────────────────────────────────────────────

/// Java: `ActingPlayer.setPlayerId`. The strength reset (`setStrength(getStrengthWithModifiers())`)
/// is not part of `toJsonValue`, and the next change in every corpus sync sets it anyway.
fn java_set_acting_player_id(game: &mut Game, player_id: Option<String>) {
    let ap = &mut game.acting_player;
    if ap.player_id == player_id {
        return;
    }
    ap.old_player_state = None;
    ap.player_id = player_id;
    ap.used_skills.clear();
    ap.current_move = 0;
    ap.goes_for_it = false;
    ap.dodging = false;
    ap.has_blocked = false;
    ap.has_fouled = false;
    ap.has_passed = false;
    ap.has_moved = false;
    ap.has_fed = false;
    ap.jumping = false;
    ap.player_action = None;
    ap.standing_up = false;
    ap.suffering_blood_lust = false;
    ap.suffering_animosity = false;
    ap.fumblerooskie_pending = false;
    ap.jumps_without_modifiers = false;
    ap.held_in_place = false;
    ap.must_complete_action = false;
    ap.fell_from_rush = false;
    ap.has_triggered_effect = false;
    ap.forgone = false;
    // Rust-only per-activation fields, reset like the engine's set_player does.
    ap.took_square = false;
    ap.blood_lust_discards_move_stack = false;
    ap.move_stack_at_selection = false;
    ap.move_after_foul = false;
    let strength = match game.acting_player.player_id.clone() {
        // ZappedPlayer: getStatWithModifiers(ST, position strength) over the original's modifiers.
        Some(id) => match game.zapped_players.iter().find(|z| z.original_player.id == id) {
            Some(z) if player_side(game, Some(&id)).is_some() => {
                let mut frog = z.original_player.clone();
                frog.strength = z.position.get_strength();
                frog.strength_with_modifiers()
            }
            _ => player_mut(game, &id).map_or(0, |p| p.strength_with_modifiers()),
        },
        None => 0,
    };
    game.acting_player.strength = strength;
    game.acting_player.skills_granted_by.clear();
}

/// `skill.getSkillUsageType().isTrackOutsideActivation()` for the game's ruleset class of the
/// skill (Java-exact table; a skill the ruleset has no class for cannot be a Java `Skill` here).
fn java_tracks_outside_activation(game: &Game, skill: SkillId) -> Result<bool, String> {
    crate::factory::skill_factory::SkillFactory::usage_type_in(game.rules, skill)
        .map(|u| u.track_outside_activation())
        .ok_or_else(|| format!("{skill:?} is not a {:?} skill", game.rules))
}

/// Java: `ActingPlayer.markSkillUsed(Skill)`.
fn java_acting_player_mark_skill_used(game: &mut Game, skill: Option<SkillId>) -> Result<(), String> {
    let Some(skill) = skill else { return Ok(()) };
    if game.acting_player.used_skills.contains(&skill) {
        return Ok(());
    }
    game.acting_player.used_skills.insert(skill);
    if java_tracks_outside_activation(game, skill)? {
        let id = game.acting_player.player_id.clone();
        let player = id
            .as_deref()
            .and_then(|id| player_mut(game, id))
            .ok_or_else(|| format!("actingPlayerMarkSkillUsed({skill:?}): getPlayer() is null (NPE)"))?;
        if !player.used_skills.contains(&skill) {
            player.used_skills.insert(skill);
        }
    }
    Ok(())
}

/// Java: `ActingPlayer.markSkillUnused(Skill)` (`isSkillUsed` = own set or the player's).
fn java_acting_player_mark_skill_unused(game: &mut Game, skill: Option<SkillId>) -> Result<(), String> {
    let Some(skill) = skill else { return Ok(()) };
    let id = game.acting_player.player_id.clone();
    if !game.acting_player.used_skills.contains(&skill) {
        // isSkillUsed: `fUsedSkills.contains(skill) || getPlayer().isUsed(skill)`.
        let player = id
            .as_deref()
            .and_then(|id| player_mut(game, id))
            .ok_or_else(|| format!("actingPlayerMarkSkillUnused({skill:?}): getPlayer() is null (NPE)"))?;
        if !player.used_skills.contains(&skill) {
            return Ok(());
        }
    }
    game.acting_player.used_skills.remove(&skill);
    if java_tracks_outside_activation(game, skill)? {
        let player = id
            .as_deref()
            .and_then(|id| player_mut(game, id))
            .ok_or_else(|| format!("actingPlayerMarkSkillUnused({skill:?}): getPlayer() is null (NPE)"))?;
        player.used_skills.remove(&skill);
    }
    Ok(())
}

// ── FieldModel (Java methods) ───────────────────────────────────────────────

/// Java: `FieldModel.setPlayerCoordinate(player, coordinate)` (no-op for a null player/coordinate).
fn java_set_player_coordinate(game: &mut Game, player_id: Option<&str>, coordinate: Option<FieldCoordinate>) {
    let (Some(_), Some(coordinate)) = (player_side(game, player_id), coordinate) else { return };
    let id = player_id.unwrap_or_default();
    let fm = &mut game.field_model;
    if fm.player_coordinates.get(id) != Some(&coordinate) {
        fm.player_coordinates.insert(id.to_string(), coordinate);
        fm.arrival_counter += 1;
        fm.coordinate_arrival.insert(id.to_string(), fm.arrival_counter);
    }
}

/// Java: `FieldModel.setPlayerState(player, state, false)`: stored when there is no state yet,
/// or the new state is non-null with a different id.
fn java_set_player_state(game: &mut Game, player_id: Option<&str>, state: Option<PlayerState>) {
    if player_side(game, player_id).is_none() {
        return;
    }
    let id = player_id.unwrap_or_default();
    let fm = &mut game.field_model;
    let old = fm.player_states.get(id).copied();
    match (old, state) {
        (None, None) => {}
        (None, Some(s)) => {
            fm.player_states.insert(id.to_string(), s);
        }
        (Some(o), Some(s)) if o.0 != s.0 => {
            fm.player_states.insert(id.to_string(), s);
        }
        _ => {}
    }
}

/// Java: `FieldModel.getPlayerState(player)` -- absent reads as UNKNOWN (0).
fn java_get_player_state(game: &Game, player_id: &str) -> PlayerState {
    game.field_model.player_states.get(player_id).copied().unwrap_or(PlayerState(0))
}

/// Java: `FieldModel.remove(Player)` -- the coordinate goes, the state stays.
fn java_remove_player(game: &mut Game, player_id: Option<&str>) {
    if player_side(game, player_id).is_none() {
        return;
    }
    let id = player_id.unwrap_or_default();
    game.field_model.player_coordinates.remove(id);
    game.field_model.coordinate_arrival.remove(id);
}

/// Java: `FieldModel.addChomp(chomper, chompee)`.
fn java_add_chomp(game: &mut Game, chomper: Option<&str>, chompee: Option<&str>) -> Result<(), String> {
    let (Some(_), Some(_)) = (player_side(game, chomper), player_side(game, chompee)) else {
        return Err("fieldModelAddChomp: null chomper/chompee (NPE)".into());
    };
    let (chomper, chompee) = (chomper.unwrap_or_default(), chompee.unwrap_or_default());
    let chompees = game.field_model.chomped.entry(chomper.to_string()).or_default();
    if !chompees.iter().any(|c| c == chompee) {
        chompees.push(chompee.to_string());
        let state = java_get_player_state(game, chompee).change_chomped(true);
        java_set_player_state(game, Some(chompee), Some(state));
    }
    Ok(())
}

/// Java: `FieldModel.removeChomp(chomper, chompee)`.
fn java_remove_chomp(game: &mut Game, chomper: Option<&str>, chompee: Option<&str>) -> Result<(), String> {
    let (Some(_), Some(_)) = (player_side(game, chomper), player_side(game, chompee)) else {
        return Err("fieldModelRemoveChomp: null chomper/chompee (NPE)".into());
    };
    let (chomper, chompee) = (chomper.unwrap_or_default(), chompee.unwrap_or_default());
    let removed = match game.field_model.chomped.get_mut(chomper) {
        Some(list) => match list.iter().position(|c| c == chompee) {
            Some(pos) => {
                list.remove(pos);
                true
            }
            None => false,
        },
        None => false,
    };
    if removed && !game.field_model.chomped.values().any(|l| l.iter().any(|c| c == chompee)) {
        let state = java_get_player_state(game, chompee).change_chomped(false);
        java_set_player_state(game, Some(chompee), Some(state));
    }
    Ok(())
}

/// Java: `Player.removeEnhancements(String)` = remove the source from the temporary modifier,
/// property and skill maps (the engine caches follow).
fn java_remove_enhancements(player: &mut Player, source: &str) {
    player.remove_enhancements(source);
}

/// Java `TemporaryEnhancements`, by name: stat modifiers as `TemporaryStatModifier.getName()`
/// (`<STAT>-<class>`), properties as names, skills as (skill, value).
#[derive(Debug, Default, Clone)]
struct JavaEnhancements {
    modifiers: Vec<&'static str>,
    properties: Vec<&'static str>,
    skills: Vec<(SkillId, Option<String>)>,
}

const AV_INCREMENTER: &str = "AV-com.fumbbl.ffb.modifiers.TemporaryStatIncrementer";
const MA_DECREMENTER: &str = "MA-com.fumbbl.ffb.modifiers.TemporaryStatDecrementer";

/// Java `Prayer.enhancements(StatsMechanic)` of the bb2020 / bb2025 `Prayer` enum constant
/// `enum_name` (both enums override it for the same six prayers; every other prayer inherits
/// `EnhancementProvider`'s empty `TemporaryEnhancements`).
fn java_prayer_enhancements(enum_name: &str) -> JavaEnhancements {
    let skills = |id: SkillId, value: Option<&str>| JavaEnhancements {
        skills: vec![(id, value.map(str::to_string))],
        ..Default::default()
    };
    match enum_name {
        "STILETTO" => skills(SkillId::Stab, None),
        "IRON_MAN" => JavaEnhancements { modifiers: vec![AV_INCREMENTER], ..Default::default() },
        "KNUCKLE_DUSTERS" => skills(SkillId::MightyBlow, None),
        "BAD_HABITS" => skills(SkillId::Loner, Some("2")),
        "GREASY_CLEATS" => JavaEnhancements { modifiers: vec![MA_DECREMENTER], ..Default::default() },
        // BLESSING_OF_NUFFLE: the bb2025 rename (§U1.5 PRAYER_BLESSING_OF_NUFFLE), same enhancements.
        "BLESSED_STATUE_OF_NUFFLE" | "BLESSING_OF_NUFFLE" => skills(SkillId::Pro, None),
        _ => JavaEnhancements::default(),
    }
}

const ST_INCREMENTER: &str = "ST-com.fumbbl.ffb.modifiers.TemporaryStatIncrementer";
const ST_DECREMENTER: &str = "ST-com.fumbbl.ffb.modifiers.TemporaryStatDecrementer";

/// Java `Card.activationEnhancement(mechanic)` / `deactivationEnhancement(mechanic)` of the bb2016
/// `Cards` (the only ruleset with cards): the overrides in `inducement/bb2016/Cards.java`; every
/// other card inherits the empty `TemporaryEnhancements`. Properties by `NamedProperty.getName()`.
fn java_card_enhancements(card_name: &str, activation: bool) -> JavaEnhancements {
    let skills = |ids: &[SkillId]| ids.iter().map(|id| (*id, None)).collect::<Vec<_>>();
    if !activation {
        return match card_name {
            "Gikta's Strength of da Bear" => JavaEnhancements { modifiers: vec![ST_DECREMENTER], ..Default::default() },
            _ => JavaEnhancements::default(),
        };
    }
    let mut e = JavaEnhancements::default();
    match card_name {
        "Beguiling Bracers" => e.skills = skills(&[SkillId::BoneHead, SkillId::HypnoticGaze, SkillId::SideStep]),
        "Belt of Invulnerability" => e.properties = vec!["Prevent Armour Modifications"],
        "Fawndough's Headband" => e.skills = skills(&[SkillId::Pass, SkillId::Accurate]),
        "Force Shield" => e.skills = skills(&[SkillId::Fend, SkillId::SureHands]),
        "Gikta's Strength of da Bear" => e.modifiers = vec![ST_INCREMENTER],
        "Gloves of Holding" => {
            e.skills = skills(&[SkillId::Catch, SkillId::SureHands]);
            e.properties = vec!["Prevent Regular Hand Over Action", "Prevent Regular Pass Action"];
        }
        "Inertia Damper" => e.properties = vec!["Weaken Opposing Blitzer"],
        "Lucky Charm" => e.properties = vec!["Ignore First Armour Break"],
        "Magic Gloves of Jark Longarm" => e.skills = skills(&[SkillId::PassBlock]),
        "Good Old Magic Codpiece" => e.properties = vec!["Prevent Damaging Injury Modifications", "Prevent Being Fouled"],
        "Rabbit's Foot" => e.skills = skills(&[SkillId::Pro]),
        "Wand of Smashing" => {
            e.skills = skills(&[SkillId::MightyBlow]);
            e.modifiers = vec![ST_INCREMENTER];
        }
        "Distract" => e.skills = skills(&[SkillId::DisturbingPresence]),
        "Gromskull's Exploding Runes" => e.skills = skills(&[SkillId::NoHands, SkillId::Bombardier, SkillId::SecretWeapon]),
        "Kicking Boots" => {
            e.skills = skills(&[SkillId::Kick, SkillId::DirtyPlayer]);
            e.modifiers = vec![MA_DECREMENTER];
        }
        "Stolen Playbook" => e.skills = skills(&[SkillId::PassBlock, SkillId::Shadowing]),
        _ => {}
    }
    e
}

/// Java `FieldModel.addCard(player, card)`: into the player's card set, then
/// `player.addActivationEnhancements(card, ..)`. A null player or card is a no-op.
pub fn java_add_card(game: &mut Game, player_id: Option<&str>, card: Option<&crate::inducement::card::Card>) -> Result<(), String> {
    let (Some(id), Some(card)) = (player_id, card) else { return Ok(()) };
    if player_side(game, Some(id)).is_none() {
        return Ok(());
    }
    let cards = game.field_model.player_cards.entry(id.to_string()).or_default();
    if !cards.iter().any(|c| c.name == card.name) {
        cards.push(card.clone());
    }
    let rules = game.rules;
    let player = player_mut(game, id).ok_or("addCard: player vanished")?;
    java_add_enhancement(player, rules, &card.name, &java_card_enhancements(&card.name, true))
}

/// Java `FieldModel.keepDeactivatedCard(player, card)` (:350-358): when the player holds cards,
/// `player.addDeactivationEnhancements(card, ..)` = `addEnhancement(card.getName(),
/// card.deactivationEnhancement(..))`, a no-op while the card's own name is still an active
/// enhancement source (Gikta's activation +1 ST stays; its -1 ST never lands in Java).
pub fn java_keep_deactivated_card(game: &mut Game, player_id: Option<&str>, card: Option<&crate::inducement::card::Card>) -> Result<(), String> {
    let (Some(id), Some(card)) = (player_id, card) else { return Ok(()) };
    if !game.field_model.player_cards.contains_key(id) {
        return Ok(());
    }
    let rules = game.rules;
    let Some(player) = player_mut(game, id) else { return Ok(()) };
    java_add_enhancement(player, rules, &card.name, &java_card_enhancements(&card.name, false))
}

/// Java `FieldModel.removeCard(player, card)` (:360-373): out of the player's card set, and only
/// when it was there `player.removeEnhancements(card)` (the card name as the source).
pub fn java_remove_card(game: &mut Game, player_id: Option<&str>, card_name: &str) {
    let Some(id) = player_id else { return };
    if game.field_model.remove_card(id, card_name).is_some() {
        if let Some(player) = player_mut(game, id) {
            java_remove_enhancements(player, card_name);
        }
    }
}

/// Java `FieldModel.removeCardEffect(player, effect)` (:471-485): out of the player's effect set,
/// and only when it was there `player.removeTemporarySkills(effect.getName())`.
pub fn java_remove_card_effect(game: &mut Game, player_id: &str, effect: crate::enums::CardEffect) -> bool {
    let removed = game.field_model.remove_card_effect(player_id, effect);
    if removed {
        if let Some(player) = player_mut(game, player_id) {
            player.remove_prayer_skills(effect.name());
        }
    }
    removed
}

/// Java `FieldModel.addCardEffect(player, effect)`: into the player's effect set, then
/// `player.addTemporarySkills(effect.getName(), <the effect's skills>)` (the source key is
/// created even for an effect without skills).
pub fn java_add_card_effect(game: &mut Game, player_id: Option<&str>, effect: Option<crate::enums::CardEffect>) -> Result<(), String> {
    let (Some(id), Some(effect)) = (player_id, effect) else { return Ok(()) };
    if player_side(game, Some(id)).is_none() {
        return Ok(());
    }
    game.field_model.card_effects.entry(id.to_string()).or_default().insert(effect);
    let rules = game.rules;
    for skill in effect.skills() {
        crate::factory::skill_factory::SkillFactory::name_in(rules, *skill)
            .ok_or_else(|| format!("addCardEffect {}: {skill:?} is not a {rules:?} skill", effect.name()))?;
    }
    let player = player_mut(game, id).ok_or("addCardEffect: player vanished")?;
    player.add_temporary_skills_source(effect.name());
    for skill in effect.skills() {
        player.add_prayer_skill(effect.name(), *skill, None);
    }
    Ok(())
}

/// Java `Player.getEnhancementSources().contains(name)` (= `hasActiveEnhancement`): the key sets
/// of the three temporary maps, empty-set sources included.
fn java_has_active_enhancement(player: &Player, name: &str) -> bool {
    player.temporary_modifiers_map.iter().any(|(s, _)| s == name)
        || player.temporary_skills_map.iter().any(|(s, _)| s == name)
        || player.temporary_properties_map.iter().any(|(s, _)| s == name)
}

/// Java `Game.addHatred(player, keyword)`: `PlayerResult.addGainedHatred(keyword)`, then
/// `FieldModel.addHatred` -- the ruleset's skill with canBeGainedByGettingEven (only bb2025
/// Hatred) as an enhancement named "Getting Even <keyword>". Shared by the engine's
/// StepGettingEven and the `fieldModelAddHatred` model change.
pub fn add_hatred(game: &mut Game, player_id: &str, keyword: crate::model::keyword::Keyword) -> Result<(), String> {
    let side = player_side(game, Some(player_id)).ok_or_else(|| format!("addHatred: no player {player_id} (NPE)"))?;
    game.game_result.team_result_mut(side).player_result_mut(player_id).gained_hatred.push(keyword);
    if game.rules != crate::enums::Rules::Bb2025 {
        return Err(format!("addHatred: no canBeGainedByGettingEven skill in {:?} (NPE)", game.rules));
    }
    let enhancements = JavaEnhancements {
        skills: vec![(SkillId::Hatred, Some(keyword.get_name().to_string()))],
        ..Default::default()
    };
    let rules = game.rules;
    let source = format!("Getting Even {}", keyword.get_name());
    let player = player_mut(game, player_id).ok_or_else(|| format!("addHatred: no player {player_id} (NPE)"))?;
    java_add_enhancement(player, rules, &source, &enhancements)
}

/// Java `Player.addEnhancement(name, enhancements, factory)`: a no-op while `name` is active,
/// else `addTemporaryModifiers` / `addTemporaryProperties` / `addTemporarySkills` -- each creates
/// the source key (even for an EMPTY set) and adds the elements (no equals on the elements: every
/// add is a new element). The engine caches follow (`temporary_stat_mods` with the edition limit,
/// `temporary_properties`, `temporary_skills`).
fn java_add_enhancement(player: &mut Player, rules: crate::enums::Rules, name: &str, e: &JavaEnhancements) -> Result<(), String> {
    use crate::factory::skill_factory::SkillFactory;
    use crate::model::skill_def::SkillWithValue;
    if java_has_active_enhancement(player, name) {
        return Ok(());
    }
    for (id, _) in &e.skills {
        // factory.forClass(cls): a skill the ruleset has no class for is null (NPE on write).
        SkillFactory::name_in(rules, *id).ok_or_else(|| format!("addEnhancement {name}: {id:?} is not a {rules:?} skill"))?;
    }
    // the Player's add methods write the client maps and the engine caches together
    player.begin_enhancement(name);
    for m in &e.modifiers {
        let (stat, delta) = Player::temporary_stat_modifier_for_name(m)?;
        player.add_temporary_stat_mod_limited(name, stat, delta, crate::model::player::stat_limit(rules, stat));
    }
    player.add_temporary_properties(name, &e.properties);
    for (id, value) in &e.skills {
        player.add_prayer_skill(name, *id, value.clone());
    }
    Ok(())
}

/// Java `skill.getEnhancements()` of the `rules` class of `skill` (`setEnhancements` in the
/// class's `postConstruct`; null when the class sets none -> `addEnhancement` NPEs = `Err`).
/// Property-only enhancements (bb2025 Incorporeal, Baleful Hex) are `Err` until the
/// skill-property names are ported.
fn java_skill_enhancements(rules: crate::enums::Rules, skill: SkillId) -> Result<JavaEnhancements, String> {
    use crate::enums::Rules;
    let one = |id: SkillId, value: Option<&str>| {
        Ok(JavaEnhancements { skills: vec![(id, value.map(str::to_string))], ..Default::default() })
    };
    match (skill, rules) {
        (SkillId::FrenziedRush, Rules::Bb2020 | Rules::Bb2025) => one(SkillId::Frenzy, None),
        (SkillId::ExcuseMeAreYouAZoat, Rules::Bb2020) => one(SkillId::HypnoticGaze, None),
        (SkillId::TwoForOne, Rules::Bb2020) => one(SkillId::Loner, Some("2")),
        (SkillId::SlashingNails, Rules::Bb2025) => one(SkillId::Claw, None),
        (SkillId::ShotToNothing, Rules::Bb2020 | Rules::Bb2025) => one(SkillId::HailMaryPass, None),
        (SkillId::Incorporeal | SkillId::BalefulHex, _) => {
            Err(format!("{skill:?}.getEnhancements(): skill-property enhancements not ported yet"))
        }
        _ => Err(format!("{skill:?}.getEnhancements() is null in {rules:?} (NPE)")),
    }
}

/// Java `Constant.getGrantAbleSkills(skillFactory)` filtered by `swv.getSkill().equals(skill)`:
/// the `GRANT_ABLE_SKILLS` entries whose name the ruleset's factory knows; the matching entry's
/// `SkillWithValue`. A null skill (unknown name) matches nothing.
fn java_grant_able_skill(rules: crate::enums::Rules, skill: Option<SkillId>) -> Option<crate::model::skill_def::SkillWithValue> {
    use crate::factory::skill_factory::SkillFactory;
    const GRANT_ABLE_SKILLS: [(&str, Option<&str>); 4] =
        [("Break Tackle", None), ("Dauntless", None), ("Mighty Blow", Some("1")), ("Sure Feet", None)];
    let skill = skill?;
    GRANT_ABLE_SKILLS.iter().find_map(|(name, value)| {
        let id = SkillFactory::for_name_in(rules, name)?;
        (id == skill).then(|| crate::model::skill_def::SkillWithValue { skill_id: id, value: value.map(str::to_string) })
    })
}

/// Java `FieldModel.addWisdomSkill(playerId, skillWithValue)`: `getPlayerById(playerId)` (null ->
/// NPE), the ruleset's "Wisdom of the White Dwarf" skill (null in BB2016 -> NPE), then
/// `player.addTemporarySkills(wisdomSkill.enhancementSourceName(), singleton(swv))` -- the source
/// key is created when absent and the element appended (`SkillWithValue` has identity equality).
/// `enhancementSourceName()` = `getName()`, overridden by the BB2025 class.
fn java_add_wisdom_skill(game: &mut Game, change: &DecodedModelChange, swv: crate::model::skill_def::SkillWithValue) -> Result<(), String> {
    use crate::enums::Rules;
    let rules = game.rules;
    let source = match rules {
        Rules::Bb2020 => "Wisdom of the White Dwarf",
        Rules::Bb2025 => "Granted by Wisdom of the White Dwarf",
        other => return Err(format!("fieldModelAddWisdom: no Wisdom of the White Dwarf in {other:?} (NPE)")),
    };
    let player = require_player(game, change)?;
    // addTemporarySkills: the client map and the engine cache together
    player.add_prayer_skill(source, swv.skill_id, swv.value);
    Ok(())
}

/// Java `game.getEnhancementRegistry().forName(name)`: the game's prayers (`allPrayerRolls`, by
/// `getName()`) and kick-off results (by `getName()`) -> their `enhancements(mechanic)`. Only the
/// names the corpus uses are ported: prayer names, and bb2025 "Dodgy Snack" (AV-1, MA-1); any other
/// name is `Err` (kick-off results map to EMPTY enhancements in Java, which still add the sources).
fn java_registry_enhancements(game: &Game, name: &str) -> Result<JavaEnhancements, String> {
    use crate::enums::Rules;
    if game.rules == Rules::Bb2025 && name == "Dodgy Snack" {
        return Ok(JavaEnhancements {
            modifiers: vec!["AV-com.fumbbl.ffb.modifiers.TemporaryStatDecrementer", MA_DECREMENTER],
            ..Default::default()
        });
    }
    if matches!(game.rules, Rules::Bb2020 | Rules::Bb2025) {
        if let Some(enum_name) = crate::factory::prayer_factory::for_name_in(game.rules, &game.options, name)? {
            if java_prayer_value_of(game.rules, enum_name)? == name {
                return Ok(java_prayer_enhancements(enum_name));
            }
        }
    }
    Err(format!("EnhancementRegistry.forName({name:?}) not ported yet"))
}

/// The game's `PrayerFactory.valueOf(name)` (the ruleset's `Prayer` enum constant) -> its
/// `getName()`. BB2016 games have no prayer enum (`Err`); an unknown constant is dropped by the
/// harness's `dropUnknownValues` before decode.
fn java_prayer_value_of(rules: crate::enums::Rules, enum_name: &str) -> Result<&'static str, String> {
    use crate::enums::Rules;
    match rules {
        Rules::Bb2020 => crate::inducement::bb2020::prayer::Prayer::for_enum_name(enum_name).map(|p| p.get_name()),
        Rules::Bb2025 => crate::inducement::bb2025::prayer::Prayer::for_enum_name(enum_name).map(|p| p.get_name()),
        _ => None,
    }
    .ok_or_else(|| format!("PrayerFactory.valueOf({enum_name:?}) throws in {rules:?}"))
}

// ── Game (Java setters with side effects) ───────────────────────────────────

/// Java: `Game.setLastTurnMode`.
fn java_set_last_turn_mode(game: &mut Game, mode: Option<TurnMode>) {
    game.last_turn_mode = mode;
}

/// Java: `Game.setTurnMode`: a change moves the old (non-null) mode into `lastTurnMode`.
fn java_set_turn_mode(game: &mut Game, mode: Option<TurnMode>) {
    let old = if game.turn_mode_null { None } else { Some(game.turn_mode) };
    if mode == old {
        return;
    }
    match mode {
        Some(m) => {
            game.turn_mode = m;
            game.turn_mode_null = false;
        }
        None => game.turn_mode_null = true,
    }
    if let Some(old) = old {
        java_set_last_turn_mode(game, Some(old));
    }
}

impl ModelChangeProcessor {
    pub fn new() -> Self {
        Self
    }

    /// Java: `ModelChangeProcessor.apply(game, change)`. `Ok(false)` where Java returns false (an
    /// id the switch does not handle: `sketchUpdate`); `Err` where Java throws, and for the
    /// changes whose model side is not ported yet (named in the message) -- never silent.
    pub fn apply(&self, game: &mut Game, change: &DecodedModelChange) -> Result<bool, String> {
        use ModelChangeId as Id;
        use ModelChangeValue as V;
        let key = change.key.clone();
        let key = key.as_deref();
        match change.change_id {
            Id::ActingPlayerMarkSkillUsed => java_acting_player_mark_skill_used(game, opt_skill(change)?)?,
            Id::ActingPlayerMarkSkillUnused => java_acting_player_mark_skill_unused(game, opt_skill(change)?)?,
            Id::ActingPlayerSetCurrentMove => game.acting_player.current_move = unbox_int(change)?,
            Id::ActingPlayerSetDodging => game.acting_player.dodging = unbox_bool(change)?,
            Id::ActingPlayerSetGoingForIt => game.acting_player.goes_for_it = unbox_bool(change)?,
            Id::ActingPlayerSetHasBlocked => game.acting_player.has_blocked = unbox_bool(change)?,
            Id::ActingPlayerSetHasFed => game.acting_player.has_fed = unbox_bool(change)?,
            Id::ActingPlayerSetHasFouled => game.acting_player.has_fouled = unbox_bool(change)?,
            // hasJumped is not part of ActingPlayer.toJsonValue (nor of the Rust struct).
            Id::ActingPlayerSetHasJumped => {
                unbox_bool(change)?;
            }
            Id::ActingPlayerSetHasTriggeredEffect => game.acting_player.has_triggered_effect = unbox_bool(change)?,
            Id::ActingPlayerSetHasMoved => game.acting_player.has_moved = unbox_bool(change)?,
            Id::ActingPlayerSetHasPassed => game.acting_player.has_passed = unbox_bool(change)?,
            // setJumping / setJumpsWithoutModifiers carry their Java coupling.
            Id::ActingPlayerSetJumping => game.acting_player.set_jumping(unbox_bool(change)?),
            Id::ActingPlayerSetOldPlayerState => {
                let state = opt_player_state(change)?;
                let ap = &mut game.acting_player;
                if !(ap.old_player_state.is_some() && state.is_some()) {
                    ap.old_player_state = state;
                }
            }
            Id::ActingPlayerSetPlayerAction => game.acting_player.player_action = opt_player_action(change)?,
            Id::ActingPlayerSetPlayerId => java_set_acting_player_id(game, opt_string(change)?),
            Id::ActingPlayerSetStandingUp => game.acting_player.set_standing_up(unbox_bool(change)?),
            Id::ActingPlayerSetStrength => game.acting_player.strength = unbox_int(change)?,
            Id::ActingPlayerSetSufferingAnimosity => game.acting_player.suffering_animosity = unbox_bool(change)?,
            Id::ActingPlayerSetSufferingBloodLust => game.acting_player.suffering_blood_lust = unbox_bool(change)?,
            Id::ActingPlayerSetJumpsWithoutModifiers => game.acting_player.set_jumps_without_modifiers(unbox_bool(change)?),
            Id::ActingPlayerSetHeldInPlace => game.acting_player.held_in_place = unbox_bool(change)?,
            Id::ActingPlayerSetMustCompleteAction => game.acting_player.must_complete_action = unbox_bool(change)?,
            Id::ActingPlayerSetFellFromRush => game.acting_player.fell_from_rush = unbox_bool(change)?,
            // §U1.7, head ModelChangeProcessor :131-136.
            Id::ActingPlayerSetAwaitingActionDeclaration => game.acting_player.set_awaiting_action_declaration(unbox_bool(change)?),
            Id::ActingPlayerSetInitialAdjacentPartnerIds => match &change.value {
                // setInitialAdjacentPartnerIds(null): ArrayTool.isProvided false -> cleared.
                V::Null => game.acting_player.set_initial_adjacent_partner_ids(&[]),
                V::StringArray(ids) => game.acting_player.set_initial_adjacent_partner_ids(ids),
                _ => return Err(cast_err(change)),
            },

            Id::FieldModelAddBloodSpot => match &change.value {
                V::Null => {}
                V::BloodSpot(b) => game.field_model.bloodspots.push(b.clone()),
                _ => return Err(cast_err(change)),
            },
            // HashSet.add keeps the FIRST equal element (equality = coordinate); hashCode of a
            // null coordinate NPEs.
            Id::FieldModelAddDiceDecoration => match &change.value {
                V::Null => {}
                V::DiceDecoration(d) => {
                    if d.coordinate.is_none() {
                        return Err("fieldModelAddDiceDecoration: null coordinate (NPE)".into());
                    }
                    if !game.field_model.dice_decorations.iter().any(|x| x.coordinate == d.coordinate) {
                        game.field_model.dice_decorations.push(d.clone());
                    }
                }
                _ => return Err(cast_err(change)),
            },
            // add(FieldMarker): remove the equal one, then add (= replace).
            Id::FieldModelAddFieldMarker => match &change.value {
                V::Null => {}
                V::FieldMarker(m) => {
                    game.field_model.field_markers.retain(|x| x.coordinate != m.coordinate);
                    game.field_model.field_markers.push(m.clone());
                }
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelAddMoveSquare => match &change.value {
                V::Null => {}
                V::MoveSquare(m) => {
                    game.field_model.move_squares.entry(m.coordinate).or_insert(*m);
                }
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelAddPlayerMarker => match &change.value {
                V::Null => {}
                V::PlayerMarker(m) => {
                    game.field_model.player_markers.retain(|x| x.player_id != m.player_id);
                    game.field_model.player_markers.push(m.clone());
                }
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelAddPushbackSquare => match &change.value {
                V::Null => {}
                V::PushbackSquare(p) => {
                    if !game.field_model.pushback_squares.iter().any(|x| x.coordinate == p.coordinate) {
                        game.field_model.pushback_squares.push(p.clone());
                    }
                }
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelAddTrackNumber => match &change.value {
                V::Null => {}
                V::TrackNumber(t) => {
                    if t.coordinate.is_none() {
                        return Err("fieldModelAddTrackNumber: null coordinate (NPE)".into());
                    }
                    if !game.field_model.track_numbers.iter().any(|x| x.coordinate == t.coordinate) {
                        game.field_model.track_numbers.push(t.clone());
                    }
                }
                _ => return Err(cast_err(change)),
            },
            // trapDoors is a List: add appends (a null trap door would be added as null).
            Id::FieldModelAddTrapDoor => match &change.value {
                V::TrapDoor(c) => game.field_model.trap_doors.push(*c),
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelRemoveDiceDecoration => match &change.value {
                V::DiceDecoration(d) => {
                    if d.coordinate.is_none() {
                        return Err("fieldModelRemoveDiceDecoration: null coordinate (NPE)".into());
                    }
                    game.field_model.dice_decorations.retain(|x| x.coordinate != d.coordinate);
                }
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelRemoveFieldMarker => match &change.value {
                V::FieldMarker(m) => game.field_model.field_markers.retain(|x| x.coordinate != m.coordinate),
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelRemoveMoveSquare => match &change.value {
                V::MoveSquare(m) => {
                    game.field_model.move_squares.remove(&m.coordinate);
                }
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelRemovePlayer => java_remove_player(game, key),
            Id::FieldModelRemovePlayerMarker => match &change.value {
                V::PlayerMarker(m) => game.field_model.player_markers.retain(|x| x.player_id != m.player_id),
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelRemovePushbackSquare => match &change.value {
                V::PushbackSquare(p) => game.field_model.pushback_squares.retain(|x| x.coordinate != p.coordinate),
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelRemoveSkillEnhancements => {
                let name = opt_string(change)?.ok_or("fieldModelRemoveSkillEnhancements: null name")?;
                java_remove_enhancements(require_player(game, change)?, &name);
            }
            Id::FieldModelRemoveTrackNumber => match &change.value {
                V::TrackNumber(t) => game.field_model.track_numbers.retain(|x| x.coordinate != t.coordinate),
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            // List.remove(Object): the first equal element.
            Id::FieldModelRemoveTrapDoor => match &change.value {
                V::TrapDoor(c) => {
                    if let Some(pos) = game.field_model.trap_doors.iter().position(|x| x == c) {
                        game.field_model.trap_doors.remove(pos);
                    }
                }
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelSetBallCoordinate => game.field_model.ball_coordinate = opt_coordinate(change)?,
            Id::FieldModelSetBallInPlay => game.field_model.ball_in_play = unbox_bool(change)?,
            Id::FieldModelSetBallMoving => game.field_model.ball_moving = unbox_bool(change)?,
            Id::FieldModelSetBlitzState | Id::FieldModelSetTargetSelectionState => match &change.value {
                V::Null => game.field_model.target_selection_state = None,
                V::TargetSelectionState(t) => game.field_model.target_selection_state = Some((**t).clone()),
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelSetBombCoordinate => game.field_model.bomb_coordinate = opt_coordinate(change)?,
            Id::FieldModelSetBombMoving => game.field_model.bomb_moving = unbox_bool(change)?,
            Id::FieldModelSetOutOfBounds => game.field_model.out_of_bounds = unbox_bool(change)?,
            Id::FieldModelSetPlayerCoordinate => java_set_player_coordinate(game, key, opt_coordinate(change)?),
            Id::FieldModelSetPlayerState => java_set_player_state(game, key, opt_player_state(change)?),
            Id::FieldModelSetRangeRuler => match &change.value {
                V::Null => game.field_model.range_ruler = None,
                V::RangeRuler(r) => game.field_model.range_ruler = Some(r.clone()),
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelSetWeather => match &change.value {
                V::Weather(w) => game.field_model.weather = *w,
                V::Null => return Err("fieldModelSetWeather: null weather (the Rust FieldModel cannot hold it)".into()),
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelAddChomp => java_add_chomp(game, key, opt_string(change)?.as_deref())?,
            Id::FieldModelRemoveChomp => java_remove_chomp(game, key, opt_string(change)?.as_deref())?,

            // Cards (bb2016). `(Card) value` / `(CardEffect) value`: any other type is a
            // ClassCastException; null is the no-op each FieldModel / InducementSet method starts with.
            Id::FieldModelAddCard => match &change.value {
                V::Card(card) => java_add_card(game, key, Some(card))?,
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            // keepDeactivatedCard: only for a player that holds cards.
            Id::FieldModelKeepDeactivatedCard => match &change.value {
                V::Card(card) => {
                    if let Some(id) = key.filter(|id| player_side(game, Some(id)).is_some() && game.field_model.player_cards.contains_key(*id)) {
                        let rules = game.rules;
                        let player = player_mut(game, id).ok_or("keepDeactivatedCard: player vanished")?;
                        java_add_enhancement(player, rules, &card.name, &java_card_enhancements(&card.name, false))?;
                    }
                }
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            // removeCard: when the card was in the player's set, player.removeEnhancements(card).
            Id::FieldModelRemoveCard => match &change.value {
                V::Card(card) => {
                    if let Some(id) = key.filter(|id| player_side(game, Some(id)).is_some()) {
                        let removed = match game.field_model.player_cards.get_mut(id) {
                            Some(cards) => {
                                let before = cards.len();
                                cards.retain(|c| c.name != card.name);
                                cards.len() != before
                            }
                            None => false,
                        };
                        if removed {
                            java_remove_enhancements(player_mut(game, id).ok_or("removeCard: player vanished")?, &card.name);
                        }
                    }
                }
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::FieldModelAddCardEffect => match &change.value {
                V::CardEffect(effect) => java_add_card_effect(game, key, Some(*effect))?,
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            // removeCardEffect: when the effect was in the set, player.removeTemporarySkills(name).
            Id::FieldModelRemoveCardEffect => match &change.value {
                V::CardEffect(effect) => {
                    if let Some(id) = key.filter(|id| player_side(game, Some(id)).is_some()) {
                        let removed = game.field_model.card_effects.get_mut(id).is_some_and(|set| set.remove(effect));
                        if removed {
                            player_mut(game, id).ok_or("removeCardEffect: player vanished")?.remove_prayer_skills(effect.name());
                        }
                    }
                }
                V::Null => {}
                _ => return Err(cast_err(change)),
            },
            Id::InducementSetAddAvailableCard
            | Id::InducementSetRemoveAvailableCard
            | Id::InducementSetActivateCard
            | Id::InducementSetDeactivateCard => match &change.value {
                V::Card(card) => {
                    let set = inducement_set_mut(game, change);
                    match change.change_id {
                        Id::InducementSetAddAvailableCard => set.add_available_card(card.name.clone()),
                        Id::InducementSetRemoveAvailableCard => set.remove_available_card(&card.name),
                        // activateCard: moved from available to active only if it was available
                        Id::InducementSetActivateCard => {
                            if set.is_available(&card.name) {
                                set.activate_card_full(card.clone());
                            }
                        }
                        _ => set.deactivate_card(&card.name),
                    }
                }
                V::Null => {}
                _ => return Err(cast_err(change)),
            },

            // pGame.getOptions().addOption((IGameOption) value) -- addOption(null) is a no-op.
            Id::GameOptionsAddOption => match &change.value {
                ModelChangeValue::GameOption(id, value) => {
                    let mut option = crate::factory::game_option_factory::GameOptionFactory::new().create_game_option(*id);
                    if let Some(o) = option.as_mut() {
                        o.set_value(value);
                    }
                    game.options.add_option(option);
                }
                ModelChangeValue::Null => {}
                _ => return Err(cast_err(change)),
            },
            // if (dialogParameter instanceof DialogBuyCardsAndInducementsParameter)
            //     setCardChoices((CardChoices) value);
            Id::InducementSetCardChoices => {
                let choices = match &change.value {
                    ModelChangeValue::CardChoices(c) => Some((**c).clone()),
                    ModelChangeValue::Null => None,
                    _ => return Err(cast_err(change)),
                };
                if let Some(crate::dialog::dialog_parameter_factory::DialogParameter::BuyCardsAndInducements(p)) =
                    game.dialog_parameter.as_mut()
                {
                    p.card_choices = choices;
                }
            }

            // FieldModel.addPrayerEnhancements(player, prayerFactory.valueOf(name)):
            // player.addEnhancement(prayer.getName(), prayer.enhancements(mechanic), factory).
            Id::FieldModelAddPrayer => {
                let enum_name = opt_string(change)?.ok_or("fieldModelAddPrayer: valueOf(null) (NPE)")?;
                let source = java_prayer_value_of(game.rules, &enum_name)?;
                let rules = game.rules;
                java_add_enhancement(require_player(game, change)?, rules, source, &java_prayer_enhancements(&enum_name))?;
            }
            // FieldModel.addEnhancements(player, name): the registry's enhancements, if any, under name.
            Id::FieldModelAddEnhancements => {
                let name = opt_string(change)?.ok_or("fieldModelAddEnhancements: null name")?;
                let enhancements = java_registry_enhancements(game, &name)?;
                let rules = game.rules;
                java_add_enhancement(require_player(game, change)?, rules, &name, &enhancements)?;
            }
            // FieldModel.addSkillEnhancements(player, skillFactory.forName(name)):
            // player.addEnhancement(skill.getName(), skill.getEnhancements(), factory).
            Id::FieldModelAddSkillEnhancements => {
                let name = opt_string(change)?.ok_or("fieldModelAddSkillEnhancements: forName(null)")?;
                let rules = game.rules;
                let skill = crate::factory::skill_factory::SkillFactory::for_name_in(rules, &name)
                    .ok_or_else(|| format!("fieldModelAddSkillEnhancements: skill {name:?} is null (NPE)"))?;
                let enhancements = java_skill_enhancements(rules, skill)?;
                let source = crate::factory::skill_factory::SkillFactory::name_in(rules, skill).unwrap_or_default();
                java_add_enhancement(require_player(game, change)?, rules, source, &enhancements)?;
            }
            // FieldModel.addIntensiveTrainingSkill(key, skill): player.addTemporarySkills(
            // prayerFactory.intensivePrayer().getName(), {new SkillWithValue(skill, "" + default)}) --
            // no active-source check, every call adds a new element.
            Id::FieldModelAddIntensiveTraining => {
                use crate::enums::Rules;
                let skill = opt_skill(change)?.ok_or("fieldModelAddIntensiveTraining: null skill (NPE)")?;
                let rules = game.rules;
                let source = match rules {
                    Rules::Bb2020 => crate::inducement::bb2020::prayer::Prayer::INTENSIVE_TRAINING.get_name(),
                    Rules::Bb2025 => crate::inducement::bb2025::prayer::Prayer::INTENSIVE_TRAINING.get_name(),
                    other => return Err(format!("fieldModelAddIntensiveTraining: no PrayerFactory in {other:?} (NPE)")),
                };
                let default = crate::factory::skill_factory::SkillFactory::default_skill_value_in(rules, skill)
                    .ok_or_else(|| format!("fieldModelAddIntensiveTraining: {skill:?} is not a {rules:?} skill"))?;
                let player = require_player(game, change)?;
                let value = Some(default.to_string());
                // addTemporarySkills: the client map and the engine cache together
                player.add_prayer_skill(source, skill, value);
            }
            // Constant.getGrantAbleSkills(skillFactory).stream().filter(swv.getSkill().equals(value))
            //   .findFirst().ifPresent(swv -> FieldModel.addWisdomSkill(key, swv)).
            Id::FieldModelAddWisdom => {
                let rules = game.rules;
                if let Some(value) = java_grant_able_skill(rules, opt_skill(change)?) {
                    java_add_wisdom_skill(game, change, value)?;
                }
            }
            // FieldModel.removePrayerEnhancements: player.removeEnhancements(prayer) (= by getName()).
            Id::FieldModelRemovePrayer => {
                let enum_name = opt_string(change)?.ok_or("fieldModelRemovePrayer: valueOf(null) (NPE)")?;
                let source = java_prayer_value_of(game.rules, &enum_name)?;
                java_remove_enhancements(require_player(game, change)?, source);
            }
            // PlayerResult.addGainedHatred(keyword), then FieldModel.addHatred: the ruleset's skill
            // with canBeGainedByGettingEven (only bb2025 Hatred) under "Getting Even <keyword>".
            Id::FieldModelAddHatred => {
                let name = opt_string(change)?.ok_or("fieldModelAddHatred: Keyword.forName(null)")?;
                let keyword = crate::model::keyword::Keyword::for_name(&name);
                player_result_mut(game, change)?;
                require_player(game, change)?;
                let id = key.unwrap_or_default().to_string();
                add_hatred(game, &id, keyword)?;
            }

            Id::GameSetConcededLegally => game.conceded_legally = unbox_bool(change)?,
            Id::GameSetConcessionPossible => game.concession_possible = unbox_bool(change)?,
            Id::GameSetDefenderAction => game.defender_action = opt_player_action(change)?,
            Id::GameSetDefenderId => game.defender_id = key.map(str::to_string),
            Id::GameSetDialogParameter => match &change.value {
                V::Null => {
                    game.dialog_parameter = None;
                    game.dialog_id = None;
                }
                V::DialogParameter(p) => {
                    game.dialog_id = Some(p.get_id());
                    game.dialog_parameter = Some((**p).clone());
                }
                _ => return Err(cast_err(change)),
            },
            Id::GameSetFinished => game.finished = opt_date(change)?,
            Id::GameSetHalf => game.half = unbox_int(change)?,
            Id::GameSetHomeFirstOffense => game.home_first_offense = unbox_bool(change)?,
            Id::GameSetHomePlaying => game.home_playing = unbox_bool(change)?,
            // Game.setId also sets both teams' currentGameId (not part of the JSON state).
            Id::GameSetId => match &change.value {
                V::Long(id) => game.id = u64::try_from(*id).map_err(|_| format!("gameSetId: negative id {id}"))?,
                V::Null => return Err("gameSetId: null Long unboxed (NPE)".into()),
                _ => return Err(cast_err(change)),
            },
            Id::GameSetLastDefenderId => game.last_defender_id = key.map(str::to_string),
            Id::GameSetPassCoordinate => game.pass_coordinate = opt_coordinate(change)?,
            Id::GameSetScheduled => game.scheduled = opt_date(change)?,
            Id::GameSetSetupOffense => game.setup_offense = unbox_bool(change)?,
            Id::GameSetStarted => game.started = opt_date(change)?,
            Id::GameSetTesting => game.testing = unbox_bool(change)?,
            Id::GameSetAdminMode => game.admin_mode = unbox_bool(change)?,
            Id::GameSetThrowerId => game.thrower_id = key.map(str::to_string),
            Id::GameSetThrowerAction => game.thrower_action = opt_player_action(change)?,
            Id::GameSetTimeoutEnforced => game.timeout_enforced = unbox_bool(change)?,
            Id::GameSetTimeoutPossible => game.timeout_possible = unbox_bool(change)?,
            Id::GameSetTurnMode => java_set_turn_mode(game, opt_turn_mode(change)?),
            Id::GameSetLastTurnMode => java_set_last_turn_mode(game, opt_turn_mode(change)?),
            Id::GameSetWaitingForOpponent => game.waiting_for_opponent = unbox_bool(change)?,

            Id::InducementSetAddInducement => match &change.value {
                V::Null => {}
                V::Inducement(i) => inducement_set_mut(game, change).add_inducement(i.clone()),
                _ => return Err(cast_err(change)),
            },
            Id::InducementSetAddPrayer => match &change.value {
                V::Null => {}
                V::Prayer(p) => inducement_set_mut(game, change).add_prayer(*p),
                _ => return Err(cast_err(change)),
            },
            Id::InducementSetRemoveInducement => match &change.value {
                V::Null => {}
                V::Inducement(i) => inducement_set_mut(game, change).remove_inducement(&i.type_id),
                _ => return Err(cast_err(change)),
            },
            Id::InducementSetRemovePrayer => match &change.value {
                V::Null => {}
                V::Prayer(p) => inducement_set_mut(game, change).remove_prayer(p),
                _ => return Err(cast_err(change)),
            },

            // RosterPlayer.markUsed / markUnused (null skill -> no-op).
            Id::PlayerMarkSkillUsed => {
                let skill = opt_skill(change)?;
                let player = require_player(game, change)?;
                if let Some(skill) = skill {
                    player.used_skills.insert(skill);
                }
            }
            Id::PlayerMarkSkillUnused => {
                let skill = opt_skill(change)?;
                let player = require_player(game, change)?;
                if let Some(skill) = skill {
                    player.used_skills.remove(&skill);
                }
            }
            Id::PlayerResultSetBlocks => player_result_mut(game, change)?.blocks = unbox_int(change)?,
            Id::PlayerResultSetCasualties => player_result_mut(game, change)?.casualties = unbox_int(change)?,
            Id::PlayerResultSetCatchesWithAdditionalSpp => {
                player_result_mut(game, change)?.catches_with_additional_spp = unbox_int(change)?
            }
            Id::PlayerResultSetCasualtiesWithAdditionalSpp => {
                player_result_mut(game, change)?.casualties_with_additional_spp = unbox_int(change)?
            }
            Id::PlayerResultSetCompletions => player_result_mut(game, change)?.completions = unbox_int(change)?,
            Id::PlayerResultSetCompletionsWithAdditionalSpp => {
                player_result_mut(game, change)?.completions_with_additional_spp = unbox_int(change)?
            }
            Id::PlayerResultSetCurrentSpps => player_result_mut(game, change)?.current_spps = unbox_int(change)?,
            Id::PlayerResultSetDefecting => player_result_mut(game, change)?.defecting = unbox_bool(change)?,
            Id::PlayerResultSetFouls => player_result_mut(game, change)?.fouls = unbox_int(change)?,
            Id::PlayerResultSetHasUsedSecretWeapon => {
                player_result_mut(game, change)?.has_used_secret_weapon = unbox_bool(change)?
            }
            Id::PlayerResultSetInterceptions => player_result_mut(game, change)?.interceptions = unbox_int(change)?,
            Id::PlayerResultSetDeflections => player_result_mut(game, change)?.deflections = unbox_int(change)?,
            Id::PlayerResultSetLandings => player_result_mut(game, change)?.landings = unbox_int(change)?,
            Id::PlayerResultSetPassing => player_result_mut(game, change)?.passing = unbox_int(change)?,
            Id::PlayerResultSetPlayerAwards => player_result_mut(game, change)?.player_awards = unbox_int(change)?,
            Id::PlayerResultSetRushing => player_result_mut(game, change)?.rushing = unbox_int(change)?,
            Id::PlayerResultSetSendToBoxByPlayerId => {
                let v = opt_string(change)?;
                player_result_mut(game, change)?.send_to_box_by_player_id = v;
            }
            Id::PlayerResultSetSendToBoxHalf => player_result_mut(game, change)?.send_to_box_half = unbox_int(change)?,
            Id::PlayerResultSetSendToBoxReason => {
                let v = match &change.value {
                    V::Null => None,
                    V::SendToBoxReason(r) => Some(*r),
                    _ => return Err(cast_err(change)),
                };
                player_result_mut(game, change)?.send_to_box_reason = v;
            }
            Id::PlayerResultSetSendToBoxTurn => player_result_mut(game, change)?.send_to_box_turn = unbox_int(change)?,
            Id::PlayerResultSetSeriousInjury | Id::PlayerResultSetSeriousInjuryDecay => {
                let v = match &change.value {
                    V::Null => None,
                    V::SeriousInjury(s) => Some(*s),
                    _ => return Err(cast_err(change)),
                };
                let result = player_result_mut(game, change)?;
                if change.change_id == Id::PlayerResultSetSeriousInjury {
                    result.serious_injury = v;
                } else {
                    result.serious_injury_decay = v;
                }
            }
            Id::PlayerResultSetTouchdowns => player_result_mut(game, change)?.touchdowns = unbox_int(change)?,
            Id::PlayerResultSetTurnsPlayed => player_result_mut(game, change)?.turns_played = unbox_int(change)?,

            // Not handled by the Java switch: apply returns false.
            Id::SketchUpdate => return Ok(false),

            Id::TargetSelectionCommitted => {
                if let Some(state) = game.field_model.target_selection_state.as_mut() {
                    state.committed = true;
                }
            }

            Id::TeamResultSetConceded => team_result_mut(game, change).conceded = unbox_bool(change)?,
            Id::TeamResultSetDedicatedFansModifier => {
                team_result_mut(game, change).dedicated_fans_modifier = unbox_int(change)?
            }
            Id::TeamResultSetFame => team_result_mut(game, change).fame = unbox_int(change)?,
            Id::TeamResultSetBadlyHurtSuffered => team_result_mut(game, change).badly_hurt_suffered = unbox_int(change)?,
            Id::TeamResultSetFanFactorModifier => team_result_mut(game, change).fan_factor_modifier = unbox_int(change)?,
            Id::TeamResultSetPenaltyScore => team_result_mut(game, change).penalty_score = unbox_int(change)?,
            Id::TeamResultSetPettyCashTransferred => {
                team_result_mut(game, change).petty_cash_transferred = unbox_int(change)?
            }
            Id::TeamResultSetPettyCashUsed => team_result_mut(game, change).petty_cash_used = unbox_int(change)?,
            Id::TeamResultSetRaisedDead => team_result_mut(game, change).raised_dead = unbox_int(change)?,
            Id::TeamResultSetRipSuffered => team_result_mut(game, change).rip_suffered = unbox_int(change)?,
            Id::TeamResultSetScore => team_result_mut(game, change).score = unbox_int(change)?,
            Id::TeamResultSetSeriousInjurySuffered => {
                team_result_mut(game, change).serious_injury_suffered = unbox_int(change)?
            }
            Id::TeamResultSetSpectators => team_result_mut(game, change).spectators = unbox_int(change)?,
            Id::TeamResultSetSpirallingExpenses => team_result_mut(game, change).spiralling_expenses = unbox_int(change)?,
            Id::TeamResultSetTeamValue => team_result_mut(game, change).team_value = unbox_int(change)?,
            Id::TeamResultSetFanFactor => team_result_mut(game, change).fan_factor = unbox_int(change)?,
            Id::TeamResultSetWinnings => team_result_mut(game, change).winnings = unbox_int(change)?,

            Id::TurnDataSetApothecaries => turn_data_mut(game, change).apothecaries = unbox_int(change)?,
            // TurnData.setBlitzUsed (head :162-169): the blitzing player is the client's acting player.
            Id::TurnDataSetBlitzUsed => {
                let used = unbox_bool(change)?;
                let acting = game.acting_player.player_id.clone();
                turn_data_mut(game, change).set_blitz_used(used, acting.as_deref());
            }
            Id::TurnDataSetBombUsed => turn_data_mut(game, change).bomb_used = unbox_bool(change)?,
            Id::TurnDataSetFirstTurnAfterKickoff => turn_data_mut(game, change).first_turn_after_kickoff = unbox_bool(change)?,
            Id::TurnDataSetFoulUsed => turn_data_mut(game, change).foul_used = unbox_bool(change)?,
            Id::TurnDataSetHandOverUsed => turn_data_mut(game, change).hand_over_used = unbox_bool(change)?,
            Id::TurnDataSetLeaderState => match &change.value {
                V::LeaderState(s) => turn_data_mut(game, change).leader_state = *s,
                V::Null => return Err("turnDataSetLeaderState: null leader state (the Rust TurnData cannot hold it)".into()),
                _ => return Err(cast_err(change)),
            },
            Id::TurnDataSetPassUsed => turn_data_mut(game, change).pass_used = unbox_bool(change)?,
            Id::TurnDataSetTtmUsed => turn_data_mut(game, change).ttm_used = unbox_bool(change)?,
            Id::TurnDataSetKtmUsed => turn_data_mut(game, change).ktm_used = unbox_bool(change)?,
            Id::TurnDataSetSecureTheBallUsed => turn_data_mut(game, change).secure_the_ball_used = unbox_bool(change)?,
            Id::TurnDataSetPuntUsed => turn_data_mut(game, change).punt_used = unbox_bool(change)?,
            Id::TurnDataSetReRolls => turn_data_mut(game, change).rerolls = unbox_int(change)?,
            Id::TurnDataSetReRollsBrilliantCoachingOneDrive => {
                turn_data_mut(game, change).rerolls_brilliant_coaching_one_drive = unbox_int(change)?
            }
            Id::TurnDataSetReRollsPumpUpTheCrowdOneDrive => {
                turn_data_mut(game, change).rerolls_pump_up_the_crowd_one_drive = unbox_int(change)?
            }
            Id::TurnDataSetReRollsShowStarOneDrive => turn_data_mut(game, change).reroll_show_star_one_drive = unbox_int(change)?,
            Id::TurnDataSetReRollsSingleUse => turn_data_mut(game, change).single_use_rerolls = unbox_int(change)?,
            Id::TurnDataSetReRollUsed => turn_data_mut(game, change).reroll_used = unbox_bool(change)?,
            Id::TurnDataSetTurnNr => turn_data_mut(game, change).turn_nr = unbox_int(change)?,
            Id::TurnDataSetTurnStarted => turn_data_mut(game, change).turn_started = unbox_bool(change)?,
            Id::TurnDataSetCoachBanned => turn_data_mut(game, change).coach_banned = unbox_bool(change)?,
            Id::TurnDataSetCheeringFansBlockAssist => turn_data_mut(game, change).cheering_fans_block_assist = unbox_int(change)?,
            Id::TurnDataSetWanderingApothecaries => turn_data_mut(game, change).wandering_apothecaries = unbox_int(change)?,
            Id::TurnDataSetPlagueDoctors => turn_data_mut(game, change).plague_doctors = unbox_int(change)?,
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{PlayerAction, Rules};
    use crate::model::team::Team;
    use serde_json::json;

    fn game() -> Game {
        let mut home = Team::new();
        home.players.push(Player { id: "h1".into(), nr: 1, ..Default::default() });
        let mut away = Team::new();
        away.players.push(Player { id: "a1".into(), nr: 1, ..Default::default() });
        Game::new(home, away, Rules::Bb2020)
    }

    /// Java `FieldModel.addCardEffect` (:397-407) creates the effect's temporary-skill source even
    /// for an effect without skills (POISONED), and `removeCardEffect` (:471-485) removes it.
    #[test]
    fn a_card_effect_adds_and_removes_its_source() {
        use crate::enums::CardEffect;
        let mut g = game();
        java_add_card_effect(&mut g, Some("h1"), Some(CardEffect::Poisoned)).unwrap();
        assert!(g.field_model.has_card_effect("h1", CardEffect::Poisoned));
        assert!(g.player("h1").unwrap().temporary_skills_map.iter().any(|(s, _)| s == "Poisoned"));
        assert!(java_remove_card_effect(&mut g, "h1", CardEffect::Poisoned));
        assert!(!g.player("h1").unwrap().temporary_skills_map.iter().any(|(s, _)| s == "Poisoned"));
        assert!(!java_remove_card_effect(&mut g, "h1", CardEffect::Poisoned), "removing twice is false");
    }

    fn apply(game: &mut Game, id: &str, key: Option<&str>, value: serde_json::Value) -> Result<bool, String> {
        let change = ModelChange::init_from(&json!({"modelChangeId": id, "modelChangeKey": key, "modelChangeValue": value}))?;
        let decoded = DecodedModelChange::decode(game, &change)?;
        ModelChangeProcessor.apply(game, &decoded)
    }

    /// ModelChangeProcessor.java:349-351 + GameOptionFactory.fromJsonValue (:406-414) +
    /// GameOptions.addOption: the option is stored, and an unknown id is a no-op.
    #[test]
    fn game_options_add_option_stores_the_option() {
        let mut g = game();
        apply(&mut g, "gameOptionsAddOption", None, json!({"gameOptionId": "pitchUrl", "gameOptionValue": "http://p"})).unwrap();
        assert_eq!(g.options.get("pitchUrl"), Some("http://p"));
        apply(&mut g, "gameOptionsAddOption", None, json!({"gameOptionId": "noSuchOption", "gameOptionValue": "1"})).unwrap();
        assert_eq!(g.options.get("noSuchOption"), None);
        // addOption's mutual exclusion still runs (pilingOnArmorOnly switches injury-only off).
        apply(&mut g, "gameOptionsAddOption", None, json!({"gameOptionId": "pilingOnInjuryOnly", "gameOptionValue": "true"})).unwrap();
        apply(&mut g, "gameOptionsAddOption", None, json!({"gameOptionId": "pilingOnArmorOnly", "gameOptionValue": "true"})).unwrap();
        assert_eq!(g.options.get("pilingOnInjuryOnly"), Some("false"));
    }

    /// ModelChangeProcessor.java:365-371: the choices land on a buy-cards dialog parameter and
    /// nowhere else.
    #[test]
    fn inducement_set_card_choices_sets_the_buy_cards_dialog() {
        use crate::dialog::dialog_parameter_factory::DialogParameter;
        let choices = json!({"cardChoiceFirst": {"cardChoiceType": "dirtyTrick", "cardChoice1": null, "cardChoice2": null}});
        let mut g = game();
        apply(&mut g, "inducementSetCardChoices", None, choices.clone()).unwrap();
        assert!(g.dialog_parameter.is_none());
        g.dialog_parameter = Some(DialogParameter::BuyCardsAndInducements(Default::default()));
        apply(&mut g, "inducementSetCardChoices", None, choices).unwrap();
        let Some(DialogParameter::BuyCardsAndInducements(p)) = &g.dialog_parameter else { panic!() };
        assert!(p.card_choices.as_ref().unwrap().initial.is_some());
    }

    #[test]
    fn set_player_id_resets_the_activation_like_java() {
        let mut g = game();
        apply(&mut g, "actingPlayerSetPlayerId", None, json!("h1")).unwrap();
        apply(&mut g, "actingPlayerSetPlayerAction", None, json!("move")).unwrap();
        apply(&mut g, "actingPlayerSetHasMoved", None, json!(true)).unwrap();
        apply(&mut g, "actingPlayerSetOldPlayerState", None, json!(1)).unwrap();
        // a second non-null old state is ignored (setOldPlayerState)
        apply(&mut g, "actingPlayerSetOldPlayerState", None, json!(2)).unwrap();
        assert_eq!(g.acting_player.old_player_state, Some(PlayerState(1)));
        assert_eq!(g.acting_player.player_action, Some(PlayerAction::Move));
        // the same id: no reset
        apply(&mut g, "actingPlayerSetPlayerId", None, json!("h1")).unwrap();
        assert!(g.acting_player.has_moved);
        apply(&mut g, "actingPlayerSetPlayerId", None, json!(null)).unwrap();
        assert!(!g.acting_player.has_moved);
        assert_eq!(g.acting_player.player_action, None);
        assert_eq!(g.acting_player.old_player_state, None);
    }

    #[test]
    fn turn_mode_moves_the_old_mode_to_last_turn_mode() {
        let mut g = game();
        g.turn_mode = TurnMode::Setup;
        apply(&mut g, "gameSetTurnMode", None, json!("kickoff")).unwrap();
        assert_eq!(g.turn_mode, TurnMode::Kickoff);
        assert_eq!(g.last_turn_mode, Some(TurnMode::Setup));
        // an unknown (newer-server) mode is null in Java (dwarfenWisdom is ported since §U1.5)
        apply(&mut g, "gameSetTurnMode", None, json!("aNewerServerMode")).unwrap();
        assert!(g.turn_mode_null);
        assert_eq!(g.last_turn_mode, Some(TurnMode::Kickoff));
        assert_eq!(g.to_json_value().unwrap()["turnMode"], json!(null));
        // back from null: lastTurnMode is NOT updated (the old mode was null)
        apply(&mut g, "gameSetTurnMode", None, json!("regular")).unwrap();
        assert!(!g.turn_mode_null);
        assert_eq!(g.last_turn_mode, Some(TurnMode::Kickoff));
    }

    #[test]
    fn field_model_player_state_coordinate_and_remove() {
        let mut g = game();
        apply(&mut g, "fieldModelSetPlayerState", Some("h1"), json!(1)).unwrap();
        apply(&mut g, "fieldModelSetPlayerCoordinate", Some("h1"), json!([5, 6])).unwrap();
        // a null state over a state: ignored
        apply(&mut g, "fieldModelSetPlayerState", Some("h1"), json!(null)).unwrap();
        assert_eq!(g.field_model.player_states.get("h1"), Some(&PlayerState(1)));
        // an unknown player: no-op
        apply(&mut g, "fieldModelSetPlayerState", Some("zz"), json!(1)).unwrap();
        assert!(!g.field_model.player_states.contains_key("zz"));
        // remove(Player): the coordinate goes, the state stays
        apply(&mut g, "fieldModelRemovePlayer", Some("h1"), json!([5, 6])).unwrap();
        assert!(g.field_model.player_coordinates.get("h1").is_none());
        assert_eq!(g.field_model.player_states.get("h1"), Some(&PlayerState(1)));
    }

    #[test]
    fn hash_set_squares_keep_the_first_and_remove_by_coordinate() {
        let mut g = game();
        apply(&mut g, "fieldModelAddMoveSquare", None, json!({"coordinate": [3, 3], "minimumRollDodge": 2, "minimumRollGfi": 0})).unwrap();
        apply(&mut g, "fieldModelAddMoveSquare", None, json!({"coordinate": [3, 3], "minimumRollDodge": 5, "minimumRollGfi": 0})).unwrap();
        assert_eq!(g.field_model.move_squares.len(), 1);
        assert_eq!(g.field_model.move_squares[&FieldCoordinate::new(3, 3)].minimum_roll_dodge, 2);
        apply(&mut g, "fieldModelRemoveMoveSquare", None, json!({"coordinate": [3, 3], "minimumRollDodge": 9, "minimumRollGfi": 0})).unwrap();
        assert!(g.field_model.move_squares.is_empty());
    }

    fn skills_of<'a>(p: &'a Player, source: &str) -> Option<&'a Vec<crate::model::skill_def::SkillWithValue>> {
        p.temporary_skills_map.iter().find(|(s, _)| s == source).map(|(_, v)| v)
    }

    #[test]
    fn prayer_enhancements_create_all_three_sources_once() {
        let mut g = game();
        g.rules = Rules::Bb2025;
        apply(&mut g, "fieldModelAddPrayer", Some("h1"), json!("BAD_HABITS")).unwrap();
        apply(&mut g, "fieldModelAddPrayer", Some("h1"), json!("BAD_HABITS")).unwrap(); // active: no-op
        let p = g.team_home.player("h1").unwrap();
        let skills = skills_of(p, "Bad Habits").unwrap();
        assert_eq!(skills.len(), 1);
        assert_eq!((skills[0].skill_id, skills[0].value.as_deref()), (SkillId::Loner, Some("2")));
        // addTemporaryModifiers/Properties with EMPTY sets still create the keys
        assert!(p.temporary_modifiers_map.iter().any(|(s, m)| s == "Bad Habits" && m.is_empty()));
        assert!(p.temporary_properties_map.iter().any(|(s, m)| s == "Bad Habits" && m.is_empty()));
        // a prayer with no enhancements: three empty sources
        apply(&mut g, "fieldModelAddPrayer", Some("h1"), json!("FOULING_FRENZY")).unwrap();
        let p = g.team_home.player("h1").unwrap();
        assert!(skills_of(p, "Fouling Frenzy").is_some_and(|s| s.is_empty()));
        // Iron Man: one AV modifier, mirrored into the engine cache
        apply(&mut g, "fieldModelAddPrayer", Some("a1"), json!("IRON_MAN")).unwrap();
        let p = g.team_away.player("a1").unwrap();
        assert!(p.temporary_modifiers_map.iter().any(|(s, m)| s == "Iron Man" && m == &vec![AV_INCREMENTER.to_string()]));
        assert_eq!(p.temporary_stat_mods.len(), 1);
        // removePrayerEnhancements removes the source from all three maps
        apply(&mut g, "fieldModelRemovePrayer", Some("a1"), json!("IRON_MAN")).unwrap();
        let p = g.team_away.player("a1").unwrap();
        assert!(!java_has_active_enhancement(p, "Iron Man"));
        assert!(p.temporary_stat_mods.is_empty());
    }

    #[test]
    fn hatred_dodgy_snack_and_intensive_training() {
        let mut g = game();
        g.rules = Rules::Bb2025;
        apply(&mut g, "fieldModelAddHatred", Some("h1"), json!("Elf")).unwrap();
        let p = g.team_home.player("h1").unwrap();
        let skills = skills_of(p, "Getting Even Elf").unwrap();
        assert_eq!((skills[0].skill_id, skills[0].value.as_deref()), (SkillId::Hatred, Some("Elf")));
        assert_eq!(g.game_result.home.player_results["h1"].gained_hatred.len(), 1);
        // an unknown keyword is UNKNOWN (Keyword.forName)
        apply(&mut g, "fieldModelAddHatred", Some("h1"), json!("squig")).unwrap();
        assert!(skills_of(g.team_home.player("h1").unwrap(), "Getting Even Unknown").is_some());
        apply(&mut g, "fieldModelAddEnhancements", Some("a1"), json!("Dodgy Snack")).unwrap();
        let p = g.team_away.player("a1").unwrap();
        assert!(p.temporary_modifiers_map.iter().any(|(s, m)| s == "Dodgy Snack" && m.len() == 2));
        // intensive training: value = the default skill value, no active check (two adds = two elements)
        apply(&mut g, "fieldModelAddIntensiveTraining", Some("a1"), json!("Mighty Blow")).unwrap();
        apply(&mut g, "fieldModelAddIntensiveTraining", Some("a1"), json!("Block")).unwrap();
        let skills = skills_of(g.team_away.player("a1").unwrap(), "Intensive Training").unwrap();
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].value.as_deref(), Some("1"));
        assert_eq!(skills[1].value.as_deref(), Some("0"));
        // bb2020 has no Getting Even skill: Java NPE
        let mut g = game();
        assert!(apply(&mut g, "fieldModelAddHatred", Some("h1"), json!("Elf")).is_err());
    }

    #[test]
    fn wisdom_grants_only_the_four_grant_able_skills_under_the_ruleset_source() {
        // bb2020: source = getName(); Mighty Blow carries "1"; two adds = two elements (identity equality)
        let mut g = game();
        apply(&mut g, "fieldModelAddWisdom", Some("h1"), json!("Mighty Blow")).unwrap();
        apply(&mut g, "fieldModelAddWisdom", Some("h1"), json!("Dauntless")).unwrap();
        let skills = skills_of(g.team_home.player("h1").unwrap(), "Wisdom of the White Dwarf").unwrap();
        assert_eq!(skills.len(), 2);
        assert_eq!((skills[0].skill_id, skills[0].value.as_deref()), (SkillId::MightyBlow, Some("1")));
        assert_eq!((skills[1].skill_id, skills[1].value.as_deref()), (SkillId::Dauntless, None));
        // a skill outside GRANT_ABLE_SKILLS: filter finds nothing, no source created
        apply(&mut g, "fieldModelAddWisdom", Some("a1"), json!("Block")).unwrap();
        assert!(g.team_away.player("a1").unwrap().temporary_skills_map.is_empty());
        // ifPresent runs before the player lookup: an unknown skill on an unknown player is a no-op
        apply(&mut g, "fieldModelAddWisdom", Some("zz"), json!("Block")).unwrap();
        assert!(apply(&mut g, "fieldModelAddWisdom", Some("zz"), json!("Sure Feet")).is_err());
        // bb2025: enhancementSourceName() is overridden
        let mut g = game();
        g.rules = Rules::Bb2025;
        apply(&mut g, "fieldModelAddWisdom", Some("a1"), json!("Break Tackle")).unwrap();
        let skills = skills_of(g.team_away.player("a1").unwrap(), "Granted by Wisdom of the White Dwarf").unwrap();
        assert_eq!(skills[0].skill_id, SkillId::BreakTackle);
        // bb2016 has no Wisdom of the White Dwarf class: forName null -> NPE
        let mut g = game();
        g.rules = Rules::Bb2016;
        assert!(apply(&mut g, "fieldModelAddWisdom", Some("h1"), json!("Dauntless")).is_err());
    }

    #[test]
    fn home_away_keys_and_player_results() {
        let mut g = game();
        apply(&mut g, "turnDataSetTurnNr", Some("home"), json!(3)).unwrap();
        apply(&mut g, "turnDataSetTurnNr", Some("away"), json!(4)).unwrap();
        assert_eq!((g.turn_data_home.turn_nr, g.turn_data_away.turn_nr), (3, 4));
        apply(&mut g, "teamResultSetScore", Some("home"), json!(2)).unwrap();
        assert_eq!(g.game_result.home.score, 2);
        apply(&mut g, "playerResultSetBlocks", Some("a1"), json!(5)).unwrap();
        assert_eq!(g.game_result.away.player_results["a1"].blocks, 5);
        assert!(apply(&mut g, "playerResultSetBlocks", Some("zz"), json!(5)).is_err());
        assert!(apply(&mut g, "turnDataSetBlitzUsed", Some("home"), json!(null)).is_err());
        assert!(!apply(&mut g, "sketchUpdate", None, json!(null)).unwrap());
    }
}
