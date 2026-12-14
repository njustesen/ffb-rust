/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.generator.bb2025.CarriedPlayerScatter`
/// (after 3.2.0; §U1.5 ILL_CARRY_YOU, 0909): the tail StepPlaceCarriedPlayer pushes below a
/// ScatterPlayer sequence when the carried partner lands on a player or bounces.
use ffb_model::enums::ApothecaryMode;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{labels, Sequence, SequenceStep};

pub struct CarriedPlayerScatter;

impl CarriedPlayerScatter {
    pub fn build_sequence() -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        seq.add(StepId::SteadyFooting, vec![StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer)]);
        seq.add(StepId::PlaceBall, vec![]);
        seq.add(StepId::Apothecary, vec![StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer)]);
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        seq.add_labelled(StepId::RightStuff, labels::RIGHT_STUFF, vec![
            StepParameter::IsKickedPlayer(false),
            StepParameter::GotoLabelOnSuccess(labels::END_SCATTER_PLAYER.into()),
        ]);
        seq.add(StepId::SteadyFooting, vec![StepParameter::GotoLabelOnSuccess(labels::END_SCATTER_PLAYER.into())]);
        seq.jump(labels::APOTHECARY_THROWN_PLAYER);
        seq.add_labelled(StepId::Apothecary, labels::APOTHECARY_THROWN_PLAYER, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::ThrownPlayer),
        ]);
        seq.add_labelled(StepId::CatchScatterThrowIn, labels::END_SCATTER_PLAYER, vec![]);
        seq.build_logged("push CarriedPlayerScatterSequence onto stack")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0909 generator/bb2025/CarriedPlayerScatter.java:25-39.
    #[test]
    fn sequence_matches_java() {
        let steps = CarriedPlayerScatter::build_sequence();
        let ids: Vec<StepId> = steps.iter().map(|s| s.step_id).collect();
        assert_eq!(ids, vec![
            StepId::SteadyFooting, StepId::PlaceBall, StepId::Apothecary, StepId::CatchScatterThrowIn,
            StepId::RightStuff, StepId::SteadyFooting, StepId::GotoLabel, StepId::Apothecary,
            StepId::CatchScatterThrowIn,
        ]);
        assert_eq!(steps[4].label.as_deref(), Some(labels::RIGHT_STUFF));
        assert_eq!(steps[7].label.as_deref(), Some(labels::APOTHECARY_THROWN_PLAYER));
        assert_eq!(steps[8].label.as_deref(), Some(labels::END_SCATTER_PLAYER));
    }
}
