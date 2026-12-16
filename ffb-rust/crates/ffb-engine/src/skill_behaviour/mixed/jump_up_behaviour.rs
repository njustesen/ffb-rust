/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.mixed.JumpUpBehaviour (BB2020 + BB2025).
///
/// COMMON StepJumpUp holds the state and calls the hooks; the Jump Up roll for a standing-up block
/// is this class. `bb2016.JumpUpBehaviour` runs the same body with its differences (`bb2016`: it
/// marks the skill used and the player moved for every action on entry, rolls only for BLOCK /
/// MULTIPLE_BLOCK, and uses the bb2016 minimum-roll formula).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::select::step_jump_up::{StepJumpUpHookState, StepJumpUpState};
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::mechanics::minimum_roll_jump_up;
use ffb_mechanics::modifiers::{Modifier, jump_up_context::JumpUpContext, jump_up_modifier_factory::JumpUpModifierFactory};
use ffb_model::enums::{PlayerAction, PlayerState, ReRollSource, SkillId, PS_PRONE};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::report_jump_up_roll::ReportJumpUpRoll;
use ffb_model::util::rng::GameRng;

pub struct JumpUpBehaviour;

impl JumpUpBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(JumpUpStepModifier));
        registry.register(SkillId::JumpUp, sb);
    }
}

impl Default for JumpUpBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct JumpUpStepModifier;

impl StepModifierTrait for JumpUpStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::JumpUp }

    fn priority(&self) -> i32 { 0 }

    /// Java: JumpUpBehaviour.handleExecuteStepHook(StepJumpUp step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepJumpUpHookState>().expect("StepJumpUpHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng, false));
        false
    }
}

