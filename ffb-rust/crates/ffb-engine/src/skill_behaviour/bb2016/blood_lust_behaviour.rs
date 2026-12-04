/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.BloodLustBehaviour.
///
/// Against the bb2020 / bb2025 class: no action-change dialog (a failure goes straight to
/// `MOVE_STACK null` and the failure label, so a declared Block or Blitz is cancelled), no
/// `commitTargetSelection`, and a fixed minimum roll, `DiceInterpreter.minimumRollBloodLust()`.
use crate::dice_interpreter::DiceInterpreter;
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::blood_lust_behaviour::fail_blood_lust;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2025::shared::step_blood_lust::{BloodLustStatus, StepBloodLustHookState};
use crate::step::framework::{StepId, StepOutcome};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_model::enums::{ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct BloodLustBehaviour;

impl BloodLustBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BloodLustStepModifier));
        registry.register(SkillId::BloodLust, sb);
    }
}

pub struct BloodLustStepModifier;

impl StepModifierTrait for BloodLustStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::BloodLust }

    fn priority(&self) -> i32 { 0 }

    /// Java bb2016 BloodLustBehaviour.handleExecuteStepHook (:39-89).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let state = step_state
            .downcast_mut::<StepBloodLustHookState>()
            .expect("BloodLustStepModifier: step_state must be StepBloodLustHookState");
        if !game.turn_mode.check_negatraits() {
            state.outcome = Some(StepOutcome::next());
            return false;
        }
        let Some(acting_id) = game.acting_player.player_id.clone() else {
            state.outcome = Some(StepOutcome::next());
            return false;
        };
        let re_rolled = state.re_rolled_action.as_deref() == Some("BLOOD_LUST");
        let mut failure = false;
        let do_roll = if re_rolled {
            let used = match state.re_roll_source.clone() {
                Some(source) => use_reroll(game, &ReRollSource::new(source.as_str()), &acting_id, rng),
                None => false,
            };
            if !used {
                failure = true;
                game.acting_player.suffering_blood_lust = true;
            }
            used
        } else {
            game.player(&acting_id).map(|p| p.has_skill(SkillId::BloodLust)).unwrap_or(false)
                && !game.acting_player.used_skills.contains(&SkillId::BloodLust)
        };
        let mut event = None;
        if do_roll {
            let roll = rng.d6();
            let min_roll = DiceInterpreter::minimum_roll_blood_lust();
            let successful = DiceInterpreter::is_skill_roll_successful(roll, min_roll);
            game.acting_player.used_skills.insert(SkillId::BloodLust);
            let mut prompt = None;
            if !successful {
                failure = true;
                if !re_rolled {
                    prompt = ask_for_reroll_if_available(game, "BLOOD_LUST", min_roll, false);
                }
                if prompt.is_none() {
                    game.acting_player.suffering_blood_lust = true;
                }
            }
            game.report_list.add(ffb_model::report::report_blood_lust_roll::ReportBloodLustRoll::new(
                Some(acting_id.clone()), successful, roll, min_roll, re_rolled && state.re_roll_source.is_some(), Vec::new(),
            ));
            let ev = GameEvent::BloodLustRoll { player_id: acting_id.clone(), roll, success: successful };
            if let Some(prompt) = prompt {
                state.updated_re_rolled_action = Some("BLOOD_LUST".into());
                state.updated_re_roll_source = Some("TRR".into());
                state.status = BloodLustStatus::WaitingForReRoll;
                state.outcome = Some(StepOutcome::cont().with_event(ev).with_prompt(prompt));
                return false;
            }
            event = Some(ev);
        }
        let out = if failure {
            state.status = BloodLustStatus::Failure;
            fail_blood_lust(game, state)
        } else {
            state.status = BloodLustStatus::Success;
            StepOutcome::next()
        };
        state.outcome = Some(match event { Some(ev) => out.with_event(ev), None => out });
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bb2016_registry_holds_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let sb = reg.get(SkillId::BloodLust).expect("registered");
        assert!(sb.get_step_modifiers()[0].type_name().contains("::bb2016::blood_lust_behaviour::"));
    }
}
