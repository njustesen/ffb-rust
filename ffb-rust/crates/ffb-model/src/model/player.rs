use std::any::Any;
use std::collections::HashSet;
use serde::{Deserialize, Serialize};
use crate::enums::{PlayerType, PlayerGender, SeriousInjuryKind};
use crate::factory::player_gender_factory::PlayerGenderFactory;
use crate::factory::player_type_factory::PlayerTypeFactory;
use crate::factory::serious_injury_factory::{self, SeriousInjuryFactory};
use crate::enums::Rules;
use crate::util::java_json;
use serde_json::Value;
use crate::factory::skill_factory::SkillFactory;
use crate::model::game::Game;
use crate::model::player_status::PlayerStatus;
use crate::model::property::named_properties::NamedProperties;
use crate::model::skill_def::{SkillId, SkillWithValue};
use crate::model::roster_position::RosterPosition;
use crate::xml::{IXmlReadable, XmlAttributes};
use crate::xml::util_xml::{get_string_attribute, get_int_attribute, get_int_attribute_or, get_boolean_attribute};

/// Java: `Player.XML_TAG` (defined on the concrete `RosterPlayer` subclass).
pub(crate) const XML_TAG: &str = "player";
const XML_ATTRIBUTE_ID: &str = "id";
const XML_ATTRIBUTE_NR: &str = "nr";
const XML_ATTRIBUTE_STATUS: &str = "status";
const XML_ATTRIBUTE_VALUE: &str = "value";

const XML_TAG_NAME: &str = "name";
const XML_TAG_TYPE: &str = "type";
const XML_TAG_GENDER: &str = "gender";
const XML_TAG_POSITION_ID: &str = "positionId";

const XML_TAG_SKILL_LIST: &str = "skillList";
const XML_TAG_SKILL: &str = "skill";

const XML_TAG_INJURY_LIST: &str = "injuryList";
const XML_TAG_INJURY: &str = "injury";
const XML_ATTRIBUTE_RECOVERING: &str = "recovering";

const XML_TAG_PLAYER_STATISTICS: &str = "playerStatistics";
const XML_ATTRIBUTE_CURRENT_SPPS: &str = "currentSpps";

const XML_TAG_MOVEMENT: &str = "movement";
const XML_TAG_STRENGTH: &str = "strength";
const XML_TAG_AGILITY: &str = "agility";
const XML_TAG_PASSING: &str = "passing";
const XML_TAG_ARMOUR: &str = "armour";

/// Unique player identifier (string id as in the Java model).
pub type PlayerId = String;

/// Stat code constants matching Java's PlayerStatKey ordinal.
pub const STAT_MA: u8 = 0;
pub const STAT_ST: u8 = 1;
pub const STAT_AG: u8 = 2;
pub const STAT_PA: u8 = 3;
pub const STAT_AV: u8 = 4;

/// A concrete player instance on a team.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Player {
    pub id: PlayerId,
    pub name: String,
    pub nr: i32,
    pub position_id: String,
    pub player_type: PlayerType,
    pub gender: PlayerGender,

    // Current stats (may include advancements — Java: player.getXxx())
    pub movement: i32,
    pub strength: i32,
    pub agility: i32,
    pub passing: i32,
    pub armour: i32,

    // Position base stats — never modified after creation (Java: player.getPosition().getXxx())
    #[serde(default)]
    pub position_movement: i32,
    #[serde(default)]
    pub position_strength: i32,
    #[serde(default)]
    pub position_agility: i32,
    #[serde(default)]
    pub position_passing: i32,
    #[serde(default)]
    pub position_armour: i32,
    /// Java: `player.getPosition().getCost()` — the position's hiring cost in gold. Java reaches
    /// it through the position; Rust copies it here at creation like the other position facts.
    /// Read by the heuristic agent's setup scorer ("cheap units on the line").
    #[serde(default)]
    pub position_cost: i32,
    /// Java: `player.getPosition().getTeamWithPositionId()` -- the partner position of a star
    /// pair (bb2020 Two for One, `UtilServerGame.checkForMissingPartners`). Copied at creation.
    #[serde(default)]
    pub position_team_with_position_id: Option<String>,

    /// Skills the position starts with (defined on the roster position).
    #[serde(default)]
    pub starting_skills: Vec<SkillWithValue>,
    /// Skills gained via levelling (on top of position starting skills).
    pub extra_skills: Vec<SkillWithValue>,
    /// Skills granted temporarily (cards, prayers, etc.).
    pub temporary_skills: Vec<SkillWithValue>,
    /// Java: Player.temporaryProperties — bare skill PROPERTIES granted by an enhancement
    /// source without a carrier skill (e.g. Baleful Hex grants hasToMissTurn to its target).
    /// (source, property) pairs; consulted by has_skill_property and removed with the source.
    #[serde(default)]
    pub temporary_properties: Vec<(String, String)>,
    /// Skills used this turn (reset at turn start).
    pub used_skills: HashSet<SkillId>,

    /// Java: `player.getPosition().getSkillCategories(false)` — the categories this player can take
    /// a skill from on a NORMAL roll. Java reaches them through the position; Rust's `Player` and
    /// `RosterPosition` are separate structs and the position is not reachable from the player at
    /// runtime, so `update_position` copies them here the same way it already copies `keywords`.
    /// Read by the Intensive Training prayer, which offers only skills in these categories.
    #[serde(default)]
    pub skill_categories_normal: Vec<crate::enums::SkillCategory>,

    /// Permanent serious injuries reducing stats.
    /// NOT read by the engine: Java counts nigglings from `lastingInjuries` -- use
    /// [`Player::niggling_injury_count`]. Nothing ever wrote this field, so a rostered Niggling
    /// Injury was ignored (FUMBBL 1963821).
    pub niggling_injuries: i32,
    pub stat_injuries: Vec<SeriousInjuryKind>,

    pub current_spps: i32,
    pub career_spps: i32,

    /// Whether this player's position is a thrall (Java: position.isThrall()).
    #[serde(default)]
    pub is_thrall: bool,

    /// Whether this player's position has the BIG_GUY keyword (Java: position.getKeywords().contains(BIG_GUY)).
    /// Stored here to avoid roster lookup at mechanic time.
    #[serde(default)]
    pub is_big_guy: bool,

    /// Whether this player's position has the LINEMAN keyword (Java: position.getKeywords().contains(LINEMAN)).
    /// Stored here to avoid roster lookup at mechanic time, mirroring `is_big_guy`.
    #[serde(default)]
    pub is_lineman: bool,

    /// Race identifier for Animosity checks (e.g. "Hobgoblin", "Bull Centaur").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<String>,

    /// Java: `Player.getPosition().getKeywords()` — copied from the roster position at
    /// creation time (same convention as `is_big_guy`/`is_lineman`), used by Animosity's
    /// race-matching check.
    #[serde(default)]
    pub keywords: Vec<String>,

    /// Temporary stat modifications from prayers/cards, keyed by source name for removal.
    /// Java: Player.addTemporaryModifiers(sourceName, modifiers) / removeTemporaryModifiers(sourceName).
    /// Each entry: (source_name, stat_code, delta, limit_min, limit_max). stat_code uses
    /// STAT_MA..STAT_AV constants; the limit mirrors Java's `PlayerStatLimit` carried by
    /// `TemporaryStatModifier`, with (0, 0) meaning "no limit" exactly as Java's default does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temporary_stat_mods: Vec<(String, u8, i32, i32, i32)>,

    /// Source tracking for prayer/card skill grants, keyed by source name for removal.
    /// Java: Player.addTemporarySkills(sourceName, skills) / removeTemporarySkills(sourceName).
    /// Paired with `temporary_skills` — when a skill is added via prayer, it appears in both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temporary_skill_sources: Vec<(String, SkillId)>,

    /// Java: RosterPlayer.fRecoveringInjury — the serious injury the player is recovering from (MNG).
    /// None means the player has no current MNG injury.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovering_injury: Option<SeriousInjuryKind>,

    /// Java: RosterPlayer.playerStatus — ACTIVE for registered players, JOURNEYMAN for hired-for-game players.
    #[serde(default)]
    pub player_status: PlayerStatus,

    /// True when this player has been ZAP-ped by a card; stats replaced by ZappedPosition values.
    /// Java: player instanceof ZappedPlayer check — tracked via GameState.isZapped().
    #[serde(default)]
    pub zapped: bool,

    // ── Java `RosterPlayer` fields carried for the Java JSON (BACKLOG §O replay state) ──
    /// Java: `RosterPlayer.fLastingInjuries` -- one element per Java list element, `None` where
    /// Java holds null (an injury name the game's ruleset does not know). The engine reads
    /// `stat_injuries` (filled alongside, known injuries only, as the XML load does).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lasting_injuries: Vec<Option<SeriousInjuryKind>>,
    /// Java: `RosterPlayer.fUrlPortrait`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_portrait: Option<String>,
    /// Java: `RosterPlayer.fUrlIconSet`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_icon_set: Option<String>,
    /// Java: `RosterPlayer.fNrOfIcons`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub nr_of_icons: i32,
    /// Java: `RosterPlayer.fIconSetIndex` (JSON `positionIconIndex`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub icon_set_index: i32,
    /// Java: `RosterPlayer.fSkills` may hold `null` (an unknown skill name from a newer server:
    /// `UtilJson.toEnumWithName` -> null, added as is). `extra_skills` cannot hold a null, so the
    /// Java list index of each null is kept here and `to_json_value` re-inserts it (BACKLOG §O).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown_skill_slots: Vec<usize>,
    /// Java: `RosterPlayer.skillValues` (`Map<Skill, String>`; entries with a null value exist).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skill_values_map: Vec<(SkillId, Option<String>)>,
    /// Java: `RosterPlayer.displayValues` (`Map<Skill, String>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skill_display_values_map: Vec<(SkillId, Option<String>)>,
    /// Java: `Player.temporarySkills` (`Map<String, Set<SkillWithValue>>`) as the JSON carries it,
    /// including sources with an EMPTY set. The engine reads `temporary_skills` /
    /// `temporary_skill_sources`, filled alongside at load.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temporary_skills_map: Vec<(String, Vec<SkillWithValue>)>,
    /// Java: `Player.temporaryModifiers` (`Map<String, Set<TemporaryStatModifier>>`): source ->
    /// modifier names (`TemporaryStatModifier.getName()`, decoded by
    /// `temporary_stat_modifier_for_name`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temporary_modifiers_map: Vec<(String, Vec<String>)>,
    /// Java: `Player.temporaryProperties` (`Map<String, Set<ISkillProperty>>`): source ->
    /// property names (`ISkillProperty.getName()`; the engine cache holds the property key).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temporary_properties_map: Vec<(String, Vec<String>)>,
    /// Java: `RosterPlayer.playerStatus` is null (the JSON had no `playerStatus`); Java's only
    /// reads (`isJourneyman`, `== JOURNEYMAN`) treat null like ACTIVE, which `player_status` keeps.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub player_status_null: bool,

    /// Java: `RosterPlayer.fInsideSkillList` (transient) — true while inside `<skillList>`.
    #[serde(skip)]
    pub inside_skill_list: bool,
    /// Java: `RosterPlayer.fInsideInjuryList` (transient).
    #[serde(skip)]
    pub inside_injury_list: bool,
    /// Java: `RosterPlayer.fInjuryCurrent` (transient) — recovering= attribute of `<injury>`.
    #[serde(skip)]
    pub injury_current: bool,
    /// Java: `RosterPlayer.fInsidePlayerStatistics` (transient).
    #[serde(skip)]
    pub inside_player_statistics: bool,
    /// Java: `RosterPlayer.fCurrentSkillValue` (transient) — value= attribute of `<skill>`.
    #[serde(skip)]
    pub current_skill_value: Option<String>,
}

