use ffb_model::enums::{Rules, SkillId};
use ffb_model::model::SpecialEffect;
use ffb_model::model::{Game, Player};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::util_player::UtilPlayer;
use crate::modifiers::injury_modifier::InjuryModifier;
use crate::modifiers::injury_modifier_context::InjuryModifierContext;
use crate::modifiers::injury_modifiers::InjuryModifiers;
use crate::modifiers::bb2016::injury_modifiers::Bb2016InjuryModifiers;
use crate::modifiers::bb2020::injury_modifiers::Bb2020InjuryModifiers;
use crate::modifiers::bb2025::injury_modifiers::Bb2025InjuryModifiers;
use crate::modifiers::modifier_aggregator::ModifierAggregator;
use crate::modifiers::static_injury_modifier::StaticInjuryModifier;
use crate::modifiers::static_injury_modifier_attacker::StaticInjuryModifierAttacker;
use crate::modifiers::variable_injury_modifier_attacker::VariableInjuryModifierAttacker;

/// 1:1 translation of com.fumbbl.ffb.factory.InjuryModifierFactory.
pub struct InjuryModifierFactory {
    rules: Rules,
    injury_modifiers: Box<dyn InjuryModifiers>,
    modifier_aggregator: ModifierAggregator,
}

impl InjuryModifierFactory {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            injury_modifiers: make_injury_modifiers(rules),
            modifier_aggregator: ModifierAggregator::new(),
        }
    }

    /// Java: forName(String) → first modifier matching name across all_values + aggregator.
    pub fn for_name(&self, name: &str) -> Option<Box<dyn InjuryModifier>> {
        let from_collection = self.injury_modifiers.all_values()
            .into_iter()
            .find(|m| m.get_name() == name);
        if from_collection.is_some() { return from_collection; }

        self.modifier_aggregator.get_injury_modifiers(self.rules)
            .into_iter()
            .find(|m| m.get_name() == name)
    }

    /// Java: findInjuryModifiersWithoutNiggling — scans attacker then defender skills.
    pub fn find_injury_modifiers_without_niggling(
        &self,
        game: &Game,
        attacker: Option<&Player>,
        defender: &Player,
        is_stab: bool,
        is_foul: bool,
        is_vomit_like: bool,
        is_chainsaw: bool,
    ) -> Vec<Box<dyn InjuryModifier>> {
        let mut context = InjuryModifierContext::new(game, attacker, defender, is_stab, is_foul, is_vomit_like, is_chainsaw);
        let mut modifiers = get_injury_modifiers_from_skills(attacker, &context);
        context.set_defender_mode();
        modifiers.extend(get_injury_modifiers_from_skills(Some(defender), &context));
        modifiers
    }

    /// Java: findInjuryModifiers — without-niggling + getNigglingInjuryModifier.
    pub fn find_injury_modifiers(
        &self,
        game: &Game,
        attacker: Option<&Player>,
        defender: &Player,
        is_stab: bool,
        is_foul: bool,
        is_vomit_like: bool,
    ) -> Vec<Box<dyn InjuryModifier>> {
        self.find_injury_modifiers_chainsaw(game, attacker, defender, is_stab, is_foul, is_vomit_like, false)
    }

    /// Java: findInjuryModifiers (with isChainsaw parameter).
    pub fn find_injury_modifiers_chainsaw(
        &self,
        game: &Game,
        attacker: Option<&Player>,
        defender: &Player,
        is_stab: bool,
        is_foul: bool,
        is_vomit_like: bool,
        is_chainsaw: bool,
    ) -> Vec<Box<dyn InjuryModifier>> {
        let mut modifiers = self.find_injury_modifiers_without_niggling(
            game, attacker, defender, is_stab, is_foul, is_vomit_like, is_chainsaw,
        );
        if let Some(niggling) = self.get_niggling_injury_modifier(defender) {
            modifiers.push(niggling);
        }
        modifiers
    }

    /// Java: getNigglingInjuryModifier(Player) — finds niggling modifier matching player's NI count.
    pub fn get_niggling_injury_modifier(&self, player: &Player) -> Option<Box<dyn InjuryModifier>> {
        let count = player.niggling_injury_count();
        if count <= 0 { return None; }
        self.injury_modifiers.values()
            .into_iter()
            .find(|m| m.is_niggling_injury_modifier() && m.get_modifier(None, player) == count)
    }

    /// Java: specialEffectInjuryModifiers(SpecialEffect) — returns modifiers for given effect.
    pub fn special_effect_injury_modifiers(&self, special_effect: SpecialEffect) -> Vec<Box<dyn InjuryModifier>> {
        self.injury_modifiers.values()
            .into_iter()
            .filter(|m| m.get_special_effect() == Some(special_effect))
            .collect()
    }

    /// Initialize with use_all flag (controls legacy Bomb modifier inclusion).
    pub fn set_use_all(&mut self, use_all: bool) {
        self.injury_modifiers.set_use_all(use_all);
    }
}

