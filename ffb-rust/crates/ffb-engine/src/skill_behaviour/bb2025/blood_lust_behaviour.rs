/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.BloodLustBehaviour.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::step::framework::StepId;
use crate::step::bb2025::shared::step_blood_lust::StepBloodLustHookState;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_model::enums::{PlayerAction, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::mechanics::minimum_roll_blood_lust_with;
use ffb_model::report::report_blood_lust_roll::ReportBloodLustRoll;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use crate::step::framework::{StepOutcome, StepParameter};

/// Blood Lust: vampire must bite a thrall or suffer Blood Lust failure before acting.
pub struct BloodLustBehaviour;

impl BloodLustBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BloodLustStepModifier));
        registry.register(SkillId::BloodLust, sb);
    }
}

impl Default for BloodLustBehaviour {
    fn default() -> Self { Self::new() }
}

// ── BloodLustStepModifier ─────────────────────────────────────────────────────

pub struct BloodLustStepModifier;

impl StepModifierTrait for BloodLustStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::BloodLust }

    fn priority(&self) -> i32 { 0 }

    /// Java: BloodLustBehaviour.handleExecuteStepHook(StepBloodLust step, StepState state)
    fn handle_execute_step(
        &self,
        game: &mut Game,
        rng: &mut GameRng,
        step_state: &mut dyn std::any::Any,
    ) -> bool {
        let state = step_state
            .downcast_mut::<StepBloodLustHookState>()
            .expect("BloodLustStepModifier: step_state must be StepBloodLustHookState");

        // Java: Phase 2 — after dialog was shown (WAIT_FOR_ACTION_CHANGE)
        if state.wait_for_action_change {
            return handle_phase2(game, state);
        }

        // Java: if (!game.getTurnMode().checkNegatraits()) → NEXT_STEP
        if !game.turn_mode.check_negatraits() {
            state.outcome = Some(StepOutcome::next());
            return false;
        }

        let acting_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => { state.outcome = Some(StepOutcome::next()); return false; }
        };

        let re_rolled = state.re_rolled_action.as_deref() == Some("BLOOD_LUST");
        let do_roll;

        if re_rolled {
            if let Some(ref source_str) = state.re_roll_source.clone() {
                let source = ReRollSource::new(source_str.as_str());
                if use_reroll(game, &source, &acting_id, rng) {
                    do_roll = true;
                } else {
                    // declined → go straight to failure
                    state.outcome = Some(fail_for_action(game, state));
                    return false;
                }
            } else {
                // no source → declined
                state.outcome = Some(fail_for_action(game, state));
                return false;
            }
        } else {
            do_roll = game.player(&acting_id)
                .map(|p| p.has_skill(SkillId::BloodLust) && !p.used_skills.contains(&SkillId::BloodLust))
                .unwrap_or(false);
        }

        if !do_roll {
            state.outcome = Some(StepOutcome::next());
            return false;
        }

        // Java: goodConditions = BLITZ_MOVE | isKickingDowned | BLITZ | isBlockAction | MULTIPLE_BLOCK | STAND_UP_BLITZ
        let good_conditions = game.acting_player.player_action.map(|a|
            a == PlayerAction::BlitzMove
                || a.is_kicking_downed()
                || a == PlayerAction::Blitz
                || a.is_block_action()
                || a == PlayerAction::MultipleBlock
                || a == PlayerAction::StandUpBlitz
        ).unwrap_or(false);
        // Java: minimumRoll = max(2, getSkillIntValue(Bloodlust) - (goodConditions ? 1 : 0)).
        let skill_value = game.player(&acting_id)
            .map(|p| p.get_skill_value_int(SkillId::BloodLust, 2))
            .unwrap_or(2);
        // Java: step.commitTargetSelection() right before the roll (`if (doRoll) {`).
        if let Some(ts) = game.field_model.target_selection_state.as_mut() {
            ts.commit();
        }
        let roll = rng.d6();
        let min_roll = minimum_roll_blood_lust_with(skill_value, good_conditions);
        // Java `BloodLustBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);

        if let Some(player) = game.player_mut(&acting_id) {
            player.used_skills.insert(SkillId::BloodLust);
        }

        let re_rolled_flag = re_rolled && state.re_roll_source.is_some();
        game.report_list.add(ReportBloodLustRoll::new(
            Some(acting_id.clone()),
            successful,
            roll,
            min_roll,
            re_rolled_flag,
            vec![],
        ));
        let event = GameEvent::BloodLustRoll { player_id: acting_id.clone(), roll, success: successful };

        if !successful {
            if !re_rolled {
                if let Some(prompt) = ask_for_reroll_if_available(game, "BLOOD_LUST", min_roll, false) {
                    state.updated_re_rolled_action = Some("BLOOD_LUST".into());
                    state.updated_re_roll_source = Some("TRR".into());
                    state.outcome = Some(StepOutcome::cont().with_event(event).with_prompt(prompt));
                    return false;
                }
            }
            let fail_outcome = fail_for_action(game, state).with_event(event);
            state.outcome = Some(fail_outcome);
            return false;
        }

        state.outcome = Some(StepOutcome::next().with_event(event));
        false
    }
}