/// Java `Player.getStatWithModifiers(stat, baseValue)` (`Player.java:245-262`).
///
/// Sums the temporary deltas onto the base, then clamps to the `PlayerStatLimit` carried by the
/// FIRST modifier for that stat. Two details are load-bearing and easy to get wrong:
///
/// * the clamp only applies when a modifier for the stat EXISTS — Java sources the limit from the
///   modifier stream, so a base stat already above the cap is never clamped down;
/// * a zero bound means "unbounded" (Java's `PlayerStatLimit(0, 0)` default), and the minimum is
///   floored at 0 rather than the limit when the BASE value is 0.
///
/// Rust previously just summed the deltas, so an Iron Man prayer pushed a BB2020 Treeman to AV 12
/// where Java caps AV at 11 (halfling bb2020 seed 9: Java `11`, Rust `12`). Invisible until
/// effective stats entered the state hash.
fn stat_with_modifiers(base: i32, mods: &[(String, u8, i32, i32, i32)], stat: u8) -> i32 {
    let mut sum = base;
    let mut limit: Option<(i32, i32)> = None;
    for (_, s, delta, min, max) in mods.iter() {
        if *s != stat {
            continue;
        }
        sum += *delta;
        if limit.is_none() {
            limit = Some((*min, *max));
        }
    }
    if let Some((min, max)) = limit {
        if max != 0 {
            sum = sum.min(max);
        }
        if min != 0 {
            sum = sum.max(if base == 0 { 0 } else { min });
        }
    }
    sum
}

/// Java `mechanics/{bb2016,mixed}/StatsMechanic.limit(PlayerStatKey)` — the bounds an edition
/// attaches to a temporary stat modifier. `(0, 0)` is Java's "no limit".
///
/// The editions genuinely differ: BB2016 bounds only AV, BB2020/BB2025 bound every stat. Applying
/// one edition's table to the other mis-clamps — a BB2016 MA-1 player with Greasy Cleats must be
/// able to reach 0, where the mixed table would floor it at 1.
pub fn stat_limit(rules: crate::enums::Rules, stat: u8) -> (i32, i32) {
    use crate::enums::Rules;
    match rules {
        // BB2016 bounds MA, ST, AG and AV alike — the Java switch falls through all four cases to
        // one PlayerStatLimit(1, 10) (`bb2016/StatsMechanic.java:44-49`). Only PA is unbounded.
        Rules::Bb2016 => match stat {
            STAT_MA | STAT_ST | STAT_AG | STAT_AV => (1, 10),
            _ => (0, 0),
        },
        _ => match stat {
            STAT_MA => (1, 9),
            STAT_ST => (1, 8),
            STAT_AG => (1, 6),
            STAT_PA => (1, 6),
            STAT_AV => (3, 11),
            _ => (0, 0),
        },
    }
}

impl Player {
    /// Java: Player.getMovementWithModifiers() — base plus temporary deltas, then clamped.
    pub fn movement_with_modifiers(&self) -> i32 {
        stat_with_modifiers(self.movement, &self.temporary_stat_mods, STAT_MA)
    }

    pub fn strength_with_modifiers(&self) -> i32 {
        stat_with_modifiers(self.strength, &self.temporary_stat_mods, STAT_ST)
    }

    pub fn agility_with_modifiers(&self) -> i32 {
        stat_with_modifiers(self.agility, &self.temporary_stat_mods, STAT_AG)
    }

    pub fn passing_with_modifiers(&self) -> i32 {
        stat_with_modifiers(self.passing, &self.temporary_stat_mods, STAT_PA)
    }

    pub fn armour_with_modifiers(&self) -> i32 {
        stat_with_modifiers(self.armour, &self.temporary_stat_mods, STAT_AV)
    }

    /// Java: Player.addTemporaryModifiers(source, modifiers) — add a temporary stat delta with NO
    /// limit. Java always attaches a `PlayerStatLimit` from the edition's `StatsMechanic`, so engine
    /// code should prefer `add_temporary_stat_mod_limited`; this remains for tests and for the
    /// handful of sources Java gives `PlayerStatLimit(0, 0)`.
    pub fn add_temporary_stat_mod(&mut self, source: &str, stat: u8, delta: i32) {
        self.add_temporary_stat_mod_limited(source, stat, delta, (0, 0));
    }

    /// Java: the same, with the `PlayerStatLimit` the edition's `StatsMechanic` attaches to the
    /// modifier. Use `stat_limit(rules, stat)` to obtain it.
    pub fn add_temporary_stat_mod_limited(&mut self, source: &str, stat: u8, delta: i32, limit: (i32, i32)) {
        // the client's `temporaryModifiersMap` (a Java HashSet per source; the modifier classes
        // have no equals, so a second instance is a second entry)
        if let Some(name) = Self::temporary_stat_modifier_name(stat, delta) {
            Self::map_entry(&mut self.temporary_modifiers_map, source).push(name);
        }
        self.add_temporary_stat_mod_cache(source, stat, delta, limit);
    }

    /// The engine-side cache of a temporary stat modifier only (the client map is already set,
    /// e.g. when decoding the Java JSON).
    pub(crate) fn add_temporary_stat_mod_cache(&mut self, source: &str, stat: u8, delta: i32, limit: (i32, i32)) {
        self.temporary_stat_mods.push((source.to_string(), stat, delta, limit.0, limit.1));
    }

    /// Java `TemporaryStatModifier.getName()`: `<STAT>-<class>` of the +1/-1 modifier classes.
    fn temporary_stat_modifier_name(stat: u8, delta: i32) -> Option<String> {
        let class = match delta {
            1 => "com.fumbbl.ffb.modifiers.TemporaryStatIncrementer",
            -1 => "com.fumbbl.ffb.modifiers.TemporaryStatDecrementer",
            _ => return None,
        };
        let key = match stat {
            STAT_MA => "MA",
            STAT_ST => "ST",
            STAT_AG => "AG",
            STAT_PA => "PA",
            STAT_AV => "AV",
            _ => return None,
        };
        Some(format!("{key}-{class}"))
    }

