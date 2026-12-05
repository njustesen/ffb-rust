/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.UnchannelledFuryBehaviour: the
/// bb2025 body with bb2020's cancelPlayerAction switch.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::StepId;
use crate::step::mixed::step_unchannelled_fury::StepUnchannelledFuryHookState;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct UnchannelledFuryBehaviour;

impl UnchannelledFuryBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(UnchannelledFuryStepModifier));
        registry.register(SkillId::UnchannelledFury, sb);
    }
}

impl Default for UnchannelledFuryBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct UnchannelledFuryStepModifier;

impl StepModifierTrait for UnchannelledFuryStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::UnchannelledFury }

    fn priority(&self) -> i32 { 0 }

    /// Java: UnchannelledFuryBehaviour.handleExecuteStepHook(StepUnchannelledFury step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepUnchannelledFuryHookState>().expect("StepUnchannelledFuryHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng, false));
        false
    }
}
