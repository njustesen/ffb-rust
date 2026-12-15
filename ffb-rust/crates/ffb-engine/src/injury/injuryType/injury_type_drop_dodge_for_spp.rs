/// Translation of com.fumbbl.ffb.server.injury.injuryType.InjuryTypeDropDodgeForSpp.
/// Like DropDodge, arm bar player field kept for SPP variant.
use ffb_model::enums::{ApothecaryMode, PlayerState, SendToBoxReason, PS_PRONE};
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;
use ffb_mechanics::modifiers::ARMOR_CHAINSAW_3;
use ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory;
use crate::injury::{InjuryContext, InjuryTypeServer, do_armor_roll, do_injury_roll_for_player};
use crate::injury::injuryType::modification_aware_injury_type_server::leak_injury_modifier;

pub struct InjuryTypeDropDodgeForSpp {
    ctx: InjuryContext,
    arm_bar_player_id: Option<String>,
}

impl InjuryTypeDropDodgeForSpp {
    pub fn new() -> Self { Self { ctx: InjuryContext::new(ApothecaryMode::Defender), arm_bar_player_id: None } }
    pub fn new_with_arm_bar(arm_bar_player_id: Option<String>) -> Self {
        Self { ctx: InjuryContext::new(ApothecaryMode::Defender), arm_bar_player_id }
    }
}
impl Default for InjuryTypeDropDodgeForSpp { fn default() -> Self { Self::new() } }

impl InjuryTypeServer for InjuryTypeDropDodgeForSpp {
    fn java_type_name(&self) -> &'static str { "dropDodgeForSpp" }
    fn handle_injury(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, _from_coord: Option<FieldCoordinate>, _old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode) {
        // §U1.5 DWARFEN_GRIT, n120 (upstream cfc8aa825, PR #273): 0909 InjuryTypeDropDodgeForSpp
        // extends ModificationAwareInjuryTypeServer. 3.2.0 InjuryTypeDropDodgeForSpp.java:32
        // (extends InjuryTypeServer) is the plain handleInjury below.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT) {
            crate::injury::injuryType::modification_aware_injury_type_server::modification_aware_handle_injury(
                self, game, rng, attacker_id, defender_id, coord, _from_coord, _old_ctx, apo_mode);
            return;
        }
        self.ctx.defender_id = Some(defender_id.to_owned());
        // Java: `injuryContext.setAttackerId(armBarPlayer.getId())` — SPP/box credit always
        // goes to the arm-bar/diving-tackle player, not the `pAttacker` handleInjury parameter
        // (which is still used below, unchanged, for injury-modifier lookup).
        self.ctx.attacker_id = self.arm_bar_player_id.clone();
        self.ctx.defender_coordinate = Some(coord);
        self.ctx.apothecary_mode = apo_mode;
        if !self.ctx.armor_broken {
            let defender_ignores = game.player(defender_id)
                .map(|p| p.has_unused_skill_with_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
                .unwrap_or(false);
            if !defender_ignores {
                if game.player(defender_id)
                    .map(|p| p.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW))
                    .unwrap_or(false)
                {
                    self.ctx.add_armor_modifier(ARMOR_CHAINSAW_3);
                }
            } else {
                // Java: `injuryContext.addArmorModifiers(defender.getSkillWithProperty(
                //   ignoresArmourModifiersFromSkills).getArmorModifiers())` — Iron Hard Skin's
                // value-0 StaticArmourModifier, so the report NAMES the skill (H.59; chaos_dwarf
                // bb2025 seed 3 dropGfi). No armour total moves.
                self.ctx.add_armor_modifier(ffb_mechanics::modifiers::Modifier::new(
                    "Iron Hard Skin", 0, game.rules));
            }
            do_armor_roll(game, rng, &mut self.ctx, defender_id);
        }
        // Java: avOrInjModifierSkill = armBarPlayer.getSkillWithProperty(affectsEitherArmourOrInjuryOnDodge)
        // (no search here — the specific arm-bar/diving-tackle player was chosen by StepMoveDodge).
        // Armour-OR-injury mutual exclusion: +1 breaks armour first; if the armour broke on its
        // own, the +1 shifts to the injury roll instead.
        let defender_ignores_mods = game.player(defender_id)
            .map(|p| p.has_unused_skill_with_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
            .unwrap_or(false);
        let mut has_av_or_inj_skill = !defender_ignores_mods
            && self.arm_bar_player_id.as_deref()
                .and_then(|pid| game.player(pid))
                .map(|p| p.has_skill_property(NamedProperties::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE))
                .unwrap_or(false);
        if !self.ctx.armor_broken && has_av_or_inj_skill {
            self.ctx.add_armor_modifier(ffb_mechanics::modifiers::Modifier::new("Arm Bar", 1, game.rules));
            crate::injury::recalc_armor_broken(game, &mut self.ctx, defender_id);
            has_av_or_inj_skill = false;
        }
        if self.ctx.armor_broken {
            // Java: `factory.findInjuryModifiers(game, injuryContext, pAttacker, pDefender,
            // isStab(), isFoul(), isVomitLike())` — DropDodgeForSpp doesn't override any of
            // isStab/isFoul/isVomitLike, so all three are false (inherited InjuryType defaults).
            if let Some(defender) = game.player(defender_id) {
                let attacker = attacker_id.and_then(|aid| game.player(aid));
                let factory = InjuryModifierFactory::new(game.rules);
                for m in factory.find_injury_modifiers(game, attacker, defender, false, false, false) {
                    self.ctx.add_injury_modifier(leak_injury_modifier(m.as_ref(), attacker, defender, game.rules));
                }
            }
            // Java: if (avOrInjModifierSkill != null) — armour broke without the +1, so it
            // applies to the injury roll instead.
            if has_av_or_inj_skill {
                self.ctx.add_injury_modifier(ffb_mechanics::modifiers::Modifier::new("Arm Bar", 1, game.rules));
            }
            do_injury_roll_for_player(rng, &mut self.ctx, game, defender_id);
        }
        else { self.ctx.injury = Some(PlayerState::new(PS_PRONE)); }
    }
    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    fn falling_down_causes_turnover(&self) -> bool { true }
    /// Java: `DropDodgeForSpp` constructed with `worthSpps=true`.
    fn is_worth_spps(&self) -> bool { true }
    /// Java: `DropDodgeForSpp.isCausedByOpponent()` — true (overridden, unlike base `DropDodge`).
    fn is_caused_by_opponent(&self) -> bool { true }
    /// Java: `DropDodgeForSpp()` constructor passes `SendToBoxReason.DODGE_FAIL`.
    fn send_to_box_reason(&self) -> Option<SendToBoxReason> { Some(SendToBoxReason::DodgeFail) }
}

