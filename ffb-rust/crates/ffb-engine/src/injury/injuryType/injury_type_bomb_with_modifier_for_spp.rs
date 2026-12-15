/// Translation of com.fumbbl.ffb.server.injury.injuryType.InjuryTypeBombWithModifierForSpp, via
/// the shared com.fumbbl.ffb.server.injury.injuryType.AbstractInjuryTypeBombWithModifier logic
/// (see `injury_type_bomb_with_modifier.rs` for the detailed step-by-step Java trace — this is
/// the "ForSpp" variant, whose model class `BombForSpp` overrides `isCausedByOpponent` to true,
/// so the attacker IS passed to `findInjuryModifiers` and attacker-sourced injury modifiers like
/// Mighty Blow DO apply — the inverse of the base `Bomb` variant).
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_PRONE};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::SpecialEffect;
use ffb_model::option::game_option_id::BOMB_USES_MB;
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_mechanics::modifiers::armor_modifier::ArmorModifier;
use ffb_mechanics::modifiers::armor_modifier_factory::ArmorModifierFactory;
use ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory;
use ffb_mechanics::modifiers::Modifier;
use ffb_model::model::player::Player;
use crate::injury::{InjuryContext, InjuryTypeServer, do_armor_roll, recalc_armor_broken, do_injury_roll_for_player};
use crate::injury::injuryType::modification_aware_injury_type_server::leak_injury_modifier;

/// See `injury_type_bomb_with_modifier.rs::leak_armor_modifier` for rationale.
fn leak_armor_modifier(m: &dyn ArmorModifier, attacker: Option<&Player>, defender: &Player, rules: ffb_model::enums::Rules) -> Modifier {
    let name: &'static str = Box::leak(m.get_name().to_owned().into_boxed_str());
    Modifier::new(name, m.get_modifier(attacker, defender), rules)
}

pub struct InjuryTypeBombWithModifierForSpp { ctx: InjuryContext }
impl InjuryTypeBombWithModifierForSpp { pub fn new() -> Self { Self { ctx: InjuryContext::new(ApothecaryMode::Defender) } } }
impl Default for InjuryTypeBombWithModifierForSpp { fn default() -> Self { Self::new() } }

impl InjuryTypeServer for InjuryTypeBombWithModifierForSpp {
    fn java_type_name(&self) -> &'static str { "bombForSpp" }
    fn handle_injury(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, _from_coord: Option<FieldCoordinate>, _old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode) {
        // §U1.5 DWARFEN_GRIT, n128 (upstream 3d0276b19, PR #273): 0909
        // AbstractInjuryTypeBombWithModifier extends ModificationAwareInjuryTypeServer. 3.2.0
        // InjuryTypeBombWithModifierForSpp.java:29 (extends InjuryTypeServer) is the plain
        // handleInjury below.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT) {
            crate::injury::injuryType::modification_aware_injury_type_server::modification_aware_handle_injury(
                self, game, rng, attacker_id, defender_id, coord, _from_coord, _old_ctx, apo_mode);
            return;
        }
        self.ctx.defender_id = Some(defender_id.to_owned());
        self.ctx.attacker_id = attacker_id.map(str::to_owned);
        self.ctx.defender_coordinate = Some(coord);
        self.ctx.apothecary_mode = apo_mode;

        // Java rolls armour UNCONDITIONALLY and recomputes armorBroken (see the non-ForSpp twin
        // for the full note) — the old skip-armour-roll translation matched an earlier Java version.
        // §U1.5 BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL (upstream f668dfbff, 0909
        // `AbstractInjuryTypeBombWithModifier.armourRoll` :35-43): a placedProneCausesInjuryRoll
        // defender's armour counts as broken without dice. 3.2.0 always rolls.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL)
            && game.player(defender_id).is_some_and(|d| d.has_skill_property(NamedProperties::PLACED_PRONE_CAUSES_INJURY_ROLL)) {
            self.ctx.armor_broken = true;
        } else {
            do_armor_roll(game, rng, &mut self.ctx, defender_id);
        }

        let mut added_special_armor_modifier = false;
        if !self.ctx.armor_broken {
            if let Some(defender) = game.player(defender_id) {
                let mut factory = ArmorModifierFactory::new(game.rules);
                factory.set_use_all(is_option_enabled(game, BOMB_USES_MB));
                let attacker = attacker_id.and_then(|aid| game.player(aid));
                let mods = factory.special_effect_armour_modifiers(SpecialEffect::BOMB, defender);
                // Java: `noneMatch(modifier -> modifier instanceof SpecialEffectArmourModifier)` —
                // Iron Hard Skin's marker is a StaticArmourModifier and does not count.
                added_special_armor_modifier = mods.iter().any(|m| m.get_special_effect().is_some());
                for m in mods {
                    self.ctx.add_armor_modifier(leak_armor_modifier(m.as_ref(), attacker, defender, game.rules));
                }
                recalc_armor_broken(game, &mut self.ctx, defender_id);
            }
        }