fn make_injury_modifiers(rules: Rules) -> Box<dyn InjuryModifiers> {
    match rules {
        Rules::Bb2016 => Box::new(Bb2016InjuryModifiers),
        Rules::Bb2020 => Box::new(Bb2020InjuryModifiers::new()),
        Rules::Bb2025 | Rules::Common => Box::new(Bb2025InjuryModifiers),
    }
}

/// Java: InjuryModifierFactory.getInjuryModifiers — iterates player skills in current mode.
fn get_injury_modifiers_from_skills(
    player: Option<&Player>,
    context: &InjuryModifierContext,
) -> Vec<Box<dyn InjuryModifier>> {
    let Some(player) = player else { return vec![]; };
    player
        .all_skill_ids()
        .filter_map(|skill_id| skill_to_injury_modifier(skill_id, context))
        .collect()
}

/// Maps a SkillId to its injury modifier for the given context.
/// Translates Java `Skill.getInjuryModifiers()` + `appliesToContext` per-skill logic.
/// As in Java, both armour and injury modifiers are offered here; the either/or rule
/// (`affectsEitherArmourOrInjuryOn...`, e.g. Mighty Blow) is applied by the injury types
/// (`ffb-engine/src/injury/injuryType/*`), which drop the injury modifier once armour used it.
fn skill_to_injury_modifier(
    skill_id: SkillId,
    context: &InjuryModifierContext,
) -> Option<Box<dyn InjuryModifier>> {
    // Bug (fixed, #9): the created modifiers carried no `registered_to` skill, so downstream
    // isRegisteredToSkillWithProperty-style filters (e.g. InjuryTypeFumbledKtm keeping only
    // affectsEitherArmourOrInjuryOnBlock modifiers = Mighty Blow) dropped everything. Java's
    // Skill.registerModifier ties every modifier to its owning skill — mirrored here by
    // tagging the result with the skill's Java class name.
    let mut modifier = skill_to_injury_modifier_untagged(skill_id, context);
    if let Some(m) = modifier.as_mut() {
        m.set_registered_to(Some(skill_id.class_name().to_string()));
    }
    modifier
}

