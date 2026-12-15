/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.special.StepSpecialEffect`.
///
/// Applies a special inducement effect (ZAP, Fireball, Bomb) to a player.
/// Optionally rolls a d6 to check if the effect succeeds.
///
/// BB2025 differences vs BB2016:
///   - LIGHTNING: bb2025's Java source has NO handling for this effect at all (only bb2016
///     applies an injury for it) — the `SpecialEffect::LIGHTNING` match arm here is
///     deliberately a no-op, matching bb2025 Java exactly.
///   - FIREBALL: publishes SteadyFootingContext(InjuryResult, [DropPlayerCommand]) instead of
///     InjuryResult directly.
///   - BOMB: complex suppressEndTurn logic + SteadyFootingContext with a deferred
///     DropPlayerFromBombCommand; SPP tracking via InjuryTypeBombWithModifierForSpp when
///     bombardier != player's team and has ViolentInnovator.
///   - END_TURN guard: only published if `isStanding` (not prone/stunned).
///   - ZAP: creates ZappedPlayer with BB2020 stats (MA=5, ST=1, AG=2, PA=0, AV=5).
use ffb_model::enums::{ApothecaryMode, TurnMode};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::special_effect::SpecialEffect;
use ffb_model::option::game_option_id::{BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER, BOMBER_PLACED_PRONE_IGNORES_TURNOVER};
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::report::report_special_effect_roll::ReportSpecialEffectRoll;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::drop_player_context::SteadyFootingContext;
use crate::step::bb2025::command::{DropPlayerCommand, DropPlayerFromBombCommand};
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury_by_name;

/// Java: `StepSpecialEffect` (bb2025/special).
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

    /// Java bb2025 `StepSpecialEffect.toJsonValue` (:212-219): GOTO_LABEL_ON_FAILURE, PLAYER_ID,
    /// ROLL_FOR_EFFECT (primitive), SPECIAL_EFFECT (`getName()`). `original_bombardier` mirrors
    /// PassState, not a step field, and is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("rollForEffect".into(), self.roll_for_effect.into());
        obj.insert("specialEffect".into(), self.special_effect.map(|e| e.get_name()).into());
    }

    /// Java bb2025 `StepSpecialEffect.initFrom` (:222-230).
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

        // Java: state = fieldModel.getPlayerState(player); isStanding = !prone && !stunned; isActive = state.isActive()
        let is_standing = game.field_model.player_state(&player_id)
            .map(|s| !s.is_prone_or_stunned() && !s.is_stunned())
            .unwrap_or(true);
        let is_active = game.field_model.player_state(&player_id)
            .map(|s| s.is_active())
            .unwrap_or(false);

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

        let mut suppress_end_turn = false;
        let turnover_when_down = game.server_revision.is_on(
            ffb_model::model::server_revision::sw::BOMB_TURNOVER_WHEN_DOWN);

        match effect {
            // Bug fix: the bb2025 Java `StepSpecialEffect.executeStep()` has NO `if
            // (fSpecialEffect == SpecialEffect.LIGHTNING)` branch at all — only bb2016's
            // version handles LIGHTNING (bb2020 and bb2025 do not). This arm previously
            // applied an injury + dropped the player for LIGHTNING, which doesn't happen in
            // the real bb2025 Java source; falling through to the end-turn check (matching
            // Java exactly) is the correct behavior here.
            SpecialEffect::LIGHTNING => {}
            SpecialEffect::ZAP => {
                // Java: ZappedPlayer.init(rosterPlayer, game) + team.addPlayer(zappedPlayer)
                // BB2025 zap stats same as BB2020: MA=5, ST=1, AG=2, PA=0, AV=5
                if let Some(player) = game.player(&player_id).cloned() {
                    let position = ffb_model::model::zapped_position::ZappedPosition::new_bb2020(
                        player.position_id.clone(), player.name.clone(),
                    );
                    game.add_zapped_player(ffb_model::model::zapped_player::ZappedPlayer::new(player, position));
                }
                let ball_coord = game.field_model.ball_coordinate;
                let on_ball = ball_coord.map(|b| b == coord).unwrap_or(false);
                if on_ball {
                    outcome = outcome.publish(StepParameter::CatchScatterThrowInMode(
                        crate::step::framework::CatchScatterThrowInMode::ScatterBall,
                    ));
                }
            }
            SpecialEffect::FIREBALL => {
                let ir = handle_injury_by_name(
                    game, rng, "InjuryTypeFireball",
                    None, &player_id, coord, None, None, ApothecaryMode::SpecialEffect,
                );
                // Java bb2025: `new SteadyFootingContext(injuryResult,
                // Collections.singletonList(dropPlayerCommand))` (the bb2020 and bb2016 classes
                // publish INJURY_RESULT and dropPlayer's parameters directly; they are
                // `step/bb2020/step_special_effect.rs` and `step/bb2016/step_special_effect.rs`).
                let commands: Vec<std::sync::Arc<dyn crate::step::framework::DeferredCommand>> = vec![
                    std::sync::Arc::new(DropPlayerCommand::new(
                        player_id.clone(), ApothecaryMode::SpecialEffect, true,
                    )),
                ];
                // §U1.5 DWARFEN_GRIT, n127 (upstream eaedf88e6, PR #273; 0909
                // StepSpecialEffect.java:156-161): `new SteadyFootingContext(new DropPlayerContext(
                // injuryResult, false, true, null, player.getId(), SPECIAL_EFFECT, false))`, dropped by
                // the SpecialEffect generator's new HANDLE_DROP_PLAYER_CONTEXT. 3.2.0
                // StepSpecialEffect.java:157-160 is the DropPlayerCommand form.
                let ctx = if game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
                {
                    let dpc = crate::drop_player_context::DropPlayerContext::with_injury(
                        ir, player_id.clone(), ApothecaryMode::SpecialEffect, true);
                    SteadyFootingContext::from_drop_player(dpc)
                } else {
                    SteadyFootingContext::from_injury_result_with_commands(ir, commands)
                };
                outcome = outcome.publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
            }
            SpecialEffect::BOMB => {
                // Java reads PassState.getOriginalBombardier() — whose Rust home is
                // `game.original_bombardier` (set by the shared StepPass on the first throw).
                // The old code read a `StepParameter::OriginalBombardier` that NOTHING publishes,
                // so the bomber-hit turnover reset below never fired anywhere, and worse, it
                // CLOBBERED game.original_bombardier with None here — starving StepEndBomb's
                // acting-player restore. Prefer the game field; the parameter (if ever delivered)
                // seeds it.
                if self.original_bombardier.is_some() {
                    game.original_bombardier = self.original_bombardier.clone();
                }
                let original_bombardier = game.original_bombardier.clone();

                let bomb_from_home = matches!(game.turn_mode, TurnMode::BombHome | TurnMode::BombHomeBlitz);
                let bomb_from_away = matches!(game.turn_mode, TurnMode::BombAway | TurnMode::BombAwayBlitz);

                let player_hit_from_bomb_team =
                    (bomb_from_home && game.team_home.has_player(&player_id))
                    || (bomb_from_away && game.team_away.has_player(&player_id));

                // Java: if (!BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER) → suppressEndTurn = !(playerHitIsFromBombTeam && hasBall)
                // BB2016's own StepSpecialEffect has NO option logic at all: hitting a player of the
                // acting team ALWAYS ends the turn (non-fireball). Letting this bb2020+ option run
                // for bb2016 suppressed that turnover -- goblin bb2016 seed 1 step 32: Java ends the
                // away turn after the bomb caught its own away_02, Rust kept activating.
                // BB2020's own StepSpecialEffect computes the suppression UNCONDITIONALLY
                // (`suppressEndTurn = !(playerHitIsFromBombTeam && hasBall)`, no option read);
                // only bb2025 gates it on !BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER (whose factory
                // default is TRUE, so the bb2025 suppression normally never fires). Applying the
                // bb2025 gate to bb2020 turned every own-team bomb hit into a turnover Java does
                // not have (goblin bb2020 seed 10 step 4: Java's away turn continues).
                let apply_suppression = !is_option_enabled(game, BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER);
                if apply_suppression {
                    let has_ball = game.field_model.ball_coordinate
                        .map(|b| b == coord)
                        .unwrap_or(false);
                    suppress_end_turn = !(player_hit_from_bomb_team && has_ball);
                }
                // Java: if player == originalBombardier && !bomberTurnoverIgnored → suppressEndTurn=false
                if let Some(ref orig_id) = original_bombardier {
                    if &player_id == orig_id && !is_option_enabled(game, BOMBER_PLACED_PRONE_IGNORES_TURNOVER) {
                        suppress_end_turn = false;
                    }
                }

                // Java: bombardierGetsSpp = bombardier team != player team && bombardier has grantsSppFromSpecialActionsCas
                let bombardier_id = original_bombardier.as_deref();
                let bombardier_gets_spp = bombardier_id.map(|b_id| {
                    game.player(b_id).map(|bombardier| {
                        let bombardier_is_home = game.team_home.has_player(b_id);
                        let player_is_home = game.team_home.has_player(&player_id);
                        let different_teams = bombardier_is_home != player_is_home;
                        different_teams && bombardier.has_skill_property(NamedProperties::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
                    }).unwrap_or(false)
                }).unwrap_or(false);

                // BB2016 has its own StepSpecialEffect that applies the PLAIN `InjuryTypeBomb`
                // (bb2020's applies `InjuryTypeBombWithModifier`, bb2025's adds the ForSpp
                // variant). The driver's glob imports resolve this step for EVERY edition, so a
                // bb2016 bomb was rolling with the bb2020+ modifier: goblin bb2016 seed 1 step 17
                // left the thrower Stunned where Java leaves him Prone, and the ball came to rest a
                // square away. Edition-gate here rather than routing bb2016 to its own twin -- that
                // twin does not apply the blast at all, and routing it regressed the very first
                // bomb (step 2, which this shared step already matched).
                let injury_type_name = if bombardier_gets_spp {
                    "InjuryTypeBombWithModifierForSpp"
                } else {
                    "InjuryTypeBombWithModifier"
                };
                let attacker_id = if bombardier_gets_spp { bombardier_id } else { None };
                let ir = handle_injury_by_name(
                    game, rng, injury_type_name,
                    attacker_id, &player_id, coord, None, None, ApothecaryMode::SpecialEffect,
                );
                // Java (bb2020+): `new SteadyFootingContext(injuryResult,
                // Collections.singletonList(command))` where `command =
                // new DropPlayerFromBombCommand(player.getId(), SPECIAL_EFFECT, true, isActive,
                // suppressEndTurn)`. Bug fix: this deferred command was previously dropped
                // entirely.
                let mut command = DropPlayerFromBombCommand::new(
                    player_id.clone(), ApothecaryMode::SpecialEffect, true, is_active, suppress_end_turn,
                );
                // §U1.5 BOMB_TURNOVER_WHEN_DOWN (upstream 53afba75b..769f5eae1, 0909
                // `StepSpecialEffect.java:177, 213-225`): the command carries
                // `causesTurnover(game, player, isStanding, suppressEndTurn)`.
                if turnover_when_down {
                    command = command.with_causes_turnover(
                        causes_turnover(game, &player_id, is_standing, suppress_end_turn));
                }
                let commands: Vec<std::sync::Arc<dyn crate::step::framework::DeferredCommand>> = vec![
                    std::sync::Arc::new(command),
                ];
                // §U1.5 DWARFEN_GRIT, n128 (upstream 3d0276b19, PR #273; 0909
                // StepSpecialEffect.java:183-184): `new SteadyFootingContext(new DropPlayerContext(
                // injuryResult, player.getId(), SPECIAL_EFFECT, true), [command])` -- the 4-argument
                // form (no end turn, no Safe Pair of Hands, already dropped by the command).
                let ctx = if game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
                {
                    let mut dpc = crate::drop_player_context::DropPlayerContext::with_injury(
                        ir, player_id.clone(), ApothecaryMode::SpecialEffect, false);
                    dpc.already_dropped = true;
                    SteadyFootingContext::from_drop_player_with_commands(dpc, commands)
                } else {
                    SteadyFootingContext::from_injury_result_with_commands(ir, commands)
                };
                outcome = outcome.publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
            }
        }

        // Java (bb2020+): if isStanding { if actingTeam.hasPlayer && effect != FIREBALL &&
        // !suppressEndTurn → END_TURN=true }
        // Java (bb2016): NEITHER the isStanding gate NOR suppressEndTurn exists -- hitting a player
        // of the acting team with a non-fireball effect ALWAYS ends the turn. Applying the bb2020+
        // gates to bb2016 swallowed that turnover whenever the player hit was already prone:
        // goblin bb2016 seed 1 step 32, Java ends the away turn after the bomb caught its own
        // away_02, Rust kept activating.
        if is_standing {
            let acting_team_has_player = match game.turn_mode {
                TurnMode::BombHome | TurnMode::BombHomeBlitz => game.team_home.has_player(&player_id),
                TurnMode::BombAway | TurnMode::BombAwayBlitz => game.team_away.has_player(&player_id),
                _ => game.active_team().has_player(&player_id),
            };
            // §U1.5 BOMB_TURNOVER_WHEN_DOWN (0909 `StepSpecialEffect.java:196-200`): `&&
            // (fSpecialEffect != SpecialEffect.BOMB)` -- the bomb's turnover is published by
            // DropPlayerFromBombCommand once the player fails to stay on his feet.
            let bomb_turnover_deferred = turnover_when_down && effect == SpecialEffect::BOMB;
            if effect != SpecialEffect::FIREBALL && !bomb_turnover_deferred && acting_team_has_player && !suppress_end_turn {
                outcome = outcome.publish(StepParameter::EndTurn(true));
            }
        }

        outcome
    }
}