    /// `map.computeIfAbsent(source, new HashSet<>())` on one of the client-visible source maps.
    fn map_entry<'a, T>(map: &'a mut Vec<(String, Vec<T>)>, source: &str) -> &'a mut Vec<T> {
        if let Some(pos) = map.iter().position(|(s, _)| s == source) {
            &mut map[pos].1
        } else {
            map.push((source.to_string(), Vec::new()));
            &mut map.last_mut().expect("just pushed").1
        }
    }

    /// Java `Player.addEnhancement(name, ...)` puts `name` into ALL THREE source maps (modifiers,
    /// properties, skills) even when one of its sets is empty -- the client sees `name: []`.
    /// Call before the individual adds of an enhancement.
    pub fn begin_enhancement(&mut self, name: &str) {
        Self::map_entry(&mut self.temporary_modifiers_map, name);
        Self::map_entry(&mut self.temporary_properties_map, name);
        Self::map_entry(&mut self.temporary_skills_map, name);
    }

    /// Java: Player.removeTemporaryModifiers(source) — remove all stat mods for this source.
    pub fn remove_temporary_stat_mods(&mut self, source: &str) {
        self.temporary_stat_mods.retain(|(s, _, _, _, _)| s != source);
        self.temporary_modifiers_map.retain(|(s, _)| s != source);
    }

    /// Java `addTemporarySkills(source, skills)` with an EMPTY set: the source key alone (a card
    /// effect without skills, e.g. Poisoned, still shows as `"Poisoned": []`).
    pub fn add_temporary_skills_source(&mut self, source: &str) {
        Self::map_entry(&mut self.temporary_skills_map, source);
    }

    /// Java: Player.addTemporarySkills(source, skills) — add a skill grant tagged by source.
    pub fn add_prayer_skill(&mut self, source: &str, skill_id: SkillId, value: Option<String>) {
        // the client's `temporarySkillsMap` (SkillWithValue has no equals: no dedup)
        Self::map_entry(&mut self.temporary_skills_map, source)
            .push(SkillWithValue { skill_id, value: value.clone() });
        self.add_temporary_skill_cache(source, skill_id, value);
    }

    /// The engine-side cache of a temporary skill only (see `add_temporary_stat_mod_cache`).
    pub(crate) fn add_temporary_skill_cache(&mut self, source: &str, skill_id: SkillId, value: Option<String>) {
        self.temporary_skill_sources.push((source.to_string(), skill_id));
        self.temporary_skills.push(SkillWithValue { skill_id, value });
    }

    /// Java: Player.removeTemporarySkills(source) — remove all skills granted by this source.
    pub fn remove_prayer_skills(&mut self, source: &str) {
        self.temporary_skills_map.retain(|(s, _)| s != source);
        let to_remove: Vec<SkillId> = self.temporary_skill_sources.iter()
            .filter(|(s, _)| s == source)
            .map(|(_, id)| *id)
            .collect();
        self.temporary_skill_sources.retain(|(s, _)| s != source);
        for skill_id in to_remove {
            if let Some(pos) = self.temporary_skills.iter().position(|sw| sw.skill_id == skill_id) {
                self.temporary_skills.remove(pos);
            }
        }
    }

    /// Java: Player.addTemporaryProperties(source, properties).
    ///
    /// A property is given either as its key (the Java field name, as the engine's
    /// `NamedProperties` constants hold it) or as its Java `getName()` (as a decoded Java model
    /// change carries it). The client's `temporaryPropertiesMap` holds `getName()` -- what Java
    /// serialises ("Has To Miss Turn", not "hasToMissTurn") -- and the engine cache holds the key
    /// `has_skill_property` matches on.
    pub fn add_temporary_properties(&mut self, source: &str, properties: &[&str]) {
        use crate::model::property::NamedProperties;
        let resolved: Vec<(String, String)> = properties.iter().map(|p| {
            let key = if NamedProperties::java_name(p).is_some() { *p }
                      else { NamedProperties::key_for_java_name(p).unwrap_or(p) };
            let name = NamedProperties::java_name(key).unwrap_or(p);
            (key.to_string(), name.to_string())
        }).collect();
        // the client's `temporaryPropertiesMap` (properties are singletons: a set by identity)
        let names = Self::map_entry(&mut self.temporary_properties_map, source);
        for (_, name) in &resolved {
            if !names.iter().any(|n| n == name) {
                names.push(name.clone());
            }
        }
        for (key, _) in resolved {
            self.temporary_properties.push((source.to_string(), key));
        }
    }

    /// Java: Player.removeTemporaryProperties(source).
    pub fn remove_temporary_properties(&mut self, source: &str) {
        self.temporary_properties.retain(|(s, _)| s != source);
        self.temporary_properties_map.retain(|(s, _)| s != source);
    }

    /// Java `Player.getSource(ISkillProperty)` (:417-420): the first temporary-properties source
    /// that holds `property` (a `NamedProperties` key), or None.
    pub fn get_source(&self, property: &str) -> Option<&str> {
        self.temporary_properties.iter()
            .find(|(_, key)| key == property)
            .map(|(source, _)| source.as_str())
    }

    /// Java: Player.removeEnhancements(source) — remove all stat mods, properties AND skill
    /// grants for source.
    pub fn remove_enhancements(&mut self, source: &str) {
        self.remove_temporary_stat_mods(source);
        self.remove_temporary_properties(source);
        self.remove_prayer_skills(source);
    }

    /// Java: Player.hasActiveEnhancement(name) — `getEnhancementSources().contains(name)`, the
    /// union of the temporary modifier, skill and property source keys.
    pub fn has_active_enhancement(&self, name: &str) -> bool {
        self.temporary_modifiers_map.iter().any(|(s, _)| s == name)
            || self.temporary_properties_map.iter().any(|(s, _)| s == name)
            || self.temporary_skills_map.iter().any(|(s, _)| s == name)
            || self.temporary_stat_mods.iter().any(|(s, ..)| s == name)
            || self.temporary_skill_sources.iter().any(|(s, _)| s == name)
            || self.temporary_properties.iter().any(|(s, _)| s == name)
    }

    /// Java: Player.addEnhancement(name, enhancements, factory) for an enhancement that grants
    /// SKILLS only (`TemporaryEnhancements.withSkills`): a no-op while `name` is already active.
    pub fn add_skill_enhancement(&mut self, name: &str, skills: &[SkillId]) {
        if self.has_active_enhancement(name) {
            return;
        }
        self.begin_enhancement(name);
        for skill_id in skills {
            self.add_prayer_skill(name, *skill_id, None);
        }
    }

    pub fn all_skill_ids(&self) -> impl Iterator<Item = SkillId> + '_ {
        self.starting_skills
            .iter()
            .chain(self.extra_skills.iter())
            .chain(self.temporary_skills.iter())
            .map(|sw| sw.skill_id)
    }

    pub fn has_skill(&self, id: SkillId) -> bool {
        let has = self.all_skill_ids().any(|s| s == id);
        if has {
            crate::skill_touch::touch(id);
        }
        has
    }

    /// Java `Arrays.stream(player.getLastingInjuries()).filter(si -> si.getInjuryAttribute() ==
    /// InjuryAttribute.NI).count()` -- the count both `InjuryModifierFactory` (:70-71) and
    /// `CasualtyModifierFactory.findModifiers` take for the Niggling Injury modifiers.
    pub fn niggling_injury_count(&self) -> i32 {
        self.lasting_injuries.iter().flatten()
            .filter(|si| si.injury_attribute() == Some(crate::model::injury_attribute::InjuryAttribute::NI))
            .count() as i32
    }

    /// 1:1 translation of hasSkillProperty — checks if any of the player's skills has the given
    /// property. Java also unions Player.temporaryProperties (bare property grants).
    pub fn has_skill_property(&self, property: &str) -> bool {
        let has_skill = self.all_skill_ids().any(|id| id.properties().contains(&property));
        if has_skill {
            crate::skill_touch::touch_all(self.all_skill_ids().filter(|id| id.properties().contains(&property)));
        }
        has_skill || self.temporary_properties.iter().any(|(_, p)| p == property)
    }

    /// Edition-aware `hasSkillProperty`. Java resolves a skill's properties through the per-edition
    /// skill class, so a skill whose `postConstruct` differs between rulesets (see
    /// `SkillId::properties_for`) must be asked with the game's `Rules`. Use this wherever the
    /// caller has a `Game`; `has_skill_property` keeps the edition-agnostic union for the many call
    /// sites that do not.
    pub fn has_skill_property_in(&self, rules: crate::enums::Rules, property: &str) -> bool {
        if self.temporary_properties.iter().any(|(_, p)| p == property) {
            return true;
        }
        let has = self.all_skill_ids().any(|id| id.properties_for(rules).contains(&property));
        if has {
            crate::skill_touch::touch_all(
                self.all_skill_ids().filter(|id| id.properties_for(rules).contains(&property)),
            );
        }
        has
    }

    /// Java `Player.hasUnusedSkillProperty(property)` (Player.java:360-366): a skill (temporary
    /// ones included) that is not used and has the property, or a temporary property grant.
    pub fn has_unused_skill_property_in(&self, rules: crate::enums::Rules, property: &str) -> bool {
        self.all_skill_ids()
            .filter(|id| !self.used_skills.contains(id))
            .any(|id| id.properties_for(rules).contains(&property))
            || self.temporary_properties.iter().any(|(_, p)| p == property)
    }

    /// Java `RosterPlayer.markUsed(ISkillProperty, Game)` (upstream `ea244a6d7`, RosterPlayer.java
    /// :861-869 at 0909): the first of `getSkills()` with the property is marked used
    /// (`markUsed(skill, game)`, a no-op when it already is). Returns the skill marked.
    pub fn mark_used_property(&mut self, rules: crate::enums::Rules, property: &str) -> Option<SkillId> {
        let skill = self.get_skills().into_iter().find(|id| id.properties_for(rules).contains(&property))?;
        self.used_skills.insert(skill);
        Some(skill)
    }

    /// 1:1 translation of `UtilCards.hasUncanceledSkillWithProperty(Player, ISkillProperty)`:
    ///
    /// ```java
    /// return Arrays.stream(skills).anyMatch(skill -> skill.hasSkillProperty(property))
    ///     && Arrays.stream(skills).flatMap(skill -> skill.getSkillProperties().stream())
    ///        .noneMatch(sp -> sp instanceof CancelSkillProperty && sp.cancelsProperty(property));
    /// ```
    ///
    /// i.e. the player has the property AND no skill of theirs cancels it. Rust models Java's
    /// `CancelSkillProperty(X)` as the pseudo-property `cancelsX`, so the cancel check is a lookup
    /// for that name.
    ///
    /// This matters wherever Java calls the "uncanceled" variant: a BB2020 goblin Bombardier has
    /// `ignoreTacklezonesWhenDodging` from Stunty but its own Bombardier skill registers
    /// `CancelSkillProperty(ignoreTacklezonesWhenDodging)`, so it IS affected by tackle zones when
    /// dodging (goblin bb2020 seed 16).
    pub fn has_uncanceled_skill_property_in(&self, rules: crate::enums::Rules, property: &str) -> bool {
        if !self.has_skill_property_in(rules, property) {
            return false;
        }
        let cancel = format!("cancels{}{}", property[..1].to_uppercase(), &property[1..]);
        !self.all_skill_ids().any(|id| id.properties_for(rules).contains(&cancel.as_str()))
    }

    /// 1:1 translation of `UtilCards.hasSkillToCancelProperty(Player, ISkillProperty)`:
    ///
    /// ```java
    /// return Arrays.stream(findAllSkills(player)).flatMap(s -> s.getSkillProperties().stream())
    ///     .anyMatch(sp -> sp instanceof CancelSkillProperty && sp.cancelsProperty(property));
    /// ```
    ///
    /// Unlike `has_uncanceled_skill_property_in` this asks ONLY whether some skill cancels the
    /// property — the player need not have it. Java calls this at a dozen sites
    /// (`FoulAppearanceBehaviour`, `PilingOnBehaviour`, `StepEndBlocking`, `StepHypnoticGaze`,
    /// `StepJump`, `JumpModifierFactory`, `InjuryMechanic`, `UtilPassing`, …).
    ///
    /// Skill-touch telemetry (no game effect): like `has_skill_property_in`, a true answer records
    /// a touch of every cancelling skill -- bb2020 Defensive's ONLY live effect is this check (the
    /// Guard cancel in `ServerUtilPlayer.findBlockStrength`), so without it the ledger saw it SILENT.
    pub fn has_skill_to_cancel_property_in(&self, rules: crate::enums::Rules, property: &str) -> bool {
        let cancel = format!("cancels{}{}", property[..1].to_uppercase(), &property[1..]);
        let has = self.all_skill_ids().any(|id| id.properties_for(rules).contains(&cancel.as_str()));
        if has {
            crate::skill_touch::touch_all(
                self.all_skill_ids().filter(|id| id.properties_for(rules).contains(&cancel.as_str())),
            );
        }
        has
    }

    /// Java: getSkillWithProperty — returns the first SkillId that has the given property.
    pub fn skill_id_with_property(&self, property: &str) -> Option<SkillId> {
        let found = self.all_skill_ids().find(|id| id.properties().contains(&property));
        if let Some(id) = found {
            crate::skill_touch::touch(id);
        }
        found
    }

    /// Edition-aware `getSkillWithProperty`: Java only knows the skill class of the game's edition,
    /// so a skill whose classes register different properties per edition (Incorporeal) must be
    /// looked up through `properties_for(rules)`, not the union in `properties()`.
    pub fn skill_id_with_property_in(&self, rules: crate::enums::Rules, property: &str) -> Option<SkillId> {
        let found = self.all_skill_ids().find(|id| id.properties_for(rules).contains(&property));
        if let Some(id) = found {
            crate::skill_touch::touch(id);
        }
        found
    }

    /// Java: UtilCards.hasUnusedSkillWithProperty — true if player has a skill with the given property
    /// AND that skill has not been used this drive (not in used_skills).
    pub fn has_unused_skill_with_property(&self, property: &str) -> bool {
        let found = self
            .all_skill_ids()
            .filter(|id| id.properties().contains(&property))
            .find(|id| !self.used_skills.contains(id));
        if let Some(id) = found {
            crate::skill_touch::touch(id);
        }
        found.is_some()
    }

    /// Edition-aware `has_unused_skill_with_property` (see `has_skill_property_in`): Java resolves
    /// the property through the per-edition skill class. bb2020's `PilingOn` registers NO
    /// properties (it is not a BB2020 skill, `eligible() == false`), so a bb2020 Piling On player
    /// must never be offered the pile-on that the edition-blind union grants (§M phase 2 sweep).
    pub fn has_unused_skill_with_property_in(&self, rules: crate::enums::Rules, property: &str) -> bool {
        let found = self
            .all_skill_ids()
            .filter(|id| id.properties_for(rules).contains(&property))
            .find(|id| !self.used_skills.contains(id));
        if let Some(id) = found {
            crate::skill_touch::touch(id);
        }
        found.is_some()
    }

    /// Java: `Player.getSkillValueExcludingTemporaryOnes(Skill)` (`RosterPlayer` override) —
    /// the configured value for a non-temporary skill instance (starting or extra), e.g. the
    /// `value="goblin"` attribute on an Animosity skill entry.
    pub fn skill_value_excluding_temporary_ones(&self, skill_id: SkillId) -> Option<String> {
        self.starting_skills
            .iter()
            .chain(self.extra_skills.iter())
            .find(|sw| sw.skill_id == skill_id)
            .and_then(|sw| sw.value.clone())
    }

    /// Java: `Player.temporarySkillValues(Skill)` — the set of configured values for a skill
    /// granted temporarily (cards, prayers, etc.), excluding `None` values.
    pub fn temporary_skill_values(&self, skill_id: SkillId) -> HashSet<String> {
        self.temporary_skills
            .iter()
            .filter(|sw| sw.skill_id == skill_id)
            .filter_map(|sw| sw.value.clone())
            .collect()
    }

    /// 1:1 translation of `Player.getSkillIntValue(ISkillProperty)` =
    /// `getSkillIntValue(getSkillWithProperty(property))`: find the skill on this player that
    /// registers `property` and return its integer value (roster-assigned value across
    /// starting/extra/temporary skills, e.g. Secret Weapon's send-off penalty, Loner's roll,
    /// Dirty Player's armour bonus). Falls back to 0 when no such skill or no numeric value —
    /// the same result the previous stub gave for the no-value case.
    pub fn get_skill_int_value(&self, property: &str) -> i32 {
        let matching: Vec<&crate::model::skill_def::SkillWithValue> = self.starting_skills.iter()
            .chain(self.extra_skills.iter())
            .chain(self.temporary_skills.iter())
            .filter(|sw| sw.skill_id.properties().contains(&property))
            .collect();
        // Java: `getSkillIntValue(Skill)` hands the skill's permanent value PLUS every temporary
        // value of the same skill to `skill.evaluator().intValue(values)`. The ROLL evaluator
        // (Loner, Secret Weapon, Hypnotic Gaze, Bloodlust -- every edition's class returns
        // `SkillValueEvaluator.ROLL`) takes the MINIMUM. This only matters once one skill carries
        // two values: bb2020 Two for One grants a temporary "Loner (2+)" on top of the star's
        // permanent "Loner (4+)" (UtilServerGame.checkForMissingPartners) -> 2. §M 2b(g).
        if let Some(first) = matching.first().map(|sw| sw.skill_id) {
            let rolls: Vec<i32> = matching.iter()
                .filter(|sw| sw.skill_id == first)
                .filter_map(|sw| sw.value.as_deref()
                    .and_then(|v| v.trim().trim_end_matches('+').parse::<i32>().ok()))
                .collect();
            let roll_evaluator = matches!(first,
                SkillId::Loner | SkillId::SecretWeapon | SkillId::HypnoticGaze | SkillId::BloodLust);
            if roll_evaluator && rolls.len() > 1 {
                return *rolls.iter().min().unwrap();
            }
        }
        matching.iter()
            .find_map(|sw| sw.value.as_deref()
                .and_then(|v| v.trim().trim_end_matches('+').parse::<i32>().ok()))
            // Java: `intValue != null ? intValue : skill.getDefaultSkillValue()` — a skill
            // carried WITHOUT a roster value falls back to its class constructor default.
            // Returning a bare 0 made bb2025's valueless "Loner" (the chaos_pact big guys)
            // auto-pass every Loner check: Java's mixed/Loner defaults to 4, its roll of 3
            // FAILED and the dodge was never re-rolled, while Rust re-rolled it
            // (chaos_pact bb2025 seed 2 i=10, the troll's dodge — pos 24 Loner=3).
            .unwrap_or_else(|| matching.first()
                .map(|sw| sw.skill_id.default_skill_value())
                .unwrap_or(0))
    }

    /// Java: Player.getSkillIntValue(Skill) — the numeric value attached to a specific skill on this
    /// player (e.g. Bloodlust's roll rating), falling back to the skill's default when the roster
    /// provides no value. Reads the SkillWithValue across starting/extra/temporary skills; the stored
    /// value string may be a bare number or a roll like "3+" (the trailing '+' is stripped).
    pub fn get_skill_value_int(&self, skill_id: SkillId, default: i32) -> i32 {
        self.starting_skills.iter()
            .chain(self.extra_skills.iter())
            .chain(self.temporary_skills.iter())
            .find(|sw| sw.skill_id == skill_id)
            .and_then(|sw| sw.value.as_deref())
            .and_then(|v| v.trim().trim_end_matches('+').parse::<i32>().ok())
            .unwrap_or(default)
    }

    /// 1:1 translation of `Player.canBeThrown()` — true if the player has `canBeThrown`, or has
    /// `canBeThrownIfStrengthIs3orLess` and ST<=3.
    ///
    /// Takes `rules` where Java takes none. Java's `Player` holds the PER-EDITION skill objects, so
    /// `hasSkillProperty` there is already edition-resolved; Rust's `has_skill_property` answers
    /// from the edition-agnostic UNION, and Right Stuff is precisely the skill whose properties
    /// differ by edition (bb2016/bb2025 register `canBeThrown`, bb2020 registers
    /// `canBeThrownIfStrengthIs3orLess`). Asked against the union, a BB2020 Right Stuff player
    /// answered `true` at ANY strength, because the union carries bb2025's unconditional
    /// `canBeThrown` — dropping BB2020's ST<=3 restriction entirely. That went unnoticed for as
    /// long as it did only because no BB2020 game ever reached a throw: the parity harness filtered
    /// its own candidate list on the raw `canBeThrown` property, found nobody, and never threw.
    pub fn can_be_thrown(&self, rules: crate::enums::Rules) -> bool {
        self.has_skill_property_in(rules, NamedProperties::CAN_BE_THROWN)
            || (self.has_skill_property_in(rules, NamedProperties::CAN_BE_THROWN_IF_STRENGTH_IS_3_OR_LESS)
                && self.strength_with_modifiers() <= 3)
    }

    /// 1:1 translation of isJourneyman — true if the player has journeyman status (borrowed for the drive).
    pub fn is_journeyman(&self) -> bool { self.player_status == PlayerStatus::JOURNEYMAN }

    /// Java: player instanceof ZappedPlayer — true when this player was ZAP-ped this drive.
    pub fn is_zapped(&self) -> bool { self.zapped }

    /// Java: RosterPlayer.resetUsedSkills — removes from used_skills all entries with the given usage type.
    pub fn reset_used_skills(&mut self, usage_type: crate::enums::SkillUsageType) {
        self.used_skills.retain(|id| id.usage_type() != usage_type);
    }

    /// `reset_used_skills` with the edition's usage types (`SkillId::usage_type_for`).
    pub fn reset_used_skills_in(&mut self, usage_type: crate::enums::SkillUsageType, rules: crate::enums::Rules) {
        self.used_skills.retain(|id| id.usage_type_for(rules) != usage_type);
    }

    /// Java: RosterPlayer.setPlayerStatus
    pub fn set_player_status(&mut self, status: PlayerStatus) { self.player_status = status; }

    /// Java: RosterPlayer.getPlayerStatus
    pub fn get_player_status(&self) -> PlayerStatus { self.player_status }

    /// Java: RosterPlayer.addSkill — adds to extra_skills if not already present.
    pub fn add_skill(&mut self, skill_id: SkillId) {
        if !self.has_skill(skill_id) {
            self.extra_skills.push(SkillWithValue { skill_id, value: None });
        }
    }

    /// Java: RosterPlayer.removeSkill — removes from extra_skills.
    pub fn remove_skill(&mut self, skill_id: SkillId) {
        if let Some(pos) = self.extra_skills.iter().position(|sw| sw.skill_id == skill_id) {
            self.extra_skills.remove(pos);
        }
    }

    /// Java: RosterPlayer.getSkills — all skills (starting + extra).
    pub fn get_skills(&self) -> Vec<SkillId> {
        self.starting_skills.iter().chain(self.extra_skills.iter()).map(|sw| sw.skill_id).collect()
    }

    /// Construct a new player instance from a roster position template.
    pub fn from_position(id: impl Into<String>, name: impl Into<String>, nr: i32, pos: &RosterPosition) -> Self {
        Player {
            id: id.into(),
            name: name.into(),
            nr,
            position_id: pos.id.clone(),
            skill_categories_normal: pos.skill_categories_normal.clone(),
            player_type: pos.player_type,
            gender: pos.gender,
            movement: pos.movement,
            strength: pos.strength,
            agility: pos.agility,
            passing: pos.passing,
            armour: pos.armour,
            position_movement: pos.movement,
            position_strength: pos.strength,
            position_agility: pos.agility,
            position_passing: pos.passing,
            position_armour: pos.armour,
            position_cost: pos.cost,
            position_team_with_position_id: pos.team_with_position_id.clone(),
            starting_skills: pos.skills.clone(),
            extra_skills: vec![],
            temporary_skills: vec![],
            temporary_properties: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            // Java `position.isThrall()` (RosterPosition.java:360-362: the tag OR the keyword).
            is_thrall: pos.thrall(),
            is_big_guy: pos.is_big_guy,
            is_lineman: pos.is_lineman,
            race: pos.race.clone(),
            keywords: pos.keywords.clone(),
            temporary_stat_mods: vec![],
            temporary_skill_sources: vec![],
            recovering_injury: None,
            player_status: PlayerStatus::ACTIVE,
            zapped: false,
            inside_skill_list: false,
            inside_injury_list: false,
            injury_current: false,
            inside_player_statistics: false,
            current_skill_value: None, ..Default::default()
        }
    }

    /// Java: `RosterPlayer.updatePosition(RosterPosition, IFactorySource, long)`, called from
    /// `Team.updateRoster` once a team's roster has been resolved (e.g. after XML-loading a
    /// standalone-mode team). Bounded scope: applies stat/skill resolution from the roster
    /// position; does not replay `PlayerModifier`/skill-behaviour effects (those apply once
    /// the player enters an active game, at a different layer, not at roster-load time).
    pub fn update_position(&mut self, position: Option<&RosterPosition>) {
        let Some(position) = position else { return };
        self.position_id = position.id.clone();
        self.movement = position.movement;
        self.strength = position.strength;
        self.agility = position.agility;
        self.passing = position.passing;
        self.armour = position.armour;
        self.position_movement = position.movement;
        self.position_strength = position.strength;
        self.position_agility = position.agility;
        self.position_passing = position.passing;
        self.position_armour = position.armour;
        self.position_cost = position.cost;
        self.is_thrall = position.thrall();
        self.is_big_guy = position.is_big_guy;
        self.is_lineman = position.is_lineman;
        self.race = position.race.clone();
        self.keywords = position.keywords.clone();
        self.skill_categories_normal = position.skill_categories_normal.clone();
        for sw in &position.skills {
            self.add_skill(sw.skill_id);
        }
    }
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