fn skill_to_injury_modifier_untagged(
    skill_id: SkillId,
    context: &InjuryModifierContext,
) -> Option<Box<dyn InjuryModifier>> {
    if context.is_defender_mode() {
        // Java's factory walks the DEFENDER's skills in defender mode too, and Stunty registers an
        // InjuryModifier there: `appliesToContext = !isStab && defender.isHurtMoreEasily &&
        // !preventDamagingInjuryModifications`. Rust returned None for the entire defender pass, so
        // `injuryModifiers` never listed Stunty — the modifier list is the ONLY place a passive
        // skill is visible in either engine's telemetry (H.50).
        //
        // Value 0 by construction (see `find_registered_injury_modifiers`): the numeric effect of
        // Stunty lives in `interpret_injury_total_*` via IS_HURT_MORE_EASILY, so this cannot move
        // an injury total — it only names the skill in the report.
        // `!isStab` is bb2016's gate only (`skill/bb2016/Stunty`); the mixed bb2020/bb2025
        // Stunty names itself on a stab injury too (underworld bb2025 seed 3, §K).
        if skill_id == SkillId::Stunty
            && !(context.is_stab && context.game.rules == Rules::Bb2016)
            && !context.get_defender().has_skill_property(NamedProperties::PREVENT_DAMAGING_INJURY_MODIFICATIONS)
            && context.get_defender().has_skill_property(NamedProperties::IS_HURT_MORE_EASILY)
        {
            return Some(Box::new(StaticInjuryModifier::new("Stunty", 0, false)));
        }
        return None;
    }
    match skill_id {
        SkillId::MightyBlow => {
            // Java's `VariableInjuryModifierAttacker.appliesToContext` is
            // `context.isAttackerMode() && UtilCards.hasSkill(context.getAttacker(), registeredTo)`,
            // and the factory flips the context to DEFENDER mode before walking the defender's own
            // skills. Without that gate an attacker-side modifier was collected from the DEFENDER:
            // a kicked Ogre's own Mighty Blow added +1 to the injury roll against itself, turning a
            // total of 9 into 10 and sending it to the casualty table where Java stopped at a
            // knock-out (ogre bb2025 seed 2 i=245 — the fumbled-kick apo-KO injury on away_08).
            if !context.is_attacker_mode() {
                return None;
            }
            if context.is_foul || context.is_stab || context.is_vomit_like || context.is_chainsaw {
                return None;
            }
            // BB2025: attacker must not be distracted.
            if context.game.rules == Rules::Bb2025 {
                if let Some(a) = context.attacker {
                    if context.game.field_model.player_state(&a.id)
                        .map_or(false, |s| s.is_distracted()) { return None; }
                }
            }
            // Java: bb2016 registers a StaticInjuryModifierAttacker(+1); bb2020/bb2025 register a
            // VariableInjuryModifierAttacker = attacker.getSkillIntValue(MightyBlow) (default 1, 2 for a
            // Troll). Mirrors the armour-side fix — Mighty Blow's value must track the skill, not a fixed 1.
            if context.game.rules == Rules::Bb2016 {
                Some(Box::new(StaticInjuryModifierAttacker::new("Mighty Blow", 1, false)))
            } else {
                Some(Box::new(VariableInjuryModifierAttacker::new("Mighty Blow", false)
                    .with_modifier_fn(|a, _d| a.map(|p| p.get_skill_value_int(SkillId::MightyBlow, 1)).unwrap_or(1))))
            }
        }
        SkillId::DirtyPlayer => {
            if context.is_foul {
                // Same split as Mighty Blow above: bb2016 registers a StaticInjuryModifierAttacker(+1)
                // (`bb2016/DirtyPlayer.java:37`), bb2020 a VariableInjuryModifierAttacker whose value is
                // the attacker's own skill value (`bb2020/DirtyPlayer.java:38`) -- 2 for the dwarf
                // Deathroller's "Dirty Player (2)".
                // bb2025 is static again (`bb2025/DirtyPlayer.java:35`,
                // StaticInjuryModifierAttacker("Dirty Player", 1)): its class has no default value,
                // so an Intensive Training grant carries "0" and the variable form read 0.
                if context.game.rules == Rules::Bb2020 {
                    Some(Box::new(VariableInjuryModifierAttacker::new("Dirty Player", false)
                        .with_modifier_fn(|a, _d| {
                            a.map(|p| p.get_skill_value_int(SkillId::DirtyPlayer, 1)).unwrap_or(1)
                        })))
                } else {
                    Some(Box::new(StaticInjuryModifierAttacker::new("Dirty Player", 1, false)))
                }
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
            Some(Box::new(StaticInjuryModifierAttacker::new("Lethal Flight", 1, false)))
        }
        SkillId::ASneakyPair => {
            // BB2020 + BB2025: bonus on foul/stab when a partner is adjacent to the defender.
            // Java: bb2020/special/ASneakyPair.postConstruct AND bb2025/special/ASneakyPair
            // both register StaticInjuryModifierAttacker(+1, foul OR stab, partnerMarksDefender)
            // (bb2020 registers ONLY this one -- no armour modifier, no property). This arm was
            // bb2025-only, so a bb2020 Dribl foul / Drull stab with the partner marking never got
            // the +1 injury (BACKLOG §M 2b(x)). The bb2025 predicate also guards against
            // double-counting with the armor-side modifier via `InjuryContext.getArmorModifiers()`;
            // that either/or check isn't ported here — see this function's doc comment above.
            if context.game.rules != Rules::Bb2025 && context.game.rules != Rules::Bb2020 { return None; }
            if !context.is_foul && !context.is_stab { return None; }
            if !UtilPlayer::partner_marks_defender(context.game, &context.defender.id, SkillId::ASneakyPair) {
                return None;
            }
            Some(Box::new(StaticInjuryModifierAttacker::new("A Sneaky Pair", 1, false)))
        }
        _ => None,
    }
}

/// Java: `ModifierAggregator.getInjuryModifiers()`'s skill half —
/// `skillFactory.getSkills().flatMap(skill -> skill.getInjuryModifiers())`, restructured as a
/// static per-ruleset catalog of every skill-registered `InjuryModifier`. See
/// `armor_modifier_factory::find_registered_armour_modifiers` for the analogous armor-side
/// catalog and its predicate conventions.
pub fn find_registered_injury_modifiers(rules: Rules) -> Vec<Box<dyn InjuryModifier>> {
    let mut mods: Vec<Box<dyn InjuryModifier>> = Vec::new();

    // Stunty (bb2016 + mixed bb2020/2025): value-0 catalog entry — the actual 7/9 (bb2016) and
    // KO-to-Stun (via ThickSkull below) reinterpretations are already handled directly by
    // `interpret_injury_total_bb2016`/`_bb2020` via the `IS_HURT_MORE_EASILY` property, so this
    // registered modifier never changes a numeric total; it exists for `for_name()` lookup only.
    mods.push(Box::new(StaticInjuryModifier::new("Stunty", 0, false).with_predicate(|ctx| {
        // bb2016 only: the mixed Stunty has no isStab gate.
        if ctx.is_stab() && ctx.game.rules == Rules::Bb2016 { return false; }
        !ctx.get_defender().has_skill_property(NamedProperties::PREVENT_DAMAGING_INJURY_MODIFICATIONS)
            && ctx.get_defender().has_skill_property(NamedProperties::IS_HURT_MORE_EASILY)
    })));

    // ThickSkull (Rules.COMMON — all editions): value-0 catalog entry, same reasoning as Stunty
    // above (the KO-on-8→Stunned conversion is already handled via CONVERT_KO_TO_STUN_ON_8).
    mods.push(Box::new(StaticInjuryModifier::new("Thick Skull", 0, false).with_predicate(|_| false)));

    if rules == Rules::Bb2020 {
        // BrutalBlock (bb2020 only): ONCE_PER_GAME manual application, Java appliesToContext → false.
        mods.push(Box::new(StaticInjuryModifierAttacker::new("Brutal Block", 1, false).with_predicate(|_| false)));
        // DwarfenScourge injury half — Java itself has a typo: the armor modifier is registered
        // as "DwarvenScourge"/"DwarfenScourge" per edition, but the injury modifier name is
        // always "DwarfenScourge" (missing the 'v') even in the bb2025 DwarvenScourge.java file.
        mods.push(Box::new(
            VariableInjuryModifierAttacker::new("DwarfenScourge", false)
                .with_modifier_fn(|_a, _d| 1)
                .with_predicate(|_| false),
        ));
    }
    if rules == Rules::Bb2025 {
        mods.push(Box::new(
            VariableInjuryModifierAttacker::new("DwarfenScourge", false)
                .with_modifier_fn(|_a, _d| 1)
                .with_predicate(|_| false),
        ));
    }
    if rules == Rules::Bb2020 || rules == Rules::Bb2025 {
        mods.push(Box::new(StaticInjuryModifier::new("Arm Bar", 1, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticInjuryModifierAttacker::new("Ram", 1, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticInjuryModifierAttacker::new("Slayer", 1, false).with_predicate(|_| false)));
        mods.push(Box::new(StaticInjuryModifierAttacker::new("Toxin Connoisseur", 1, false).with_predicate(|_| false)));

        // ASneakyPair: both the bb2020 and the bb2025 skill class register the injury modifier.
        mods.push(Box::new(StaticInjuryModifierAttacker::new("A Sneaky Pair", 1, false).with_predicate(|ctx| {
            if !ctx.is_foul() && !ctx.is_stab() { return false; }
            let defender = ctx.get_defender();
            UtilPlayer::partner_marks_defender(ctx.get_game(), defender.id.as_str(), SkillId::ASneakyPair)
        })));
    }

    mods
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PlayerType, PlayerGender, SkillId};

    fn dummy_player_with_nigglings(id: &str, count: i32) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, lasting_injuries: vec![Some(ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi); (count) as usize], stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    #[test]
    fn for_name_finds_niggling() {
        let f = InjuryModifierFactory::new(Rules::Bb2016);
        assert!(f.for_name("1 Niggling Injury").is_some());
    }

    #[test]
    fn for_name_returns_none_in_bb2025() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        assert!(f.for_name("1 Niggling Injury").is_none());
    }

    #[test]
    fn get_niggling_modifier_matches_count() {
        let f = InjuryModifierFactory::new(Rules::Bb2016);
        let p = dummy_player_with_nigglings("p", 2);
        let m = f.get_niggling_injury_modifier(&p);
        assert!(m.is_some());
        assert_eq!(m.unwrap().get_name(), "2 Niggling Injuries");
    }

    #[test]
    fn get_niggling_modifier_zero_returns_none() {
        let f = InjuryModifierFactory::new(Rules::Bb2016);
        let p = dummy_player_with_nigglings("p", 0);
        assert!(f.get_niggling_injury_modifier(&p).is_none());
    }

    #[test]
    fn special_effect_fireball_bb2025() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let mods = f.special_effect_injury_modifiers(SpecialEffect::FIREBALL);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Fireball");
    }

    #[test]
    fn special_effect_bomb_not_in_bb2025() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        assert!(f.special_effect_injury_modifiers(SpecialEffect::BOMB).is_empty());
    }

    #[test]
    fn special_effect_bomb_in_bb2020_use_all() {
        let mut f = InjuryModifierFactory::new(Rules::Bb2020);
        f.set_use_all(true);
        assert!(!f.special_effect_injury_modifiers(SpecialEffect::BOMB).is_empty());
    }

    fn bare_player(id: &str) -> Player {
        dummy_player_with_nigglings(id, 0)
    }

    fn player_with_skill(id: &str, skill_id: SkillId) -> Player {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut p = bare_player(id);
        p.starting_skills = vec![SkillWithValue { skill_id, value: None }];
        p
    }

    fn make_game(rules: Rules) -> Game {
        use ffb_model::model::team::Team;
        let home = Team {
            id: "home".into(), name: "home".into(), race: "human".into(),
            roster_id: "human".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0, assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0,
            team_value: 0, treasury: 0, special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        };
        let away = home.clone();
        Game::new(home, away, rules)
    }

    /// §K: only `skill/bb2016/Stunty` excludes stab injuries (`!context.isStab()`); the mixed
    /// bb2020/bb2025 Stunty has no such gate, so a stabbed Stunty victim lists "Stunty"
    /// (underworld bb2025 seed 3).
    #[test]
    fn stunty_names_itself_on_a_stab_except_in_bb2016() {
        let stabber = bare_player("a");
        let victim = player_with_skill("d", SkillId::Stunty);
        for (rules, expected) in [(Rules::Bb2025, true), (Rules::Bb2020, true), (Rules::Bb2016, false)] {
            let f = InjuryModifierFactory::new(rules);
            let game = make_game(rules);
            let mods = f.find_injury_modifiers_without_niggling(
                &game, Some(&stabber), &victim, true, false, false, false);
            assert_eq!(mods.iter().any(|m| m.get_name() == "Stunty"), expected, "{rules:?}");
        }
    }

    /// Java's `VariableInjuryModifierAttacker.appliesToContext` is
    /// `isAttackerMode() && hasSkill(attacker, registeredTo)`, and the factory flips the context to
    /// DEFENDER mode before walking the defender's own skills. Without that gate an attacker-side
    /// modifier was collected from the DEFENDER — a player's own Mighty Blow modified the injury
    /// roll against itself, turning a total of 9 into 10 (casualty instead of knock-out).
    #[test]
    fn attacker_side_modifiers_do_not_apply_to_their_owner_as_defender() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let victim = player_with_skill("d", SkillId::MightyBlow);
        let plain = player_with_skill("a2", SkillId::Block);

        // The victim owns Mighty Blow but is the DEFENDER: it must not modify its own injury.
        let mods = f.find_injury_modifiers_without_niggling(
            &game, Some(&plain), &victim, false, false, false, false);
        assert!(!mods.iter().any(|m| m.get_name() == "Mighty Blow"),
            "a defender's own Mighty Blow must not modify the injury roll against it");

        // The same skill on the ATTACKER still applies.
        let attacker_mb = player_with_skill("a", SkillId::MightyBlow);
        let mods = f.find_injury_modifiers_without_niggling(
            &game, Some(&attacker_mb), &plain, false, false, false, false);
        assert!(mods.iter().any(|m| m.get_name() == "Mighty Blow"),
            "an attacker's Mighty Blow must still apply");
    }

    #[test]
    fn find_injury_modifiers_mighty_blow_applies_on_block() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, false, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Mighty Blow");
    }

    #[test]
    fn find_injury_modifiers_mighty_blow_ignores_foul() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert!(mods.is_empty());
    }

    /// `bb2020/DirtyPlayer.java:38` registers a VariableInjuryModifierAttacker, so the foul injury
    /// bonus is the attacker's OWN skill value -- 2 for the dwarf Deathroller's "Dirty Player (2)".
    /// bb2016 keeps a StaticInjuryModifierAttacker(+1) (`bb2016/DirtyPlayer.java:37`).
    #[test]
    fn find_injury_modifiers_dirty_player_value_tracks_the_skill_in_bb2020() {
        use ffb_model::model::skill_def::SkillWithValue;
        let f = InjuryModifierFactory::new(Rules::Bb2020);
        let game = make_game(Rules::Bb2020);
        let mut attacker = bare_player("a");
        attacker.starting_skills = vec![SkillWithValue {
            skill_id: SkillId::DirtyPlayer,
            value: Some("2".into()),
        }];
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_modifier(Some(&attacker), &defender), 2);
    }

    #[test]
    fn find_injury_modifiers_dirty_player_stays_static_in_bb2016() {
        use ffb_model::model::skill_def::SkillWithValue;
        let f = InjuryModifierFactory::new(Rules::Bb2016);
        let game = make_game(Rules::Bb2016);
        let mut attacker = bare_player("a");
        attacker.starting_skills = vec![SkillWithValue {
            skill_id: SkillId::DirtyPlayer,
            value: Some("2".into()),
        }];
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_modifier(Some(&attacker), &defender), 1);
    }

    /// `bb2025/DirtyPlayer.java:35` registers StaticInjuryModifierAttacker("Dirty Player", 1). Its
    /// constructor passes no default value, so Intensive Training (`IntensiveTrainingHandler`
    /// `applySelection`, `String.valueOf(skill.getDefaultSkillValue())`) grants it as "0"; the
    /// foul injury bonus is still +1 (goblin v snotling bb2025 seed 1005201).
    #[test]
    fn find_injury_modifiers_dirty_player_is_static_in_bb2025() {
        use ffb_model::model::skill_def::SkillWithValue;
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let mut attacker = bare_player("a");
        attacker.temporary_skills = vec![SkillWithValue {
            skill_id: SkillId::DirtyPlayer,
            value: Some("0".into()),
        }];
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_modifier(Some(&attacker), &defender), 1);
    }

    #[test]
    fn find_injury_modifiers_mighty_blow_ignores_stab() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, true, false, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_injury_modifiers_dirty_player_applies_on_foul() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::DirtyPlayer);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Dirty Player");
    }

    #[test]
    fn find_injury_modifiers_dirty_player_ignores_block() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::DirtyPlayer);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, false, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_injury_modifiers_no_attacker_returns_empty() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, None, &defender, false, false, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_injury_modifiers_chainsaw_skips_mighty_blow() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_game(Rules::Bb2025);
        let attacker = player_with_skill("a", SkillId::MightyBlow);
        let defender = bare_player("d");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, false, false, true);
        assert!(mods.is_empty());
    }

    // ── ASneakyPair ───────────────────────────────────────────────────────────

    fn make_sneaky_team(id: &str, players: Vec<Player>) -> ffb_model::model::team::Team {
        use ffb_model::model::team::Team;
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

    fn make_sneaky_pair_game() -> Game {
        use ffb_model::types::FieldCoordinate;
        use ffb_model::enums::PlayerState;
        let def = bare_player("def");
        let a1 = player_with_skill("a1", SkillId::ASneakyPair);
        let a2 = player_with_skill("a2", SkillId::ASneakyPair);
        let home = make_sneaky_team("home", vec![def]);
        let away = make_sneaky_team("away", vec![a1.clone(), a2.clone()]);
        let mut game = Game::new(home, away, Rules::Bb2025);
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
    fn find_injury_modifiers_a_sneaky_pair_applies_on_foul_with_two_partners() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_sneaky_pair_game();
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = bare_player("def");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "A Sneaky Pair");
    }

    #[test]
    fn find_injury_modifiers_a_sneaky_pair_requires_foul_or_stab() {
        let f = InjuryModifierFactory::new(Rules::Bb2025);
        let game = make_sneaky_pair_game();
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = bare_player("def");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, false, false, false);
        assert!(mods.is_empty());
    }

    /// Java bb2020/special/ASneakyPair registers the same StaticInjuryModifierAttacker(+1, foul OR
    /// stab, partnerMarksDefender) as bb2025 (BACKLOG §M 2b(x)); this used to assert the opposite.
    #[test]
    fn find_injury_modifiers_a_sneaky_pair_applies_in_bb2020() {
        let f = InjuryModifierFactory::new(Rules::Bb2020);
        let mut game = make_sneaky_pair_game();
        game.rules = Rules::Bb2020;
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = bare_player("def");
        // foul
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "A Sneaky Pair");
        // stab
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, true, false, false, false);
        assert_eq!(mods.len(), 1);
        // neither
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, false, false, false);
        assert!(mods.is_empty());
    }

    #[test]
    fn find_injury_modifiers_a_sneaky_pair_absent_in_bb2016() {
        let f = InjuryModifierFactory::new(Rules::Bb2016);
        let mut game = make_sneaky_pair_game();
        game.rules = Rules::Bb2016;
        let attacker = player_with_skill("a1", SkillId::ASneakyPair);
        let defender = bare_player("def");
        let mods = f.find_injury_modifiers_without_niggling(&game, Some(&attacker), &defender, false, true, false, false);
        assert!(mods.is_empty());
    }
}
