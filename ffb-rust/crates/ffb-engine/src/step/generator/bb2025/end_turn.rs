/// BB2025 end-turn step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.EndTurn`.
use ffb_model::enums::ApothecaryMode;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep};

/// Parameters for the EndTurn sequence — mirrors Java `EndTurn.SequenceParams`.
#[derive(Debug, Clone)]
pub struct EndTurnParams {
    pub check_forgo: bool,
    /// The game's upstream server revision (§U1.5); base by default.
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

impl Default for EndTurnParams {
    fn default() -> Self {
        Self { check_forgo: false, server_revision: ffb_model::model::server_revision::ServerRevision::base() }
    }
}

pub struct EndTurn;

impl EndTurn {
    pub fn new() -> Self { Self }

    /// Build the end-turn step sequence (Java `pushSequence`).
    pub fn build_sequence(params: &EndTurnParams) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();

        // 1 FORGONE_STALLING
        seq.add(StepId::ForgoneStalling, vec![
            StepParameter::CheckForgo(params.check_forgo),
        ]);
        // 2 STEADY_FOOTING (HIT_PLAYER) -- gone from STEADY_FOOTING_OWN_ACTIVATION (head
        // generator/bb2025/EndTurn.java:24-25: FORGONE_STALLING, HANDLE_DROP_PLAYER_CONTEXT): the
        // stalling rock bypasses Steady Footing (head StallingExtension.java:140-141).
        if !params.server_revision.is_on(ffb_model::model::server_revision::sw::STEADY_FOOTING_OWN_ACTIVATION) {
            seq.add(StepId::SteadyFooting, vec![
                StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer),
            ]);
        }
        // §U1.5 DWARFEN_GRIT, n126 (upstream 79a862196, PR #273; 0909 generator/bb2025/EndTurn.java:26):
        // HANDLE_DROP_PLAYER_CONTEXT for the stalling rock's DropPlayerContext.
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT) {
            seq.add(StepId::HandleDropPlayerContext, vec![]);
        }
        // 3 PLACE_BALL
        seq.add(StepId::PlaceBall, vec![]);
        // 4 APOTHECARY (HIT_PLAYER)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer),
        ]);
        // 5 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 6 END_TURN
        seq.add(StepId::EndTurn, vec![]);

        seq.build_logged("push endTurnSequence onto stack")
    }
}

impl Default for EndTurn {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_turn_sequence_has_six_steps() {
        let steps = EndTurn::build_sequence(&EndTurnParams::default());
        assert_eq!(steps.len(), 6);
    }

    #[test]
    fn end_turn_sequence_starts_with_forgone_stalling() {
        let steps = EndTurn::build_sequence(&EndTurnParams::default());
        assert_eq!(steps[0].step_id, StepId::ForgoneStalling);
    }

    #[test]
    fn end_turn_sequence_ends_with_end_turn() {
        let steps = EndTurn::build_sequence(&EndTurnParams::default());
        assert_eq!(steps.last().unwrap().step_id, StepId::EndTurn);
    }

    #[test]
    fn end_turn_check_forgo_param_is_forwarded() {
        let steps = EndTurn::build_sequence(&EndTurnParams { check_forgo: true, ..Default::default() });
        let forgone = &steps[0];
        assert!(forgone.params.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }
    #[test]
    fn build_sequence_returns_vec() {
        let seq = EndTurn::build_sequence(&Default::default());
        assert!(!seq.is_empty(), "sequence should not be empty");
    }

    /// §U1.5 DWARFEN_GRIT, n126: 0909 generator/bb2025/EndTurn.java:26 adds
    /// HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING; 3.2.0 EndTurn.java has none.
    #[test]
    fn the_stalling_rock_context_is_handled_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let ids = |rev| EndTurn::build_sequence(&EndTurnParams { server_revision: rev, ..Default::default() })
            .iter().map(|s| s.step_id).collect::<Vec<_>>();
        assert!(!ids(ServerRevision::base()).contains(&StepId::HandleDropPlayerContext));
        let on = ids(ServerRevision::at("0909").unwrap());
        assert_eq!(on[2], StepId::HandleDropPlayerContext);
        assert_eq!(on[1], StepId::SteadyFooting);
    }

    /// §U1.5 STEADY_FOOTING_OWN_ACTIVATION: head generator/bb2025/EndTurn.java:24-29 is
    /// FORGONE_STALLING, HANDLE_DROP_PLAYER_CONTEXT, PLACE_BALL, APOTHECARY(HIT_PLAYER),
    /// CATCH_SCATTER_THROW_IN, END_TURN -- no STEADY_FOOTING: the stalling rock publishes
    /// DROP_PLAYER_CONTEXT itself (head StallingExtension.java:140-141). Up to 1121 the
    /// STEADY_FOOTING(HIT_PLAYER) step stands after FORGONE_STALLING.
    #[test]
    fn the_end_turn_sequence_has_no_steady_footing_from_own_activation_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let ids = |rev: &str| EndTurn::build_sequence(&EndTurnParams {
            server_revision: ServerRevision::at(rev).unwrap(), ..Default::default() })
            .iter().map(|s| s.step_id).collect::<Vec<_>>();
        assert_eq!(ids("1121"), vec![StepId::ForgoneStalling, StepId::SteadyFooting,
            StepId::HandleDropPlayerContext, StepId::PlaceBall, StepId::Apothecary,
            StepId::CatchScatterThrowIn, StepId::EndTurn]);
        for rev in ["d2e1502ec", "u14head"] {
            assert_eq!(ids(rev), vec![StepId::ForgoneStalling,
                StepId::HandleDropPlayerContext, StepId::PlaceBall, StepId::Apothecary,
                StepId::CatchScatterThrowIn, StepId::EndTurn], "{rev}");
        }
    }

}