/// Java `String.split("_")` for the `JsonSkillWithValuesMapOption` entries: trailing empty
/// strings removed; an empty input yields `[""]`; an input of only separators yields `[]`.
fn java_split_underscore(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return vec![""];
    }
    let mut parts: Vec<&str> = s.split('_').collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

/// The JSON object at `key` if the option is defined AND holds an object (every Java map option
/// in `RosterPlayer` reads `isDefinedIn` + `instanceof JsonObject`, else an empty map).
fn json_map<'a>(o: &'a java_json::JsonObject, key: &str) -> Option<&'a java_json::JsonObject> {
    o.get(key).and_then(Value::as_object)
}

/// Java `toEnumWithName(skillFactory, value)` for one array element: JSON null -> null.
fn skill_element(rules: Rules, what: &str, element: &Value) -> Result<Option<SkillId>, String> {
    match element {
        Value::Null => Ok(None),
        Value::String(name) => Ok(SkillFactory::for_name_in(rules, name)),
        other => Err(format!("{what}: asString on {other}")),
    }
}

impl Player {
    /// Java: `Player.getFrom(source, json)` = `createPlayer` (a `ZappedPlayer` for
    /// `playerKind == "zappedPlayer"`, else a `RosterPlayer`) + `RosterPlayer.initFrom` (BACKLOG §O
    /// replay JSON), on a freshly constructed player. `Err` where Java throws and where the Rust
    /// struct cannot hold the Java value (null id/name/type/gender, an unknown used skill, an
    /// unknown temporary skill -- its later `toJsonValue` NPEs in Java --, an unknown temporary
    /// stat modifier name). A zapped player (`{"playerKind":"zappedPlayer","player":{..}}`,
    /// ZappedPlayer :264-269 / :337-340) is refused: Rust keeps the original in
    /// `Game::zapped_players`, so the wrapper belongs to the game's JSON (FINISH_BACKLOG R4.4,
    /// known gap; Zap exists only in bb2016 cards and the bb2020 wizard, not on the BB2025 server).
    pub fn init_from(&mut self, rules: Rules, json_value: &Value) -> Result<(), String> {
        let o = java_json::to_json_object(json_value)?;
        if java_json::get_string(o, "playerKind")?.as_deref() == Some("zappedPlayer") {
            return Err("Player: ZappedPlayer JSON is not ported yet".into());
        }
        self.id = java_json::get_string(o, "playerId")?.ok_or("Player: null playerId")?;
        self.nr = java_json::get_int(o, "playerNr")?;
        self.position_id = java_json::get_string(o, "positionId")?.ok_or("Player: null positionId")?;
        self.name = java_json::get_string(o, "playerName")?.ok_or("Player: null playerName")?;
        self.gender = PlayerGenderFactory::default()
            .for_name(java_json::get_enum_name(o, "playerGender")?.unwrap_or(""))
            .ok_or("Player: null playerGender")?;
        self.player_type = PlayerTypeFactory::default()
            .for_name(java_json::get_enum_name(o, "playerType")?.unwrap_or(""))
            .ok_or("Player: null playerType")?;

        self.movement = java_json::get_int(o, "movement")?;
        self.strength = java_json::get_int(o, "strength")?;
        self.agility = java_json::get_int(o, "agility")?;
        self.passing = java_json::get_int(o, "passing")?;
        self.armour = java_json::get_int(o, "armour")?;

        self.lasting_injuries.clear();
        let lasting = java_json::get_array(o, "lastingInjuries")?.ok_or("Player: lastingInjuries is null (Java NPE)")?;
        for element in lasting {
            let injury = match element {
                Value::Null => None,
                Value::String(name) => serious_injury_factory::for_name_in(rules, name).map(|i| i.to_kind()),
                other => return Err(format!("Player lastingInjuries: asString on {other}")),
            };
            self.lasting_injuries.push(injury);
        }
        // Rust-only engine cache, as the XML load fills it.
        self.stat_injuries = self.lasting_injuries.iter().flatten().copied().collect();
        self.recovering_injury = java_json::get_enum_name(o, "recoveringInjury")?
            .and_then(|name| serious_injury_factory::for_name_in(rules, name))
            .map(|i| i.to_kind());

        self.url_portrait = java_json::get_string(o, "urlPortrait")?;
        self.url_icon_set = java_json::get_string(o, "urlIconSet")?;
        self.nr_of_icons = java_json::get_int(o, "nrOfIcons")?;
        self.icon_set_index = java_json::get_int(o, "positionIconIndex")?;

        self.starting_skills.clear();
        self.extra_skills.clear();
        self.unknown_skill_slots.clear();
        let skill_array = java_json::get_array(o, "skillArray")?.ok_or("Player: skillArray is null (Java NPE)")?;
        for (i, element) in skill_array.iter().enumerate() {
            match skill_element(rules, "Player skillArray", element)? {
                Some(skill_id) => self.extra_skills.push(SkillWithValue::new(skill_id)),
                None => self.unknown_skill_slots.push(i),
            }
        }

        // JsonTemporaryModifiersMapOption / JsonSkillWithValuesMapOption / JsonSkillPropertiesMapOption.
        self.temporary_modifiers_map.clear();
        if let Some(map) = json_map(o, "temporaryModifiersMap") {
            for (source, array_value) in map {
                let Some(array) = array_value.as_array() else { continue };
                let mut names = Vec::new();
                for value in array {
                    let name = value.as_str().ok_or_else(|| format!("Player temporaryModifiersMap: asString on {value}"))?;
                    Self::temporary_stat_modifier_for_name(name)?;
                    names.push(name.to_string());
                }
                self.temporary_modifiers_map.push((source.clone(), names));
            }
        }
        self.temporary_skills_map.clear();
        if let Some(map) = json_map(o, "temporarySkillsMap") {
            for (source, array_value) in map {
                let Some(array) = array_value.as_array() else { continue };
                let mut skills = Vec::new();
                for value in array {
                    let text = value.as_str().ok_or_else(|| format!("Player temporarySkillsMap: asString on {value}"))?;
                    let parts = java_split_underscore(text);
                    let first = parts.first().ok_or_else(|| format!("Player temporarySkillsMap: {text:?} splits to nothing (Java AIOOBE)"))?;
                    let skill_id = SkillFactory::for_name_in(rules, first)
                        .ok_or_else(|| format!("Player temporarySkillsMap: unknown skill {first:?} (Java NPE on write)"))?;
                    skills.push(SkillWithValue { skill_id, value: parts.get(1).map(|v| v.to_string()) });
                }
                self.temporary_skills_map.push((source.clone(), skills));
            }
        }
        // JsonSkillPropertiesMapOption: source -> the properties' names (`factory.forName(name)`;
        // a set, so a repeated name counts once). The names are kept as written: an unknown name
        // would be a null element in Java, which only fails when the player is written again.
        self.temporary_properties_map.clear();
        self.temporary_properties.clear();
        if let Some(map) = json_map(o, "temporaryPropertiesMap") {
            for (source, array_value) in map {
                let Some(array) = array_value.as_array() else { continue };
                let mut names: Vec<String> = Vec::new();
                for value in array {
                    let name = value.as_str().ok_or_else(|| format!("Player temporaryPropertiesMap: asString on {value}"))?;
                    if !names.iter().any(|n| n == name) {
                        names.push(name.to_string());
                        // the engine cache holds the property KEY has_skill_property matches on
                        let key = crate::model::property::NamedProperties::key_for_java_name(name).unwrap_or(name);
                        self.temporary_properties.push((source.clone(), key.to_string()));
                    }
                }
                self.temporary_properties_map.push((source.clone(), names));
            }
        }
        // Rust-only engine caches of the temporary skills.
        self.temporary_skills.clear();
        self.temporary_skill_sources.clear();
        let grants: Vec<(String, SkillWithValue)> = self
            .temporary_skills_map
            .iter()
            .flat_map(|(source, skills)| skills.iter().map(move |sw| (source.clone(), sw.clone())))
            .collect();
        for (source, sw) in grants {
            self.add_temporary_skill_cache(&source, sw.skill_id, sw.value);
        }
        // ... and of the temporary stat modifiers (limit = the edition's `StatsMechanic.limit`).
        self.temporary_stat_mods.clear();
        let modifiers: Vec<(String, String)> = self
            .temporary_modifiers_map
            .iter()
            .flat_map(|(source, names)| names.iter().map(move |n| (source.clone(), n.clone())))
            .collect();
        for (source, name) in modifiers {
            let (stat, delta) = Self::temporary_stat_modifier_for_name(&name)?;
            self.add_temporary_stat_mod_cache(&source, stat, delta, stat_limit(rules, stat));
        }

        self.skill_values_map = Self::skill_values_from(rules, o, "skillValuesMap")?;
        self.skill_display_values_map = Self::skill_values_from(rules, o, "skillDisplayValuesMap")?;

        // PlayerStatus.forName: null/empty -> null, else valueOf(upper case) or null.
        let status = java_json::get_string(o, "playerStatus")?
            .filter(|s| !s.is_empty())
            .and_then(|s| PlayerStatus::for_name(&s));
        self.player_status = status.unwrap_or(PlayerStatus::ACTIVE);
        self.player_status_null = status.is_none();

        if let Some(used) = java_json::get_array(o, "usedSkills")? {
            for element in used {
                let skill_id = skill_element(rules, "Player usedSkills", element)?
                    .ok_or_else(|| format!("Player usedSkills: null/unknown skill {element}"))?;
                self.used_skills.insert(skill_id);
            }
        }
        Ok(())
    }

