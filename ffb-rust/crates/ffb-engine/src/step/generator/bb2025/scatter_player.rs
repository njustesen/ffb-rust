/// BB2025 scatter-player step sequence (for Throw Team-Mate landing).
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.ScatterPlayer`.
use ffb_model::enums::ApothecaryMode;
use ffb_model::types::FieldCoordinate;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};

#[derive(Debug, Clone)]
pub struct ScatterPlayerParams {
    pub thrown_player_id: Option<String>,
    pub thrown_player_state: Option<ffb_model::enums::PlayerState>,
    pub thrown_player_has_ball: bool,
    pub thrown_player_coordinate: Option<FieldCoordinate>,
    pub throw_scatter: bool,
    /// Whether to include the SWOOP step (Swoop skill).
    pub has_swoop: bool,
    /// BB2020 only: `PASS_DEVIATES`. `bb2020/StepDispatchScatterPlayer` sets this for a
    /// WILDLY_INACCURATE throw — a result BB2025 does not have at all (its evaluatePass returns
    /// FUMBLE there), so BB2025 always leaves this false and its behaviour is unchanged.
    pub deviates: bool,
    /// Whether the player was KICKED rather than thrown.
    ///
    /// NOT passed on to `INIT_SCATTER_PLAYER`: neither Java `ScatterPlayer` generator
    /// (bb2020 nor bb2025) lists `IS_KICKED_PLAYER` among that step's parameters. The step
    /// only ever learns it from a PUBLISHED parameter, which is exactly where the two editions
    /// differ (see `StepDispatchScatterPlayer`). Kept on the params struct because the
    /// dispatch/end steps thread it through their own publishes.
    pub is_kicked: bool,
    /// The game's upstream server revision (`game.server_revision`, §U1.5); base by default.
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

impl Default for ScatterPlayerParams {
    fn default() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_has_ball: false,
            thrown_player_coordinate: None,
            throw_scatter: false,
            has_swoop: false,
            deviates: false,
            is_kicked: false,
            server_revision: ffb_model::model::server_revision::ServerRevision::base(),
        }
    }
}

pub struct ScatterPlayer;

impl ScatterPlayer {
    pub fn new() -> Self { Self }

    pub fn build_sequence(params: &ScatterPlayerParams) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();

        // Optional leading SWOOP step
        if params.has_swoop {
            let mut swoop_params = vec![
                StepParameter::ThrownPlayerHasBall(params.thrown_player_has_ball),
                StepParameter::ThrowScatter(params.throw_scatter),
                StepParameter::GotoLabelOnFallDown(labels::APOTHECARY_HIT_PLAYER.into()),
            ];
            if let Some(ref id) = params.thrown_player_id {
                swoop_params.push(StepParameter::ThrownPlayerId(Some(id.clone())));
            }
            if let Some(state) = params.thrown_player_state {
                swoop_params.push(StepParameter::ThrownPlayerState(state));
            }
            if let Some(coord) = params.thrown_player_coordinate {
                swoop_params.push(StepParameter::ThrownPlayerCoordinate(Some(coord)));
            }
            seq.add(StepId::Swoop, swoop_params);
        }

        // INIT_SCATTER_PLAYER
        let mut init_params = vec![
            StepParameter::ThrownPlayerHasBall(params.thrown_player_has_ball),
            StepParameter::ThrowScatter(params.throw_scatter),
            // `bb2025/ScatterPlayer.java:33-37` does not pass PASS_DEVIATES (the bb2020 class does).
        ];
        if let Some(ref id) = params.thrown_player_id {
            init_params.push(StepParameter::ThrownPlayerId(Some(id.clone())));
        }
        if let Some(state) = params.thrown_player_state {
            init_params.push(StepParameter::ThrownPlayerState(state));
        }
        if let Some(coord) = params.thrown_player_coordinate {
            init_params.push(StepParameter::ThrownPlayerCoordinate(Some(coord)));
        }
        seq.add(StepId::InitScatterPlayer, init_params);

        // TRAP_DOOR [SCATTER_BALL]
        seq.add_labelled(StepId::TrapDoor, labels::SCATTER_BALL, vec![]);
        // APOTHECARY (TRAP_DOOR)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::TrapDoor),
        ]);
        // STEADY_FOOTING (HIT_PLAYER, goto END on success)
        seq.add(StepId::SteadyFooting, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer),
            StepParameter::GotoLabelOnSuccess(labels::END.into()),
        ]);
        // §U1.5 DWARFEN_GRIT, n125 (upstream 9dbe2674a, PR #273; 0909
        // generator/bb2025/ScatterPlayer.java:44): HANDLE_DROP_PLAYER_CONTEXT for the landed-upon
        // player's DropPlayerContext (StepInitScatterPlayer).
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT) {
            seq.add(StepId::HandleDropPlayerContext, vec![]);
        }
        // PLACE_BALL
        seq.add(StepId::PlaceBall, vec![]);
        // APOTHECARY [APOTHECARY_HIT_PLAYER] (HIT_PLAYER)
        seq.add_labelled(StepId::Apothecary, labels::APOTHECARY_HIT_PLAYER, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer),
        ]);
        // CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // END_SCATTER_PLAYER [END]
        seq.add_labelled(StepId::EndScatterPlayer, labels::END, vec![]);
        seq.build_logged("push scatterPlayerSequence onto stack")
    }
}

impl Default for ScatterPlayer {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §U1.5 DWARFEN_GRIT, n125 (upstream 9dbe2674a): 0909 generator/bb2025/ScatterPlayer.java:44
    /// adds HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING(HIT_PLAYER); 3.2.0 has none.
    #[test]
    fn the_hit_player_context_is_handled_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let next = |rev| {
            let steps = ScatterPlayer::build_sequence(&ScatterPlayerParams { server_revision: rev, ..Default::default() });
            let i = steps.iter().position(|s| s.step_id == StepId::SteadyFooting).unwrap();
            steps[i + 1].step_id
        };
        assert_eq!(next(ServerRevision::base()), StepId::PlaceBall);
        assert_eq!(next(ServerRevision::at("0909").unwrap()), StepId::HandleDropPlayerContext);
    }

    #[test]
    fn scatter_player_without_swoop_has_8_steps() {
        let steps = ScatterPlayer::build_sequence(&ScatterPlayerParams::default());
        assert_eq!(steps.len(), 8);
    }

    #[test]
    fn scatter_player_with_swoop_has_9_steps() {
        let steps = ScatterPlayer::build_sequence(&ScatterPlayerParams { has_swoop: true, ..Default::default() });
        assert_eq!(steps.len(), 9);
    }

    #[test]
    fn scatter_player_ends_with_end_scatter_player_labelled_end() {
        let steps = ScatterPlayer::build_sequence(&ScatterPlayerParams::default());
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::EndScatterPlayer);
        assert_eq!(last.label.as_deref(), Some(labels::END));
    }

    #[test]
    fn scatter_player_apothecary_hit_player_is_labelled() {
        let steps = ScatterPlayer::build_sequence(&ScatterPlayerParams::default());
        let apo = steps.iter().find(|s| s.label.as_deref() == Some(labels::APOTHECARY_HIT_PLAYER)).unwrap();
        assert_eq!(apo.step_id, StepId::Apothecary);
    }
    #[test]
    fn build_sequence_returns_vec() {
        let seq = ScatterPlayer::build_sequence(&Default::default());
        assert!(!seq.is_empty(), "sequence should not be empty");
    }

}
