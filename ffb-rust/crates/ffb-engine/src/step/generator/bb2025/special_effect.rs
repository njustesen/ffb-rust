/// BB2025 special-effect card step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.SpecialEffect`.
use ffb_model::enums::ApothecaryMode;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};

#[derive(Debug, Clone, Default)]
pub struct SpecialEffectParams {
    /// Java SpecialEffectKey enum — string until the enum is fully ported.
    pub special_effect_key: String,
    pub player_id: String,
    pub roll_for_effect: bool,
    /// The game's upstream server revision (`game.server_revision`, §U1.5).
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

pub struct SpecialEffect;

impl SpecialEffect {
    pub fn new() -> Self { Self }

    pub fn build_sequence(params: &SpecialEffectParams) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        // 1 SPECIAL_EFFECT
        seq.add(StepId::SpecialEffect, vec![
            StepParameter::SpecialEffectKey(params.special_effect_key.clone()),
            StepParameter::PlayerId(params.player_id.clone()),
            StepParameter::RollForEffect(params.roll_for_effect),
            StepParameter::GotoLabelOnFailure(labels::END_SPECIAL_EFFECT.into()),
        ]);
        // 2 STEADY_FOOTING (goto END_SPECIAL_EFFECT on success)
        let mut steady_footing = vec![
            StepParameter::GotoLabelOnSuccess(labels::END_SPECIAL_EFFECT.into()),
        ];
        // §U1.5 BOMB_TURNOVER_WHEN_DOWN (upstream 769f5eae1, 0909 `SpecialEffect.java:28-29`):
        // `from(StepParameterKey.REVERT_END_TURN, false)`.
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_TURNOVER_WHEN_DOWN) {
            steady_footing.push(StepParameter::RevertEndTurn(false));
        }
        seq.add(StepId::SteadyFooting, steady_footing);
        // §U1.5 DWARFEN_GRIT, n127 (upstream eaedf88e6, PR #273; 0909
        // generator/bb2025/SpecialEffect.java:30): HANDLE_DROP_PLAYER_CONTEXT for the Fireball and
        // Bomb DropPlayerContexts (StepSpecialEffect).
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT) {
            seq.add(StepId::HandleDropPlayerContext, vec![]);
        }
        // 3 PLACE_BALL
        seq.add(StepId::PlaceBall, vec![]);
        // 4 APOTHECARY (SPECIAL_EFFECT)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::SpecialEffect),
        ]);
        // 5 NEXT_STEP [END_SPECIAL_EFFECT]
        seq.add_labelled(StepId::NextStep, labels::END_SPECIAL_EFFECT, vec![]);
        // Java: "push specialEffectSequence onto stack (player " + params.getPlayerId() + ")"
        seq.build_logged(format!("push specialEffectSequence onto stack (player {})", params.player_id))
    }
}

impl Default for SpecialEffect {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ffb_model::model::server_revision::ServerRevision;

    #[test]
    fn special_effect_has_5_steps() {
        let steps = SpecialEffect::build_sequence(&SpecialEffectParams { server_revision: ServerRevision::base(), ..Default::default() });
        assert_eq!(steps.len(), 5);
        assert!(!steps[1].params.iter().any(|p| matches!(p, StepParameter::RevertEndTurn(_))));
    }

    /// §U1.5 BOMB_TURNOVER_WHEN_DOWN: 0909 `bb2025/SpecialEffect.java:28-29` (upstream
    /// 769f5eae1) gives STEADY_FOOTING `REVERT_END_TURN = false`; 3.2.0 :28 does not.
    #[test]
    fn from_the_switch_steady_footing_does_not_revert_the_turnover() {
        let steps = SpecialEffect::build_sequence(&SpecialEffectParams {
            server_revision: ServerRevision::at("0909").unwrap(), ..Default::default() });
        assert_eq!(steps[1].step_id, StepId::SteadyFooting);
        assert!(steps[1].params.iter().any(|p| matches!(p, StepParameter::RevertEndTurn(false))));
    }

    /// §U1.5 DWARFEN_GRIT, n127: 0909 generator/bb2025/SpecialEffect.java:30 (upstream
    /// eaedf88e6) adds HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING; 3.2.0 has none.
    #[test]
    fn the_effect_drop_context_is_handled_from_the_switch_on() {
        let base = SpecialEffect::build_sequence(&SpecialEffectParams { server_revision: ServerRevision::base(), ..Default::default() });
        assert!(!base.iter().any(|s| s.step_id == StepId::HandleDropPlayerContext));
        let on = SpecialEffect::build_sequence(&SpecialEffectParams {
            server_revision: ServerRevision::at("0909").unwrap(), ..Default::default() });
        assert_eq!(on[2].step_id, StepId::HandleDropPlayerContext);
        assert_eq!(on[3].step_id, StepId::PlaceBall);
    }

    #[test]
    fn special_effect_next_step_is_labelled_end_special_effect() {
        let steps = SpecialEffect::build_sequence(&SpecialEffectParams::default());
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::NextStep);
        assert_eq!(last.label.as_deref(), Some(labels::END_SPECIAL_EFFECT));
    }

    #[test]
    fn special_effect_key_passed_to_first_step() {
        let params = SpecialEffectParams {
            special_effect_key: "LIGHTNING".into(),
            player_id: "p1".into(),
            roll_for_effect: true,
            ..Default::default()
        };
        let steps = SpecialEffect::build_sequence(&params);
        let has_key = steps[0].params.iter().any(|p| {
            matches!(p, StepParameter::SpecialEffectKey(k) if k == "LIGHTNING")
        });
        assert!(has_key);
    }

    #[test]
    fn player_id_passed_to_first_step() {
        let params = SpecialEffectParams {
            special_effect_key: "ZAP".into(),
            player_id: "player42".into(),
            roll_for_effect: false,
            ..Default::default()
        };
        let steps = SpecialEffect::build_sequence(&params);
        let has_pid = steps[0].params.iter().any(|p| {
            matches!(p, StepParameter::PlayerId(id) if id == "player42")
        });
        assert!(has_pid);
    }

    #[test]
    fn apothecary_step_uses_special_effect_mode() {
        let steps = SpecialEffect::build_sequence(&SpecialEffectParams::default());
        let apo = steps.iter().find(|s| s.step_id == StepId::Apothecary).unwrap();
        let has_mode = apo.params.iter().any(|p| {
            matches!(p, StepParameter::ApothecaryMode(ApothecaryMode::SpecialEffect))
        });
        assert!(has_mode);
    }
}