        if self.ctx.armor_broken {
            // Bug (fixed, #10): Java's AbstractInjuryTypeBombWithModifier passes
            // `injuryType.isCausedByOpponent() ? pAttacker : null` to findInjuryModifiers —
            // BombForSpp overrides isCausedByOpponent to TRUE, so the ATTACKER IS PASSED and
            // attacker-sourced injury modifiers (Mighty Blow) DO apply for the ForSpp variant.
            // (The base InjuryTypeBombWithModifier uses Bomb, isCausedByOpponent false → null.)
            // The old code hardcoded None with a comment misstating the Java source.
            // §U1.5 BOMB_INJURY_ATTACKER_BY_CAUSE (upstream 4ec456b65, master 04-07): that
            // `isCausedByOpponent() ? pAttacker : null` is 0909 `AbstractInjuryTypeBombWithModifier
            // .java:45-46`. 3.2.0 `InjuryTypeBombWithModifierForSpp.java:48` passes null.
            if let Some(defender) = game.player(defender_id) {
                let attacker = attacker_id.and_then(|aid| game.player(aid))
                    .filter(|_| game.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_INJURY_ATTACKER_BY_CAUSE));
                let mut factory = InjuryModifierFactory::new(game.rules);
                for m in factory.find_injury_modifiers(game, attacker, defender, false, false, false) {
                    self.ctx.add_injury_modifier(leak_injury_modifier(m.as_ref(), attacker, defender, game.rules));
                }
                if !added_special_armor_modifier {
                    factory.set_use_all(is_option_enabled(game, BOMB_USES_MB));
                    for m in factory.special_effect_injury_modifiers(SpecialEffect::BOMB) {
                        self.ctx.add_injury_modifier(leak_injury_modifier(m.as_ref(), None, defender, game.rules));
                    }
                }
            }
            do_injury_roll_for_player(rng, &mut self.ctx, game, defender_id);
        } else {
            self.ctx.injury = Some(PlayerState::new(PS_PRONE));
        }
    }
    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    // Bug (fixed, flag audit 2026-08-01): falling_down_causes_turnover was hardcoded false;
    // the Java model class has NO override (InjuryType base default is true — only
    // CrowdPush/Saboteur/TrapDoorFall families override to false).
    /// Java: `new BombForSpp()` constructor passes `worthSpps=true` and `SendToBoxReason.BOMB`.
    fn is_worth_spps(&self) -> bool { true }
    /// Java: `BombForSpp.isCausedByOpponent()` — true (overridden; plain `Bomb` keeps the false default).
    fn is_caused_by_opponent(&self) -> bool { true }
    fn send_to_box_reason(&self) -> Option<ffb_model::enums::SendToBoxReason> {
        Some(ffb_model::enums::SendToBoxReason::Bomb)
    }
}

