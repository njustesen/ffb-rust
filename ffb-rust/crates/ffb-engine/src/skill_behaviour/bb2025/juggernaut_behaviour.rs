/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.JuggernautBehaviour: the same
/// class as the mixed one (bb2016 / bb2020), whose body it runs.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_juggernaut::StepJuggernautHookState;
use crate::step::framework::StepId;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct JuggernautBehaviour;

impl JuggernautBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(JuggernautStepModifier));
        registry.register(SkillId::Juggernaut, sb);
    }
}

impl Default for JuggernautBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct JuggernautStepModifier;

impl StepModifierTrait for JuggernautStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Juggernaut }

    /// Java: handleCommandHook -- state.usingJuggernaut = useSkillCommand.isSkillUsed().
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        if let Some(hs) = step_state.downcast_mut::<StepJuggernautHookState>() {
            hs.state.using_juggernaut = Some(skill_used);
        }
        crate::step::framework::StepCommandStatus::ExecuteStep
    }

    /// Java: handleExecuteStepHook(StepJuggernaut step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepJuggernautHookState>().expect("StepJuggernautHookState");
        hs.outcome = Some(hs.state.execute_hook(game));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_for_its_editions() {
        for rules in [ffb_model::enums::Rules::Bb2025] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::Juggernaut).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains("::bb2025::juggernaut_behaviour::"), "{rules:?}: {name}");
        }
    }
}