/// Java: failBloodLustForAction — show dialog if action allows it, else direct failure.
fn fail_for_action(game: &mut Game, state: &mut StepBloodLustHookState) -> StepOutcome {
    // The live copy of this rule is `step::bb2025::shared::step_blood_lust` (nothing dispatches
    // this behaviour through `dispatch::execute_step_hooks`); share its predicate so the two
    // copies cannot drift the way they had by the vampire campaign.
    let current_action = game.acting_player.player_action;
    let needs_dialog = current_action
        .map(|a| crate::step::bb2025::shared::step_blood_lust::shows_bloodlust_action_dialog(
            game.rules, a))
        .unwrap_or(false);

    if needs_dialog {
        // Java: UtilServerDialog.showDialog(step.getGameState(), new DialogBloodlustActionParameter(changeToMove), false)
        let change_to_move = current_action
            .map(|a| crate::step::bb2025::shared::step_blood_lust::bloodlust_dialog_change_to_move(game.rules, a))
            .unwrap_or(false);
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::BloodlustAction(
                ffb_model::dialog::dialog_bloodlust_action_parameter::DialogBloodlustActionParameter { change_to_move },
            ),
            false,
        );
        state.wait_for_action_change = true;
        let player_id = game.acting_player.player_id.clone().unwrap_or_default();
        return StepOutcome::cont()
            .with_prompt(AgentPrompt::BloodlustAction { player_id });
    }

    fail_blood_lust(game, state)
}

/// Java: failBloodLust — set sufferingBloodLust, publish MOVE_STACK + optional goto.
fn fail_blood_lust(game: &mut Game, state: &StepBloodLustHookState) -> StepOutcome {
    game.acting_player.suffering_blood_lust = true;

    let base = match &state.goto_label_on_failure {
        Some(l) if !l.is_empty() => StepOutcome::goto(l),
        _ => StepOutcome::next(),
    };
    let out = base.publish(StepParameter::MoveStack(vec![]));
    match state.bloodlust_action {
        Some(action) => out.publish(StepParameter::BloodLustAction(Some(action))),
        None => out,
    }
}

/// Java: Phase 2 handler — after dialog was answered.
fn handle_phase2(game: &mut Game, state: &mut StepBloodLustHookState) -> bool {
    // The dialog answer was stored in state.bloodlust_action by handle_command
    let result = fail_blood_lust(game, state);
    state.outcome = Some(result);
    false
}

/// Java: getAlternateAction — maps action to its move variant.
fn get_alternate_action(current: PlayerAction) -> PlayerAction {
    match current {
        PlayerAction::Pass => PlayerAction::PassMove,
        PlayerAction::HandOver => PlayerAction::HandOverMove,
        PlayerAction::Foul => PlayerAction::FoulMove,
        PlayerAction::StandUpBlitz => PlayerAction::BlitzSelect,
        PlayerAction::ThrowTeamMate => PlayerAction::ThrowTeamMateMove,
        PlayerAction::KickTeamMate => PlayerAction::KickTeamMateMove,
        _ => PlayerAction::Move,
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
        BloodLustBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::BloodLust).expect("BloodLust must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn step_modifier_applies_to_correct_step() {
        let m = BloodLustStepModifier;
        assert!(m.applies_to(StepId::BloodLust));
    }

    #[test]
    fn step_modifier_does_not_apply_to_wrong_step() {
        let m = BloodLustStepModifier;
        assert!(!m.applies_to(StepId::BlockRoll));
    }

    #[test]
    fn modifier_no_negatraits_gives_next() {
        use ffb_model::enums::TurnMode;
        let m = BloodLustStepModifier;
        let mut game = test_game();
        game.set_turn_mode(TurnMode::KickoffReturn);
        let mut hook = StepBloodLustHookState {
            goto_label_on_failure: None,
            re_rolled_action: None,
            re_roll_source: None,
            bloodlust_action: None,
            wait_for_action_change: false,
            outcome: None,
            updated_re_rolled_action: None,
            updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        assert!(hook.outcome.is_some());
    }
}
