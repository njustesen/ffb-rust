/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.WrestleBehaviour.
///
/// The bb2025 class without the ball-carrier REVERT_END_TURN (the Java-to-Java diff is those three
/// lines and an import), so it runs the shared body with that switched off.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::wrestle_behaviour::{execute, record_answer};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_wrestle::StepWrestleHookState;
use crate::step::framework::{StepCommandStatus, StepId};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct WrestleBehaviour;

impl WrestleBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(WrestleStepModifier));
        registry.register(SkillId::Wrestle, sb);
    }
}

pub struct WrestleStepModifier;

impl StepModifierTrait for WrestleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Wrestle }

    fn priority(&self) -> i32 { 0 }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill: SkillId, used: bool) -> StepCommandStatus {
        record_answer(step_state, used)
    }

    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepWrestleHookState>().expect("StepWrestleHookState");
        hs.outcome = Some(execute(game, rng, hs, false));
        false
    }
}
