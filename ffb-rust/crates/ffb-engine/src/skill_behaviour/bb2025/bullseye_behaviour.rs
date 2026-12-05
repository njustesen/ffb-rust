/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.BullseyeBehaviour: a
/// StepThrowTeamMate modifier (priority 2) whose command hook takes the coach's answer to the
/// Bullseye offer after a superb throw: mark it used, report it, publish USING_BULLSEYE and the
/// pass result, NEXT_STEP (SKIP_STEP: the step does not execute again). Its execute hook does nothing.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2025::ttm::step_throw_team_mate::StepThrowTeamMateHookState;
use crate::step::framework::{StepCommandStatus, StepId, StepOutcome, StepParameter};
use ffb_model::enums::{PassOutcome, SkillId};
use ffb_model::model::game::Game;

pub struct BullseyeBehaviour;

impl BullseyeBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BullseyeStepModifier));
        registry.register(SkillId::Bullseye, sb);
    }
}

impl Default for BullseyeBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: `new StepModifier<StepThrowTeamMate, StepState>(2)`.
pub struct BullseyeStepModifier;

impl StepModifierTrait for BullseyeStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::ThrowTeamMate }

    fn priority(&self) -> i32 { 2 }

    /// Java: handleCommandHook(StepThrowTeamMate step, StepState state, useSkillCommand).
    fn handle_command(&self, game: &mut Game, step_state: &mut dyn std::any::Any, skill_id: SkillId,
                      skill_used: bool) -> StepCommandStatus {
        let Some(hs) = step_state.downcast_mut::<StepThrowTeamMateHookState>() else {
            return StepCommandStatus::UnhandledCommand;
        };
        hs.state.using_bullseye = Some(skill_used);
        let player_id = game.acting_player.player_id.clone();
        if skill_used {
            if let Some(ref p) = player_id {
                crate::step::util_server_steps::mark_skill_used(game, p, skill_id);
            }
        }
        game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
            player_id, skill_id, skill_used, ffb_model::model::skill_use::SkillUse::BULLSEYE));
        hs.outcome = Some(StepOutcome::next()
            .publish(StepParameter::UsingBullseye(skill_used))
            .publish(StepParameter::PassResultParam(hs.state.pass_result.unwrap_or(PassOutcome::Complete))));
        StepCommandStatus::SkipStep
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::bb2025::ttm::step_throw_team_mate::StepThrowTeamMateState;
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;

    /// Java BullseyeBehaviour:24-34: the answer sets usingBullseye, reports it, publishes
    /// USING_BULLSEYE and PASS_RESULT, and skips the step (NEXT_STEP without executing it).
    #[test]
    fn the_answer_publishes_and_skips_the_step() {
        let mut game = Game::new(test_team("h", 0), test_team("a", 0), Rules::Bb2025);
        let mut hs = StepThrowTeamMateHookState { state: StepThrowTeamMateState::new(), outcome: None };
        hs.state.pass_result = Some(PassOutcome::Complete);
        let status = crate::skill_behaviour::dispatch::handle_skill_command(
            &mut game, StepId::ThrowTeamMate, &mut hs, SkillId::Bullseye, true);
        assert_eq!(status, StepCommandStatus::SkipStep);
        assert_eq!(hs.state.using_bullseye, Some(true));
        let out = hs.outcome.expect("outcome");
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingBullseye(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(PassOutcome::Complete))));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }
}