impl StepJumpUpState {
    /// Java: JumpUpBehaviour(BB2020/BB2025).handleExecuteStepHook
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng, bb2016: bool) -> StepOutcome {
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };
        if !bb2016 && StepJumpUpState::rework_on(game) {
            return self.execute_hook_1121(game, rng, &player_id);
        }

        let re_rolled = self.re_rolled_action.as_deref() == Some("JUMP_UP");

        // Java: (isStandingUp && !hasMoved && hasUnusedSkill(JumpUp)) || reRolledAction == JUMP_UP
        let has_unused_jump_up = game.player(&player_id)
            // ActingPlayer.isSkillUsed = the activation's set OR Player.isUsed
            .map(|p| p.has_skill(SkillId::JumpUp) && !p.used_skills.contains(&SkillId::JumpUp)
                && !game.acting_player.used_skills.contains(&SkillId::JumpUp))
            .unwrap_or(false);

        let enter_logic = (game.acting_player.standing_up
            && !game.acting_player.has_moved
            && has_unused_jump_up)
            || re_rolled;

        if !enter_logic {
            return StepOutcome::next();
        }

        // Java: game.setConcessionPossible(false)
        game.concession_possible = false;

        let action = game.acting_player.player_action;

        // Java bb2016 JumpUpBehaviour: on entry, for EVERY action, `actingPlayer.setHasMoved(true)`
        // and `markSkillUsed(skill)`; then it rolls only for BLOCK or MULTIPLE_BLOCK (the literal
        // actions, not isBlockAction). The mixed (bb2020/bb2025) behaviour marks and moves only
        // inside the block branch (§Q3.9: bb2016 ran the mixed shape).
        if bb2016 {
            game.acting_player.has_moved = true;
            mark_used(game, &player_id);
        }
        let is_block = if bb2016 {
            action == Some(PlayerAction::Block) || action == Some(PlayerAction::MultipleBlock)
        } else {
            // Java: if (playerAction.isBlockAction() || playerAction == MULTIPLE_BLOCK)
            action.map(|a| a.is_block_action()).unwrap_or(false)
                || action == Some(PlayerAction::MultipleBlock)
        };

        if !is_block {
            return StepOutcome::next();
        }

        // Java: if (JUMP_UP == reRolledAction) { if (source == null || !useReRoll) → fail }
        if re_rolled {
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if !use_reroll(game, &source, &player_id, rng) {
                    // Token exhausted — fail immediately.
                    // Java: this early `return false` happens before `actingPlayer.markSkillUsed(skill)`
                    // at the bottom of handleExecuteStepHook, so the skill is NOT marked used here.
                    let ps = game.field_model.player_state(&player_id).unwrap_or_else(|| PlayerState::new(PS_PRONE));
                    game.field_model.set_player_state(&player_id, ps.change_base(PS_PRONE).change_active(false));
                    return StepOutcome::goto(&self.goto_label_on_failure)
                        .publish(StepParameter::EndPlayerAction(true));
                }
                // Re-roll consumed — fall through to re-roll dice
            } else {
                // Player declined (handle_command cleared source) — fail immediately.
                // Java: same early-return path as the exhausted-token case above — no markSkillUsed call.
                let ps = game.field_model.player_state(&player_id).unwrap_or_else(|| PlayerState::new(PS_PRONE));
                game.field_model.set_player_state(&player_id, ps.change_base(PS_PRONE).change_active(false));
                return StepOutcome::goto(&self.goto_label_on_failure)
                    .publish(StepParameter::EndPlayerAction(true));
            }
        }

        // Java: modifierFactory.findModifiers(new JumpUpContext(actingPlayer, game))
        // Java: `pPlayer.getAgilityWithModifiers()` in every edition's AgilityMechanic.
        let agility = game.player(&player_id).map(|p| p.agility_with_modifiers()).unwrap_or(3);
        let factory = JumpUpModifierFactory::for_rules(game.rules);
        let ctx = JumpUpContext::new(game, &game.acting_player);
        // Java: `new ReportJumpUpRoll(..., modifiers.toArray(new JumpUpModifier[0]))` -- the report
        // names every modifier the factory found (bb2020/bb2025 "Jump Up"); Rust passed none (§K).
        let found: Vec<(String, i32)> = factory.find_modifiers(&ctx).iter()
            .map(|m| (m.get_name().to_string(), m.get_modifier()))
            .collect();
        let modifier_names: Vec<String> = found.iter().map(|(n, _)| n.clone()).collect();
        let modifiers: Vec<Modifier> = found
            .iter()
            .map(|(_, v)| Modifier::new("Jump Up", *v, game.rules))
            .collect();
        let min_roll = if bb2016 {
            // Java bb2016 AgilityMechanic.minimumRollJumpUp: AG is a stat, not a target --
            // max(2, (7 - min(AG, 6)) + modifiers). The bb2020/bb2025 target formula gave a
            // Jump Up AG4 player a 3+ where Java rolls 2+ (star tier: Roxanna Darknail).
            let total: i32 = found.iter().map(|(_, v)| *v).sum();
            (7 - agility.min(6) + total).max(2)
        } else {
            minimum_roll_jump_up(agility, &modifiers)
        };
        let roll = rng.d6();
        // Java `JumpUpBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);

        let jump_up_event = GameEvent::JumpUpRoll {
            player_id: player_id.clone(),
            target: min_roll,
            roll,
            success: successful,
        };

        // Java: step.getResult().addReport(new ReportJumpUpRoll(...))
        game.report_list.add(ReportJumpUpRoll::new(
            Some(player_id.clone()),
            successful,
            roll,
            min_roll,
            re_rolled,
            modifier_names,
        ));

        // Java marks the skill used at the END of the block branch (`actingPlayer.markSkillUsed(skill)`,
        // mixed JumpUpBehaviour :90), after the re-roll question (:79-81). Marked before it, the used
        // Jump Up made `hasActedIgnoringNegativeTraits` true, so bb2025 `eligibleForPro` (SkillMechanic
        // :35) let a Pro player standing up be offered Pro for its failed Jump Up, which Java does not
        // offer (cert34 BC s1322062, command 778: Rust asked, Java's tape replay went on).
        let outcome = if successful {
            game.acting_player.has_moved = true;
            game.acting_player.standing_up = false;
            StepOutcome::next().with_event(jump_up_event)
        } else {
            // Java: if (reRolledAction != JUMP_UP && askForReRollIfAvailable(...)) → CONTINUE
            let prompt = if re_rolled { None } else { ask_for_reroll_if_available(game, "JUMP_UP", min_roll, false) };
            if let Some(prompt) = prompt {
                self.re_rolled_action = Some("JUMP_UP".into());
                self.re_roll_source = Some("TRR".into());
                StepOutcome::cont().with_event(jump_up_event).with_prompt(prompt)
            } else {
                let ps = game.field_model.player_state(&player_id).unwrap_or_else(|| PlayerState::new(PS_PRONE));
                game.field_model.set_player_state(&player_id, ps.change_base(PS_PRONE).change_active(false));
                StepOutcome::goto(&self.goto_label_on_failure)
                    .with_event(jump_up_event)
                    .publish(StepParameter::EndPlayerAction(true))
            }
        };
        mark_used(game, &player_id);
        outcome
    }
}

