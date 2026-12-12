/// Translation of com.fumbbl.ffb.server.injury.injuryType.InjuryTypeBreathFireForSpp.
/// ModificationAware: standard armor roll + injury roll. savedByArmour -> PRONE (default).
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_PRONE};
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory;
use crate::injury::{InjuryContext, InjuryTypeServer, do_armor_roll, do_injury_roll_for_player};
use crate::injury::injuryType::modification_aware_injury_type_server::{ModificationAwareInjuryType, modification_aware_handle_injury, leak_injury_modifier};

pub struct InjuryTypeBreatheFireForSpp { ctx: InjuryContext }
impl InjuryTypeBreatheFireForSpp { pub fn new() -> Self { Self { ctx: InjuryContext::new(ApothecaryMode::Defender) } } }
impl Default for InjuryTypeBreatheFireForSpp { fn default() -> Self { Self::new() } }

impl InjuryTypeServer for InjuryTypeBreatheFireForSpp {
    fn java_type_name(&self) -> &'static str { "breatheFireForSpp" }
    fn java_class_name(&self) -> &'static str { "BreatheFireForSpp" }
    fn is_vomit_like(&self) -> bool { true }
    fn handle_injury(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, from_coord: Option<FieldCoordinate>, old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode) {
        modification_aware_handle_injury(self, game, rng, attacker_id, defender_id, coord, from_coord, old_ctx, apo_mode);
    }
    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    // Bug (fixed, flag audit 2026-08-01): falling_down_causes_turnover was hardcoded false;
    // the Java model class has NO override (InjuryType base default is true — only
    // CrowdPush/Saboteur/TrapDoorFall families override to false).
    /// Java: `BreatheFireForSpp.isWorthSpps()` — true.
    fn is_worth_spps(&self) -> bool { true }
    /// Java: `BreatheFireForSpp.isCausedByOpponent()` — true.
    fn is_caused_by_opponent(&self) -> bool { true }
    /// Java: `new BreatheFireForSpp()` constructor passes `SendToBoxReason.BREATHE_FIRE` to the
    /// `InjuryType` base class.
    fn send_to_box_reason(&self) -> Option<ffb_model::enums::SendToBoxReason> {
        Some(ffb_model::enums::SendToBoxReason::BreatheFire)
    }
}
impl ModificationAwareInjuryType for InjuryTypeBreatheFireForSpp {
    /// Java `injuryRoll` ends with the context-less `setInjury(pDefender, gameState, diceRoller)`.
    fn interprets_member_injury(&self) -> bool { true }
    fn armour_roll(&mut self, game: &Game, rng: &mut GameRng, _attacker_id: Option<&str>, defender_id: &str, roll: bool) {
        // Java: `if (!injuryContext.isArmorBroken()) { if (roll) setArmorRoll(rollArmour());
        // setArmorBroken(isArmourBroken(...)); }` — a Ball & Chain defender arrives pre-broken
        // (placedProneCausesInjuryRoll) and rolls NO armour; Rust rolled it anyway, so a breathed-on
        // Fanatic's injury was lost (star tier: chaos_dwarf vs goblin bb2020 seed 1).
        if self.ctx.armor_broken {
            return;
        }
        if roll {
            do_armor_roll(game, rng, &mut self.ctx, defender_id);
        } else {
            crate::injury::recalc_armor_broken(game, &mut self.ctx, defender_id);
        }
    }
    fn injury_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str) {
        // Java: `factory.findInjuryModifiers(game, injuryContext, pAttacker, pDefender,
        // isStab(), isFoul(), isVomitLike())` — BreatheFireForSpp.isVomitLike() is true,
        // isStab()/isFoul() are false (inherited InjuryType defaults).
        if let Some(defender) = game.player(defender_id) {
            let attacker = attacker_id.and_then(|aid| game.player(aid));
            let factory = InjuryModifierFactory::new(game.rules);
            for m in factory.find_injury_modifiers(game, attacker, defender, false, false, true) {
                self.ctx.add_injury_modifier(leak_injury_modifier(m.as_ref(), attacker, defender, game.rules));
            }
        }
        do_injury_roll_for_player(rng, &mut self.ctx, game, defender_id);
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
        let mut t = InjuryTypeBreatheFireForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert_eq!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn armor_break_results_in_injury_roll() {
        let mut t = InjuryTypeBreatheFireForSpp::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(2), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken); assert_ne!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    /// Java: armourRoll is wrapped in `if (!injuryContext.isArmorBroken())`.
    #[test]
    fn pre_broken_armour_is_not_rerolled() {
        let mut t = InjuryTypeBreatheFireForSpp::new(); let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.armour_roll(&game_with_armor(13), &mut rng, None, "p1", true);
        assert!(t.ctx.armor_broken);
        assert!(t.ctx.armor_roll.is_none());
    }
    #[test]
    fn turnover_default_true() { assert!(InjuryTypeBreatheFireForSpp::new().falling_down_causes_turnover()); }
    #[test]
    fn send_to_box_reason_is_breathe_fire() {
        use ffb_model::enums::SendToBoxReason;
        assert_eq!(InjuryTypeBreatheFireForSpp::new().send_to_box_reason(), Some(SendToBoxReason::BreatheFire));
    }
    #[test]
    fn new_creates_instance_with_correct_apo_mode() {
        let t = InjuryTypeBreatheFireForSpp::new();
        assert_eq!(t.ctx.apothecary_mode, ApothecaryMode::Defender);
    }
    #[test]
    fn injury_context_returns_context() {
        let t = InjuryTypeBreatheFireForSpp::new();
        assert_eq!(t.injury_context().apothecary_mode, ApothecaryMode::Defender);
    }

    /// isVomitLike=true blocks Mighty Blow, and DirtyPlayer needs isFoul=true, so no
    /// attacker skill applies for BreatheFireForSpp. Niggling Injuries (defender-side,
    /// BB2016-only since BB2025 has no niggling modifiers) proves the factory is reached.
    fn game_with_niggling_defender(rules: Rules, niggling_injuries: i32) -> Game {
        use std::collections::HashSet;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(Player { id: "p1".into(), name: "p1".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, lasting_injuries: vec![Some(ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi); niggling_injuries as usize], stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default() });
        Game::new(home, crate::step::framework::test_team("away", 0), rules)
    }

    #[test]
    fn niggling_injury_adds_injury_modifier() {
        use ffb_mechanics::modifiers::Modifier;
        let game = game_with_niggling_defender(Rules::Bb2016, 1);
        let mut t = InjuryTypeBreatheFireForSpp::new();
        let mut rng = GameRng::new(1);
        t.injury_roll(&game, &mut rng, None, "p1");
        assert!(t.ctx.injury_modifiers.contains(&Modifier::new("1 Niggling Injury", 1, game.rules)));
    }

    #[test]
    fn no_niggling_injury_no_injury_modifier() {
        use ffb_mechanics::modifiers::Modifier;
        let game = game_with_niggling_defender(Rules::Bb2016, 0);
        let mut t = InjuryTypeBreatheFireForSpp::new();
        let mut rng = GameRng::new(1);
        t.injury_roll(&game, &mut rng, None, "p1");
        assert!(!t.ctx.injury_modifiers.contains(&Modifier::new("1 Niggling Injury", 1, game.rules)));
    }
}
