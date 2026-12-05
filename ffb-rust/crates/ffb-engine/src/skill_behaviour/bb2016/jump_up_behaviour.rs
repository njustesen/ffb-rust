/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.JumpUpBehaviour: the mixed
/// body with bb2016's differences (the `bb2016` flag of `execute_hook`).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::select::step_jump_up::StepJumpUpHookState;
use crate::step::framework::StepId;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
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
        hs.outcome = Some(hs.state.execute_hook(game, rng, true));
        false
    }
}