    /// Java: `TemporaryStatModifierFactory.forName(name)` -- `name.split("-")` = `<PlayerStatKey>`
    /// and the modifier's canonical class name, instantiated by reflection. The only
    /// `TemporaryStatModifier` subclasses are the incrementer (+1) and the decrementer (-1); any other
    /// class, a bad key or a missing separator throws in Java. Returns (stat code, delta); the name
    /// itself is what `getName()` writes back.
    pub(crate) fn temporary_stat_modifier_for_name(name: &str) -> Result<(u8, i32), String> {
        let parts: Vec<&str> = name.split('-').collect();
        let class = parts.get(1).ok_or_else(|| format!("TemporaryStatModifierFactory: {name:?} has no class part"))?;
        let delta = match *class {
            "com.fumbbl.ffb.modifiers.TemporaryStatIncrementer" => 1,
            "com.fumbbl.ffb.modifiers.TemporaryStatDecrementer" => -1,
            other => return Err(format!("TemporaryStatModifierFactory: no modifier class {other:?}")),
        };
        let stat = match parts[0] {
            "MA" => STAT_MA,
            "ST" => STAT_ST,
            "AG" => STAT_AG,
            "PA" => STAT_PA,
            "AV" => STAT_AV,
            other => return Err(format!("TemporaryStatModifierFactory: PlayerStatKey.valueOf({other:?}) throws")),
        };
        Ok((stat, delta))
    }

    /// `JsonSkillValuesMapOption.getFrom`: skill name -> value (JSON null -> null). An unknown
    /// name is a NULL KEY in Java, which `addTo` skips and nothing reads -- not kept.
    fn skill_values_from(rules: Rules, o: &java_json::JsonObject, key: &str) -> Result<Vec<(SkillId, Option<String>)>, String> {
        let mut out: Vec<(SkillId, Option<String>)> = Vec::new();
        if let Some(map) = json_map(o, key) {
            for (name, value) in map {
                let value = match value {
                    Value::Null => None,
                    Value::String(s) => Some(s.clone()),
                    other => return Err(format!("Player {key}: asString on {other}")),
                };
                let Some(skill_id) = SkillFactory::for_name_in(rules, name) else { continue };
                match out.iter_mut().find(|(s, _)| *s == skill_id) {
                    Some(entry) => entry.1 = value,
                    None => out.push((skill_id, value)),
                }
            }
        }
        Ok(out)
    }

    /// Java: `RosterPlayer.updatePosition(position, updateStats = false, ..)` -- what
    /// `Team.initFrom`'s `updateRoster(roster, false, ..)` does to each player: position id, the
    /// type if unset (never: `init_from` refuses a null type), the icon index if negative. Plus the
    /// Rust-only position caches the engine reads instead of `player.getPosition()` (the same
    /// copies `update_position` makes; no Java-visible field changes).
    pub fn update_position_json(&mut self, position: Option<&mut RosterPosition>) {
        let Some(position) = position else { return };
        self.position_id = position.id.clone();
        if self.icon_set_index < 0 {
            self.icon_set_index = position.find_next_icon_set_index();
        }
        self.position_movement = position.movement;
        self.position_strength = position.strength;
        self.position_agility = position.agility;
        self.position_passing = position.passing;
        self.position_armour = position.armour;
        self.position_cost = position.cost;
        self.position_team_with_position_id = position.team_with_position_id.clone();
        self.is_thrall = position.thrall();
        self.is_big_guy = position.is_big_guy;
        self.is_lineman = position.is_lineman;
        self.race = position.race.clone();
        self.keywords = position.keywords.clone();
        self.skill_categories_normal = position.skill_categories_normal.clone();
        // Engine cache of Java `getSkillValueExcludingTemporaryOnes`: the player's own value, else
        // the position's.
        for sw in &mut self.extra_skills {
            let own = self.skill_values_map.iter().find(|(s, _)| *s == sw.skill_id).and_then(|(_, v)| v.clone());
            sw.value = own.or_else(|| position.skills.iter().find(|p| p.skill_id == sw.skill_id).and_then(|p| p.value.clone()));
        }
    }

    /// Java: `RosterPlayer.addSkill(skill)` on `fSkills` (= `extra_skills` for a JSON-loaded
    /// player): a STAT_INCREASE / STAT_DECREASE skill is always appended (the only such classes
    /// are the five `*Increase` skills), any other skill only when not yet in the list.
    fn java_add_skill(&mut self, skill_id: SkillId) {
        let stat_change = matches!(
            skill_id,
            SkillId::MovementIncrease
                | SkillId::StrengthIncrease
                | SkillId::AgilityIncrease
                | SkillId::PassingIncrease
                | SkillId::ArmourIncrease
        );
        if stat_change || !self.extra_skills.iter().any(|sw| sw.skill_id == skill_id) {
            self.extra_skills.push(SkillWithValue::new(skill_id));
        }
    }

    /// Java: `RosterPlayer.updatePosition(position, updateStats = true, factorySource, gameId)`
    /// (BACKLOG §O: `ClientCommandHandlerAddPlayer` for a new player). Position id, type if unset,
    /// icon index if negative, then the position's stats, `addSkill` of every position skill, the
    /// skills' `PlayerModifier`s -- none: no common `Skill` registers one, and the stat-increase
    /// `SkillBehaviour` modifiers exist only once `UtilSkillBehaviours.registerBehaviours` ran, which
    /// the replay JVM never calls --, then the lasting injuries through the ruleset's
    /// `StatsMechanic` (`statCanBeReducedByInjury(old, current)` against the stats as they were
    /// before the injury loop).
    pub fn update_position_with_stats(&mut self, rules: Rules, position: Option<&mut RosterPosition>) -> Result<(), String> {
        let Some(position) = position else { return Ok(()) };
        self.movement = position.movement;
        self.strength = position.strength;
        self.agility = position.agility;
        self.passing = position.passing;
        self.armour = position.armour;
        let position_skills: Vec<SkillId> = position.skills.iter().map(|sw| sw.skill_id).collect();
        for skill_id in position_skills {
            self.java_add_skill(skill_id);
        }
        // position id, icon index (the position's counter advances), engine caches incl. the
        // skill-value cache of the skills just added.
        self.update_position_json(Some(position));

        let (old_ma, old_av, old_ag, old_st, old_pa) = (self.movement, self.armour, self.agility, self.strength, self.passing);
        let bb2016 = rules == Rules::Bb2016;
        // bb2016: (original - current) < 2; mixed: always.
        let can_reduce = |original: i32, current: i32| !bb2016 || (original - current) < 2;
        // applyLastingInjury: bb2016 max(v - 1, min) for every key; mixed AG/PA min(v + 1, max),
        // the rest max(v - 1, min).
        let apply = |value: i32, stat: u8| {
            let (min, max) = stat_limit(rules, stat);
            if !bb2016 && (stat == STAT_AG || stat == STAT_PA) { (value + 1).min(max) } else { (value - 1).max(min) }
        };
        use crate::model::injury_attribute::InjuryAttribute;
        use crate::model::serious_injury::SeriousInjury;
        let injuries: Vec<SeriousInjuryKind> = self.lasting_injuries.iter().flatten().copied().collect();
        for kind in injuries {
            let name = serious_injury_factory::name_of_kind_in(rules, kind)
                .ok_or_else(|| format!("Player {}: {kind:?} is not a {} injury", self.id, rules.name()))?;
            let injury = serious_injury_factory::for_name_in(rules, &name)
                .ok_or_else(|| format!("Player {}: no {} injury {name:?}", self.id, rules.name()))?;
            match injury.get_injury_attribute() {
                Some(InjuryAttribute::MA) if can_reduce(old_ma, self.movement) => self.movement = apply(self.movement, STAT_MA),
                Some(InjuryAttribute::AV) if can_reduce(old_av, self.armour) => self.armour = apply(self.armour, STAT_AV),
                Some(InjuryAttribute::AG) if can_reduce(old_ag, self.agility) => self.agility = apply(self.agility, STAT_AG),
                Some(InjuryAttribute::ST) if can_reduce(old_st, self.strength) => self.strength = apply(self.strength, STAT_ST),
                Some(InjuryAttribute::PA) if can_reduce(old_pa, self.passing) => self.passing = apply(self.passing, STAT_PA),
                _ => {}
            }
        }
        Ok(())
    }

