/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.mixed.AbstractStepModifierMultipleBlock:
/// the multi-block skill roll against every block target (Dauntless on StepDauntlessMultiple, Foul
/// Appearance on StepFoulAppearanceMultiple), the per-target re-roll dialog, and the resolution.
/// The skills fill in the abstract methods; the step holds the state (`MultipleRollsHookState`, the
/// fields of Java's `StepStateMultipleRolls` the hook reads and writes).
use std::collections::HashMap;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{StepAction, StepOutcome};
use crate::step::mixed::multiblock::abstract_step_multiple::build_reroll_prompt;
use crate::step::util_server_re_roll::use_reroll;
use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::util::rng::GameRng;

/// What the hook sees of Java's `StepStateMultipleRolls`, and the outcome it decides.
#[derive(Debug, Default)]
pub struct MultipleRollsHookState {
    /// Java: state.goToLabelOnFailure (empty when the step has none)
    pub goto_label_on_failure: String,
    /// Java: state.blockTargets
    pub block_targets: Vec<String>,
    /// Java: state.initialCount
    pub initial_count: usize,
    /// Java: state.firstRun
    pub first_run: bool,
    /// Java: state.reRollTarget
    pub re_roll_target: Option<String>,
    /// Java: state.reRollSource
    pub re_roll_source: Option<ReRollSource>,
    /// Java: state.reRollAvailableAgainst
    pub re_roll_available_against: Vec<String>,
    /// Java: state.minimumRolls
    pub minimum_rolls: HashMap<String, i32>,
    pub outcome: Option<StepOutcome>,
}

pub trait AbstractStepModifierMultipleBlock {
    /// Java: reRolledAction()
    fn re_rolled_action(&self) -> &'static str;

    /// Java: requiresRoll(actingPlayer, opponentPlayer)
    fn requires_roll(&self, game: &Game, acting_player: &Player, opponent_player: &Player) -> bool;

    /// Java: canBeSkipped(actingPlayer)
    fn can_be_skipped(&self, game: &Game, acting_player: &Player) -> bool;

    /// Java: skillRoll(step) -- rollSkill() for both skills.
    fn skill_roll(&self, rng: &mut GameRng) -> i32 { rng.d6() }

    /// Java: minimumRoll(game, actingPlayer, opponentPlayer)
    fn minimum_roll(&self, game: &Game, acting_player: &Player, opponent_player: &Player) -> i32;

    /// Java: addReport(report(game, playerId, mayBlock, actualRoll, minimumRoll, reRolling, currentTargetId))
    #[allow(clippy::too_many_arguments)]
    fn add_report(&self, game: &mut Game, player_id: &str, may_block: bool, actual_roll: i32, minimum_roll: i32,
                  re_rolling: bool, current_target_id: &str);

    /// Java: UtilCards.getUnusedRerollSource(actingPlayer, reRolledAction()).
    fn unused_re_roll_source(&self, _game: &Game, _acting_player_id: &str) -> Option<ReRollSource> { None }

    /// Java: unhandledTargetsCallback(step, state)
    fn unhandled_targets_callback(&self, _game: &mut Game, _hs: &MultipleRollsHookState, outcome: StepOutcome) -> StepOutcome { outcome }

    /// Java: cleanUp(step, state)
    fn clean_up(&self, _game: &mut Game, _hs: &mut MultipleRollsHookState) {}

    /// Java: successFulRollCallback(step, successfulId)
    fn successful_roll_callback(&self, outcome: StepOutcome, _successful_id: &str) -> StepOutcome { outcome }

    /// Java: failedRollEffect(step) -- the sound of Foul Appearance; nothing a headless engine keeps.
    fn failed_roll_effect(&self, outcome: StepOutcome) -> StepOutcome { outcome }

