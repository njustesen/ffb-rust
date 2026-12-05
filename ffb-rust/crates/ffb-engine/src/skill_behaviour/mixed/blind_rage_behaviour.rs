/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.mixed.BlindRageBehaviour (BB2020 +
/// BB2025): a StepDauntless modifier at priority 1 whose command hook takes a Blind Rage re-roll
/// answer (DAUNTLESS, source BLIND_RAGE or none). Its execute hook does nothing; the silent re-roll
/// of a failed Dauntless roll is DauntlessBehaviour's.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_dauntless::StepDauntlessHookState;
use crate::step::framework::{StepCommandStatus, StepId};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;

pub struct BlindRageBehaviour;

impl BlindRageBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BlindRageStepModifier));
        registry.register(SkillId::BlindRage, sb);
    }
}

impl Default for BlindRageBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: `new StepModifier<StepDauntless, StepDauntless.StepState>(1)`.
pub struct BlindRageStepModifier;

impl StepModifierTrait for BlindRageStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Dauntless }

    fn priority(&self) -> i32 { 1 }

    /// Java: setReRolledAction(DAUNTLESS); setReRollSource(isSkillUsed ? BLIND_RAGE : null).
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: SkillId, skill_used: bool) -> StepCommandStatus {
        if let Some(hs) = step_state.downcast_mut::<StepDauntlessHookState>() {
            hs.state.re_rolled_action = Some("DAUNTLESS".into());
            hs.state.re_roll_source = skill_used.then(|| "Blind Rage".to_string());
        }
        StepCommandStatus::ExecuteStep
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::action::block::step_dauntless::StepDauntlessState;
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;

    /// Java BlindRageBehaviour:22-26.
    #[test]
    fn the_answer_sets_the_dauntless_re_roll() {
        let mut game = Game::new(test_team("h", 0), test_team("a", 0), Rules::Bb2025);
        for (used, source) in [(true, Some("Blind Rage")), (false, None)] {
            let mut hs = StepDauntlessHookState { state: StepDauntlessState::default(), outcome: None };
            let status = crate::skill_behaviour::dispatch::handle_skill_command(
                &mut game, StepId::Dauntless, &mut hs, SkillId::BlindRage, used);
            assert_eq!(status, StepCommandStatus::ExecuteStep);
            assert_eq!(hs.state.re_rolled_action.as_deref(), Some("DAUNTLESS"));
            assert_eq!(hs.state.re_roll_source.as_deref(), source);
        }
    }
}
