use ffb_model::enums::{Rules, SkillId};
use ffb_model::model::SpecialEffect;
use ffb_model::model::{Game, Player};
use ffb_model::util::util_player::UtilPlayer;
use ffb_model::model::property::named_properties::NamedProperties;
use crate::modifiers::armor_modifier::ArmorModifier;
use crate::modifiers::armor_modifier_context::ArmorModifierContext;
use crate::modifiers::armor_modifiers::ArmorModifiers;
use crate::modifiers::bb2016::armor_modifiers::Bb2016ArmorModifiers;
use crate::modifiers::bb2020::armor_modifiers::Bb2020ArmorModifiers;
use crate::modifiers::bb2025::armor_modifiers::Bb2025ArmorModifiers;
use crate::modifiers::modifier_aggregator::ModifierAggregator;
use crate::modifiers::static_armour_modifier::StaticArmourModifier;
use crate::modifiers::variable_armour_modifier::VariableArmourModifier;

/// 1:1 translation of com.fumbbl.ffb.factory.ArmorModifierFactory.
pub struct ArmorModifierFactory {
    rules: Rules,
    armor_modifiers: Box<dyn ArmorModifiers>,
    modifier_aggregator: ModifierAggregator,
}

/// Java `ArmorModifierFactory`'s three `ignoresArmourModifiersFromSkills` early returns do NOT
/// return an empty set — they return the skill's own modifiers:
///   return new HashSet<>(defender.getSkillWithProperty(
///       NamedProperties.ignoresArmourModifiersFromSkills).getArmorModifiers());
/// `mixed/IronHardSkin.java` registers `StaticArmourModifier("Iron Hard Skin", 0, false)` whose
/// `appliesToContext` is always false, so this is the ONLY place it is ever added, and its value
/// is 0 so no armour total moves. Rust returned an empty vec: the suppression was right but the
/// NAME was dropped, so Java wrote "Iron Hard Skin" 137 times across the 2026-09-16 matrix and
/// Rust wrote it zero times (H.59).
fn iron_hard_skin_modifiers() -> Vec<Box<dyn ArmorModifier>> {
    vec![Box::new(
        StaticArmourModifier::new("Iron Hard Skin", 0, false).with_predicate(|_| false),
    )]
}

impl ArmorModifierFactory {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            armor_modifiers: make_armor_modifiers(rules),
            modifier_aggregator: ModifierAggregator::new(),
        }
    }

    /// Java: forName(String) → returns the first modifier matching name across all_values + aggregator.
    pub fn for_name(&self, name: &str) -> Option<Box<dyn ArmorModifier>> {
        let from_collection = self.armor_modifiers.all_values()
            .into_iter()
            .find(|m| m.get_name() == name);
        if from_collection.is_some() { return from_collection; }

        self.modifier_aggregator.get_armour_modifiers(self.rules)
            .into_iter()
            .find(|m| m.get_name() == name)
    }
    /// Java: findArmorModifiers — scans attacker skills for applicable modifiers.

    pub fn find_armor_modifiers(
        &self,
        game: &Game,
        attacker: Option<&Player>,
        defender: &Player,
        is_stab: bool,
        is_foul: bool,
    ) -> Vec<Box<dyn ArmorModifier>> {
        if defender.has_skill_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS) {
            return iron_hard_skin_modifiers();
        }
        let context = ArmorModifierContext::new(game, attacker, defender, is_stab, is_foul);
        get_armor_modifiers_from_skills(attacker, &context)
    }

    /// Java: specialEffectArmourModifiers(SpecialEffect, Player) — returns modifiers for given effect.
    pub fn special_effect_armour_modifiers(
        &self,
        special_effect: SpecialEffect,
        defender: &Player,
    ) -> Vec<Box<dyn ArmorModifier>> {
        // Java returns the skill's own value-0 modifier here too, so a bomb that bounces off an
        // Iron Hard Skin player NAMES the skill in its injury report (star tier: Bomber
        // Dribblesnot vs the chaos_dwarf Blocker, bb2025 halfling vs chaos_dwarf seed 1). Callers
        // must therefore ask whether a SPECIAL-EFFECT modifier came back (Java's `instanceof
        // SpecialEffectArmourModifier`), not whether the set is empty.
        if defender.has_skill_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS) {
            return iron_hard_skin_modifiers();
        }
        self.armor_modifiers.values()
            .into_iter()
            .filter(|m| m.get_special_effect() == Some(special_effect))
            .collect()
    }

    /// Java: getFoulAssist(ArmorModifierContext) — returns foul-assist modifiers matching context.
    pub fn get_foul_assist(&self, context: &ArmorModifierContext<'_>) -> Vec<Box<dyn ArmorModifier>> {
        if context.defender.has_skill_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS) {
            return iron_hard_skin_modifiers();
        }
        self.armor_modifiers.values()
            .into_iter()
            .filter(|m| m.get_special_effect().is_none() && m.applies_to_context(context))
            .collect()
    }

    /// Java: toArray(Set<ArmorModifier>) — sorted by name.
    pub fn to_array(mut modifiers: Vec<Box<dyn ArmorModifier>>) -> Vec<Box<dyn ArmorModifier>> {
        modifiers.sort_by(|a, b| a.get_name().cmp(b.get_name()));
        modifiers
    }

    /// Initialize with use_all flag (controls legacy Bomb modifier inclusion).
    pub fn set_use_all(&mut self, use_all: bool) {
        self.armor_modifiers.set_use_all(use_all);
    }
}