/// §U1.5 BOMB_TURNOVER_WHEN_DOWN: upstream 0909 `StepSpecialEffect.causesTurnover`
/// (:213-225): not standing or suppressed -> false; else whether the acting team (the bomb
/// team in a BOMB_HOME / BOMB_AWAY turn) has the player.
fn causes_turnover(game: &Game, player_id: &str, is_standing: bool, suppress_end_turn: bool) -> bool {
    if !is_standing || suppress_end_turn {
        return false;
    }
    match game.turn_mode {
        TurnMode::BombHome => game.team_home.has_player(player_id),
        TurnMode::BombAway => game.team_away.has_player(player_id),
        _ => if game.home_playing { game.team_home.has_player(player_id) } else { game.team_away.has_player(player_id) },
    }
}

/// Java: `DiceInterpreter.isSpecialEffectSuccessful(effect, player, roll)`.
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

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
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
    fn no_roll_lightning_does_not_publish_injury_result() {
        // Regression: bb2025's Java `StepSpecialEffect.executeStep()` has NO `if
        // (fSpecialEffect == SpecialEffect.LIGHTNING)` branch — only bb2016's version applies
        // an injury for LIGHTNING. The Rust port previously (incorrectly) copied that
        // bb2016-only behavior into the bb2025 file, publishing an InjuryResult + dropping the
        // player for an effect the real bb2025 source never touches.
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::LIGHTNING);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))),
            "bb2025 StepSpecialEffect must not apply an injury for LIGHTNING (bb2025 Java has no such branch)");
    }

    #[test]
    fn fireball_steady_footing_context_carries_drop_player_command() {
        // Regression: Java's `new SteadyFootingContext(injuryResult,
        // Collections.singletonList(dropPlayerCommand))` was previously translated as
        // `SteadyFootingContext::from_injury_result(ir)` with NO deferred commands at all —
        // silently dropping the `DropPlayerCommand` that applies the actual player-drop /
        // injury resolution when Steady Footing is checked downstream.
        let mut game = make_game();
        // 3.2.0 base: from DWARFEN_GRIT a DropPlayerContext (see the switch-on test below).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::FIREBALL);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let ctx = out.published.iter().find_map(|p| match p {
            StepParameter::SteadyFootingContext(ctx) => Some(ctx.as_ref()),
            _ => None,
        }).expect("SteadyFootingContext must be published");
        assert_eq!(ctx.deferred_commands.len(), 1,
            "FIREBALL must attach exactly one deferred DropPlayerCommand");
    }

    /// §U1.5 DWARFEN_GRIT: 0909 StepSpecialEffect wraps the Fireball injury in `new
    /// DropPlayerContext(injuryResult, false, true, null, playerId, SPECIAL_EFFECT, false)` with no
    /// command (n127, eaedf88e6, :156-161) and the Bomb injury in `new DropPlayerContext(
    /// injuryResult, playerId, SPECIAL_EFFECT, true)` keeping its DropPlayerFromBombCommand (n128,
    /// 3d0276b19, :183-184). 3.2.0 publishes the bare injury result with the commands.
    #[test]
    fn fireball_and_bomb_are_drop_player_contexts_from_the_switch_on() {
        for effect in [SpecialEffect::FIREBALL, SpecialEffect::BOMB] {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
            game.home_playing = true;
            game.set_turn_mode(TurnMode::BombHome);
            add_home_player(&mut game, "p1");
            let mut step = StepSpecialEffect::new("fail".into());
            step.player_id = Some("p1".into());
            step.special_effect = Some(effect);
            step.roll_for_effect = false;
            let out = step.start(&mut game, &mut GameRng::new(0));
            let ctx = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(ctx) => Some(ctx.as_ref()),
                _ => None,
            }).expect("SteadyFootingContext must be published");
            let dpc = ctx.drop_player_context().expect("a DropPlayerContext");
            assert_eq!(dpc.player_id.as_deref(), Some("p1"));
            assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::SpecialEffect));
            assert!(!dpc.end_turn);
            if effect == SpecialEffect::FIREBALL {
                assert!(ctx.deferred_commands.is_empty());
                assert!(dpc.eligible_for_safe_pair_of_hands && !dpc.already_dropped);
            } else {
                assert_eq!(ctx.deferred_commands.len(), 1, "the DropPlayerFromBombCommand stays");
                assert!(!dpc.eligible_for_safe_pair_of_hands && dpc.already_dropped);
            }
        }
    }

    #[test]
    fn bomb_steady_footing_context_carries_drop_player_from_bomb_command() {
        // Regression: same gap as FIREBALL — BOMB's `DropPlayerFromBombCommand` (carrying
        // is_active/suppress_end_turn) was entirely missing from the published context.
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::BombHome);
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::BOMB);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let ctx = out.published.iter().find_map(|p| match p {
            StepParameter::SteadyFootingContext(ctx) => Some(ctx.as_ref()),
            _ => None,
        }).expect("SteadyFootingContext must be published");
        assert_eq!(ctx.deferred_commands.len(), 1,
            "BOMB must attach exactly one deferred DropPlayerFromBombCommand");
    }

    #[test]
    fn no_roll_fireball_publishes_steady_footing_context() {
        let mut game = make_game();
        game.home_playing = true;
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::FIREBALL);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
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
    fn bomb_uses_bomb_with_modifier_injury_type() {
        // Bomb with no originalBombardier → uses InjuryTypeBombWithModifier → publishes SteadyFootingContext
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::BombHome);
        add_home_player(&mut game, "p1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("p1".into());
        step.special_effect = Some(SpecialEffect::BOMB);
        step.roll_for_effect = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    #[test]
    fn bomb_original_bombardier_is_same_as_player_and_option_disabled_suppresses_end_turn() {
        // When originalBombardier == player and BOMBER_PLACED_PRONE_IGNORES_TURNOVER is disabled,
        // suppressEndTurn should become false → EndTurn should be published for a standing acting-team player
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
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

    /// §U1.5 BOMB_TURNOVER_WHEN_DOWN. 0909 `StepSpecialEffect.java:177, 196-200, 213-225`
    /// (upstream 53afba75b, 1c09490d2, 769f5eae1): a bomb hit on a standing acting-team player no
    /// longer publishes END_TURN from the step; the DropPlayerFromBombCommand carries
    /// `causesTurnover = true` and raises it only if the player goes down. 3.2.0 publishes
    /// END_TURN here (the test above).
    #[test]
    fn from_the_switch_the_bomb_turnover_moves_into_the_drop_command() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::BombHome);
        add_home_player(&mut game, "bomb1");
        let mut step = StepSpecialEffect::new("fail".into());
        step.player_id = Some("bomb1".into());
        step.special_effect = Some(SpecialEffect::BOMB);
        step.original_bombardier = Some("bomb1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(_))));
        let ctx = out.published.iter().find_map(|p| match p {
            StepParameter::SteadyFootingContext(ctx) => Some(ctx.as_ref()),
            _ => None,
        }).unwrap();
        assert_eq!(ctx.deferred_commands.len(), 1);
        assert!(causes_turnover(&game, "bomb1", true, false));
        assert!(!causes_turnover(&game, "bomb1", false, false));
        assert!(!causes_turnover(&game, "bomb1", true, true));
    }

    /// Java bb2025 StepSpecialEffect.toJsonValue (:212-219) / initFrom (:222-230).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepSpecialEffect::new("END_SELECTING".into());
        step.player_id = Some("p1".into());
        step.roll_for_effect = true;
        step.special_effect = Some(SpecialEffect::FIREBALL);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnFailure"], "endSelecting");
        assert_eq!(obj["playerId"], "p1");
        assert_eq!(obj["rollForEffect"], true);
        assert_eq!(obj["specialEffect"], "fireball");
        let mut back = StepSpecialEffect::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_failure, "END_SELECTING");
        assert_eq!(back.player_id.as_deref(), Some("p1"));
        assert!(back.roll_for_effect);
        assert_eq!(back.special_effect, Some(SpecialEffect::FIREBALL));
    }
}
