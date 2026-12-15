/// BB2025 Throw a Rock kickoff result step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.ThrowARock`.
use ffb_model::enums::ApothecaryMode;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep};

#[derive(Debug, Clone, Default)]
pub struct ThrowARockParams {
    pub home_team: bool,
    /// The game's upstream server revision (`game.server_revision`): from
    /// `sw::THROW_A_ROCK_SINGLE_INJURY` on, Java's `ThrowARock.java` ends at PLACE_BALL.
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

pub struct ThrowARock;

impl ThrowARock {
    pub fn new() -> Self { Self }

    pub fn build_sequence(params: &ThrowARockParams) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        // 1 THROW_A_ROCK
        seq.add(StepId::ThrowARock, vec![
            StepParameter::HomeTeam(params.home_team),
        ]);
        // 2 STEADY_FOOTING (DEFENDER) -- gone from STEADY_FOOTING_OWN_ACTIVATION (d2e1502ec,
        // head ThrowARock.java:25-26): the rock bypasses Steady Footing.
        if !params.server_revision.is_on(ffb_model::model::server_revision::sw::STEADY_FOOTING_OWN_ACTIVATION) {
            seq.add(StepId::SteadyFooting, vec![
                StepParameter::ApothecaryMode(ApothecaryMode::Defender),
            ]);
        }
        // 3 HANDLE_DROP_PLAYER_CONTEXT
        seq.add(StepId::HandleDropPlayerContext, vec![]);
        // 4 PLACE_BALL
        seq.add(StepId::PlaceBall, vec![]);
        // §U1.5 THROW_A_ROCK_SINGLE_INJURY (upstream 73a2da642, ThrowARock.java :30-31): "apothecary
        // and catch scatter throw in are handled by the surrounding inducement sequence, adding
        // them here would apply the injury result twice".
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::THROW_A_ROCK_SINGLE_INJURY) {
            return seq.build_logged("push throw a rock onto stack");
        }
        // 5 APOTHECARY (DEFENDER)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
        ]);
        // 6 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        seq.build_logged("push throw a rock onto stack")
    }
}

impl Default for ThrowARock {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> ThrowARockParams {
        ThrowARockParams { server_revision: ffb_model::model::server_revision::ServerRevision::base(), ..Default::default() }
    }

    #[test]
    fn throw_a_rock_has_6_steps() {
        let steps = ThrowARock::build_sequence(&base());
        assert_eq!(steps.len(), 6);
    }

    /// 3.2.0 ThrowARock.java :25-31 ends APOTHECARY(DEFENDER), CATCH_SCATTER_THROW_IN; 73a2da642
    /// (1121 and the head) ends at PLACE_BALL.
    #[test]
    fn the_single_injury_switch_drops_apothecary_and_throw_in() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, last, len) in [("0909", StepId::CatchScatterThrowIn, 6), ("1121", StepId::PlaceBall, 4)] {
            let steps = ThrowARock::build_sequence(&ThrowARockParams { home_team: true, server_revision: ServerRevision::at(rev).unwrap() });
            assert_eq!((steps.len(), steps.last().unwrap().step_id), (len, last), "{rev}");
        }
    }

    #[test]
    fn throw_a_rock_starts_with_throw_a_rock() {
        let steps = ThrowARock::build_sequence(&ThrowARockParams::default());
        assert_eq!(steps[0].step_id, StepId::ThrowARock);
    }

    #[test]
    fn home_team_param_passed_to_first_step() {
        let steps = ThrowARock::build_sequence(&ThrowARockParams { home_team: true, ..Default::default() });
        assert!(steps[0].params.iter().any(|p| matches!(p, StepParameter::HomeTeam(true))));
    }

    #[test]
    fn away_team_param_passed_to_first_step() {
        let steps = ThrowARock::build_sequence(&ThrowARockParams { home_team: false, ..Default::default() });
        assert!(steps[0].params.iter().any(|p| matches!(p, StepParameter::HomeTeam(false))));
    }

    #[test]
    fn contains_catch_scatter_throw_in_as_last() {
        let steps = ThrowARock::build_sequence(&base());
        assert_eq!(steps.last().unwrap().step_id, StepId::CatchScatterThrowIn);
    }

    /// §U1.5 STEADY_FOOTING_OWN_ACTIVATION (d2e1502ec): head ThrowARock.java has no
    /// STEADY_FOOTING step; THROW_A_ROCK, HANDLE_DROP_PLAYER_CONTEXT, PLACE_BALL.
    #[test]
    fn the_rock_sequence_has_no_steady_footing_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let ids = |rev: &str| ThrowARock::build_sequence(&ThrowARockParams { home_team: true, server_revision: ServerRevision::at(rev).unwrap() })
            .iter().map(|s| s.step_id).collect::<Vec<_>>();
        assert_eq!(ids("1121"), vec![StepId::ThrowARock, StepId::SteadyFooting, StepId::HandleDropPlayerContext, StepId::PlaceBall]);
        assert_eq!(ids("d2e1502ec"), vec![StepId::ThrowARock, StepId::HandleDropPlayerContext, StepId::PlaceBall]);
    }
}