    /// Java: `RosterPlayer.init(RosterPlayer other, source)` (`ClientCommandHandlerAddPlayer` for a
    /// player the team already has): stats, lasting injuries (nulls skipped), recovering injury,
    /// portrait / icon set / icon count, `fSkills` rebuilt through `addSkill` (nulls skipped) and the
    /// player status. Id, nr, name, position and the temporary maps stay.
    pub fn init_roster_player(&mut self, other: &Player) {
        self.movement = other.movement;
        self.strength = other.strength;
        self.agility = other.agility;
        self.passing = other.passing;
        self.armour = other.armour;
        self.lasting_injuries = other.lasting_injuries.iter().flatten().map(|k| Some(*k)).collect();
        self.stat_injuries = self.lasting_injuries.iter().flatten().copied().collect();
        self.recovering_injury = other.recovering_injury;
        self.url_portrait = other.url_portrait.clone();
        self.url_icon_set = other.url_icon_set.clone();
        self.nr_of_icons = other.nr_of_icons;
        let old_values: Vec<(SkillId, Option<String>)> =
            self.extra_skills.iter().chain(self.starting_skills.iter()).map(|sw| (sw.skill_id, sw.value.clone())).collect();
        self.extra_skills.clear();
        self.starting_skills.clear();
        self.unknown_skill_slots.clear();
        // other.getSkills(): Java fSkills; for a JSON-decoded player = extra_skills (+ nulls).
        let skills: Vec<SkillId> = other.extra_skills.iter().map(|sw| sw.skill_id).collect();
        for skill_id in skills {
            self.java_add_skill(skill_id);
        }
        // Engine cache of the skill values (no Java field): the old cached value of the same skill
        // (= own value, else the position's), else the player's own value.
        for sw in &mut self.extra_skills {
            let own = self.skill_values_map.iter().find(|(s, _)| *s == sw.skill_id).and_then(|(_, v)| v.clone());
            sw.value = own.or_else(|| old_values.iter().find(|(s, _)| *s == sw.skill_id).and_then(|(_, v)| v.clone()));
        }
        self.player_status = other.player_status;
        self.player_status_null = other.player_status_null;
    }

    /// Java: `RosterPlayer.toJsonValue()` (BACKLOG §O). `skillArray` = Java `fSkills`: for a JSON
    /// loaded player exactly `extra_skills` with the nulls back in place; for an engine-built
    /// player Java's `fSkills` is its own skills then the position's (`addSkill`), which is
    /// `extra_skills` then the `starting_skills` not already present.
    pub fn to_json_value(&self, rules: Rules) -> Result<Value, String> {
        let skill_name = |id: SkillId| -> Result<&'static str, String> {
            SkillFactory::name_in(rules, id).ok_or_else(|| format!("Player {}: {id:?} is not a {} skill", self.id, rules.name()))
        };
        let injury_name = |kind: SeriousInjuryKind| -> Result<Value, String> {
            serious_injury_factory::name_of_kind_in(rules, kind)
                .map(Value::from)
                .ok_or_else(|| format!("Player {}: {kind:?} is not a {} injury", self.id, rules.name()))
        };
        let s = |v: &Option<String>| java_json::string_or_null(v.as_deref());
        let mut o = java_json::JsonObject::new();
        o.insert("playerKind".into(), Value::from("rosterPlayer"));
        o.insert("playerId".into(), Value::from(self.id.clone()));
        o.insert("playerNr".into(), Value::from(self.nr));
        o.insert("positionId".into(), Value::from(self.position_id.clone()));
        o.insert("playerName".into(), Value::from(self.name.clone()));
        o.insert("playerGender".into(), Value::from(self.gender.name()));
        o.insert("playerType".into(), Value::from(self.player_type.name()));
        o.insert("movement".into(), Value::from(self.movement));
        o.insert("strength".into(), Value::from(self.strength));
        o.insert("agility".into(), Value::from(self.agility));
        o.insert("passing".into(), Value::from(self.passing));
        o.insert("armour".into(), Value::from(self.armour));

        let lasting = self
            .lasting_injuries
            .iter()
            .map(|i| i.map_or(Ok(Value::Null), injury_name))
            .collect::<Result<Vec<_>, _>>()?;
        o.insert("lastingInjuries".into(), Value::Array(lasting));
        o.insert("recoveringInjury".into(), self.recovering_injury.map_or(Ok(Value::Null), injury_name)?);

        o.insert("urlPortrait".into(), s(&self.url_portrait));
        o.insert("urlIconSet".into(), s(&self.url_icon_set));
        o.insert("nrOfIcons".into(), Value::from(self.nr_of_icons));
        o.insert("positionIconIndex".into(), Value::from(self.icon_set_index));

        let mut skills: Vec<Value> = Vec::new();
        for sw in &self.extra_skills {
            skills.push(Value::from(skill_name(sw.skill_id)?));
        }
        for sw in &self.starting_skills {
            if !self.extra_skills.iter().any(|e| e.skill_id == sw.skill_id) {
                skills.push(Value::from(skill_name(sw.skill_id)?));
            }
        }
        for &slot in &self.unknown_skill_slots {
            if slot > skills.len() {
                return Err(format!("Player {}: unknown skill slot {slot} beyond the skill list", self.id));
            }
            skills.insert(slot, Value::Null);
        }
        o.insert("skillArray".into(), Value::Array(skills));

        let mut temporary_skills = java_json::JsonObject::new();
        for (source, set) in &self.temporary_skills_map {
            let mut array = Vec::new();
            for sw in set {
                let mut text = skill_name(sw.skill_id)?.to_string();
                if let Some(v) = &sw.value {
                    text.push('_');
                    text.push_str(v);
                }
                array.push(Value::from(text));
            }
            temporary_skills.insert(source.clone(), Value::Array(array));
        }
        o.insert("temporarySkillsMap".into(), Value::Object(temporary_skills));
        let name_sets = |map: &Vec<(String, Vec<String>)>| {
            Value::Object(
                map.iter()
                    .map(|(source, names)| (source.clone(), Value::Array(names.iter().map(|n| Value::from(n.clone())).collect())))
                    .collect(),
            )
        };
        o.insert("temporaryModifiersMap".into(), name_sets(&self.temporary_modifiers_map));
        o.insert("temporaryPropertiesMap".into(), name_sets(&self.temporary_properties_map));
        let values_map = |map: &Vec<(SkillId, Option<String>)>| -> Result<Value, String> {
            let mut out = java_json::JsonObject::new();
            for (id, v) in map {
                out.insert(skill_name(*id)?.to_string(), s(v));
            }
            Ok(Value::Object(out))
        };
        o.insert("skillValuesMap".into(), values_map(&self.skill_values_map)?);
        o.insert("skillDisplayValuesMap".into(), values_map(&self.skill_display_values_map)?);

        if !self.player_status_null {
            o.insert("playerStatus".into(), Value::from(self.player_status.get_name()));
        }
        let used = self.used_skills.iter().map(|id| skill_name(*id).map(Value::from)).collect::<Result<Vec<_>, _>>()?;
        o.insert("usedSkills".into(), Value::Array(used));
        Ok(Value::Object(o))
    }
}

impl IXmlReadable for Player {
    /// Java: `RosterPlayer.startXmlElement(Game, String, Attributes)`.
    fn start_xml_element(&mut self, _game: Option<&Game>, tag: &str, atts: &XmlAttributes) -> Option<Box<dyn IXmlReadable>> {
        if self.inside_skill_list {
            if tag == XML_TAG_SKILL {
                self.current_skill_value = get_string_attribute(atts, XML_ATTRIBUTE_VALUE).filter(|v| !v.is_empty());
                // Java also tracks `currentDisplayValue` (displayValueAs=) — cosmetic, discarded.
            }
        } else if self.inside_injury_list {
            if tag == XML_TAG_INJURY {
                self.injury_current = get_boolean_attribute(atts, XML_ATTRIBUTE_RECOVERING);
            }
        } else {
            if tag == XML_TAG {
                if let Some(id) = get_string_attribute(atts, XML_ATTRIBUTE_ID) {
                    self.id = id;
                }
                self.nr = get_int_attribute(atts, XML_ATTRIBUTE_NR);
                if let Some(status) = get_string_attribute(atts, XML_ATTRIBUTE_STATUS).and_then(|s| PlayerStatus::for_name(&s)) {
                    self.player_status = status;
                }
                // Java: `iconSetIndex=` attribute — cosmetic client-rendering data, discarded.
            }
            if tag == XML_TAG_INJURY_LIST {
                self.inside_injury_list = true;
            }
            // Java: `<iconSet size=...>` — cosmetic, no field here; discarded.
            if tag == XML_TAG_SKILL_LIST {
                self.inside_skill_list = true;
            }
            if tag == XML_TAG_PLAYER_STATISTICS {
                self.current_spps = get_int_attribute_or(atts, XML_ATTRIBUTE_CURRENT_SPPS, 0);
                self.inside_player_statistics = true;
            }
        }
        None
    }

    /// Java: `RosterPlayer.endXmlElement(Game, String, String)`.
    fn end_xml_element(&mut self, game: Option<&Game>, tag: &str, value: &str) -> bool {
        let complete = tag == XML_TAG;
        if !complete {
            if self.inside_skill_list {
                if tag == XML_TAG_SKILL_LIST {
                    self.inside_skill_list = false;
                }
                if tag == XML_TAG_SKILL {
                    // Java: `game.getRules().getFactory(SKILL).forName(pValue)` -- a skill the
                    // game's ruleset does not know is null and dropped. Without a game (cache
                    // skeleton parsing) every known skill is kept.
                    let skill = SkillFactory::new().for_name(value).filter(|id| {
                        game.map_or(true, |g| SkillFactory::name_in(g.rules, *id).is_some())
                    });
                    if let Some(skill_id) = skill {
                        let sw = match self.current_skill_value.take() {
                            Some(v) => SkillWithValue::with_value(skill_id, v),
                            None => SkillWithValue::new(skill_id),
                        };
                        self.extra_skills.push(sw);
                    }
                }
            } else if self.inside_injury_list {
                if tag == XML_TAG_INJURY_LIST {
                    self.inside_injury_list = false;
                }
                if tag == XML_TAG_INJURY {
                    // Java: `((SeriousInjuryFactory) game.getFactory(SERIOUS_INJURY)).forName(pValue)`
                    // — requires a real `Game` (for `rules`); skipped when parsing without one
                    // (e.g. standalone roster/team caching before a game exists).
                    if let Some(game) = game {
                        let mut factory = SeriousInjuryFactory::new();
                        factory.initialize(game);
                        if let Some(injury) = factory.for_name(value) {
                            let kind = injury.to_kind();
                            // Java :554 `fLastingInjuries.add(injury)`.
                            self.lasting_injuries.push(Some(kind));
                            self.stat_injuries.push(kind);
                            if self.injury_current {
                                self.recovering_injury = Some(kind);
                            }
                        }
                    }
                }
            } else if self.inside_player_statistics {
                if tag == XML_TAG_PLAYER_STATISTICS {
                    self.inside_player_statistics = false;
                }
            } else {
                // Java: `<portrait>`/`<iconSet>` — cosmetic client-rendering data, discarded.
                if tag == XML_TAG_NAME {
                    self.name = value.to_string();
                }
                if tag == XML_TAG_GENDER {
                    self.gender = PlayerGenderFactory::default().for_name(value).unwrap_or(PlayerGender::Male);
                }
                if tag == XML_TAG_POSITION_ID {
                    self.position_id = value.to_string();
                }
                if tag == XML_TAG_TYPE {
                    if let Some(t) = PlayerTypeFactory::default().for_name(value) {
                        self.player_type = t;
                    }
                }
                // Java: special "player without rosterPosition" fields — set stats on this
                // player directly, matching the RosterPlayer fallback path.
                if tag == XML_TAG_MOVEMENT {
                    self.movement = value.parse().unwrap_or(0);
                }
                if tag == XML_TAG_STRENGTH {
                    self.strength = value.parse().unwrap_or(0);
                }
                if tag == XML_TAG_AGILITY {
                    self.agility = value.parse().unwrap_or(0);
                }
                if tag == XML_TAG_PASSING {
                    self.passing = if !value.is_empty() { value.parse().unwrap_or(0) } else { 0 };
                }
                if tag == XML_TAG_ARMOUR {
                    self.armour = value.parse().unwrap_or(0);
                }
                // Java: `<race>`/`<shorthand>` write into `getPosition()` (the resolved
                // RosterPosition) — this parse layer has no roster reference to mutate;
                // discarded, same treatment as the other position-lookup-dependent tags.
            }
        }
        complete
    }

    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
    fn into_any(self: Box<Self>) -> Box<dyn Any> { self }
}

#[cfg(test)]
mod tests {

