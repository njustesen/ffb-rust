/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.mixed.IndomitableBehaviour (BB2020 +
/// BB2025): a StepDauntless modifier at priority 3, after Dauntless's own. Its command hook
/// records the coach's answer to the dialog Dauntless raised after a successful roll; its execute
/// hook applies it (DOUBLE_TARGET_STRENGTH, ReportIndomitable) or keeps the step waiting.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_dauntless::{DauntlessStatus, StepDauntlessHookState};
use crate::step::framework::{StepAction, StepCommandStatus, StepId, StepOutcome, StepParameter};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::mixed::report_indomitable::ReportIndomitable;
use ffb_model::util::rng::GameRng;

pub struct IndomitableBehaviour;

impl IndomitableBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(IndomitableStepModifier));
        registry.register(SkillId::Indomitable, sb);
    }
}

impl Default for IndomitableBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: `new StepModifier<StepDauntless, StepState>(3)`.
pub struct IndomitableStepModifier;

impl StepModifierTrait for IndomitableStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Dauntless }

    fn priority(&self) -> i32 { 3 }

    /// Java: handleCommandHook -- a canDoubleStrengthAfterDauntless skill's answer sets the status.
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, skill_id: SkillId, skill_used: bool) -> StepCommandStatus {
        if let Some(hs) = step_state.downcast_mut::<StepDauntlessHookState>() {
            if skill_id.properties().contains(&NamedProperties::CAN_DOUBLE_STRENGTH_AFTER_DAUNTLESS) {
                hs.state.status = Some(if skill_used { DauntlessStatus::SkillChoiceYes } else { DauntlessStatus::SkillChoiceNo });
            }
        }
        StepCommandStatus::ExecuteStep
    }

    /// Java: handleExecuteStepHook.
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDauntlessHookState>().expect("StepDauntlessHookState");
        let mut do_next_step = true;
        let mut outcome = hs.outcome.take().unwrap_or_else(StepOutcome::next);
        match hs.state.status {
            Some(DauntlessStatus::SkillChoiceYes) => {
                if let Some(player_id) = game.acting_player.player_id.clone() {
                    // Java: actingPlayer.markSkillUsed(NamedProperties.canDoubleStrengthAfterDauntless)
                    let skill = game.player(&player_id)
                        .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_DOUBLE_STRENGTH_AFTER_DAUNTLESS));
                    if let Some(skill) = skill {
                        crate::step::util_server_steps::mark_skill_used(game, &player_id, skill);
                    }
                    outcome = outcome.publish(StepParameter::DoubleTargetStrength(true));
                    game.report_list.add(ReportIndomitable::new(Some(player_id), game.defender_id.clone()));
                }
            }
            Some(DauntlessStatus::WaitingForSkillUse) => do_next_step = false,
            _ => {}
        }
        if do_next_step {
            outcome.action = StepAction::NextStep;
        }
        hs.outcome = Some(outcome);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;

    #[test]
    fn bb2020_and_bb2025_register_this_class() {
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let m = &reg.get(SkillId::Indomitable).expect("registered").get_step_modifiers()[0];
            assert!(m.type_name().contains("::mixed::indomitable_behaviour::"), "{rules:?}");
            assert_eq!(m.priority(), 3);
        }
        assert!(crate::skill_behaviour::registry::registry_for(Rules::Bb2016).get(SkillId::Indomitable).is_none());
    }
}
