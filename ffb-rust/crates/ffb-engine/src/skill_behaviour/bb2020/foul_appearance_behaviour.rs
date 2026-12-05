/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.FoulAppearanceBehaviour, its
/// StepFoulAppearance hook: the bb2025 body with the bb2020 differences (see FoulAppearanceEdition).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::foul_appearance_behaviour::{execute, FoulAppearanceEdition};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::StepId;
use crate::step::mixed::step_foul_appearance::StepFoulAppearanceHookState;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct FoulAppearanceBehaviour;

impl FoulAppearanceBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(FoulAppearanceStepModifier));
        // Java bb2020 :122: the same AbstractStepModifierMultipleBlock as bb2025's.
        sb.register_step_modifier(Box::new(
            crate::skill_behaviour::bb2025::foul_appearance_behaviour::FoulAppearanceMultipleStepModifier));
        registry.register(SkillId::FoulAppearance, sb);
    }
}

pub struct FoulAppearanceStepModifier;

impl StepModifierTrait for FoulAppearanceStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::FoulAppearance }

    fn priority(&self) -> i32 { 0 }

    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepFoulAppearanceHookState>().expect("StepFoulAppearanceHookState");
        hs.outcome = Some(execute(game, rng, hs, FoulAppearanceEdition::BB2020));
        false
    }
}