    /// Java serialises `temporaryPropertiesMap` with `NamedProperty.getName()` ("Has To Miss
    /// Turn"); the engine matches on the property key ("hasToMissTurn"). Both input forms --
    /// the engine's key (Baleful Hex) and a decoded Java change's name -- must land the same way
    /// (bb2025 star view check: Estelle's Baleful Hex showed "hasToMissTurn" to the client).
    #[test]
    fn temporary_properties_show_the_java_name_and_match_on_the_key() {
        use crate::model::property::NamedProperties;
        for given in [NamedProperties::HAS_TO_MISS_TURN, "Has To Miss Turn"] {
            let mut p = Player { id: "p".into(), name: "p".into(), nr: 1, ..Default::default() };
            p.add_temporary_properties("Baleful Hex", &[given]);
            assert_eq!(p.temporary_properties_map,
                vec![("Baleful Hex".to_string(), vec!["Has To Miss Turn".to_string()])], "given {given}");
            assert!(p.has_skill_property(NamedProperties::HAS_TO_MISS_TURN), "given {given}");
            p.remove_temporary_properties("Baleful Hex");
            assert!(!p.has_skill_property(NamedProperties::HAS_TO_MISS_TURN));
        }
        assert_eq!(NamedProperties::java_name("dontDropFumbles"), Some("Don't Drop 2+ Fumbles"));
        assert_eq!(NamedProperties::key_for_java_name("Can Force Interception Reroll"), Some("canCancelInterceptions"));
    }

    /// `Player.canBeThrown` must be resolved against the GAME's edition, because Right Stuff is
    /// exactly the skill whose registered properties differ by edition: bb2016/bb2025 grant
    /// `canBeThrown` unconditionally, bb2020 grants `canBeThrownIfStrengthIs3orLess`. Answering from
    /// the edition-agnostic union made a BB2020 ST4 Right Stuff player throwable, silently dropping
    /// BB2020's strength restriction — invisible only because no BB2020 game ever reached a throw.
    #[test]
    fn can_be_thrown_is_resolved_per_edition() {
        use crate::enums::{Rules, SkillId};
        use crate::model::player::STAT_ST;
        use crate::model::skill_def::SkillWithValue;

        let mut p = Player { id: "rs".into(), name: "rs".into(), nr: 1, strength: 3, ..Default::default() };
        p.starting_skills = vec![SkillWithValue::new(SkillId::RightStuff)];

        // ST 3 — throwable under every edition.
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            assert!(p.can_be_thrown(rules), "ST3 Right Stuff must be throwable under {rules:?}");
        }

        // ST 4 — bb2016/bb2025 still throwable, bb2020 NOT (its property is ST<=3 only).
        p.strength = 4;
        assert!(p.can_be_thrown(Rules::Bb2016));
        assert!(p.can_be_thrown(Rules::Bb2025));
        assert!(!p.can_be_thrown(Rules::Bb2020),
            "BB2020 Right Stuff only allows a throw at ST<=3");

        // The restriction reads the MODIFIED strength, like Java's getStrengthWithModifiers().
        p.strength = 4;
        p.add_temporary_stat_mod("SOME_DEBUFF", STAT_ST, -1);
        assert!(p.can_be_thrown(Rules::Bb2020),
            "a ST4 player debuffed to ST3 becomes throwable in BB2020");

