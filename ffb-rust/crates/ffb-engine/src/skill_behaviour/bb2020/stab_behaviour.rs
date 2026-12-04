/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.StabBehaviour.
///
/// The bb2025 class without the InjuryTypeStabForSpp choice (always `InjuryTypeStab(true)`).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::stab_behaviour::execute;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_stab::StepStabHookState;
use crate::step::framework::StepId;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct StabBehaviour;

impl StabBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(StabStepModifier));
        registry.register(SkillId::Stab, sb);
    }
}

pub struct StabStepModifier;

impl StepModifierTrait for StabStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Stab }

    fn priority(&self) -> i32 { 0 }

    /// Java: StabBehaviour.handleExecuteStepHook(StepStab step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepStabHookState>().expect("StepStabHookState");
        hs.outcome = Some(execute(game, rng, hs, false));
        false
    }
}
