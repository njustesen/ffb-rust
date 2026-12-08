/// BB2025 Furious Outburst step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.FuriousOutburst`.
use ffb_model::enums::ApothecaryMode;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};
use super::activation_sequence_builder::ActivationSequenceBuilder;

pub struct FuriousOutburst;

impl FuriousOutburst {
    pub fn new() -> Self { Self }

    pub fn build_sequence(rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
        // Java asks the game's SequenceGeneratorFactory: a BB2020 game builds `bb2020/FuriousOutburst`.
        if matches!(rules, ffb_model::enums::Rules::Bb2020) {
            return crate::step::generator::bb2020::furious_outburst::FuriousOutburst::build_sequence();
        }
        let mut seq = Sequence::new();
        // 1 INIT_FURIOUS_OUTBURST
        seq.add(StepId::InitFuriousOutburst, vec![
            StepParameter::GotoLabelOnEnd(labels::END.into()),
        ]);
        // [ACTIVATION(END)] — Java pushSequence inserts the activation sub-sequence here
        // (ActivationSequenceBuilder.create().withFailureLabel(END).addTo(sequence)).
        ActivationSequenceBuilder::new()
            .with_rules(rules)
            .with_failure_label(labels::END)
            .add_to(&mut seq);
        // 2 FOUL_APPEARANCE (goto END on failure)
        seq.add(StepId::FoulAppearance, vec![
            StepParameter::GotoLabelOnFailure(labels::END.into()),
        ]);
        // 3 FIRST_MOVE_FURIOUS_OUTBURST (goto END on end)
        seq.add(StepId::FirstMoveFuriousOutburst, vec![
            StepParameter::GotoLabelOnEnd(labels::END.into()),
        ]);
        // 4 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 5 DUMP_OFF
        seq.add(StepId::DumpOff, vec![]);
        // 6 BLOCK_STATISTICS [NEXT]
        seq.add_labelled(StepId::BlockStatistics, labels::NEXT, vec![]);
        // 7 STAB (goto NEXT on success — skip DROP_FALLING_PLAYERS)
        seq.add(StepId::Stab, vec![
            StepParameter::GotoLabelOnSuccess(labels::NEXT.into()),
        ]);
        // 8 DROP_FALLING_PLAYERS
        seq.add(StepId::DropFallingPlayers, vec![]);
        // 9 HANDLE_DROP_PLAYER_CONTEXT
        seq.add(StepId::HandleDropPlayerContext, vec![]);
        // 10 PLACE_BALL [NEXT]
        seq.add_labelled(StepId::PlaceBall, labels::NEXT, vec![]);
        // 11 APOTHECARY (DEFENDER)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
        ]);
        // 12 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 13 SECOND_MOVE_FURIOUS_OUTBURST (goto END on end)
        seq.add(StepId::SecondMoveFuriousOutburst, vec![
            StepParameter::GotoLabelOnEnd(labels::END.into()),
        ]);
        // 14 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 15 END_FURIOUS_OUTBURST [END]
        seq.add_labelled(StepId::EndFuriousOutburst, labels::END, vec![]);
        seq.build_logged("push furiousOutburstSequence onto stack")
    }
}

impl Default for FuriousOutburst {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furious_outburst_has_28_steps_with_activation() {
        // Java pushSequence: INIT_FURIOUS_OUTBURST (1) + ActivationSequenceBuilder (13)
        // + 14 own steps = 28.
        let steps = FuriousOutburst::build_sequence(ffb_model::enums::Rules::Bb2025);
        assert_eq!(steps.len(), 28);
        assert_eq!(steps[1].step_id, StepId::InitActivation);
    }

    #[test]
    fn furious_outburst_ends_with_end_furious_outburst_labelled_end() {
        let steps = FuriousOutburst::build_sequence(ffb_model::enums::Rules::Bb2025);
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::EndFuriousOutburst);
        assert_eq!(last.label.as_deref(), Some(labels::END));
    }

    #[test]
    fn furious_outburst_place_ball_is_labelled_next() {
        let steps = FuriousOutburst::build_sequence(ffb_model::enums::Rules::Bb2025);
        let pb = steps.iter().find(|s| {
            s.step_id == StepId::PlaceBall && s.label.as_deref() == Some(labels::NEXT)
        });
        assert!(pb.is_some());
    }

    #[test]
    fn furious_outburst_starts_with_init_furious_outburst() {
        let steps = FuriousOutburst::build_sequence(ffb_model::enums::Rules::Bb2025);
        assert_eq!(steps[0].step_id, StepId::InitFuriousOutburst);
    }

    #[test]
    fn furious_outburst_has_stab() {
        let steps = FuriousOutburst::build_sequence(ffb_model::enums::Rules::Bb2025);
        assert!(steps.iter().any(|s| s.step_id == StepId::Stab));
    }
}