        // No Right Stuff at all — never throwable.
        let plain = Player { id: "p".into(), name: "p".into(), nr: 2, strength: 2, ..Default::default() };
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            assert!(!plain.can_be_thrown(rules));
        }
    }

    /// 1:1 of `UtilCards.hasSkillToCancelProperty`: asks only whether SOME skill cancels the
    /// property — the player need not have it. Java calls this at a dozen sites (FoulAppearance,
    /// PilingOn, StepEndBlocking, StepHypnoticGaze, StepJump, JumpModifierFactory, InjuryMechanic,
    /// UtilPassing).
    #[test]
    fn skill_to_cancel_property_does_not_require_having_it() {
        use crate::enums::{Rules, SkillId};
        use crate::model::skill_def::SkillWithValue;

        let mut bombardier = Player { id: "b".into(), name: "b".into(), nr: 1, ..Default::default() };
        bombardier.starting_skills = vec![SkillWithValue::new(SkillId::Bombardier)];
        // Bombardier cancels ignoreTacklezonesWhenDodging without granting it.
        assert!(!bombardier.has_skill_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"));
        assert!(bombardier.has_skill_to_cancel_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"));

        // BB2025 Bombardier does not carry the cancel (it is a BB2020-only registration).
        assert!(!bombardier.has_skill_to_cancel_property_in(Rules::Bb2025, "ignoreTacklezonesWhenDodging"));

        let plain = Player { id: "p".into(), name: "p".into(), nr: 2, ..Default::default() };
        assert!(!plain.has_skill_to_cancel_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"));
    }

    /// 1:1 of Java's `UtilCards.hasUncanceledSkillWithProperty`: the player must HAVE the property
    /// and no skill of theirs may cancel it. A BB2020 goblin Bombardier gets
    /// `ignoreTacklezonesWhenDodging` from Stunty, but `skill/bb2020/Bombardier` registers
    /// `CancelSkillProperty(ignoreTacklezonesWhenDodging)` — so it IS affected by tackle zones when
    /// dodging. Using the plain check dropped the tackle-zone modifier, turning a minimum of 4 into
    /// 3 so a rolled 3 passed in Rust and failed in Java (goblin bb2020 seed 16).
    #[test]
    fn uncanceled_skill_property_respects_cancellation() {
        use crate::enums::{Rules, SkillId};
        use crate::model::skill_def::SkillWithValue;

        let mut stunty_only = Player { id: "g".into(), name: "g".into(), nr: 1, ..Default::default() };
        stunty_only.starting_skills = vec![SkillWithValue::new(SkillId::Stunty)];
        assert!(stunty_only.has_uncanceled_skill_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"),
            "Stunty alone grants it uncancelled");

        let mut bombardier = Player { id: "b".into(), name: "b".into(), nr: 2, ..Default::default() };
        bombardier.starting_skills = vec![
            SkillWithValue::new(SkillId::Stunty),
            SkillWithValue::new(SkillId::Bombardier),
        ];
        // The plain check still says true — that is exactly the trap.
        assert!(bombardier.has_skill_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"));
        assert!(!bombardier.has_uncanceled_skill_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"),
            "bb2020 Bombardier cancels it, so the dodger IS affected by tackle zones");

        // No property at all → false regardless of cancellation.
        let plain = Player { id: "p".into(), name: "p".into(), nr: 3, ..Default::default() };
        assert!(!plain.has_uncanceled_skill_property_in(Rules::Bb2020, "ignoreTacklezonesWhenDodging"));
    }

    /// `has_skill_property_in` must answer with the PER-EDITION property set, not the union.
    /// Ball & Chain registers `grabOutsideBlock` only in `skill/bb2016/BallAndChain`, so a BB2020 or
    /// BB2025 Fanatic must answer false — the union answered true in every ruleset.
    #[test]
    fn has_skill_property_in_is_edition_aware() {
        use crate::enums::{Rules, SkillId};
        use crate::model::skill_def::SkillWithValue;

        let mut p = Player { id: "fanatic".into(), name: "fanatic".into(), nr: 1, ..Default::default() };
        p.starting_skills = vec![SkillWithValue::new(SkillId::BallAndChain)];

        assert!(p.has_skill_property_in(Rules::Bb2016, "grabOutsideBlock"));
        assert!(!p.has_skill_property_in(Rules::Bb2020, "grabOutsideBlock"),
            "bb2020 Ball & Chain does not register grabOutsideBlock");
        assert!(!p.has_skill_property_in(Rules::Bb2025, "grabOutsideBlock"));

        // The union-based accessor still reports it — that is what the edition-aware one exists to fix.
        assert!(p.has_skill_property("grabOutsideBlock"));

        // A property every edition registers is unaffected.
        for r in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            assert!(p.has_skill_property_in(r, "movesRandomly"));
        }
    }
    use super::*;
    use crate::enums::{PlayerType, PlayerGender};
    use crate::model::player_status::PlayerStatus;

    fn test_player() -> Player {
        Player {
            id: "p1".into(),
            name: "Joe".into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6,
            strength: 3,
            agility: 3,
            passing: 4,
            armour: 8,
            position_movement: 6,
            position_strength: 3,
            position_agility: 3,
            position_passing: 4,
            position_armour: 8,
            position_cost: 0, position_team_with_position_id: None,
            starting_skills: vec![],
            extra_skills: vec![],
            temporary_skills: vec![],
            temporary_properties: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            is_thrall: false,
            is_big_guy: false,
            is_lineman: false,
            race: None,
            keywords: vec![],
            temporary_stat_mods: vec![],
            temporary_skill_sources: vec![],
            recovering_injury: None,
            player_status: PlayerStatus::ACTIVE,
            zapped: false,
            inside_skill_list: false,
            inside_injury_list: false,
            injury_current: false,
            inside_player_statistics: false,
            current_skill_value: None,
            skill_categories_normal: vec![], ..Default::default()
        }
    }

    // ── PlayerModelTest.java mirrors (RosterPlayer setter/getter ↔ pub field) ──

    #[test]
    fn serde_round_trip() {
        let p = test_player();
        let json = serde_json::to_string(&p).unwrap();
        let back: Player = serde_json::from_str(&json).unwrap();
        assert_eq!(p.id, back.id);
        assert_eq!(p.movement, back.movement);
    }

    /// Java: a skill carried WITHOUT a roster value falls back to the class default —
    /// mixed/Loner is 4 (chaos_pact bb2025 troll/ogre carry plain "Loner").
    #[test]
    fn valueless_loner_defaults_to_four() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = Player::default();
        p.starting_skills.push(SkillWithValue { skill_id: crate::enums::SkillId::Loner, value: None });
        assert_eq!(p.get_skill_int_value(crate::model::property::named_properties::NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL), 4);
    }

    #[test]
    fn get_skill_int_value_reads_property_skill_value() {
        use crate::model::skill_def::SkillWithValue;
        use crate::model::property::named_properties::NamedProperties;
        // A goblin Bombardier's Secret Weapon carries a send-off penalty value (5). getsSentOffAtEndOfDrive
        // is registered by SecretWeapon, so get_skill_int_value(getsSentOffAtEndOfDrive) must return 5 — a
        // penalty > 0 makes the end-of-drive send-off ROLL 2d6 instead of auto-banning (the previous stub
        // returned 0 → auto-ban → wrong dice + wrong ban, goblin seed 1 i=146).
        let mut p = test_player();
        p.starting_skills = vec![SkillWithValue::with_value(SkillId::SecretWeapon, "5")];
        assert_eq!(p.get_skill_int_value(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE), 5);

        // A penalty-less Secret Weapon (no roster value, e.g. Chainsaw/Ball & Chain) → 0 (auto-ban).
        let mut q = test_player();
        q.starting_skills = vec![SkillWithValue::new(SkillId::SecretWeapon)];
        assert_eq!(q.get_skill_int_value(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE), 0);

        // A player without the property → 0.
        assert_eq!(test_player().get_skill_int_value(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE), 0);
    }

    /// §M 2b(g): Java's ROLL evaluator (Loner) takes the MINIMUM of the permanent value and every
    /// temporary value of the skill -- bb2020 Two for One grants "Loner (2+)" on top of a star's
    /// "Loner (4+)", so the Loner roll becomes 2+. Order of the grants must not matter.
    #[test]
    fn get_skill_int_value_roll_evaluator_takes_the_minimum() {
        use crate::model::skill_def::SkillWithValue;
        use crate::model::property::named_properties::NamedProperties;
        let mut p = test_player();
        p.starting_skills = vec![SkillWithValue::with_value(SkillId::Loner, "4")];
        assert_eq!(p.get_skill_int_value(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL), 4);
        p.add_prayer_skill("Two for One", SkillId::Loner, Some("2".to_string()));
        assert_eq!(p.get_skill_int_value(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL), 2);
        // A MODIFIER-style skill is not affected by the ROLL rule (first value, as before).
        let mut q = test_player();
        q.starting_skills = vec![SkillWithValue::with_value(SkillId::SecretWeapon, "3")];
        q.add_prayer_skill("x", SkillId::SecretWeapon, Some("5".to_string()));
        assert_eq!(q.get_skill_int_value(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE), 3);
    }

    #[test]
    fn has_skill_false_when_empty() {
        let p = test_player();
        assert!(!p.has_skill(SkillId::Block));
    }

    #[test]
    fn has_skill_true_for_starting_skill() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.starting_skills.push(SkillWithValue { skill_id: SkillId::Block, value: None });
        assert!(p.has_skill(SkillId::Block));
        assert!(!p.has_skill(SkillId::Tackle));
    }

    #[test]
    fn has_skill_true_for_extra_skill() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.extra_skills.push(SkillWithValue { skill_id: SkillId::Dodge, value: None });
        assert!(p.has_skill(SkillId::Dodge));
    }

    #[test]
    /// Java `Player.getStatWithModifiers` clamps the modified stat to the `PlayerStatLimit` the
    /// edition attaches to the modifier. Rust summed the deltas unclamped, so an Iron Man prayer
    /// pushed a BB2020 Treeman to AV 12 where Java caps AV at 11 (halfling bb2020 seed 9).
    #[test]
    fn modified_stats_clamp_to_the_editions_limit() {
        use crate::enums::Rules;
        let mut p = test_player();

        // BB2020/BB2025: AV is capped at 11, so base 11 + Iron Man's +1 stays 11.
        p.armour = 11;
        p.add_temporary_stat_mod_limited("IRON_MAN", STAT_AV, 1, stat_limit(Rules::Bb2020, STAT_AV));
        assert_eq!(p.armour_with_modifiers(), 11, "AV must not exceed the BB2020 cap of 11");

        // The clamp only applies when a modifier for that stat EXISTS — a base above the cap is
        // never clamped down, mirroring Java sourcing the limit from the modifier stream.
        let mut untouched = test_player();
        untouched.armour = 12;
        assert_eq!(untouched.armour_with_modifiers(), 12, "an unmodified base stat is never clamped");

        // The editions differ, and not only in the numbers: BB2016's switch falls through MA/ST/AG/AV
        // to one (1, 10) limit and leaves PA unbounded, while BB2020 bounds each stat separately.
        assert_eq!(stat_limit(Rules::Bb2016, STAT_MA), (1, 10));
        assert_eq!(stat_limit(Rules::Bb2016, STAT_ST), (1, 10));
        assert_eq!(stat_limit(Rules::Bb2016, STAT_AG), (1, 10));
        assert_eq!(stat_limit(Rules::Bb2016, STAT_AV), (1, 10));
        assert_eq!(stat_limit(Rules::Bb2016, STAT_PA), (0, 0), "BB2016 leaves PA unbounded");
        assert_eq!(stat_limit(Rules::Bb2020, STAT_MA), (1, 9));
        assert_eq!(stat_limit(Rules::Bb2020, STAT_ST), (1, 8));
        assert_eq!(stat_limit(Rules::Bb2020, STAT_AV), (3, 11));

        // Both editions floor MA at 1, so Greasy Cleats cannot take an MA-1 player to 0.
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let mut p = test_player();
            p.movement = 1;
            p.add_temporary_stat_mod_limited("GREASY_CLEATS", STAT_MA, -1, stat_limit(rules, STAT_MA));
            assert_eq!(p.movement_with_modifiers(), 1, "{rules:?} floors MA at 1");
        }
    }

    fn movement_with_modifiers_returns_base() {
        let p = test_player();
        assert_eq!(p.movement_with_modifiers(), 6);
    }

    #[test]
    fn strength_with_modifiers_returns_base() {
        let p = test_player();
        assert_eq!(p.strength_with_modifiers(), 3);
    }

    #[test]
    fn agility_with_modifiers_returns_base() {
        let p = test_player();
        assert_eq!(p.agility_with_modifiers(), 3);
    }

    #[test]
    fn armour_with_modifiers_returns_base() {
        let p = test_player();
        assert_eq!(p.armour_with_modifiers(), 8);
    }

    #[test]
    fn passing_with_modifiers_returns_base() {
        let p = test_player();
        assert_eq!(p.passing_with_modifiers(), 4);
    }

    #[test]
    fn has_skill_true_for_temporary_skill() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.temporary_skills.push(SkillWithValue { skill_id: SkillId::Sprint, value: None });
        assert!(p.has_skill(SkillId::Sprint));
        assert!(!p.has_skill(SkillId::Block));
    }

    #[test]
    fn has_unused_skill_with_property_in_follows_the_edition_skill_class() {
        use crate::enums::Rules;
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.extra_skills.push(SkillWithValue { skill_id: SkillId::PilingOn, value: None });
        // Java bb2016.PilingOn registers canPileOnOpponent; bb2020.PilingOn registers nothing.
        assert!(p.has_unused_skill_with_property_in(Rules::Bb2016, "canPileOnOpponent"));
        assert!(!p.has_unused_skill_with_property_in(Rules::Bb2020, "canPileOnOpponent"));
        p.used_skills.insert(SkillId::PilingOn);
        assert!(!p.has_unused_skill_with_property_in(Rules::Bb2016, "canPileOnOpponent"), "used -> false");
    }

    #[test]
    fn all_skill_ids_iterates_all_three_skill_lists() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.starting_skills.push(SkillWithValue { skill_id: SkillId::Block, value: None });
        p.extra_skills.push(SkillWithValue { skill_id: SkillId::Dodge, value: None });
        p.temporary_skills.push(SkillWithValue { skill_id: SkillId::Sprint, value: None });
        let ids: Vec<SkillId> = p.all_skill_ids().collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&SkillId::Block));
        assert!(ids.contains(&SkillId::Dodge));
        assert!(ids.contains(&SkillId::Sprint));
    }

    #[test]
    fn niggling_injuries_default_zero_and_stat_injuries_empty() {
        let p = test_player();
        assert_eq!(p.niggling_injuries, 0);
        assert!(p.stat_injuries.is_empty());
        assert_eq!(p.current_spps, 0);
        assert_eq!(p.career_spps, 0);
    }

    #[test]
    fn from_position_copies_starting_skills() {
        use crate::model::skill_def::SkillWithValue;
        use crate::model::roster_position::RosterPosition;
        use crate::enums::{PlayerType, PlayerGender, SkillCategory};
        let pos = RosterPosition {
            id: "blitzer".into(),
            name: "Blitzer".into(),
            display_name: None,
            shorthand: None,
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            quantity: 4,
            cost: 80_000,
            movement: 7,
            strength: 3,
            agility: 3,
            passing: 4,
            armour: 9,
            skills: vec![SkillWithValue { skill_id: SkillId::Block, value: None }],
            skill_categories_normal: vec![SkillCategory::General],
            skill_categories_double: vec![],
            keywords: vec![],
            is_big_guy: false,
            is_lineman: false,
            is_undead: false,
            is_thrall: false,
            race: None,
            replaces_position: None, team_with_position_id: None,
            inside_skill_list_tag: false,
            inside_skill_category_list_tag: false,
            current_skill_value: None, ..Default::default()
        };
        let p = Player::from_position("p1", "Blitzer Joe", 3, &pos);
        assert_eq!(p.position_id, "blitzer");
        assert_eq!(p.movement, 7);
        assert!(p.has_skill(SkillId::Block));
        assert!(!p.has_skill(SkillId::Tackle));
    }

    #[test]
    fn has_skill_property_returns_true_for_matching_skill() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.starting_skills.push(SkillWithValue { skill_id: SkillId::Block, value: None });
        assert!(p.has_skill_property("preventFallOnBothDown"));
        assert!(!p.has_skill_property("canLeap"));
    }

    #[test]
    fn has_skill_property_false_when_no_skills() {
        let p = test_player();
        assert!(!p.has_skill_property("preventFallOnBothDown"));
    }

    #[test]
    fn has_skill_property_checks_all_skill_lists() {
        use crate::model::skill_def::SkillWithValue;
        let mut p = test_player();
        p.extra_skills.push(SkillWithValue { skill_id: SkillId::Leap, value: None });
        assert!(p.has_skill_property("canLeap"));
    }

    #[test]
    fn reset_used_skills_clears_matching_usage_type() {
        use crate::enums::SkillUsageType;
        let mut p = test_player();
        p.used_skills.insert(SkillId::BeerBarrelBash); // OncePerDrive
        p.used_skills.insert(SkillId::Leader);         // OncePerHalf
        p.reset_used_skills(SkillUsageType::OncePerDrive);
        assert!(!p.used_skills.contains(&SkillId::BeerBarrelBash));
        assert!(p.used_skills.contains(&SkillId::Leader));
    }

    #[test]
    fn reset_used_skills_does_not_clear_wrong_type() {
        use crate::enums::SkillUsageType;
        let mut p = test_player();
        p.used_skills.insert(SkillId::GhostlyFlames); // OncePerHalf
        p.reset_used_skills(SkillUsageType::OncePerDrive);
        assert!(p.used_skills.contains(&SkillId::GhostlyFlames));
    }

    // ── temporary stat mod tests ─────────────────────────────────────────────

    #[test]
    fn movement_with_modifiers_includes_negative_delta() {
        let mut p = test_player(); // movement = 6
        p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        assert_eq!(p.movement_with_modifiers(), 5);
    }

    #[test]
    fn armour_with_modifiers_includes_positive_delta() {
        let mut p = test_player(); // armour = 8
        p.add_temporary_stat_mod("IRON_MAN", STAT_AV, 1);
        assert_eq!(p.armour_with_modifiers(), 9);
    }

    #[test]
    fn multiple_stat_mods_stack() {
        let mut p = test_player(); // movement = 6
        p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        p.add_temporary_stat_mod("OTHER", STAT_MA, -1);
        assert_eq!(p.movement_with_modifiers(), 4);
    }

    #[test]
    fn stat_mod_does_not_affect_other_stats() {
        let mut p = test_player();
        p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        // armour unaffected
        assert_eq!(p.armour_with_modifiers(), 8);
    }

    #[test]
    fn remove_temporary_stat_mods_clears_source() {
        let mut p = test_player();
        p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        p.remove_temporary_stat_mods("GREASY_CLEATS");
        assert_eq!(p.movement_with_modifiers(), 6);
        assert!(p.temporary_stat_mods.is_empty());
    }

    #[test]
    fn remove_temporary_stat_mods_only_removes_matching_source() {
        let mut p = test_player();
        p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        p.add_temporary_stat_mod("OTHER", STAT_MA, -1);
        p.remove_temporary_stat_mods("GREASY_CLEATS");
        assert_eq!(p.movement_with_modifiers(), 5); // OTHER still applies
    }

    // ── prayer skill grant tests ──────────────────────────────────────────────

    #[test]
    fn add_prayer_skill_adds_to_temporary_skills() {
        let mut p = test_player();
        p.add_prayer_skill("STILETTO", SkillId::Stab, None);
        assert!(p.has_skill(SkillId::Stab));
    }

    #[test]
    fn add_prayer_skill_with_value_stores_value() {
        let mut p = test_player();
        p.add_prayer_skill("BAD_HABITS", SkillId::Loner, Some("2".to_string()));
        assert!(p.has_skill(SkillId::Loner));
        let sw = p.temporary_skills.iter().find(|sw| sw.skill_id == SkillId::Loner).unwrap();
        assert_eq!(sw.value.as_deref(), Some("2"));
    }

    #[test]
    fn remove_prayer_skills_removes_from_temporary() {
        let mut p = test_player();
        p.add_prayer_skill("STILETTO", SkillId::Stab, None);
        assert!(p.has_skill(SkillId::Stab));
        p.remove_prayer_skills("STILETTO");
        assert!(!p.has_skill(SkillId::Stab));
        assert!(p.temporary_skill_sources.is_empty());
    }

    #[test]
    fn remove_prayer_skills_only_removes_matching_source() {
        let mut p = test_player();
        p.add_prayer_skill("STILETTO", SkillId::Stab, None);
        p.add_prayer_skill("BLESSING", SkillId::Block, None);
        p.remove_prayer_skills("STILETTO");
        assert!(!p.has_skill(SkillId::Stab));
        assert!(p.has_skill(SkillId::Block));
    }

    #[test]
    fn remove_enhancements_clears_both_mods_and_skills() {
        let mut p = test_player();
        p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        p.add_prayer_skill("GREASY_CLEATS", SkillId::Stab, None); // hypothetical
        p.remove_enhancements("GREASY_CLEATS");
        assert_eq!(p.movement_with_modifiers(), 6);
        assert!(!p.has_skill(SkillId::Stab));
    }

    #[test]
    fn remove_skill_removes_from_extra() {
        let mut p = test_player();
        p.add_skill(SkillId::Dodge);
        p.remove_skill(SkillId::Dodge);
        assert!(!p.get_skills().contains(&SkillId::Dodge));
    }
}