/// §U1.5 DWARFEN_GRIT, n128: the 0909 armourRoll/injuryRoll (see
/// `injury_type_bomb_with_modifier::bomb_armour_roll`). BombForSpp is caused by the opponent, so
/// findInjuryModifiers gets the attacker (:57) under BOMB_INJURY_ATTACKER_BY_CAUSE.
impl crate::injury::injuryType::modification_aware_injury_type_server::ModificationAwareInjuryType for InjuryTypeBombWithModifierForSpp {
    fn armour_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str, roll: bool) {
        crate::injury::injuryType::injury_type_bomb_with_modifier::bomb_armour_roll(
            game, rng, &mut self.ctx, attacker_id, defender_id, roll);
    }

    fn injury_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str) {
        let injury_attacker = attacker_id
            .filter(|_| game.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_INJURY_ATTACKER_BY_CAUSE));
        crate::injury::injuryType::injury_type_bomb_with_modifier::bomb_injury_roll(
            game, rng, &mut self.ctx, injury_attacker, defender_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    fn game_with_armor(armour: i32) -> Game {
        use std::collections::HashSet;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(Player { id: "p1".into(), name: "p1".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, lasting_injuries: vec![Some(ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi); (0) as usize], stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
    ..Default::default() });
        Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025)
    }
    fn coord() -> FieldCoordinate { FieldCoordinate::new(5, 5) }
    #[test]
    fn armor_save_results_in_prone() {
        let mut t = InjuryTypeBombWithModifierForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert_eq!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn armor_break_results_in_injury_roll() {
        let mut t = InjuryTypeBombWithModifierForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(2), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken); assert_ne!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn turnover_default_true() { assert!(InjuryTypeBombWithModifierForSpp::new().falling_down_causes_turnover()); }
    #[test]
    fn is_worth_spps_and_caused_by_opponent() {
        let t = InjuryTypeBombWithModifierForSpp::new();
        assert!(t.is_worth_spps());
        assert!(t.is_caused_by_opponent());
    }
    #[test]
    fn send_to_box_reason_is_bomb() {
        use ffb_model::enums::SendToBoxReason;
        assert_eq!(InjuryTypeBombWithModifierForSpp::new().send_to_box_reason(), Some(SendToBoxReason::Bomb));
    }
    /// See `injury_type_bomb_with_modifier.rs`'s equivalent test: the "Bomb" special-effect armor
    /// modifier requires the legacy `bombUsesMb` game option, and BB2025 never has it regardless.
    #[test]
    fn no_bomb_armor_modifier_under_bb2025_default_options() {
        let mut t = InjuryTypeBombWithModifierForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_modifiers.is_empty());
    }
    #[test]
    fn bomb_armor_modifier_is_added_under_bb2020_when_bomb_uses_mb_enabled() {
        let mut game = game_with_armor(13);
        game.rules = Rules::Bb2020;
        game.options.set(ffb_model::option::game_option_id::BOMB_USES_MB, "true");
        let mut t = InjuryTypeBombWithModifierForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game, &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_modifiers.iter().any(|m| m.name == "Bomb"));
    }
    // NOTE (test equalization): `default_equivalent_to_new` pruned — Rust `Default`-impl
    // plumbing with no Java counterpart (Java has no Default trait).

    fn game_with_attacker_and_defender_rules(rules: Rules, attacker_skills: Vec<ffb_model::enums::SkillId>, defender_armour: i32, defender_nigglings: i32) -> Game {
        use std::collections::HashSet;
        use ffb_model::model::player::Player;
        use ffb_model::model::SkillWithValue;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(Player {
            id: "attacker".into(), name: "attacker".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 7, starting_skills: attacker_skills.into_iter().map(SkillWithValue::new).collect(), extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, lasting_injuries: vec![Some(ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi); (0) as usize], stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let mut away = crate::step::framework::test_team("away", 0);
        away.players.push(Player {
            id: "defender".into(), name: "defender".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: defender_armour, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, lasting_injuries: vec![Some(ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi); (defender_nigglings) as usize], stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        Game::new(home, away, rules)
    }

    // Bug (fixed, #10): this test previously asserted the OPPOSITE (attacker ignored), with a
    // comment misstating the Java source. Java passes `isCausedByOpponent() ? pAttacker : null`
    // and BombForSpp overrides isCausedByOpponent to TRUE — the attacker IS passed, so the
    // attacker's Mighty Blow contributes an injury modifier.
    #[test]
    fn attacker_mighty_blow_applies_because_bomb_for_spp_is_caused_by_opponent() {
        use ffb_model::enums::SkillId;
        let game = game_with_attacker_and_defender_rules(Rules::Bb2025, vec![SkillId::MightyBlow], 2, 0);
        let mut t = InjuryTypeBombWithModifierForSpp::new();
        let mut rng = GameRng::new(1);
        t.handle_injury(&game, &mut rng, Some("attacker"), "defender", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken);
        assert!(t.ctx.injury_modifiers.iter().any(|m| m.name == "Mighty Blow"));
    }
    /// §U1.5 BOMB_INJURY_ATTACKER_BY_CAUSE, base side: 3.2.0
    /// `InjuryTypeBombWithModifierForSpp.java:48` passes `null` as the attacker to
    /// findInjuryModifiers, so the bombardier's Mighty Blow does not apply.
    #[test]
    fn base_bomb_for_spp_ignores_the_attackers_mighty_blow() {
        use ffb_model::enums::SkillId;
        let mut game = game_with_attacker_and_defender_rules(Rules::Bb2025, vec![SkillId::MightyBlow], 2, 0);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let mut t = InjuryTypeBombWithModifierForSpp::new();
        t.handle_injury(&game, &mut GameRng::new(1), Some("attacker"), "defender", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken);
        assert!(!t.ctx.injury_modifiers.iter().any(|m| m.name == "Mighty Blow"));
    }
    #[test]
    fn niggling_injury_modifier_still_applies() {
        // Bb2016 has niggling injury modifiers; Bb2025's factory has none (see
        // Bb2025InjuryModifiers), so this uses Bb2016 rules to prove the factory is wired in.
        let game = game_with_attacker_and_defender_rules(Rules::Bb2016, vec![], 2, 1);
        let mut t = InjuryTypeBombWithModifierForSpp::new();
        let mut rng = GameRng::new(1);
        t.handle_injury(&game, &mut rng, Some("attacker"), "defender", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.injury_modifiers.iter().any(|m| m.name.contains("Niggling")));
    }
}
