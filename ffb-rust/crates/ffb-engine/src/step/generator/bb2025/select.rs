/// BB2025 select (activate player) step sequence — the action dispatch hub.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.Select`.
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};
use super::activation_sequence_builder::ActivationSequenceBuilder;

/// Parameters for the Select sequence — mirrors Java `Select.SequenceParams`.
#[derive(Debug, Clone)]
pub struct SelectParams {
    pub update_persistence: bool,
    /// True when the current player action is a blitz move (affects ResetFumblerooskie).
    pub is_blitz_move: bool,
    /// Java `blockTargets` — defender IDs threaded to END_SELECTING (here as strings, matching
    /// the bb2020 sibling convention, since `BlockTarget` isn't threaded through this step layer).
    pub block_targets: Vec<ffb_model::model::block_target::BlockTarget>,
    /// Edition this sequence is built for; only BB2020 differs (no STEADY_FOOTING in the activation).
    pub rules: ffb_model::enums::Rules,
}

impl Default for SelectParams {
    fn default() -> Self {
        Self {
            update_persistence: Default::default(),
            is_blitz_move: Default::default(),
            block_targets: Default::default(),
            rules: ffb_model::enums::Rules::Bb2025,
        }
    }
}

pub struct Select;

impl Select {
    pub fn new() -> Self { Self }

    /// Build the select step sequence (Java `pushSequence`).
    pub fn build_sequence(params: &SelectParams) -> Vec<SequenceStep> {
        // Java resolves `Select` through the game's per-ruleset SequenceGeneratorFactory, so a
        // BB2016 game always builds `generator/bb2016/Select` (INIT_SELECTING, BONE_HEAD,
        // REALLY_STUPID, TAKE_ROOT, WILD_ANIMAL, BLOOD_LUST, JUMP_UP, STAND_UP, END_SELECTING).
        // The shared push sites (EndFeeding, EndInducement, BlitzTurn, PassBlock) build this
        // generator for every edition; without the hand-off a failed Wild Animal still let
        // STAND_UP run and mark the turn started (bb2016 chaos_dwarf seed 14 i=82).
        if params.rules == ffb_model::enums::Rules::Bb2016 {
            return crate::step::generator::bb2016::select::Select::build_sequence(
                &crate::step::generator::bb2016::select::SelectParams {
                    update_persistence: params.update_persistence,
                });
        }
        let mut seq = Sequence::new();
        let fl = labels::END_SELECTING;

        // 1 INIT_SELECTING
        seq.add(StepId::InitSelecting, vec![
            StepParameter::GotoLabelOnEnd(fl.into()),
            StepParameter::UpdatePersistence(params.update_persistence),
        ]);

        // 2 [ACTIVATION(END_SELECTING)] — no SET_DEFENDER for select
        ActivationSequenceBuilder::new()
            .with_rules(params.rules)
            .with_failure_label(fl)
            .add_to(&mut seq);

        // 3 GOTO_LABEL → NEXT (alternate → END_SELECTING)
        seq.add(StepId::GotoLabel, vec![
            StepParameter::GotoLabel(labels::NEXT.into()),
            StepParameter::AlternateGotoLabel(fl.into()),
        ]);

        // 4 JUMP_UP [NEXT]
        seq.add_labelled(StepId::JumpUp, labels::NEXT, vec![
            StepParameter::GotoLabelOnFailure(fl.into()),
        ]);

        // 5 STAND_UP
        seq.add(StepId::StandUp, vec![
            StepParameter::GotoLabelOnFailure(fl.into()),
        ]);

        // 6 RESET_FUMBLEROOSKIE [END_SELECTING]
        seq.add_labelled(StepId::ResetFumblerooskie, fl, vec![
            StepParameter::InSelect(true),
            StepParameter::ResetForFailedBlock(params.is_blitz_move),
        ]);

        // 7 END_SELECTING (Java always passes params.getBlockTargets())
        seq.add(StepId::EndSelecting, vec![
            StepParameter::BlockTargets(params.block_targets.clone()),
        ]);

        seq.build_logged("push selectSequence onto stack")
    }
}