impl InjuryTypeDropDodgeForSpp {
    /// 0909 `InjuryTypeDropDodgeForSpp.avOrInjModifierSkill` (:81-87): the Arm Bar player's
    /// affectsEitherArmourOrInjuryOnDodge skill, unless the defender ignores skill modifiers.
    fn has_av_or_inj_skill(&self, game: &Game, defender_id: &str) -> bool {
        let defender_ignores = game.player(defender_id)
            .map(|p| p.has_unused_skill_with_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
            .unwrap_or(false);
        !defender_ignores
            && self.arm_bar_player_id.as_deref()
                .and_then(|pid| game.player(pid))
                .map(|p| p.has_skill_property(NamedProperties::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE))
                .unwrap_or(false)
    }
}

/// §U1.5 DWARFEN_GRIT, n120: 0909 `InjuryTypeDropDodgeForSpp.armourRoll` (:29-55) /
/// `injuryRoll` (:57-79). Both set the context's attacker to the Arm Bar player (:33, :61).
impl crate::injury::injuryType::modification_aware_injury_type_server::ModificationAwareInjuryType for InjuryTypeDropDodgeForSpp {
    fn armour_roll(&mut self, game: &Game, rng: &mut GameRng, _attacker_id: Option<&str>, defender_id: &str, roll: bool) {
        self.ctx.attacker_id = self.arm_bar_player_id.clone();
        crate::injury::injuryType::modification_aware_injury_type_server::standard_armour_roll(
            game, rng, &mut self.ctx, defender_id, roll);
        if !self.ctx.armor_broken && self.has_av_or_inj_skill(game, defender_id) {
            self.ctx.add_armor_modifier(ffb_mechanics::modifiers::Modifier::new("Arm Bar", 1, game.rules));
            crate::injury::recalc_armor_broken(game, &mut self.ctx, defender_id);
        }
    }

