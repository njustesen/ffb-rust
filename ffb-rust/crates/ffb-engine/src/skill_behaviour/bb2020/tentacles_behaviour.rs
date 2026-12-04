/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.TentaclesBehaviour.
///
/// The bb2025 class with one more trigger: the check also runs when the acting player has blocked
/// and a `coordinateFrom` is known (Java :50, the blitz that moves on out of a Tentacles zone).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::tentacles_behaviour::execute;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::StepId;
use crate::step::mixed::move_::step_tentacles::StepTentaclesHookState;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct TentaclesBehaviour;

impl TentaclesBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(TentaclesStepModifier));
        registry.register(SkillId::Tentacles, sb);
    }
}

pub struct TentaclesStepModifier;

impl StepModifierTrait for TentaclesStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Tentacles }

    fn priority(&self) -> i32 { 0 }

    /// Java: TentaclesBehaviour.handleExecuteStepHook(StepTentacles step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state
            .downcast_mut::<StepTentaclesHookState>()
            .expect("TentaclesStepModifier: step_state must be StepTentaclesHookState");
        hs.outcome = Some(execute(game, rng, &mut hs.state, &mut hs.re_roll_state, true));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bb2020_registry_holds_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let sb = reg.get(SkillId::Tentacles).expect("registered");
        assert!(sb.get_step_modifiers()[0].type_name().contains("::bb2020::tentacles_behaviour::"));
    }
}