impl Default for Select {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_sequence_starts_with_init_selecting() {
        let steps = Select::build_sequence(&SelectParams::default());
        assert_eq!(steps[0].step_id, StepId::InitSelecting);
    }

    #[test]
    fn select_sequence_ends_with_end_selecting() {
        let steps = Select::build_sequence(&SelectParams::default());
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::EndSelecting);
    }

    #[test]
    fn select_sequence_has_reset_fumblerooskie_labelled_end_selecting() {
        let steps = Select::build_sequence(&SelectParams::default());
        let rfr = steps.iter().find(|s| s.step_id == StepId::ResetFumblerooskie).unwrap();
        assert_eq!(rfr.label.as_deref(), Some(labels::END_SELECTING));
    }

    #[test]
    fn update_persistence_param_passed_to_init_selecting() {
        let params = SelectParams { update_persistence: true, ..Default::default() };
        let steps = Select::build_sequence(&params);
        let has = steps[0].params.iter().any(|p| matches!(p, StepParameter::UpdatePersistence(true)));
        assert!(has);
    }

    #[test]
    fn is_blitz_move_sets_reset_for_failed_block() {
        let params = SelectParams { is_blitz_move: true, ..Default::default() };
        let steps = Select::build_sequence(&params);
        let rfr = steps.iter().find(|s| s.step_id == StepId::ResetFumblerooskie).unwrap();
        let has = rfr.params.iter().any(|p| matches!(p, StepParameter::ResetForFailedBlock(true)));
        assert!(has);
    }

    #[test]
    fn block_targets_wired_to_end_selecting_when_present() {
        let params = SelectParams { block_targets: vec!["p1".into()], ..Default::default() };
        let steps = Select::build_sequence(&params);
        let end = steps.iter().find(|s| s.step_id == StepId::EndSelecting).unwrap();
        assert!(end.params.iter().any(|p| matches!(p, StepParameter::BlockTargets(v) if v.iter().filter_map(|t| t.get_player_id().cloned()).collect::<Vec<_>>() == vec!["p1".to_string()])));
    }

    /// `generator/bb2025/Select.java` has no FOUL_APPEARANCE: a bb2020 blitz rolls it in
    /// SelectBlitzTarget, a bb2025 blitz in BlitzBlock.
    #[test]
    fn the_select_sequence_has_no_foul_appearance() {
        let steps = Select::build_sequence(&SelectParams::default());
        assert!(!steps.iter().any(|s| s.step_id == StepId::FoulAppearance));
    }

    /// Java builds `generator/bb2016/Select` for a BB2016 game: WILD_ANIMAL precedes STAND_UP
    /// and there is no activation block (no ANIMAL_SAVAGERY / UNCHANNELLED_FURY).
    #[test]
    fn bb2016_rules_build_the_bb2016_select_sequence() {
        let params = SelectParams { update_persistence: true, rules: ffb_model::enums::Rules::Bb2016, ..Default::default() };
        let steps = Select::build_sequence(&params);
        let ids: Vec<StepId> = steps.iter().map(|s| s.step_id).collect();
        assert_eq!(ids, vec![
            StepId::InitSelecting, StepId::BoneHead, StepId::ReallyStupid, StepId::TakeRoot,
            StepId::WildAnimal, StepId::BloodLust, StepId::JumpUp, StepId::StandUp, StepId::EndSelecting,
        ]);
        assert!(steps[0].params.iter().any(|p| matches!(p, StepParameter::UpdatePersistence(true))));
    }

    #[test]
    fn block_targets_are_always_passed_as_java() {
        // Java: sequence.add(StepId.END_SELECTING, from(BLOCK_TARGETS, params.getBlockTargets()))
        let steps = Select::build_sequence(&SelectParams::default());
        let end = steps.iter().find(|s| s.step_id == StepId::EndSelecting).unwrap();
        assert!(matches!(end.params.as_slice(), [StepParameter::BlockTargets(v)] if v.is_empty()));
    }
}
