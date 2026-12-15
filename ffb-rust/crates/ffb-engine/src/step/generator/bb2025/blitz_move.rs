/// BB2025 blitz-move step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.BlitzMove`.
/// Like Move but NO activation block and NO FoulAppearance/DumpOff/HypnoticGaze preamble;
/// EndMoving carries no bloodlust action.
use ffb_model::enums::ApothecaryMode;
use ffb_model::types::FieldCoordinate;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};

/// Parameters — mirrors Java `BlitzMove.SequenceParams`.
#[derive(Debug, Clone)]
pub struct BlitzMoveParams {
    pub move_stack: Vec<FieldCoordinate>,
    pub gaze_victim_id: Option<String>,
    pub move_start: Option<FieldCoordinate>,
    /// Ruleset this sequence is built for: Java `generator/bb2020/BlitzMove.java` has no
    /// STEADY_FOOTING step and fails GO_FOR_IT / JUMP / MOVE_DODGE to FALL_DOWN (see
    /// `bb2025::MoveParams::rules`, same split). Pass `game.rules` at every call site.
    pub rules: ffb_model::enums::Rules,
    /// The game's upstream server revision (`game.server_revision`, §U1.5).
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

impl Default for BlitzMoveParams {
    fn default() -> Self {
        Self {
            move_stack: Vec::new(),
            gaze_victim_id: None,
            move_start: None,
            rules: ffb_model::enums::Rules::Bb2025,
            server_revision: ffb_model::model::server_revision::ServerRevision::base(),
        }
    }
}

pub struct BlitzMove;

impl BlitzMove {
    pub fn new() -> Self { Self }

    /// Build the blitz-move step sequence (Java `pushSequence`).
    pub fn build_sequence(params: &BlitzMoveParams) -> Vec<SequenceStep> {
        // Java asks the game's SequenceGeneratorFactory: a BB2020 game builds `bb2020/BlitzMove`.
        if matches!(params.rules, ffb_model::enums::Rules::Bb2020) {
            return crate::step::generator::bb2020::blitz_move::BlitzMove::build_sequence(
                &crate::step::generator::bb2020::blitz_move::BlitzMoveParams {
                    move_stack: params.move_stack.clone(),
                    gaze_victim_id: params.gaze_victim_id.clone(),
                    move_start: params.move_start,
                });
        }
        let mut seq = Sequence::new();
        let fl = labels::END_MOVING;

        // 1 INIT_MOVING
        let mut init_params = vec![
            StepParameter::GotoLabelOnEnd(fl.into()),
            StepParameter::GazeVictimId(params.gaze_victim_id.clone()),
        ];
        if !params.move_stack.is_empty() {
            init_params.push(StepParameter::MoveStack(params.move_stack.clone()));
        }
        seq.add(StepId::InitMoving, init_params);

        // 2 MOVE_BALL_AND_CHAIN
        seq.add(StepId::MoveBallAndChain, vec![
            StepParameter::GotoLabelOnEnd(fl.into()),
            StepParameter::GotoLabelOnFallDown(labels::FALL_DOWN.into()),
        ]);
        // 3 MOVE
        seq.add(StepId::Move, vec![]);
        // Java's bb2020 generator has no STEADY_FOOTING step here: the fall steps go to FALL_DOWN
        // and the bb2020 step classes publish INJURY_TYPE for StepFallDown.
        let fall_label = labels::STEADY_FOOTING;
        // 4 GO_FOR_IT (plain)
        seq.add(StepId::GoForIt, vec![
            StepParameter::GotoLabelOnFailure(fall_label.into()),
        ]);
        // 5 GO_FOR_IT (ball-and-chain variant)
        seq.add(StepId::GoForIt, vec![
            StepParameter::GotoLabelOnFailure(fall_label.into()),
            StepParameter::BallAndChainGfi(true),
        ]);
        // 6 STEADY_FOOTING [STEADY_FOOTING]
        seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![
            StepParameter::GotoLabelOnFailure(labels::FALL_DOWN.into()),
        ]);
        // 7 TENTACLES
        seq.add(StepId::Tentacles, vec![
            StepParameter::GotoLabelOnSuccess(fl.into()),
        ]);
        // 8 JUMP (with MOVE_START if set)
        let mut jump_params = vec![
            StepParameter::GotoLabelOnFailure(fall_label.into()),
        ];
        if let Some(coord) = params.move_start {
            jump_params.push(StepParameter::MoveStart(coord));
        }
        seq.add(StepId::Jump, jump_params);
        // 9 STEADY_FOOTING [STEADY_FOOTING]
        seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![
            StepParameter::GotoLabelOnFailure(labels::FALL_DOWN.into()),
        ]);
        // 10 MOVE_DODGE
        seq.add(StepId::MoveDodge, vec![
            StepParameter::GotoLabelOnFailure(fall_label.into()),
        ]);
        // 11 DIVING_TACKLE
        seq.add(StepId::DivingTackle, vec![
            StepParameter::GotoLabelOnSuccess(labels::RETRY_DODGE.into()),
        ]);
        // 12 GOTO_LABEL → SHADOWING
        seq.jump(labels::SHADOWING);
        // 13 MOVE_DODGE [RETRY_DODGE]
        seq.add_labelled(StepId::MoveDodge, labels::RETRY_DODGE, vec![
            StepParameter::GotoLabelOnFailure(fall_label.into()),
        ]);
        // 14 STEADY_FOOTING [STEADY_FOOTING]
        seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![
            StepParameter::GotoLabelOnFailure(labels::FALL_DOWN.into()),
        ]);
        // 15 DROP_DIVING_TACKLER
        seq.add(StepId::DropDivingTackler, vec![]);
        // 16 SHADOWING [SHADOWING]
        seq.add_labelled(StepId::Shadowing, labels::SHADOWING, vec![]);
        // 17 PICK_UP
        seq.add(StepId::PickUp, vec![
            StepParameter::GotoLabelOnFailure(labels::SCATTER_BALL.into()),
        ]);
        // 18 GOTO_LABEL → SCATTER_BALL
        seq.jump(labels::SCATTER_BALL);
        // 19 DROP_DIVING_TACKLER [FALL_DOWN]
        seq.add_labelled(StepId::DropDivingTackler, labels::FALL_DOWN, vec![]);
        // 20 SHADOWING
        seq.add(StepId::Shadowing, vec![]);
        // 21 FALL_DOWN
        seq.add(StepId::FallDown, vec![]);
        // §U1.5 DWARFEN_GRIT, n119 (upstream b7a07e7f6, PR #273; 0909
        // generator/bb2025/BlitzMove.java:57): HANDLE_DROP_PLAYER_CONTEXT after FALL_DOWN.
        if params.rules == ffb_model::enums::Rules::Bb2025
            && params.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
        {
            seq.add(StepId::HandleDropPlayerContext, vec![]);
        }
        // 22 PLACE_BALL -- BB2025 ONLY. `generator/bb2020/BlitzMove.java:44-45` goes straight
        // from FALL_DOWN to APOTHECARY(DEFENDER), as `generator/bb2020/Move.java` does (the Move
        // generator here already leaves it out for BB2020).
        seq.add(StepId::PlaceBall, vec![]);
        // 23 APOTHECARY (DEFENDER)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
        ]);
        // 24 APOTHECARY (ATTACKER)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Attacker),
        ]);
        // 25 TRAP_DOOR [SCATTER_BALL]
        seq.add_labelled(StepId::TrapDoor, labels::SCATTER_BALL, vec![]);
        // 26 APOTHECARY (TRAP_DOOR)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::TrapDoor),
        ]);
        // 27 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 28 END_MOVING [END_MOVING]
        seq.add_labelled(StepId::EndMoving, fl, vec![]);

        seq.build()
    }
}