    /// Java: handleExecuteStepHook(step, state).
    fn execute_multiple(&self, game: &mut Game, rng: &mut GameRng, hs: &mut MultipleRollsHookState) {
        let Some(actor_id) = game.acting_player.player_id.clone() else {
            hs.outcome = Some(StepOutcome::next());
            return;
        };
        let skipped = game.player(&actor_id).is_some_and(|p| self.can_be_skipped(game, p));
        if skipped {
            hs.outcome = Some(StepOutcome::next());
            return;
        }
        let mut outcome = StepOutcome::next();
        if hs.first_run {
            hs.first_run = false;
            hs.initial_count = hs.block_targets.len();
            hs.block_targets = hs.block_targets.iter()
                .filter(|target| match (game.player(&actor_id), game.player(target)) {
                    (Some(actor), Some(opponent)) => self.requires_roll(game, actor, opponent),
                    _ => false,
                })
                .cloned()
                .collect();
            if !hs.block_targets.is_empty() {
                game.acting_player.has_blocked = true;
            }
            for target in hs.block_targets.clone() {
                outcome = self.roll_target(game, rng, hs, &actor_id, &target, false, outcome);
            }
            hs.re_roll_available_against.extend(hs.block_targets.iter().cloned());
            outcome = self.decide_next_step(game, hs, &actor_id, outcome);
        } else {
            match (hs.re_roll_target.clone(), hs.re_roll_source.clone()) {
                (Some(target), Some(source)) if !target.is_empty() => {
                    if use_reroll(game, &source, &actor_id, rng) {
                        outcome = self.roll_target(game, rng, hs, &actor_id, &target, true, outcome);
                    }
                    hs.re_roll_available_against.retain(|t| *t != target);
                    outcome = self.decide_next_step(game, hs, &actor_id, outcome);
                }
                _ => outcome = self.next_step(game, hs, outcome),
            }
        }
        hs.outcome = Some(outcome);
    }

    /// Java: nextStep(step, state).
    fn next_step(&self, game: &mut Game, hs: &mut MultipleRollsHookState, mut outcome: StepOutcome) -> StepOutcome {
        if !hs.goto_label_on_failure.is_empty() && hs.block_targets.len() == hs.initial_count {
            outcome.action = StepAction::GotoLabel;
            outcome.goto_label = Some(hs.goto_label_on_failure.clone());
            for target in hs.block_targets.clone() {
                if let Some(state) = game.field_model.player_state(&target) {
                    game.field_model.set_player_state(&target,
                        state.change_selected_stab_target(false).change_selected_block_target(false));
                }
            }
        } else {
            outcome = self.unhandled_targets_callback(game, hs, outcome);
            outcome.action = StepAction::NextStep;
        }
        self.clean_up(game, hs);
        outcome
    }

    /// Java: decideNextStep(game, step, state).
    fn decide_next_step(&self, game: &mut Game, hs: &mut MultipleRollsHookState, actor_id: &str, mut outcome: StepOutcome) -> StepOutcome {
        if hs.block_targets.is_empty() {
            outcome.action = StepAction::NextStep;
            return outcome;
        }
        match build_reroll_prompt(game, actor_id, self.re_rolled_action(), &hs.block_targets,
                                  &hs.minimum_rolls, &hs.re_roll_available_against) {
            Some(prompt) => {
                hs.re_roll_target = None;
                hs.re_roll_source = None;
                outcome.action = StepAction::Continue;
                outcome.prompt = Some(prompt);
                outcome
            }
            None => self.next_step(game, hs, outcome),
        }
    }

    /// Java: roll(step, actingPlayer, currentTargetId, reRolling, minimumRolls, state).
    #[allow(clippy::too_many_arguments)]
    fn roll_target(&self, game: &mut Game, rng: &mut GameRng, hs: &mut MultipleRollsHookState, actor_id: &str,
                   target_id: &str, re_rolling: bool, mut outcome: StepOutcome) -> StepOutcome {
        let mut actual_roll = self.skill_roll(rng);
        let minimum_roll = match (game.player(actor_id), game.player(target_id)) {
            (Some(actor), Some(opponent)) => self.minimum_roll(game, actor, opponent),
            _ => 6,
        };
        let mut successful = DiceInterpreter::is_skill_roll_successful(actual_roll, minimum_roll);
        hs.minimum_rolls.insert(target_id.to_string(), minimum_roll);
        if !successful {
            if let Some(source) = self.unused_re_roll_source(game, actor_id) {
                self.add_report(game, actor_id, false, actual_roll, minimum_roll, re_rolling, target_id);
                actual_roll = self.skill_roll(rng);
                successful = actual_roll >= minimum_roll;
                hs.block_targets.retain(|t| t != target_id);
                game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
                    Some(actor_id.to_string()), source, successful, minimum_roll));
            }
        }
        self.add_report(game, actor_id, successful, actual_roll, minimum_roll, re_rolling, target_id);
        if successful {
            hs.block_targets.retain(|t| t != target_id);
            outcome = self.successful_roll_callback(outcome, target_id);
        } else if !re_rolling {
            outcome = self.failed_roll_effect(outcome);
        }
        outcome
    }
}