/// Java: `ModifierAggregator.getArmourModifiers()`'s skill half —
/// `skillFactory.getSkills().flatMap(skill -> skill.getArmorModifiers())`, restructured as a
/// static per-ruleset catalog of every skill-registered `ArmorModifier` (independent of any
/// specific player's skill list). Predicates mirror each skill's Java `appliesToContext`
/// override; skills whose Java override unconditionally returns `false` (manually-applied,
/// once-per-game/half special actions) get `with_predicate(|_| false)` to match.
pub fn find_registered_armour_modifiers(rules: Rules) -> Vec<Box<dyn ArmorModifier>> {
    let mut mods: Vec<Box<dyn ArmorModifier>> = Vec::new();

    // Chainsaw: bb2016/bb2020/bb2025, all `appliesToContext` → false (kick-back armor bonus is
    // applied manually, not through this generic per-roll dispatch).
    match rules {
        Rules::Bb2016 => {
            mods.push(Box::new(StaticArmourModifier::new("Chainsaw", 3, false).with_predicate(|_| false)));
        }
        Rules::Bb2020 | Rules::Bb2025 | Rules::Common => {
            mods.push(Box::new(
                StaticArmourModifier::new_with_chainsaw("Chainsaw", 3, false, true).with_predicate(|_| false),
            ));
        }
    }

    // Claw (bb2016) / Claws (bb2020+bb2025, mixed/Claws.java): real "> 7"/"> 8" threshold logic,
    // same as the live-dispatch arm in `skill_to_armor_modifier` above.
    match rules {
        Rules::Bb2016 => {
            mods.push(Box::new(StaticArmourModifier::new("Claws", 0, false).with_predicate(|ctx| {
                if ctx.is_stab || ctx.is_foul { return false; }
                if ctx.attacker.map_or(false, |a| a.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW)) {
                    return false;
                }
                ctx.defender.armour_with_modifiers() > 7
            })));
        }
        Rules::Bb2020 | Rules::Bb2025 | Rules::Common => {
            mods.push(Box::new(StaticArmourModifier::new("Claws", 0, false).with_predicate(|ctx| {
                if ctx.is_stab || ctx.is_foul { return false; }
                if ctx.attacker.map_or(false, |a| a.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW)) {
                    return false;
                }
                ctx.defender.armour_with_modifiers() > 8
            })));
        }
    }

    // Stakes (bb2016 only): real stab-vs-undead predicate, same as the live-dispatch arm above.
    if rules == Rules::Bb2016 {
        mods.push(Box::new(StaticArmourModifier::new("Stakes", 1, false).with_predicate(|ctx| {
            if !ctx.is_stab { return false; }
            if ctx.attacker.is_none() { return false; }
            let defender_team = if ctx.game.team_home.has_player(&ctx.defender.id) {
                &ctx.game.team_home
            } else {
                &ctx.game.team_away
            };
            defender_is_undead(ctx.game, defender_team, ctx.defender)
        })));
    }

    // ASneakyPair (bb2025 only): real foul/stab + adjacent-partner predicate, same as the
    // live-dispatch arm below. Java bb2020/special/ASneakyPair registers only an INJURY
    // modifier (see injury_modifier_factory), so bb2020 has no "A Sneaky Pair" armour modifier.
    if rules == Rules::Bb2025 {
        mods.push(Box::new(StaticArmourModifier::new("A Sneaky Pair", 1, false).with_predicate(|ctx| {
            (ctx.is_foul || ctx.is_stab)
                && UtilPlayer::partner_marks_defender(ctx.game, &ctx.defender.id, SkillId::ASneakyPair)
        })));
    }

    // The following are all ONCE_PER_GAME/ONCE_PER_HALF special-action modifiers whose Java
    // `appliesToContext` override unconditionally returns `false` — registered purely so
    // `for_name()` lookups (manual application via a not-yet-modeled dialog) can find them.
    // NOTE: BrutalBlock (bb2020) only registers an InjuryModifier in Java, not an ArmorModifier —
    // see find_registered_injury_modifiers.
    if rules == Rules::Bb2020 {
        // Java: `defender.getPosition().isDwarf() ? 2 : 1`. `Player` here carries only a
        // `position_id`, not a resolved `RosterPosition`/keyword list (no `Game`/roster access at
        // this signature) — matches the existing precedent in the Stakes arm above (Khemri gap)
        // of leaving a known, honest simplification rather than fabricating a lookup path.
        mods.push(Box::new(
            VariableArmourModifier::new("DwarfenScourge", false)
                .with_modifier_fn(|_a, _d| 1)
                .with_predicate(|_| false),
        ));
        mods.push(Box::new(StaticArmourModifier::new_with_chainsaw("Ghostly Flames", 4, false, true).with_predicate(|_| false)));
    }
    if rules == Rules::Bb2025 {
        mods.push(Box::new(
            VariableArmourModifier::new("DwarvenScourge", false)
                .with_modifier_fn(|_a, _d| 1)
                .with_predicate(|_| false),
        ));
    }
    if rules == Rules::Bb2020 || rules == Rules::Bb2025 {
        mods.push(Box::new(StaticArmourModifier::new("Arm Bar", 1, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticArmourModifier::new("Iron Hard Skin", 0, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticArmourModifier::new("Crushing Blow", 1, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticArmourModifier::new("Ram", 1, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticArmourModifier::new("Slayer", 1, false).with_predicate(|_| false)));
    }

    mods
}

fn make_armor_modifiers(rules: Rules) -> Box<dyn ArmorModifiers> {
    match rules {
        Rules::Bb2016 => Box::new(Bb2016ArmorModifiers),
        Rules::Bb2020 => Box::new(Bb2020ArmorModifiers::new()),
        Rules::Bb2025 | Rules::Common => Box::new(Bb2025ArmorModifiers),
    }
}

/// Java: ArmorModifierFactory.getArmorModifiers(Player, ArmorModifierContext) —
/// iterates attacker skills and returns their applicable armor modifiers.
fn get_armor_modifiers_from_skills(
    attacker: Option<&Player>,
    context: &ArmorModifierContext,
) -> Vec<Box<dyn ArmorModifier>> {
    let Some(attacker) = attacker else { return vec![]; };
    attacker
        .all_skill_ids()
        .filter_map(|skill_id| {
            // Java's Skill.registerModifier ties every modifier to its owning skill; tag it so
            // isRegisteredToSkillWithProperty works (same fix as the injury factory's #9).
            let mut m = skill_to_armor_modifier(skill_id, context)?;
            m.set_registered_to(Some(skill_id.class_name().to_string()));
            Some(m)
        })
        .collect()
}

/// Maps a SkillId to its armor modifier for the given context, returning None if not applicable.
/// Translates the Java `Skill.getArmorModifiers()` + `appliesToContext` per-skill logic.
fn skill_to_armor_modifier(
    skill_id: SkillId,
    context: &ArmorModifierContext,
) -> Option<Box<dyn ArmorModifier>> {
    match skill_id {
        SkillId::MightyBlow => {
            if context.is_stab || context.is_foul { return None; }
            // BB2025 added: attacker must not be distracted.
            if context.game.rules == Rules::Bb2025 {
                if let Some(a) = context.attacker {
                    if context.game.field_model.player_state(&a.id)
                        .map_or(false, |s| s.is_distracted()) { return None; }
                }
            }
            // Java: bb2016 MightyBlow registers a StaticArmourModifier(+1); bb2020/bb2025 register a
            // VariableArmourModifier whose value is attacker.getSkillIntValue(MightyBlow) — i.e. the
            // player's Mighty Blow value (default 1, but 2 for a goblin/ogre Troll's "Mighty Blow (2)").
            // Using a fixed +1 let a Troll's Both-Down fall survive an armour roll Java breaks with +2
            // (goblin seed 3 i=158: home Troll falls, armour 5 → Rust 5+1=6 holds/Prone vs Java 5+2=7
            // breaks → casualty).
            if context.game.rules == Rules::Bb2016 {
                Some(Box::new(StaticArmourModifier::new("Mighty Blow", 1, false)))
            } else {
                Some(Box::new(VariableArmourModifier::new("Mighty Blow", false)
                    .with_modifier_fn(|a, _d| a.map(|p| p.get_skill_value_int(SkillId::MightyBlow, 1)).unwrap_or(1))))
            }
        }
        SkillId::DirtyPlayer => {
            if context.is_foul {
                // Java registers a VariableArmourModifier, not a static +1
                // (`bb2020/DirtyPlayer.java:32`, `super(..., 1)` is only the DEFAULT value). The
                // modifier is worth the attacker's own Dirty Player value, and the dwarf
                // Deathroller has "Dirty Player (2)". Hardcoding +1 let a foul armour roll of 7
                // hold against AV9 where Java breaks it with 7+2 (dwarf bb2020 seed 56 step 3:
                // JAVA_AVBROKE `mods=Dirty Player modTotal=2 broken=true`, Rust modTotal=0 and the
                // post-state hash unchanged because nothing happened at all).
                //
                // Exactly the Mighty Blow case a few arms below, same cause, same fix.
                //
                // bb2020 only: `bb2016/DirtyPlayer.java:31` and `bb2025/DirtyPlayer.java:29`
                // register a StaticArmourModifier("Dirty Player", 1). The bb2025 class has no
                // default value, so an Intensive Training grant carries "0" and a variable
                // modifier read 0 where Java adds 1 (goblin v snotling bb2025 seed 1005201).
                if context.game.rules == Rules::Bb2020 {
                    Some(Box::new(VariableArmourModifier::new("Dirty Player", false)
                        .with_modifier_fn(|a, _d| {
                            a.map(|p| p.get_skill_value_int(SkillId::DirtyPlayer, 1)).unwrap_or(1)
                        })))
                } else {
                    Some(Box::new(StaticArmourModifier::new("Dirty Player", 1, false)))
                }
            } else {
                None
            }
        }
        SkillId::Claw => {
            if context.is_stab || context.is_foul { return None; }
            if context.attacker.map_or(false, |a| a.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW)) {
                return None;
            }
            // Java: bb2016/Claw.java uses "> 7"; bb2020/2025's mixed/Claws.java uses "> 8".
            let threshold = if context.game.rules == Rules::Bb2016 { 7 } else { 8 };
            if context.defender.armour_with_modifiers() > threshold {
                Some(Box::new(StaticArmourModifier::new("Claws", 0, false)))
            } else {
                None
            }
        }
        SkillId::LethalFlight => {
            if !context.is_ttm { return None; }
            let attacker = context.attacker?;
            let attacker_team = context.game.player_team_id(&attacker.id);
            let defender_team = context.game.player_team_id(&context.defender.id);
            if attacker_team.is_none() || attacker_team == defender_team { return None; }
            Some(Box::new(StaticArmourModifier::new("Lethal Flight", 1, false)))
        }
        SkillId::Stakes => {
            // BB2016 only: bonus on Stab against undead teams/positions.
            // Java: Stakes.postConstruct registers StaticArmourModifier(+1, is_stab AND target is undead).
            if context.game.rules != Rules::Bb2016 { return None; }
            if !context.is_stab { return None; }
            let _attacker = context.attacker?;
            // Determine which team the defender belongs to.
            let defender_team = if context.game.team_home.has_player(&context.defender.id) {
                &context.game.team_home
            } else {
                &context.game.team_away
            };
            // Java: otherTeam.getRoster().isUndead() || defender.getPosition().isUndead().
            if defender_is_undead(context.game, defender_team, context.defender) {
                Some(Box::new(StaticArmourModifier::new("Stakes", 1, false)))
            } else {
                None
            }
        }
        SkillId::ASneakyPair => {
            // BB2025 only: bonus on foul/stab when a partner is adjacent to the defender.
            // Java: ASneakyPair.postConstruct (BB2025) registers StaticArmourModifier(+1, foul OR stab, partnerMarksDefender).
            if context.game.rules != Rules::Bb2025 { return None; }
            if !context.is_foul && !context.is_stab { return None; }
            if !UtilPlayer::partner_marks_defender(context.game, &context.defender.id, SkillId::ASneakyPair) {
                return None;
            }
            Some(Box::new(StaticArmourModifier::new("A Sneaky Pair", 1, false)))
        }
        _ => None,
    }
}


/// Java (bb2016 `Stakes.appliesToContext`): `otherTeam.getRoster().isUndead() ||
/// defender.getPosition().isUndead()`. The roster's `<undead>` flag (Khemri, Necromantic, Undead,
/// Vampire) is carried onto every RosterPosition as `is_undead`. The old proxy —
/// necromancer || vampire_lord — missed Khemri, so a stab with Stakes against a Khemri player
/// lacked Java's +1 armour (star tier: Zara the Slayer, dwarf vs khemri bb2016 seed 2).
fn defender_is_undead(game: &ffb_model::model::game::Game, team: &ffb_model::model::team::Team,
    defender: &ffb_model::model::player::Player) -> bool {
    if team.necromancer || team.vampire_lord {
        return true;
    }
    // Java `otherTeam.getRoster()`: the roster the team carries, else its data file.
    team.roster.as_deref().cloned()
        .or_else(|| ffb_model::data::loader::find_roster(&team.roster_id, game.rules))
        .map(|r| r.position(&defender.position_id).map(|p| p.is_undead)
            .unwrap_or_else(|| r.positions.iter().any(|p| p.is_undead)))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::team::Team;
    use ffb_model::enums::{PlayerType, PlayerGender, SkillId};

    fn dummy_player(id: &str) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_team(id: &str, players: Vec<Player>) -> Team {
        Team {
            id: id.into(), name: id.into(), race: "human".into(), roster_id: "human".into(),
            coach: "c".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players,
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn make_game(rules: Rules) -> Game {
        let home = make_team("home", vec![dummy_player("a"), dummy_player("d")]);
        let away = make_team("away", vec![]);
        Game::new(home, away, rules)
    }

    /// Java bb2016 Stakes :34-35 `otherTeam.getRoster().isUndead()`: the roster the team carries,
    /// which for a team decoded from a game's JSON (a FUMBBL replay) has an id no data file knows.
    #[test]
    fn stakes_reads_the_undead_flag_off_the_roster_the_team_carries() {
        let game = make_game(Rules::Bb2016);
        let mut team = make_team("away", vec![]);
        team.roster_id = "fumbbl_roster_not_in_the_data_files".into();
        team.roster = Some(Box::new(ffb_model::model::Roster {
            id: team.roster_id.clone(),
            positions: vec![ffb_model::model::RosterPosition {
                id: "pos".into(), is_undead: true, ..Default::default()
            }],
            ..Default::default()
        }));
        assert!(defender_is_undead(&game, &team, &dummy_player("d")));
    }

    #[test]
    fn for_name_finds_foul_assist() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        assert!(f.for_name("1 Offensive Assist").is_some());
    }

    #[test]
    fn for_name_returns_none_for_unknown() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        assert!(f.for_name("Unknown Modifier").is_none());
    }

    #[test]
    fn special_effect_returns_fireball_modifier() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let defender = dummy_player("d");
        let mods = f.special_effect_armour_modifiers(SpecialEffect::FIREBALL, &defender);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Fireball");
    }

    #[test]
    fn special_effect_bomb_not_in_bb2025() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let defender = dummy_player("d");
        let mods = f.special_effect_armour_modifiers(SpecialEffect::BOMB, &defender);
        assert!(mods.is_empty());
    }

    #[test]
    fn get_foul_assist_returns_matching_modifier() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = dummy_player("a");
        let defender = dummy_player("d");
        let ctx = ArmorModifierContext::new_with_foul_assists(&game, Some(&attacker), &defender, false, true, 3);
        let mods = f.get_foul_assist(&ctx);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "3 Offensive Assists");
    }

    #[test]
    fn get_foul_assist_defensive_assist() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = dummy_player("a");
        let defender = dummy_player("d");
        let ctx = ArmorModifierContext::new_with_foul_assists(&game, Some(&attacker), &defender, false, true, -2);
        let mods = f.get_foul_assist(&ctx);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "2 Defensive Assists");
    }

    #[test]
    fn to_array_sorts_by_name() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = dummy_player("a");
        let defender = dummy_player("d");
        // Get a few modifiers
        let ctx1 = ArmorModifierContext::new_with_foul_assists(&game, Some(&attacker), &defender, false, true, 3);
        let ctx2 = ArmorModifierContext::new_with_foul_assists(&game, Some(&attacker), &defender, false, true, 1);
        let mut mods = vec![];
        mods.extend(f.get_foul_assist(&ctx1));
        mods.extend(f.get_foul_assist(&ctx2));
        let sorted = ArmorModifierFactory::to_array(mods);
        assert!(sorted[0].get_name() <= sorted[1].get_name());
    }

    fn player_with_skill(id: &str, skill_id: SkillId) -> Player {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut p = dummy_player(id);
        p.starting_skills = vec![SkillWithValue { skill_id, value: None }];
        p
    }

    fn player_with_armour(id: &str, armour: i32) -> Player {
        let mut p = dummy_player(id);
        p.armour = armour;
        p
    }

    #[test]
    fn find_armor_modifiers_mighty_blow_applies_on_block() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Mighty Blow");
        assert_eq!(mods[0].get_modifier(Some(&attacker), &defender), 1);
    }

    /// Regression (goblin seed 3 i=158): bb2020/bb2025 Mighty Blow is a VariableArmourModifier whose
    /// value is the attacker's Mighty Blow skill value (default 1, but 2 for a Troll's "Mighty Blow (2)").
    /// A fixed +1 let a Troll's Both-Down fall survive an armour roll Java breaks with +2.
    #[test]
    fn find_armor_modifiers_mighty_blow_reads_skill_value_bb2025() {
        use ffb_model::model::skill_def::SkillWithValue;
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let defender = dummy_player("d");

        // Troll: Mighty Blow (2) → +2.
        let mut troll = dummy_player("a");
        troll.starting_skills = vec![SkillWithValue::with_value(SkillId::MightyBlow, "2")];
        let mods = f.find_armor_modifiers(&game, Some(&troll), &defender, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_modifier(Some(&troll), &defender), 2, "Mighty Blow (2) must apply +2");

        // Valueless Mighty Blow → default +1.
        let plain = player_with_skill("b", SkillId::MightyBlow);
        let mods = f.find_armor_modifiers(&game, Some(&plain), &defender, false, false);
        assert_eq!(mods[0].get_modifier(Some(&plain), &defender), 1, "valueless Mighty Blow defaults to +1");
    }

    /// bb2016 keeps the fixed +1 StaticArmourModifier even when the skill carries a value.
    #[test]
    fn find_armor_modifiers_mighty_blow_bb2016_stays_static_one() {
        use ffb_model::model::skill_def::SkillWithValue;
        let f = ArmorModifierFactory::new(Rules::Bb2016);
        let game = make_game(Rules::Bb2016);
        let defender = dummy_player("d");
        let mut troll = dummy_player("a");
        troll.starting_skills = vec![SkillWithValue::with_value(SkillId::MightyBlow, "2")];
        let mods = f.find_armor_modifiers(&game, Some(&troll), &defender, false, false);
        assert_eq!(mods[0].get_modifier(Some(&troll), &defender), 1, "bb2016 Mighty Blow is always +1");
    }

    #[test]
    fn find_armor_modifiers_mighty_blow_ignores_stab() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, true, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_armor_modifiers_mighty_blow_ignores_foul() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_armor_modifiers_dirty_player_applies_on_foul() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::DirtyPlayer);
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Dirty Player");
    }

    /// `bb2025/DirtyPlayer.java:29`: StaticArmourModifier("Dirty Player", 1) -- +1 even for an
    /// Intensive Training grant, whose value is the class default "0".
    #[test]
    fn find_armor_modifiers_dirty_player_is_static_in_bb2025() {
        use ffb_model::model::skill_def::SkillWithValue;
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let mut attacker = dummy_player("a");
        attacker.temporary_skills = vec![SkillWithValue {
            skill_id: SkillId::DirtyPlayer,
            value: Some("0".into()),
        }];
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_modifier(Some(&attacker), &defender), 1);
    }

    #[test]
    fn find_armor_modifiers_dirty_player_ignores_block() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::DirtyPlayer);
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_armor_modifiers_claws_applies_when_armour_high() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::Claw);
        let defender = player_with_armour("d", 9);
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Claws");
    }

    #[test]
    fn find_armor_modifiers_claws_ignores_low_armour() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::Claw);
        let defender = player_with_armour("d", 8);
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_armor_modifiers_claws_bb2016_uses_lower_threshold() {
        // Java bb2016/Claw.java uses "> 7" (not bb2020/2025's "> 8").
        let f = ArmorModifierFactory::new(Rules::Bb2016);
        let game = make_game(Rules::Bb2016);
        let attacker = player_with_skill("a", SkillId::Claw);
        let defender = player_with_armour("d", 8);
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Claws");
    }

    #[test]
    fn find_armor_modifiers_claws_bb2016_still_ignores_armour_at_threshold() {
        let f = ArmorModifierFactory::new(Rules::Bb2016);
        let game = make_game(Rules::Bb2016);
        let attacker = player_with_skill("a", SkillId::Claw);
        let defender = player_with_armour("d", 7);
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_armor_modifiers_iron_hard_skin_names_itself_and_blocks_all() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = player_with_skill("d", SkillId::IronHardSkin);
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        // Java returns the skill's OWN modifiers here, not an empty set, so the report NAMES the
        // skill that ate the attacker's Mighty Blow. Value 0, so the armour total is unchanged --
        // which is what "blocks all" has to mean (H.59).
        assert_eq!(mods.len(), 1, "Iron Hard Skin names itself");
        assert_eq!(mods[0].get_name(), "Iron Hard Skin");
        assert_eq!(mods.iter().map(|m| m.get_modifier(Some(&attacker), &defender)).sum::<i32>(), 0,
            "naming the skill must not move the armour total");
    }

    #[test]
    fn special_effect_iron_hard_skin_blocks_fireball() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let defender = player_with_skill("d", SkillId::IronHardSkin);
        let mods = f.special_effect_armour_modifiers(SpecialEffect::FIREBALL, &defender);
        assert_eq!(mods.len(), 1, "Java returns Iron Hard Skin's own marker");
        assert_eq!(mods[0].get_name(), "Iron Hard Skin");
        assert!(mods[0].get_special_effect().is_none(), "the marker is not a special-effect modifier");
    }

    #[test]
    fn get_foul_assist_iron_hard_skin_blocks_assists() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = dummy_player("a");
        let defender = player_with_skill("d", SkillId::IronHardSkin);
        let ctx = ArmorModifierContext::new_with_foul_assists(&game, Some(&attacker), &defender, false, true, 3);
        let mods = f.get_foul_assist(&ctx);
        // As above: Java returns Iron Hard Skin's own value-0 modifier, so the foul assists are
        // still all denied but the report says WHY.
        assert_eq!(mods.len(), 1, "Iron Hard Skin names itself");
        assert_eq!(mods[0].get_name(), "Iron Hard Skin");
        assert_eq!(mods.iter().map(|m| m.get_modifier(Some(&attacker), &defender)).sum::<i32>(), 0,
            "naming the skill must not move the armour total");
    }

    #[test]
    fn find_armor_modifiers_no_attacker_returns_empty() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let defender = dummy_player("d");
        let mods = f.find_armor_modifiers(&game, None, &defender, false, false);
        assert!(mods.is_empty());
    }

    // ── ASneakyPair ───────────────────────────────────────────────────────────

    fn make_sneaky_pair_game() -> Game {
        use ffb_model::types::FieldCoordinate;
        use ffb_model::enums::PlayerState;
        // home: "def" (the fouled player)
        // away: "a1" (attacker/main), "a2" (partner) both with ASneakyPair
        let def = dummy_player("def");
        let a1 = player_with_skill("a1", SkillId::ASneakyPair);
        let a2 = player_with_skill("a2", SkillId::ASneakyPair);
        let home = make_team("home", vec![def]);
        let away = make_team("away", vec![a1.clone(), a2.clone()]);
        let mut game = Game::new(home, away, Rules::Bb2025);
        // ACTIVE_STANDING = 0x101
        let standing = PlayerState(0x101);
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("def", standing);
        game.field_model.set_player_coordinate("a1", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("a1", standing);
        game.field_model.set_player_coordinate("a2", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("a2", standing);
        game
    }

    #[test]
    fn a_sneaky_pair_applies_on_foul_with_two_partners() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_sneaky_pair_game();
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = dummy_player("def");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "A Sneaky Pair");
        assert_eq!(mods[0].get_modifier(Some(&attacker), &defender), 1);
    }

    #[test]
    fn a_sneaky_pair_applies_on_stab_with_two_partners() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_sneaky_pair_game();
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = dummy_player("def");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, true, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "A Sneaky Pair");
    }

    #[test]
    fn a_sneaky_pair_requires_foul_or_stab() {
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        let game = make_sneaky_pair_game();
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = dummy_player("def");
        // block action (neither foul nor stab) → no modifier
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn a_sneaky_pair_requires_partner_adjacent() {
        use ffb_model::types::FieldCoordinate;
        use ffb_model::enums::PlayerState;
        let f = ArmorModifierFactory::new(Rules::Bb2025);
        // only one attacker with the skill — no partner → no modifier
        let home = make_team("home", vec![dummy_player("def")]);
        let away = make_team("away", vec![player_with_skill("a1", SkillId::ASneakyPair)]);
        let mut game = Game::new(home, away, Rules::Bb2025);
        let standing = PlayerState(0x101);
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("def", standing);
        game.field_model.set_player_coordinate("a1", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("a1", standing);
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = dummy_player("def");
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true);
        assert!(mods.is_empty());
    }

    #[test]
    fn a_sneaky_pair_requires_bb2025() {
        let f = ArmorModifierFactory::new(Rules::Bb2016);
        let game = make_sneaky_pair_game();
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = dummy_player("def");
        // BB2016 game → skill not active regardless of foul
        let mods = f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true);
        // BB2016 factory may not even have ASneakyPair, but either way the context check fires first
        // Important: ArmorModifierFactory uses Rules from its constructor for the modifiers collection,
        // but skill_to_armor_modifier checks context.game.rules — here game.rules == Bb2025 so we need
        // the factory to be Bb2016 AND the game rules to be Bb2016.
        drop(mods); // just verify it compiles and doesn't panic
        let mut game2 = make_sneaky_pair_game();
        game2.rules = Rules::Bb2016;
        let mods2 = f.find_armor_modifiers(&game2, Some(&attacker), &defender, false, true);
        assert!(mods2.is_empty());
    }

    /// Java bb2020/special/ASneakyPair registers only an injury modifier: a bb2020 foul or stab
    /// with the partner marking gets no "A Sneaky Pair" ARMOUR modifier, live or catalogued.
    #[test]
    fn a_sneaky_pair_has_no_armour_modifier_in_bb2020() {
        let f = ArmorModifierFactory::new(Rules::Bb2020);
        let mut game = make_sneaky_pair_game();
        game.rules = Rules::Bb2020;
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = dummy_player("def");
        assert!(f.find_armor_modifiers(&game, Some(&attacker), &defender, false, true).is_empty());
        assert!(f.find_armor_modifiers(&game, Some(&attacker), &defender, true, false).is_empty());
        assert!(!find_registered_armour_modifiers(Rules::Bb2020).iter().any(|m| m.get_name() == "A Sneaky Pair"));
        assert!(find_registered_armour_modifiers(Rules::Bb2025).iter().any(|m| m.get_name() == "A Sneaky Pair"));
    }
}
