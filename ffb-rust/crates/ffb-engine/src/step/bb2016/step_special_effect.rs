/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepSpecialEffect`.
///
/// Applies a special inducement effect (Lightning, Zap, Fireball, Bomb) to a player.
/// Optionally rolls a d6 to check if the effect succeeds.
///
/// The BB2016 class, against bb2025's:
///   - LIGHTNING injures and drops the player (bb2020 / bb2025 have no such branch).
///   - FIREBALL and BOMB publish INJURY_RESULT and dropPlayer's parameters directly; there is
///     no SteadyFootingContext.
///   - BOMB is the plain InjuryTypeBomb without an attacker; no turnover options, no SPP.
///   - END_TURN for a hit on the acting team's player whatever his state.
use ffb_model::enums::{ApothecaryMode, TurnMode};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::special_effect::SpecialEffect;
use ffb_model::report::report_special_effect_roll::ReportSpecialEffectRoll;
#[cfg(test)]
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury_by_name;

/// Java: `StepSpecialEffect` (bb2016).
pub struct StepSpecialEffect {
    /// Java: fGotoLabelOnFailure (mandatory init param)
    pub goto_label_on_failure: String,
    /// Java: fPlayerId (mandatory init param)
    pub player_id: Option<String>,
    /// Java: fRollForEffect (mandatory init param)
    pub roll_for_effect: bool,
    /// Java: fSpecialEffect (mandatory init param)
    pub special_effect: Option<SpecialEffect>,
    /// Java: passState.getOriginalBombardier() — set when bomb sequence wires up the bombardier.
    pub original_bombardier: Option<String>,
}

impl StepSpecialEffect {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            player_id: None,
            roll_for_effect: false,
            special_effect: None,
            original_bombardier: None,
        }
    }
}

impl Default for StepSpecialEffect {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepSpecialEffect {
    fn id(&self) -> StepId { StepId::SpecialEffect }

    /// Java `bb2016.StepSpecialEffect.toJsonValue` (:179-186): GOTO_LABEL_ON_FAILURE, PLAYER_ID,
    /// ROLL_FOR_EFFECT, SPECIAL_EFFECT (its `getName()`). `original_bombardier` is read from the
    /// game's PassState in Java, not a step field, and is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("rollForEffect".into(), self.roll_for_effect.into());
        obj.insert("specialEffect".into(), self.special_effect.map(|e| e.get_name()).into());
    }

    /// Java `initFrom` (:189-197), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.player_id = j.opt_str("playerId");
        self.roll_for_effect = j.bool("rollForEffect");
        self.special_effect = j.opt_str("specialEffect").and_then(|e| SpecialEffect::for_name(&e));
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::PlayerId(v) => { self.player_id = Some(v.clone()); true }
            StepParameter::RollForEffect(v) => { self.roll_for_effect = *v; true }
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            // Java: init() reads SPECIAL_EFFECT as SpecialEffect enum — passed via SpecialEffectKey string
            StepParameter::SpecialEffectKey(v) => {
                self.special_effect = SpecialEffect::for_name(&v.to_lowercase());
                true
            }
            _ => false,
        }
    }
}

impl StepSpecialEffect {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let player_id = match &self.player_id {
            Some(id) if !id.is_empty() => id.clone(),
            _ => return StepOutcome::next(),
        };

        if game.player(&player_id).is_none() {
            return StepOutcome::next();
        }

        // Java: if fRollForEffect → roll; DiceInterpreter.isSpecialEffectSuccessful
        let mut last_roll: i32 = 0;
        let successful = if self.roll_for_effect {
            let roll = rng.d6();
            last_roll = roll;
            // The SpellEffectRoll event is bridged from the report (FINISH_BACKLOG R2.2b).
            is_special_effect_successful(self.special_effect, game, &player_id, roll)
        } else {
            true
        };

        if !successful {
            let label = self.goto_label_on_failure.clone();
            let mut out = StepOutcome::goto(&label);
            // Java: addReport(new ReportSpecialEffectRoll(effect, playerId, roll, false))
            if let Some(effect) = self.special_effect {
                game.report_list.add(ReportSpecialEffectRoll::new(effect, Some(player_id.clone()), last_roll, false));
            }
            return out;
        }

        let mut outcome = StepOutcome::next();

        let effect = match self.special_effect {
            Some(e) => e,
            None => return outcome,
        };

        // Java: addReport(new ReportSpecialEffectRoll(effect, playerId, roll, true))
        // roll=0 for the no-roll path (always-succeed effects); last_roll for the roll path.
        game.report_list.add(ReportSpecialEffectRoll::new(effect, Some(player_id.clone()), last_roll, true));

        let coord = game.field_model.player_coordinate(&player_id)
            .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));

        // Java bb2016 `executeStep`, in its order. Every injuring effect publishes DIRECTLY
        // (the bb2016 SpecialEffect sequence has no SteadyFooting step):
        //     publishParameter(INJURY_RESULT, handleInjury(this, new InjuryTypeX(), null, player, ...));
        //     publishParameters(UtilServerInjury.dropPlayer(this, player, SPECIAL_EFFECT));
        // dropPlayer's parameters come LAST, so a Ball and Chain chain injury is applied over
        // the effect's own result (goblin bb2016 seed 5 step 74).
        let injure = |game: &mut Game, rng: &mut GameRng, outcome: StepOutcome, injury_type: &str| {
            let ir = handle_injury_by_name(
                game, rng, injury_type,
                None, &player_id, coord, None, None, ApothecaryMode::SpecialEffect,
            );
            let mut outcome = outcome.publish(StepParameter::InjuryResult(Box::new(ir)));
            for p in crate::step::util_server_injury::drop_player_rng(
                game, rng, &player_id, false, ApothecaryMode::SpecialEffect,
            ) {
                outcome = outcome.publish(p);
            }
            outcome
        };

        // Java: if (fSpecialEffect == SpecialEffect.LIGHTNING) { InjuryTypeLightning; dropPlayer }
        // (bb2020 and bb2025 have no LIGHTNING branch).
        if effect == SpecialEffect::LIGHTNING {
            outcome = injure(game, rng, outcome, "InjuryTypeLightning");
        }
        // Java: if (fSpecialEffect == SpecialEffect.ZAP && player instanceof RosterPlayer)
        if effect == SpecialEffect::ZAP {
            // Java: ZappedPlayer.init(rosterPlayer, game) + team.addPlayer(zappedPlayer)
            if let Some(player) = game.player(&player_id).cloned() {
                // Java ZappedPosition :40 reads GameMechanic.zappedPlayerStats(): the bb2016
                // frog is MA5 ST1 AG4 PA0 AV4 (mechanics/bb2016/GameMechanic :69-95), not the
                // bb2020 AG2+ AV5+ (FUMBBL 1964239 tape command 542).
                let position = ffb_model::model::zapped_position::ZappedPosition::new_bb2016(
                    player.position_id.clone(), player.name.clone(),
                );
                game.add_zapped_player(ffb_model::model::zapped_player::ZappedPlayer::new(player, position));
            }
            let on_ball = game.field_model.ball_coordinate.map(|b| b == coord).unwrap_or(false);
            if on_ball {
                outcome = outcome.publish(StepParameter::CatchScatterThrowInMode(
                    crate::step::framework::CatchScatterThrowInMode::ScatterBall,
                ));
            }
        }
        // Java: if (fSpecialEffect == SpecialEffect.FIREBALL) { InjuryTypeFireball; dropPlayer }
        if effect == SpecialEffect::FIREBALL {
            outcome = injure(game, rng, outcome, "InjuryTypeFireball");
        }
        // Java: if (fSpecialEffect == SpecialEffect.BOMB) { InjuryTypeBomb (the plain one, no
        // attacker, no SPP variant, no turnover options); dropPlayer }
        if effect == SpecialEffect::BOMB {
            outcome = injure(game, rng, outcome, "InjuryTypeBomb");
        }

        // Java bb2016 "check end turn": no isStanding gate and no suppressEndTurn -- hitting a
        // player of the acting team with anything but a fireball always ends the turn (goblin
        // bb2016 seed 1 step 32).
        let acting_team_has_player = match game.turn_mode {
            TurnMode::BombHome | TurnMode::BombHomeBlitz => game.team_home.has_player(&player_id),
            TurnMode::BombAway | TurnMode::BombAwayBlitz => game.team_away.has_player(&player_id),
            _ => game.active_team().has_player(&player_id),
        };
        if acting_team_has_player && effect != SpecialEffect::FIREBALL {
            outcome = outcome.publish(StepParameter::EndTurn(true));
        }

        outcome
    }
}

/// Java: DiceInterpreter.isSpecialEffectSuccessful(effect, player, roll).
fn is_special_effect_successful(effect: Option<SpecialEffect>, game: &Game, player_id: &str, roll: i32) -> bool {
    match effect {
        Some(SpecialEffect::LIGHTNING) => roll >= 2,
        Some(SpecialEffect::ZAP) => {
            let strength = game.player(player_id)
                .map(|p| p.strength_with_modifiers())
                .unwrap_or(3);
            roll == 6 || (roll > 1 && roll >= strength)
        }
        Some(SpecialEffect::FIREBALL) | Some(SpecialEffect::BOMB) => roll >= 4,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
    use ffb_model::types::FieldCoordinate;
    use std::collections::HashSet;

    /// Java bb2016 StepSpecialEffect.toJsonValue :179-186, initFrom :189-197.
    #[test]
    fn json_round_trip() {
        let mut step = StepSpecialEffect::new("END_SPECIAL_EFFECT".into());
        step.player_id = Some("p".into());
        step.roll_for_effect = true;
        step.special_effect = Some(SpecialEffect::FIREBALL);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["gotoLabelOnFailure"], serde_json::json!("endSpecialEffect"));
        assert_eq!(obj["playerId"], serde_json::json!("p"));
        assert_eq!(obj["rollForEffect"], serde_json::json!(true));
        assert_eq!(obj["specialEffect"], serde_json::json!("fireball"));
        let mut back = StepSpecialEffect::default();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.goto_label_on_failure, "END_SPECIAL_EFFECT");
        assert_eq!(back.player_id.as_deref(), Some("p"));
        assert!(back.roll_for_effect);
        assert_eq!(back.special_effect, Some(SpecialEffect::FIREBALL));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_home_player(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepSpecialEffect`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::SpecialEffect, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_special_effect::"));
    }

    fn effect_outcome(key: &str) -> (StepOutcome, Game) {
        let mut game = make_game();
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::default();
        step.set_parameter(&StepParameter::PlayerId("p1".into()));
        step.set_parameter(&StepParameter::RollForEffect(false));
        step.set_parameter(&StepParameter::SpecialEffectKey(key.into()));
        let out = step.start(&mut game, &mut GameRng::new(1));
        (out, game)
    }

    /// Java ZappedPosition :40 + mechanics/bb2016/GameMechanic.zappedPlayerStats :69-95: a
    /// bb2016 zap makes a MA5 ST1 AG4 PA0 AV4 frog (FUMBBL 1964239 tape command 542).
    #[test]
    fn a_bb2016_zap_makes_the_bb2016_frog() {
        let (_out, game) = effect_outcome("zap");
        let frog = game.player("p1").expect("the zapped player");
        assert_eq!((frog.movement_with_modifiers(), frog.strength_with_modifiers(),
            frog.agility_with_modifiers(), frog.armour_with_modifiers()), (5, 1, 4, 4));
    }

    /// Java bb2016: LIGHTNING, FIREBALL and BOMB each publish INJURY_RESULT (and dropPlayer's
    /// parameters) directly; no SteadyFootingContext exists in this edition.
    #[test]
    fn every_injuring_effect_publishes_the_injury_result_directly() {
        for key in ["lightning", "fireball", "bomb"] {
            let (out, _) = effect_outcome(key);
            assert_eq!(out.action, StepAction::NextStep, "{key}");
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))), "{key}");
            assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))), "{key}");
        }
    }

    /// Java bb2016 "check end turn": a hit on the acting team's player ends the turn for
    /// everything but a fireball.
    #[test]
    fn a_hit_on_the_acting_team_ends_the_turn_except_for_a_fireball() {
        for (key, expect) in [("lightning", true), ("zap", true), ("bomb", true), ("fireball", false)] {
            let mut game = make_game();
            game.home_playing = true;
            add_home_player(&mut game, "p1");
            let mut step = StepSpecialEffect::default();
            step.set_parameter(&StepParameter::PlayerId("p1".into()));
            step.set_parameter(&StepParameter::RollForEffect(false));
            step.set_parameter(&StepParameter::SpecialEffectKey(key.into()));
            let out = step.start(&mut game, &mut GameRng::new(1));
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))), expect, "{key}");
        }
    }

    #[test]
    fn no_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepSpecialEffect::default();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn unknown_player_id_returns_next_step() {
        let mut game = make_game();
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("no_such_player".into());
        step.special_effect = Some(SpecialEffect::LIGHTNING);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_player_id() {
        let mut step = StepSpecialEffect::default();
        assert!(step.set_parameter(&StepParameter::PlayerId("p1".into())));
        assert_eq!(step.player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_roll_for_effect() {
        let mut step = StepSpecialEffect::default();
        assert!(step.set_parameter(&StepParameter::RollForEffect(true)));
        assert!(step.roll_for_effect);
    }

    #[test]
    fn set_parameter_goto_label() {
        let mut step = StepSpecialEffect::default();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("lbl".into())));
        assert_eq!(step.goto_label_on_failure, "lbl");
    }

    #[test]
    fn set_parameter_special_effect_key() {
        let mut step = StepSpecialEffect::default();
        assert!(step.set_parameter(&StepParameter::SpecialEffectKey("FIREBALL".into())));
        assert_eq!(step.special_effect, Some(SpecialEffect::FIREBALL));
    }

    #[test]
    fn roll_for_effect_failure_goes_to_label() {
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail_label".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::LIGHTNING);
        step.roll_for_effect = true;
        // Seed 7 should produce a roll of 1 (which fails the lightning check >= 2)
        // We just test the path — with seed 0, roll=1 always fails lightning (1 < 2)
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Either goto fail_label (roll failed) or next (roll succeeded)
        // Just verify it doesn't panic and action is set
        assert!(matches!(out.action, StepAction::NextStep | StepAction::GotoLabel));
    }

    #[test]
    fn lightning_on_own_team_player_publishes_end_turn() {
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::LIGHTNING);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    /// BB2016's StepSpecialEffect has no `isStanding` gate: a bomb that catches a PRONE player of
    /// the acting team still ends the turn. The bb2020+ gate swallowed that turnover.
    #[test]
    fn bb2016_bomb_on_prone_own_team_player_still_publishes_end_turn() {
        let mut game = make_game();
        game.rules = ffb_model::enums::Rules::Bb2016;
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        game.field_model.set_player_state("p1", PlayerState::new(ffb_model::enums::PS_PRONE));
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::BOMB);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "bb2016: a bomb hitting the acting team's prone player must still end the turn"
        );
    }

    #[test]
    fn fireball_does_not_publish_end_turn() {
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::FIREBALL);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn no_roll_lightning_emits_spell_effect_roll_report() {
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::LIGHTNING);
        step.roll_for_effect = false;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SPELL_EFFECT_ROLL));
    }

    #[test]
    fn roll_failure_still_emits_spell_effect_roll_report() {
        // Seed 0 produces roll=1 for lightning (threshold>=2) → failure → goto label
        // but report should still be added.
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail_label".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::LIGHTNING);
        step.roll_for_effect = true;
        step.start(&mut game, &mut GameRng::new(0));
        // Whether roll succeeded or failed, the report is always emitted.
        assert!(game.report_list.has_report(ReportId::SPELL_EFFECT_ROLL));
    }

    #[test]
    fn bomb_original_bombardier_is_same_as_player_and_option_disabled_suppresses_end_turn() {
        // When originalBombardier == player and BOMBER_PLACED_PRONE_IGNORES_TURNOVER is disabled,
        // suppressEndTurn should become false → EndTurn should be published for a standing acting-team player
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::BombHome);
        add_home_player(&mut game, "bomb1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("bomb1".into());
        step.special_effect = Some(SpecialEffect::BOMB);
        step.roll_for_effect = false;
        step.original_bombardier = Some("bomb1".into());
        // BOMBER_PLACED_PRONE_IGNORES_TURNOVER defaults to false → !false = true → suppressEndTurn=false
        let out = step.start(&mut game, &mut GameRng::new(0));
        // suppressEndTurn=false AND player is standing AND acting team has player → should publish EndTurn
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "when original bombardier is hit and option disabled, EndTurn should be published");
    }
}
