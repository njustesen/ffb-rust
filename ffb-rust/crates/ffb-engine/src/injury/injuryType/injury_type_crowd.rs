/// Translation of com.fumbbl.ffb.server.injury.injuryType.InjuryTypeCrowd (abstract).
///
/// Provides shared crowd-push handleInjury logic for CrowdPush/TrapDoorFall variants.
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_RESERVE};
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory;
use crate::injury::{InjuryContext, do_injury_roll_for_player};
use crate::injury::injuryType::modification_aware_injury_type_server::leak_injury_modifier;

pub(crate) fn crowd_handle_injury(
    ctx: &mut InjuryContext, game: &Game, rng: &mut GameRng,
    attacker_id: Option<&str>, defender_id: &str,
    coord: FieldCoordinate, apo_mode: ApothecaryMode,
) {
    ctx.defender_id = Some(defender_id.to_owned());
    ctx.attacker_id = attacker_id.map(str::to_owned);
    ctx.defender_coordinate = Some(coord);
    ctx.apothecary_mode = apo_mode;
    ctx.armor_broken = true;
    // Java: `factory.findInjuryModifiers(game, injuryContext, pAttacker, pDefender,
    // isStab(), isFoul(), isVomitLike())` — CrowdPush/CrowdPushForSpp (the InjuryType
    // wrapped by InjuryTypeCrowd) don't override any of isStab/isFoul/isVomitLike, so
    // all three are false (inherited InjuryType defaults).
    if let Some(defender) = game.player(defender_id) {
        // §U1.5 CROWD_INJURY_NO_ATTACKER_MODIFIERS (upstream dc7135988, master 09-04; 0909
        // `InjuryTypeCrowd.java:35` passes null): the crowd causes the injury. 3.2.0 :33 passes
        // pAttacker. The context keeps the attacker id (SPP) on both sides.
        let attacker = attacker_id.and_then(|aid| game.player(aid))
            .filter(|_| !game.server_revision
                .is_on(ffb_model::model::server_revision::sw::CROWD_INJURY_NO_ATTACKER_MODIFIERS));
        let factory = InjuryModifierFactory::new(game.rules);
        for m in factory.find_injury_modifiers(game, attacker, defender, false, false, false) {
            ctx.add_injury_modifier(leak_injury_modifier(m.as_ref(), attacker, defender, game.rules));
        }
    }
    do_injury_roll_for_player(rng, ctx, game, defender_id);
    if !ctx.is_casualty() && !ctx.is_knocked_out() {
        ctx.injury = Some(PlayerState::new(PS_RESERVE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{ApothecaryMode, Rules};
    use ffb_model::model::game::Game;
    use crate::step::framework::test_team;
    use ffb_model::types::FieldCoordinate;


    #[test]
    fn sets_armor_broken_true() {
        let game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut rng = GameRng::new(1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        crowd_handle_injury(&mut ctx, &game, &mut rng, None, "def1",
            FieldCoordinate::new(0, 0), ApothecaryMode::Defender);
        assert!(ctx.armor_broken);
    }

    #[test]
    fn injury_is_set_after_call() {
        let game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut rng = GameRng::new(1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        crowd_handle_injury(&mut ctx, &game, &mut rng, None, "def1",
            FieldCoordinate::new(0, 0), ApothecaryMode::Defender);
        assert!(ctx.injury.is_some());
    }


    #[test]
    fn coordinate_values_are_preserved() {
        let game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut rng = GameRng::new(1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        let coord = FieldCoordinate::new(5, 12);
        crowd_handle_injury(&mut ctx, &game, &mut rng, None, "def1", coord, ApothecaryMode::Defender);
        assert_eq!(ctx.defender_coordinate, Some(coord));
    }

    // NOTE (test equalization): context-storage / Default / Rust-dispatch plumbing tests
    // pruned — no faithful Java twins (Java's CALLER sets the context ids).

    /// isStab/isFoul/isVomitLike are all false for CrowdPush/CrowdPushForSpp, so Mighty
    /// Blow applies normally (same as a block) — proves the factory is now reached with
    /// real attacker/defender players (the earlier tests use unregistered ids, so the
    /// `game.player(..)` lookup inside `crowd_handle_injury` always misses).
    fn make_player(id: &str, skills: Vec<ffb_model::enums::SkillId>) -> ffb_model::model::player::Player {
        use std::collections::HashSet;
        use ffb_model::model::player::Player;
        use ffb_model::model::SkillWithValue;
        use ffb_model::enums::{PlayerType, PlayerGender};
        Player { id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: skills.into_iter().map(SkillWithValue::new).collect(), extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default() }
    }

    fn game_with_attacker_and_defender(attacker_skills: Vec<ffb_model::enums::SkillId>) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(make_player("attacker", attacker_skills));
        let mut away = test_team("away", 0);
        away.players.push(make_player("defender", vec![]));
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn mighty_blow_adds_injury_modifier() {
        use ffb_mechanics::modifiers::Modifier;
        use ffb_model::enums::SkillId;
        let mut game = game_with_attacker_and_defender(vec![SkillId::MightyBlow]);
        // 3.2.0 InjuryTypeCrowd.java:33 passes pAttacker (CROWD_INJURY_NO_ATTACKER_MODIFIERS below).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let mut rng = GameRng::new(1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        crowd_handle_injury(&mut ctx, &game, &mut rng, Some("attacker"), "defender",
            FieldCoordinate::new(0, 0), ApothecaryMode::Defender);
        assert!(ctx.injury_modifiers.contains(&Modifier::new("Mighty Blow", 1, game.rules)));
    }

    /// §U1.5 CROWD_INJURY_NO_ATTACKER_MODIFIERS: 3.2.0 `InjuryTypeCrowd.java:33` hands the pusher
    /// to findInjuryModifiers (his Mighty Blow applies); 0909 `:35` (upstream dc7135988) hands
    /// null, in all three editions. The context keeps the attacker id on both sides.
    #[test]
    fn crowd_injury_ignores_the_pushers_mighty_blow_from_the_switch_on() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::server_revision::ServerRevision;
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            // The base finds the pusher's modifiers as the edition's factory does (bb2025: Mighty
            // Blow, the pinned test above); at 0909 no edition finds any.
            for (rev, on) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
                let mut game = game_with_attacker_and_defender(vec![SkillId::MightyBlow]);
                game.rules = rules;
                game.server_revision = rev;
                let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
                crowd_handle_injury(&mut ctx, &game, &mut GameRng::new(1), Some("attacker"), "defender",
                    FieldCoordinate::new(0, 0), ApothecaryMode::Defender);
                if on {
                    assert!(ctx.injury_modifiers.is_empty(), "{rules:?}: no pusher modifier at 0909");
                } else if rules == Rules::Bb2025 {
                    assert!(ctx.injury_modifiers.contains(
                        &ffb_mechanics::modifiers::Modifier::new("Mighty Blow", 1, rules)),
                        "bb2025 base applies the pusher's Mighty Blow");
                }
                assert_eq!(ctx.attacker_id.as_deref(), Some("attacker"));
            }
        }
    }

    #[test]
    fn no_mighty_blow_no_injury_modifier() {
        use ffb_mechanics::modifiers::Modifier;
        let game = game_with_attacker_and_defender(vec![]);
        let mut rng = GameRng::new(1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        crowd_handle_injury(&mut ctx, &game, &mut rng, Some("attacker"), "defender",
            FieldCoordinate::new(0, 0), ApothecaryMode::Defender);
        assert!(!ctx.injury_modifiers.contains(&Modifier::new("Mighty Blow", 1, game.rules)));
    }
}
