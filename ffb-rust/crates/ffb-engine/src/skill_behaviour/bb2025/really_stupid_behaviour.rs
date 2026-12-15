/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.ReallyStupidBehaviour.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::step::framework::StepId;
use crate::step::action::common::step_really_stupid::StepReallyStupidHookState;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use crate::step::action::common::cancel_negatrait_player_action;
use ffb_model::enums::{PlayerAction, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::mechanics::minimum_roll_confusion;
use ffb_model::report::report_confusion_roll::ReportConfusionRoll;
use crate::step::framework::{StepOutcome, StepParameter};

/// Really Stupid: player must roll 2+ (good conditions) or 4+ (bad conditions) each activation.
pub struct ReallyStupidBehaviour;

impl ReallyStupidBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(ReallyStupidStepModifier));
        registry.register(SkillId::ReallyStupid, sb);
    }
}

impl Default for ReallyStupidBehaviour {
    fn default() -> Self { Self::new() }
}

// ── ReallyStupidStepModifier ──────────────────────────────────────────────────

pub struct ReallyStupidStepModifier;

impl StepModifierTrait for ReallyStupidStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::ReallyStupid }

    fn priority(&self) -> i32 { 0 }

    /// Java: ReallyStupidBehaviour.handleExecuteStepHook(StepReallyStupid step, StepState state)
    fn handle_execute_step(
        &self,
        game: &mut Game,
        rng: &mut GameRng,
        step_state: &mut dyn std::any::Any,
    ) -> bool {
        let state = step_state
            .downcast_mut::<StepReallyStupidHookState>()
            .expect("ReallyStupidStepModifier: step_state must be StepReallyStupidHookState");

        // Java: if (!game.getTurnMode().checkNegatraits()) { setNextAction(NEXT_STEP); return false; }
        if !game.turn_mode.check_negatraits() {
            state.outcome = Some(StepOutcome::next());
            return false;
        }

        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => { state.outcome = Some(StepOutcome::next()); return false; }
        };

        let has_really_stupid = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::ReallyStupid))
            .unwrap_or(false);
        if !has_really_stupid {
            state.outcome = Some(StepOutcome::next());
            return false;
        }

        // Java:
        //   boolean doRoll = true;
        //   if ((reRolledAction != null) && (reRolledAction == step.getReRolledAction())) {
        //       if (reRollSource == null || !useReRoll(...)) { doRoll = false; status = FAILURE; cancelPlayerAction(step); }
        //   } else {
        //       doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill);
        //   }
        let mut do_roll = true;
        let mut cancel_as_failure = false;
        if state.re_rolled_action.as_deref() == Some("REALLY_STUPID") {
            if let Some(ref source_name) = state.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if !use_reroll(game, &source, &player_id, rng) {
                    do_roll = false;
                    cancel_as_failure = true;
                }
            } else {
                do_roll = false;
                cancel_as_failure = true; // player declined
            }
        } else {
            // Java: doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill) — guards against
            // re-firing the roll when StepReallyStupid is re-entered later in the same player
            // action (e.g. Blitz's move phase and block phase both push StepId::ReallyStupid).
            let already_used = game.acting_player.used_skills.contains(&SkillId::ReallyStupid);
            do_roll = !already_used;
        }

        // goodConditions (:71-84): forced for THROW_TEAM_MATE / KICK_TEAM_MATE only -- not their
        // _MOVE forms (FUMBBL 1964323) -- else an adjacent non-RS teammate.
        let good_conditions = matches!(game.acting_player.player_action,
            Some(PlayerAction::ThrowTeamMate) | Some(PlayerAction::KickTeamMate)
        ) || crate::step::action::common::step_really_stupid::has_helping_adjacent_teammate(game, &player_id,
            // §U1.5 REALLY_STUPID_DISTRACTED_NO_HELP (upstream 219e85348, master 11-19): head
            // :79-80 adds `&& !playerState(teamMate).isDistracted()`; 3.2.0 :79 any non-RS mate.
            game.server_revision.is_on(ffb_model::model::server_revision::sw::REALLY_STUPID_DISTRACTED_NO_HELP));

        let min_roll = minimum_roll_confusion(good_conditions);

        if !do_roll {
            if cancel_as_failure {
                // NO REPORT HERE. Java's `doRoll = false` branch (a declined or unusable
                // re-roll) sets FAILURE and calls `cancelPlayerAction` and that is all — the
                // `addReport(new ReportConfusionRoll(...))` is inside `if (doRoll)`, after a real
                // die. This synthesised one (roll 1, reRolled true, for a roll that never
                // happened) was the only such report in the six negatrait behaviours, and it cost
                // 98 phantom `confusionRoll` reports over 25 underworld bb2025 games — java 325,
                // rust 423, with the dice identical and parity 25/25. The Rust-only EVENT stays:
                // all six behaviours emit it, it marks a cancelled action rather than a roll, and
                // no Java twin constrains it.
                cancel_negatrait_player_action(game, &player_id);
            crate::step::action::common::mark_target_selection_failed(game);
                state.outcome = Some(
                    StepOutcome::goto(&state.goto_label_on_failure)
                        .publish(StepParameter::EndPlayerAction(true))
                );
            } else {
                // Java: doRoll == false via hasUnusedSkill → status stays SUCCESS → NEXT_STEP,
                // no roll, no report, no cancellation.
                state.outcome = Some(StepOutcome::next());
            }
            return false;
        }

        // Java: step.commitTargetSelection() right before the roll (`if (doRoll) {`).
        if let Some(ts) = game.field_model.target_selection_state.as_mut() {
            ts.commit();
        }
        let roll = rng.d6();
        // Java `ReallyStupidBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);

        // Java: actingPlayer.markSkillUsed(skill) -- the acting player's set, not the player's
        crate::step::util_server_steps::mark_skill_used(game, &player_id, SkillId::ReallyStupid);

        let re_rolled = state.re_rolled_action.as_deref() == Some("REALLY_STUPID")
            && state.re_roll_source.is_some();
        game.report_list.add(ReportConfusionRoll::new(
            Some(player_id.clone()),
            successful,
            roll,
            min_roll,
            re_rolled,
            Some(SkillId::ReallyStupid.category_and_name_for(game.rules).1.to_string()),
        ));

        if successful {
            state.outcome = Some(StepOutcome::next());
        } else if state.re_rolled_action.is_none() {
            if let Some(prompt) = ask_for_reroll_if_available(game, "REALLY_STUPID", min_roll, false) {
                state.updated_re_rolled_action = Some("REALLY_STUPID".into());
                state.updated_re_roll_source = Some("TRR".into());
                state.outcome = Some(StepOutcome::cont().with_prompt(prompt));
                return false;
            }
            cancel_negatrait_player_action(game, &player_id);
            crate::step::action::common::mark_target_selection_failed(game);
            state.outcome = Some(
                StepOutcome::goto(&state.goto_label_on_failure)
                    .publish(StepParameter::EndPlayerAction(true))
            );
        } else {
            cancel_negatrait_player_action(game, &player_id);
            crate::step::action::common::mark_target_selection_failed(game);
            state.outcome = Some(
                StepOutcome::goto(&state.goto_label_on_failure)
                    .publish(StepParameter::EndPlayerAction(true))
            );
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use crate::step::framework::test_team;

    fn test_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        ReallyStupidBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::ReallyStupid).expect("ReallyStupid must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn step_modifier_applies_to_correct_step() {
        let m = ReallyStupidStepModifier;
        assert!(m.applies_to(StepId::ReallyStupid));
    }

    #[test]
    fn step_modifier_does_not_apply_to_wrong_step() {
        let m = ReallyStupidStepModifier;
        assert!(!m.applies_to(StepId::BlockRoll));
    }

    #[test]
    fn step_modifier_no_negatraits_gives_next() {
        use ffb_model::enums::TurnMode;
        let m = ReallyStupidStepModifier;
        let mut game = test_game();
        game.set_turn_mode(TurnMode::KickoffReturn);
        let mut hook = StepReallyStupidHookState {
            goto_label_on_failure: "FAIL".into(),
            re_rolled_action: None,
            re_roll_source: None,
            outcome: None,
            updated_re_rolled_action: None,
            updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        assert!(hook.outcome.is_some());
    }

    /// Java: `doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill)` — when StepReallyStupid is
    /// re-entered later in the same player action (e.g. Blitz's move phase already rolled and
    /// marked the skill used), the block phase's re-entry must NOT roll again.
    #[test]
    fn already_used_this_action_skips_second_roll_silently() {
        use crate::step::framework::StepAction;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;

        let mut game = test_game();
        let mut p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::ReallyStupid, value: None }],
            ..Default::default()
        };
        game.team_home.players.push(p);
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.used_skills.insert(SkillId::ReallyStupid);

        let m = ReallyStupidStepModifier;
        let mut hook = StepReallyStupidHookState {
            goto_label_on_failure: "FAIL".into(),
            re_rolled_action: None,
            re_roll_source: None,
            outcome: None,
            updated_re_rolled_action: None,
            updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);

        let outcome = hook.outcome.expect("outcome must be set");
        assert_eq!(outcome.action, StepAction::NextStep, "already-used skill must silently pass through");
        assert!(!game.report_list.has_report(ReportId::CONFUSION_ROLL),
            "no roll (and thus no report) should occur when the skill was already used this action");
    }

    /// Java bb2025 ReallyStupidBehaviour :71-84: goodConditions is forced only for THROW_TEAM_MATE
    /// and KICK_TEAM_MATE; a THROW_TEAM_MATE_MOVE / KICK_TEAM_MATE_MOVE player with no adjacent
    /// non-Really-Stupid team-mate rolls at the bad-conditions target (FUMBBL 1964323 cmd 1043).
    #[test]
    fn a_lone_ttm_move_thrower_rolls_without_good_conditions() {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::field_coordinate::FieldCoordinate;
        for (action, good) in [
            (PlayerAction::ThrowTeamMateMove, false), (PlayerAction::KickTeamMateMove, false),
            (PlayerAction::ThrowTeamMate, true), (PlayerAction::KickTeamMate, true),
        ] {
            let mut game = test_game();
            game.team_home.players.push(Player {
                id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
                movement: 5, strength: 5, agility: 5, passing: 5, armour: 10,
                starting_skills: vec![SkillWithValue { skill_id: SkillId::ReallyStupid, value: None }],
                ..Default::default()
            });
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(action);
            let mut hook = StepReallyStupidHookState {
                goto_label_on_failure: "FAIL".into(), re_rolled_action: None, re_roll_source: None,
                outcome: None, updated_re_rolled_action: None, updated_re_roll_source: None,
            };
            ReallyStupidStepModifier.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
            let json = game.report_list.get_reports().last().and_then(|r| r.to_json()).expect("a confusion roll");
            assert_eq!(json["minimumRoll"].as_i64(), Some(minimum_roll_confusion(good) as i64), "{action:?}");
        }
    }

    /// §U1.5 REALLY_STUPID_DISTRACTED_NO_HELP. An adjacent Confused (Distracted) non-RS team-mate:
    /// 3.2.0 bb2025 `ReallyStupidBehaviour.java:79` counts him (good conditions); head :79-80
    /// (upstream 219e85348, in 1121) does not.
    #[test]
    fn a_distracted_team_mate_gives_no_help_from_the_switch_on() {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::field_coordinate::FieldCoordinate;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::enums::{PlayerState, PS_STANDING};
        for (rev, good) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), true),
                            (ServerRevision::at("1121").unwrap(), false)] {
            let mut game = test_game();
            game.server_revision = rev;
            game.team_home.players.push(Player {
                id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
                movement: 5, strength: 5, agility: 5, passing: 5, armour: 10,
                starting_skills: vec![SkillWithValue { skill_id: SkillId::ReallyStupid, value: None }],
                ..Default::default()
            });
            game.team_home.players.push(Player {
                id: "mate".into(), name: "mate".into(), nr: 2, position_id: "pos".into(),
                movement: 5, strength: 3, agility: 3, passing: 3, armour: 8, ..Default::default()
            });
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
            game.field_model.set_player_coordinate("mate", FieldCoordinate::new(11, 7));
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
            game.field_model.set_player_state("mate", PlayerState::new(PS_STANDING).change_confused(true));
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::Move);
            let mut hook = StepReallyStupidHookState {
                goto_label_on_failure: "FAIL".into(), re_rolled_action: None, re_roll_source: None,
                outcome: None, updated_re_rolled_action: None, updated_re_roll_source: None,
            };
            ReallyStupidStepModifier.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
            let json = game.report_list.get_reports().last().and_then(|r| r.to_json()).expect("a confusion roll");
            assert_eq!(json["minimumRoll"].as_i64(), Some(minimum_roll_confusion(good) as i64), "{rev:?}");
        }
    }
}
