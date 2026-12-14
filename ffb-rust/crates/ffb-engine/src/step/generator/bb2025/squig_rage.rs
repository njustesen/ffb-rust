/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.generator.bb2025.SquigRage` (after
/// 3.2.0; §U1.5 SQUIG_RAGE, d97d0232f, unchanged at head): the roll for Squig Rage made when the
/// player is activated, before an action is declared.
use ffb_model::enums::ApothecaryMode;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep};

/// Upstream `generator.SquigRage.SequenceParams(gameState, failureLabel)`.
#[derive(Debug, Clone, Default)]
pub struct SquigRageParams {
    pub failure_label: String,
}

pub struct SquigRage;

impl SquigRage {
    /// Upstream generator/bb2025/SquigRage.java:17-32 `pushSequence`.
    pub fn build_sequence(params: &SquigRageParams) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        seq.add(StepId::InitActivation, vec![]);
        seq.add(StepId::SquigRage, vec![StepParameter::GotoLabelOnFailure(params.failure_label.clone())]);
        seq.add(StepId::SteadyFooting, vec![]);
        seq.add(StepId::HandleDropPlayerContext, vec![]);
        seq.add(StepId::PlaceBall, vec![]);
        seq.add(StepId::Apothecary, vec![StepParameter::ApothecaryMode(ApothecaryMode::SquigRage)]);
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        seq.add(StepId::EndSquigRage, vec![StepParameter::GotoLabelOnFailure(params.failure_label.clone())]);
        seq.build_logged("push squigRageSequence onto stack")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream generator/bb2025/SquigRage.java:22-31: eight steps, the failure label on the
    /// SQUIG_RAGE and END_SQUIG_RAGE steps, the apothecary in SQUIG_RAGE mode.
    #[test]
    fn eight_steps_in_java_order() {
        let steps = SquigRage::build_sequence(&SquigRageParams { failure_label: "END_SELECTING".into() });
        let ids: Vec<StepId> = steps.iter().map(|s| s.step_id).collect();
        assert_eq!(ids, vec![
            StepId::InitActivation, StepId::SquigRage, StepId::SteadyFooting,
            StepId::HandleDropPlayerContext, StepId::PlaceBall, StepId::Apothecary,
            StepId::CatchScatterThrowIn, StepId::EndSquigRage,
        ]);
        for i in [1, 7] {
            assert!(steps[i].params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnFailure(l) if l == "END_SELECTING")));
        }
        assert!(steps[5].params.iter().any(|p| matches!(p, StepParameter::ApothecaryMode(ApothecaryMode::SquigRage))));
    }
}
