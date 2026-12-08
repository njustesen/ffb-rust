/// 1:1 translation of BB2016 `WitchBrewHandler`.
use ffb_model::enums::CardEffect;
use ffb_model::model::game::Game;
use ffb_model::inducement::card::Card;
use ffb_model::util::rng::GameRng;
use crate::dice_interpreter::DiceInterpreter;
use crate::inducements::card_handler::CardHandler;

pub struct WitchBrewHandler;

impl WitchBrewHandler {
    pub fn new() -> Self { Self }
}

impl Default for WitchBrewHandler {
    fn default() -> Self { Self::new() }
}

impl CardHandler for WitchBrewHandler {
    fn handler_key_name(&self) -> &'static str { "WITCH_BREW" }

    fn get_name(&self) -> &'static str { "WitchBrewHandler" }

    /// Java: rollCardEffect() → interpretWitchBrewRoll(roll) → addCardEffect(player, effect) → report.
    fn activate_on_game(&self, game: &mut Game, card: &Card, player_id: &str, rng: &mut GameRng) -> bool {
        let roll = rng.d6();
        let effect = DiceInterpreter::interpret_witch_brew_roll(roll);
        // Java `FieldModel.addCardEffect`: the effect AND its temporary skills (Sedative: Really
        // Stupid; Mad Cap Mushroom: Jump Up + No Hands) under the effect's name.
        if let Some(e) = effect {
            let _ = ffb_model::model::change::model_change_processor::java_add_card_effect(game, Some(player_id), Some(e));
        }
        let mut report = ffb_model::report::report_card_effect_roll::ReportCardEffectRoll::new(
            card.name.clone(), roll,
        );
        // Java CARD_EFFECT (JsonEnumWithNameOption): the effect's getName().
        report.set_card_effect(effect.map(|e| e.name().to_string()));
        game.report_list.add(report);
        true
    }

    /// Java: remove SEDATIVE and MAD_CAP_MUSHROOM_POTION if present.
    fn deactivate_on_game(&self, game: &mut Game, _card: &Card, player_id: &str) {
        use ffb_model::model::change::model_change_processor::java_remove_card_effect;
        if game.field_model.has_card_effect(player_id, CardEffect::Sedative) {
            java_remove_card_effect(game, player_id, CardEffect::Sedative);
        }
        if game.field_model.has_card_effect(player_id, CardEffect::MadCapMushroomPotion) {
            java_remove_card_effect(game, player_id, CardEffect::MadCapMushroomPotion);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target {
                return s;
            }
        }
        panic!("no seed for d6={}", target);
    }