    fn injury_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str) {
        self.ctx.attacker_id = self.arm_bar_player_id.clone();
        let arm_bar = self.has_av_or_inj_skill(game, defender_id)
            && !self.ctx.armor_modifiers.iter().any(|m| m.name == "Arm Bar");
        let extra: Vec<ffb_mechanics::modifiers::Modifier> = if arm_bar {
            vec![ffb_mechanics::modifiers::Modifier::new("Arm Bar", 1, game.rules)]
        } else {
            vec![]
        };
        crate::injury::injuryType::modification_aware_injury_type_server::standard_injury_roll(
            game, rng, &mut self.ctx, attacker_id, defender_id, &extra);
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
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
    ..Default::default() });
        Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025)
    }
    fn coord() -> FieldCoordinate { FieldCoordinate::new(5, 5) }
    #[test]
    fn armor_save_results_in_prone() {
        let mut t = InjuryTypeDropDodgeForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert_eq!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn armor_break_results_in_injury_roll() {
        let mut t = InjuryTypeDropDodgeForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(2), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken); assert_ne!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }

    #[test]
    fn falling_down_causes_turnover() {
        assert!(InjuryTypeDropDodgeForSpp::new().falling_down_causes_turnover());
    }
    #[test]
    fn is_worth_spps_is_true() {
        assert!(InjuryTypeDropDodgeForSpp::new().is_worth_spps());
    }
    #[test]
    fn is_caused_by_opponent_is_true() {
        assert!(InjuryTypeDropDodgeForSpp::new().is_caused_by_opponent());
    }
    #[test]
    fn send_to_box_reason_is_dodge_fail() {
        assert_eq!(InjuryTypeDropDodgeForSpp::new().send_to_box_reason(), Some(SendToBoxReason::DodgeFail));
    }

    // NOTE (test equalization): new_with_arm_bar_stores_player_id pruned — ctor field-storage
    // plumbing; the behavioral twin is attacker_id_credited_to_arm_bar_player below (Java's
    // constructor REQUIRES the arm-bar player and handleInjury credits it unconditionally).

    #[test]
    fn attacker_id_credited_to_arm_bar_player_not_handle_injury_attacker() {
        // Java: `InjuryTypeDropDodgeForSpp.handleInjury` calls
        // `injuryContext.setAttackerId(armBarPlayer.getId())` unconditionally, so SPP/box
        // credit goes to the arm-bar/diving-tackle player, never to the `pAttacker` argument.
        let mut t = InjuryTypeDropDodgeForSpp::new_with_arm_bar(Some("arm_bar_player".into()));
        let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, Some("real_attacker"), "p1", coord(), None, None, ApothecaryMode::Defender);
        assert_eq!(t.ctx.attacker_id.as_deref(), Some("arm_bar_player"));
    }

    #[test]
    fn pre_broken_armor_skips_armor_roll_goes_to_injury() {
        // If ctx.armor_broken is already set, the armor roll phase is skipped and injury roll runs
        let mut t = InjuryTypeDropDodgeForSpp::new();
        t.ctx.armor_broken = true; // pre-set broken
        let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(7), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken);
        assert_ne!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }

    /// isStab/isFoul/isVomitLike are all false for DropDodgeForSpp, so Mighty Blow
    /// applies normally — proves the factory is now reached.
    fn make_player(id: &str, armour: i32, skills: Vec<ffb_model::enums::SkillId>) -> ffb_model::model::player::Player {
        use std::collections::HashSet;
        use ffb_model::model::player::Player;
        use ffb_model::model::SkillWithValue;
        use ffb_model::enums::{PlayerType, PlayerGender};
        Player { id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour, starting_skills: skills.into_iter().map(SkillWithValue::new).collect(), extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default() }
    }

    fn game_with_attacker_and_defender(attacker_skills: Vec<ffb_model::enums::SkillId>) -> Game {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player("attacker", 7, attacker_skills));
        let mut away = crate::step::framework::test_team("away", 0);
        away.players.push(make_player("defender", 7, vec![]));
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn mighty_blow_adds_injury_modifier() {
        use ffb_mechanics::modifiers::Modifier;
        use ffb_model::enums::SkillId;
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow]);
        let mut t = InjuryTypeDropDodgeForSpp::new();
        t.ctx.armor_broken = true;
        let mut rng = GameRng::new(1);
        t.handle_injury(&game, &mut rng, Some("attacker"), "defender", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.injury_modifiers.contains(&Modifier::new("Mighty Blow", 1, game.rules)));
    }

    #[test]
    fn no_mighty_blow_no_injury_modifier() {
        use ffb_mechanics::modifiers::Modifier;
        let game = game_with_attacker_and_defender(vec![]);
        let mut t = InjuryTypeDropDodgeForSpp::new();
        t.ctx.armor_broken = true;
        let mut rng = GameRng::new(1);
        t.handle_injury(&game, &mut rng, Some("attacker"), "defender", coord(), None, None, ApothecaryMode::Defender);
        assert!(!t.ctx.injury_modifiers.contains(&Modifier::new("Mighty Blow", 1, game.rules)));
    }
}
