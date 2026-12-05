/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.AnimalSavageryBehaviour: the
/// bb2025 body with `is_bb2025 = false` (see that file).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::StepId;
use crate::step::mixed::shared::step_animal_savagery::StepAnimalSavageryHookState;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct AnimalSavageryBehaviour;

impl AnimalSavageryBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(AnimalSavageryStepModifier));
        registry.register(SkillId::AnimalSavagery, sb);
    }
}

impl Default for AnimalSavageryBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct AnimalSavageryStepModifier;

impl crate::model::step_modifier::StepModifierTrait for AnimalSavageryStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::AnimalSavagery }

    fn priority(&self) -> i32 { 0 }

    /// Java: AnimalSavageryBehaviour.handleExecuteStepHook(StepAnimalSavagery step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepAnimalSavageryHookState>().expect("StepAnimalSavageryHookState");
        hs.outcome = Some(hs.execute_hook(game, rng, false));
        false
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let name = reg.get(SkillId::AnimalSavagery).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2020::animal_savagery_behaviour::"), "{name}");
    }
}