    /// "p1" is on the home roster: Java's `addCardEffect` is a no-op for an unknown player.
    fn make_game() -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.team_home.players.push(ffb_model::model::player::Player { id: "p1".into(), ..Default::default() });
        game
    }

    #[test]
    fn is_responsible_for_correct_key() {
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        assert!(h.is_responsible(&card));
        let other = Card::new("Other", Some("OTHER_KEY"));
        assert!(!h.is_responsible(&other));
    }

    #[test]
    fn allows_player_default_returns_true() {
        let h = WitchBrewHandler;
        let game = make_game();
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        assert!(h.allows_player(&game, &card, "player1"));
    }

    #[test]
    fn activate_returns_true() {
        let mut game = make_game();
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        let mut rng = GameRng::new(0);
        assert!(h.activate_on_game(&mut game, &card, "player1", &mut rng));
    }

    #[test]
    fn activate_roll_1_gives_mad_cap_mushroom_potion() {
        let mut game = make_game();
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        let mut rng = GameRng::new(seed_for_d6(1));
        h.activate_on_game(&mut game, &card, "p1", &mut rng);
        assert!(game.field_model.has_card_effect("p1", CardEffect::MadCapMushroomPotion));
    }

    #[test]
    fn activate_roll_3_gives_sedative() {
        let mut game = make_game();
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        let mut rng = GameRng::new(seed_for_d6(3));
        h.activate_on_game(&mut game, &card, "p1", &mut rng);
        assert!(game.field_model.has_card_effect("p1", CardEffect::Sedative));
        // Java `FieldModel.addCardEffect` (:397-407): the effect's skills join the player as
        // temporary skills under the effect's name; `removeCardEffect` (:471-485) takes them away.
        assert!(game.player("p1").unwrap().has_skill(ffb_model::enums::SkillId::ReallyStupid));
        h.deactivate_on_game(&mut game, &card, "p1");
        assert!(!game.player("p1").unwrap().has_skill(ffb_model::enums::SkillId::ReallyStupid));
    }

    /// R7.3 (the cert20 census never saw `cardEffectRoll`). Java WitchBrewHandler.activate
    /// (:24-34): ReportCardEffectRoll(card, roll) with the interpreted effect's name, none for a
    /// roll without one.
    #[test]
    fn activate_reports_the_card_roll_and_its_effect() {
        use ffb_model::report::report_card_effect_roll::ReportCardEffectRoll;
        let report = |target: i32| {
            let mut game = make_game();
            let card = Card::new("Witch Brew", Some("WITCH_BREW"));
            WitchBrewHandler.activate_on_game(&mut game, &card, "p1", &mut GameRng::new(seed_for_d6(target)));
            game.report_list.get_reports().iter()
                .find_map(|r| (r.as_ref() as &dyn std::any::Any).downcast_ref::<ReportCardEffectRoll>())
                .map(|r| (r.get_card().to_string(), r.get_roll(), r.get_card_effect().map(str::to_string)))
                .expect("ReportCardEffectRoll")
        };
        assert_eq!(report(3), ("Witch Brew".to_string(), 3, Some("Sedative".to_string())));
        assert_eq!(report(1), ("Witch Brew".to_string(), 1, Some("MadCapMushroomPotion".to_string())));
        assert_eq!(report(2), ("Witch Brew".to_string(), 2, None));
    }

    #[test]
    fn activate_roll_2_gives_no_effect() {
        let mut game = make_game();
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        let mut rng = GameRng::new(seed_for_d6(2));
        h.activate_on_game(&mut game, &card, "p1", &mut rng);
        assert!(!game.field_model.has_card_effect("p1", CardEffect::MadCapMushroomPotion));
        assert!(!game.field_model.has_card_effect("p1", CardEffect::Sedative));
    }

    #[test]
    fn deactivate_removes_sedative() {
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 5));
        game.field_model.add_card_effect("p1", CardEffect::Sedative);
        assert!(game.field_model.has_card_effect("p1", CardEffect::Sedative));
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        h.deactivate_on_game(&mut game, &card, "p1");
        assert!(!game.field_model.has_card_effect("p1", CardEffect::Sedative));
    }

    #[test]
    fn deactivate_removes_mad_cap_mushroom_potion() {
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 5));
        game.field_model.add_card_effect("p1", CardEffect::MadCapMushroomPotion);
        assert!(game.field_model.has_card_effect("p1", CardEffect::MadCapMushroomPotion));
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        h.deactivate_on_game(&mut game, &card, "p1");
        assert!(!game.field_model.has_card_effect("p1", CardEffect::MadCapMushroomPotion));
    }

    #[test]
    fn deactivate_is_noop_when_no_effects() {
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 5));
        let h = WitchBrewHandler;
        let card = Card::new("Witch Brew", Some("WITCH_BREW"));
        h.deactivate_on_game(&mut game, &card, "p1");
        assert!(!game.field_model.has_card_effect("p1", CardEffect::Sedative));
        assert!(!game.field_model.has_card_effect("p1", CardEffect::MadCapMushroomPotion));
    }

    #[test]
    fn get_name_returns_struct_name() {
        let h = WitchBrewHandler;
        assert_eq!(h.get_name(), "WitchBrewHandler");
    }
}
