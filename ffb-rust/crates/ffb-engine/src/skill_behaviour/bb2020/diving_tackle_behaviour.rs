/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.DivingTackleBehaviour: the
/// bb2025 body with bb2020's tackler lookup (`findAdjacentOpposingPlayersWithProperty`, thrower /
/// attacker-defender filters) and Incorporeal's stat modifier (`execute_step_stat_edition` with
/// Rules::Bb2020).
use crate::dice_interpreter::DiceInterpreter;
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::move_::step_diving_tackle::{StepDivingTackleHookState, StepDivingTackleState};
use crate::step::framework::{StepId, StepOutcome, StepParameter};
#[allow(unused_imports)]
use ffb_model::enums::{Rules, SkillId};
#[allow(unused_imports)]
use ffb_model::model::{ActingPlayer, game::Game};
#[allow(unused_imports)]
use ffb_model::model::skill_use::SkillUse;
#[allow(unused_imports)]
use ffb_model::report::report_skill_use::ReportSkillUse;
#[allow(unused_imports)]
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
#[allow(unused_imports)]
use ffb_model::util::util_player::UtilPlayer;

pub struct DivingTackleBehaviour;

impl DivingTackleBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DivingTackleStepModifier));
        registry.register(SkillId::DivingTackle, sb);
    }
}

impl Default for DivingTackleBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct DivingTackleStepModifier;

impl StepModifierTrait for DivingTackleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::DivingTackle }

    fn priority(&self) -> i32 { 0 }

    /// Java: DivingTackleBehaviour.handleExecuteStepHook(StepDivingTackle step, StepState state):
    /// the decision block, then the shared tail (`if (state.usingDivingTackle != null)`).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDivingTackleHookState>().expect("StepDivingTackleHookState");
        let prompt = hs.state.execute_step_stat_edition(game, Rules::Bb2020);
        hs.outcome = Some(match prompt {
            Some(out) => out,
            None => hs.state.finish(game, Rules::Bb2020),
        });
        false
    }
}