impl Default for BlitzMove {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blitz_move_starts_with_init_moving() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        assert_eq!(steps[0].step_id, StepId::InitMoving);
    }

    #[test]
    fn blitz_move_ends_with_end_moving_labelled() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::EndMoving);
        assert_eq!(last.label.as_deref(), Some(labels::END_MOVING));
    }

    #[test]
    fn blitz_move_has_no_activation_block() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        assert!(!steps.iter().any(|s| s.step_id == StepId::InitActivation));
        assert!(!steps.iter().any(|s| s.step_id == StepId::BoneHead));
    }

    /// §U1.5 DWARFEN_GRIT, n119 (upstream b7a07e7f6): 0909 generator/bb2025/BlitzMove.java:57 adds
    /// HANDLE_DROP_PLAYER_CONTEXT right after FALL_DOWN; 3.2.0 goes FALL_DOWN, PLACE_BALL.
    #[test]
    fn the_fall_down_context_is_handled_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let after_fall = |rev| {
            let steps = BlitzMove::build_sequence(&BlitzMoveParams { server_revision: rev, ..Default::default() });
            let i = steps.iter().position(|s| s.step_id == StepId::FallDown).unwrap();
            steps[i + 1].step_id
        };
        assert_eq!(after_fall(ServerRevision::base()), StepId::PlaceBall);
        assert_eq!(after_fall(ServerRevision::at("0909").unwrap()), StepId::HandleDropPlayerContext);
    }

    #[test]
    fn blitz_move_has_no_foul_appearance_or_dump_off() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        assert!(!steps.iter().any(|s| s.step_id == StepId::FoulAppearance));
        assert!(!steps.iter().any(|s| s.step_id == StepId::DumpOff));
        assert!(!steps.iter().any(|s| s.step_id == StepId::HypnoticGaze));
    }

    #[test]
    fn blitz_move_has_three_steady_footing_steps_labelled() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        let sf: Vec<_> = steps.iter()
            .filter(|s| s.step_id == StepId::SteadyFooting && s.label.as_deref() == Some(labels::STEADY_FOOTING))
            .collect();
        assert_eq!(sf.len(), 3);
    }

    #[test]
    fn blitz_move_retry_dodge_is_labelled() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        let rd = steps.iter().find(|s| s.label.as_deref() == Some(labels::RETRY_DODGE)).unwrap();
        assert_eq!(rd.step_id, StepId::MoveDodge);
    }

    #[test]
    fn blitz_move_drop_diving_tackler_is_labelled_fall_down() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        let fds: Vec<_> = steps.iter()
            .filter(|s| s.step_id == StepId::DropDivingTackler && s.label.as_deref() == Some(labels::FALL_DOWN))
            .collect();
        assert_eq!(fds.len(), 1);
    }

    #[test]
    fn blitz_move_trap_door_is_labelled_scatter_ball() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        let td = steps.iter().find(|s| s.step_id == StepId::TrapDoor).unwrap();
        assert_eq!(td.label.as_deref(), Some(labels::SCATTER_BALL));
    }

    #[test]
    fn blitz_move_has_28_steps() {
        let steps = BlitzMove::build_sequence(&BlitzMoveParams::default());
        assert_eq!(steps.len(), 28);
    }
}
