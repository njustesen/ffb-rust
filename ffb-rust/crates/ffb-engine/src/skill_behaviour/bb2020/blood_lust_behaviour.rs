/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.BloodLustBehaviour.
///
/// The Java class is the bb2025 one with two different action lists in the failure branch
/// (:114-118): BLITZ_MOVE and GAZE_MOVE where bb2025 has SECURE_THE_BALL and PUNT. The body is the
/// shared `bb2025::blood_lust_behaviour::execute`, given this edition's lists.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::blood_lust_behaviour::{execute, Lists};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2025::shared::step_blood_lust::StepBloodLustHookState;
use crate::step::framework::StepId;
use ffb_model::enums::{PlayerAction, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct BloodLustBehaviour;

impl BloodLustBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BloodLustStepModifier));
        registry.register(SkillId::BloodLust, sb);
    }
}

/// Java bb2020 :114-116.
pub fn shows_action_dialog(action: PlayerAction) -> bool {
    use PlayerAction::*;
    matches!(
        action,
        ViciousVines | Block | Pass | HandOver | ThrowBomb | ThrowTeamMate | KickTeamMate
            | Foul | StandUp | StandUpBlitz | BlitzMove | GazeMove | MultipleBlock
    )
}

/// Java bb2020 :118.
pub fn change_to_move(action: PlayerAction) -> bool {
    use PlayerAction::*;
    matches!(action, ViciousVines | Block | ThrowBomb | StandUp | BlitzMove | GazeMove | MultipleBlock)
}

pub struct BloodLustStepModifier;

impl StepModifierTrait for BloodLustStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::BloodLust }

    fn priority(&self) -> i32 { 0 }

    /// Java: BloodLustBehaviour.handleExecuteStepHook(StepBloodLust step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let state = step_state
            .downcast_mut::<StepBloodLustHookState>()
            .expect("BloodLustStepModifier: step_state must be StepBloodLustHookState");
        execute(game, rng, state, &Lists { dialog: shows_action_dialog, change_to_move });
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2020 BloodLustBehaviour :114-116: SECURE_THE_BALL / PUNT of the bb2025 list are
    /// BLITZ_MOVE / GAZE_MOVE here.
    #[test]
    fn the_dialog_list_matches_the_java_class() {
        use PlayerAction::*;
        for a in [ViciousVines, Block, Pass, HandOver, ThrowBomb, ThrowTeamMate, KickTeamMate,
                  Foul, StandUp, StandUpBlitz, BlitzMove, GazeMove, MultipleBlock] {
            assert!(shows_action_dialog(a), "{a:?}");
        }
        for a in [Move, Blitz, SecureTheBall, Punt, PassMove, HandOverMove, FoulMove] {
            assert!(!shows_action_dialog(a), "{a:?}");
        }
    }

    /// Java bb2020 :118.
    #[test]
    fn the_change_to_move_list_matches_the_java_class() {
        use PlayerAction::*;
        for a in [ViciousVines, Block, ThrowBomb, StandUp, BlitzMove, GazeMove, MultipleBlock] {
            assert!(change_to_move(a), "{a:?}");
        }
        for a in [Pass, HandOver, Foul, StandUpBlitz, SecureTheBall] {
            assert!(!change_to_move(a), "{a:?}");
        }
    }

    #[test]
    fn the_bb2020_registry_holds_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let sb = reg.get(SkillId::BloodLust).expect("registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
        assert!(sb.get_step_modifiers()[0].type_name().contains("::bb2020::blood_lust_behaviour::"));
    }
}