impl StepJumpUpState {
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS: 1121 bb2025 `skillbehaviour/bb2025/JumpUpBehaviour.java:43-91`
    /// handleExecuteStepHook (n241 b8da8b8b3 + n245 9c8c8060c). The die is kept (rolled and
    /// reported only when none is), the re-roll flag of the report is `reRollUsed`, and a failure
    /// asks through the ReRollService with the modifier-choice dialog (Consummate Professional
    /// with the team / Pro re-roll; `!reRollUsed` allows the re-rolls).
    fn execute_hook_1121(&mut self, game: &mut Game, rng: &mut GameRng, player_id: &str) -> StepOutcome {
        use crate::util::jump_up_modifier_selection_service as jms;
        let has_unused_jump_up = game.player(player_id)
            .map(|p| p.has_skill(SkillId::JumpUp) && !p.used_skills.contains(&SkillId::JumpUp)
                && !game.acting_player.used_skills.contains(&SkillId::JumpUp))
            .unwrap_or(false);
        // :46-48
        if !(self.roll > 0 || self.re_roll_used
            || (game.acting_player.standing_up && !game.acting_player.has_moved && has_unused_jump_up))
        {
            return StepOutcome::next();
        }
        game.concession_possible = false;
        let action = game.acting_player.player_action;
        // :50-51 isBlockOrSpecialAction (3.2.0 isBlockAction, renamed) || MULTIPLE_BLOCK
        if !(action.map(|a| a.is_block_action()).unwrap_or(false) || action == Some(PlayerAction::MultipleBlock)) {
            return StepOutcome::next();
        }
        let (min_roll, modifier_names) = jms::find_modifiers(game, &self.selected_modifier_skills);
        let do_roll = self.roll == 0;
        if do_roll {
            self.roll = rng.d6();
        }
        let roll = self.roll;
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);
        let mut out_events = Vec::new();
        if do_roll {
            out_events.push(GameEvent::JumpUpRoll { player_id: player_id.to_string(), target: min_roll, roll, success: successful });
            game.report_list.add(ReportJumpUpRoll::new(Some(player_id.to_string()), successful, roll, min_roll,
                self.re_roll_used, modifier_names));
        }
        mark_used(game, player_id);
        let with_events = |mut out: StepOutcome| { for e in out_events.iter().cloned() { out = out.with_event(e); } out };
        if successful {
            self.awaiting_rescue = false;
            game.acting_player.has_moved = true;
            game.acting_player.standing_up = false;
            return with_events(StepOutcome::next());
        }
        let options = jms::find_options(game, roll);
        let combinations = jms::find_combinations(game);
        self.re_rolled_action = Some("JUMP_UP".into());
        let prompt = crate::step::util_server_re_roll::ask_for_re_roll_modifier_choice_for(
            game, player_id, "JUMP_UP", min_roll, None, &[], None, roll, options, combinations, !self.re_roll_used);
        self.awaiting_rescue = prompt.is_some();
        match prompt {
            Some(prompt) => {
                self.offered_re_roll_skill = match &prompt {
                    ffb_model::prompts::AgentPrompt::ReRollOffer { re_roll_skill: Some(s), team_re_roll_option: false, .. } => Some(*s),
                    _ => None,
                };
                self.re_roll_source = Some("TRR".into());
                with_events(StepOutcome::cont().with_prompt(prompt))
            }
            None => {
                let out = self.fail_jump_up(game);
                with_events(out)
            }
        }
    }
}

/// Java `actingPlayer.markSkillUsed(skill)`: the activation's set; the Player only for a skill
/// tracked outside the activation.
fn mark_used(game: &mut Game, player_id: &str) {
    crate::step::util_server_steps::mark_skill_used(game, player_id, SkillId::JumpUp);
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_edition_registers_its_class() {
        use ffb_model::enums::Rules;
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::mixed::"), (Rules::Bb2025, "::mixed::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::JumpUp).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
