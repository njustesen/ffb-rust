/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.SwarmingBehaviour: the bb2020
/// body with `is_bb2020 = false` (see that file).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::StepId;
use crate::step::mixed::kickoff::step_swarming::StepSwarmingHookState;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct SwarmingBehaviour;

impl SwarmingBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SwarmingStepModifier));
        registry.register(SkillId::Swarming, sb);
    }
}

impl Default for SwarmingBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct SwarmingStepModifier;

impl StepModifierTrait for SwarmingStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Swarming }

    fn priority(&self) -> i32 { 0 }

    /// Java: SwarmingBehaviour.handleExecuteStepHook(StepSwarming step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepSwarmingHookState>().expect("StepSwarmingHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng, false));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let name = reg.get(SkillId::Swarming).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::swarming_behaviour::"), "{name}");
    }
}
