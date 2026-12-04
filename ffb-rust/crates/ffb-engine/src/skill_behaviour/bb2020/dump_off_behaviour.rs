/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.DumpOffBehaviour.
///
/// With a target selection the dialog is shown for the SELECTED player, and his field
/// coordinate is the one checked against the ball (Java bb2020 :53-62).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::dump_off_behaviour::{execute, record_answer, DumpOffEdition};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_dump_off::StepDumpOffHookState;
use crate::step::framework::{StepCommandStatus, StepId};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct DumpOffBehaviour;

impl DumpOffBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DumpOffStepModifier));
        registry.register(SkillId::DumpOff, sb);
    }
}

pub struct DumpOffStepModifier;

impl StepModifierTrait for DumpOffStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::DumpOff }

    fn priority(&self) -> i32 { 0 }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill: SkillId, used: bool) -> StepCommandStatus {
        record_answer(step_state, used)
    }

    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDumpOffHookState>().expect("StepDumpOffHookState");
        hs.outcome = Some(execute(game, hs, DumpOffEdition::Bb2020));
        false
    }
}
