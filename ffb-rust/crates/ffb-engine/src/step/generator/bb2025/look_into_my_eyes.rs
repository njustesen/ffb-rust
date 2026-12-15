/// BB2025 Look Into My Eyes step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.LookIntoMyEyes`.
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};
use super::activation_sequence_builder::ActivationSequenceBuilder;

#[derive(Debug, Clone)]
pub struct LookIntoMyEyesParams {
    pub push_select: bool,
    pub goto_on_end: String,
    /// Edition this sequence is built for; only BB2020 differs (no STEADY_FOOTING in the activation).
    pub rules: ffb_model::enums::Rules,
    /// The game's upstream server revision (`game.server_revision`, §U1.5).
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

impl Default for LookIntoMyEyesParams {
    fn default() -> Self {
        Self {
            push_select: Default::default(),
            goto_on_end: Default::default(),
            rules: ffb_model::enums::Rules::Bb2025,
            server_revision: ffb_model::model::server_revision::ServerRevision::base(),
        }
    }
}

pub struct LookIntoMyEyes;

impl LookIntoMyEyes {
    pub fn new() -> Self { Self }

    pub fn build_sequence(params: &LookIntoMyEyesParams) -> Vec<SequenceStep> {
        // Java asks the game's SequenceGeneratorFactory: a BB2020 game builds `bb2020/LookIntoMyEyes`
        // (its BLOOD_LUST has no failure label).
        if matches!(params.rules, ffb_model::enums::Rules::Bb2020) {
            return crate::step::generator::bb2020::look_into_my_eyes::LookIntoMyEyes::build_sequence(
                &crate::step::generator::bb2020::look_into_my_eyes::LookIntoMyEyesParams {
                    push_select: params.push_select,
                    goto_on_end: params.goto_on_end.clone(),
                });
        }
        let mut seq = Sequence::new();

        // 1-13 [ACTIVATION(END)]
        ActivationSequenceBuilder::new()
            .with_rules(params.rules)
            .with_failure_label(labels::END)
            .add_to(&mut seq);

        // 14 INIT_LOOK_INTO_MY_EYES
        seq.add(StepId::InitLookIntoMyEyes, vec![]);
        // 15 FOUL_APPEARANCE (goto END on failure)
        seq.add(StepId::FoulAppearance, vec![
            StepParameter::GotoLabelOnFailure(labels::END.into()),
        ]);
        // §U1.5 TRICKSTER_GAZE, n410 (upstream 3251a6f1f; head generator/bb2025/LookIntoMyEyes.java:28):
        // TRICKSTER(TRICKSTER_TRIGGER STAR_PLAYER_RULE) before the steal roll; the target is the
        // game's defender.
        if params.rules == ffb_model::enums::Rules::Bb2025
            && params.server_revision.is_on(ffb_model::model::server_revision::sw::TRICKSTER_GAZE)
        {
            seq.add(StepId::Trickster, vec![
                StepParameter::TricksterTrigger(
                    crate::step::bb2025::block::trickster_trigger::TricksterTrigger::STAR_PLAYER_RULE),
            ]);
        }
        // 16 LOOK_INTO_MY_EYES [END]
        seq.add_labelled(StepId::LookIntoMyEyes, labels::END, vec![
            StepParameter::PushSelect(params.push_select),
            StepParameter::GotoLabelOnEnd(params.goto_on_end.clone()),
        ]);
        seq.build_logged("push lookIntoMyEyesSequence onto stack")
    }
}

impl Default for LookIntoMyEyes {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_into_my_eyes_has_16_steps_with_activation() {
        // Java pushSequence: ActivationSequenceBuilder.create()...addTo(sequence) (13) +
        // INIT_LOOK_INTO_MY_EYES + FOUL_APPEARANCE + LOOK_INTO_MY_EYES (3) = 16.
        let steps = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams::default());
        assert_eq!(steps.len(), 16);
        assert_eq!(steps[0].step_id, StepId::InitActivation);
    }

    /// §U1.5 TRICKSTER_GAZE, n410: head generator/bb2025/LookIntoMyEyes.java:27-28 adds
    /// TRICKSTER(TRICKSTER_TRIGGER STAR_PLAYER_RULE) between FOUL_APPEARANCE and
    /// LOOK_INTO_MY_EYES; 3.2.0 LookIntoMyEyes.java:25-26 has none.
    #[test]
    fn trickster_precedes_the_steal_roll_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use crate::step::bb2025::block::trickster_trigger::TricksterTrigger;
        let base = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams::default());
        assert!(!base.iter().any(|s| s.step_id == StepId::Trickster));
        let head = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams {
            server_revision: ServerRevision::at("u14head").unwrap(), ..Default::default() });
        assert_eq!(head.len(), 17);
        assert_eq!(head[14].step_id, StepId::FoulAppearance);
        assert_eq!(head[15].step_id, StepId::Trickster);
        assert!(matches!(head[15].params.as_slice(), [StepParameter::TricksterTrigger(TricksterTrigger::STAR_PLAYER_RULE)]));
        assert_eq!(head[16].step_id, StepId::LookIntoMyEyes);
    }

    #[test]
    fn look_into_my_eyes_step_is_labelled_end() {
        let steps = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams::default());
        let s = steps.iter().find(|s| s.step_id == StepId::LookIntoMyEyes).unwrap();
        assert_eq!(s.label.as_deref(), Some(labels::END));
    }

    #[test]
    fn push_select_param_wired() {
        let steps = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams { push_select: true, goto_on_end: String::new(), ..Default::default() });
        let s = steps.iter().find(|s| s.step_id == StepId::LookIntoMyEyes).unwrap();
        assert!(s.params.iter().any(|p| matches!(p, StepParameter::PushSelect(true))));
    }

    #[test]
    fn goto_on_end_wired() {
        let steps = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams { push_select: false, goto_on_end: "MY_LABEL".into(), ..Default::default() });
        let s = steps.iter().find(|s| s.step_id == StepId::LookIntoMyEyes).unwrap();
        assert!(s.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnEnd(l) if l == "MY_LABEL")));
    }

    #[test]
    fn init_look_into_my_eyes_follows_activation_sub_sequence() {
        let steps = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams::default());
        assert_eq!(steps[13].step_id, StepId::InitLookIntoMyEyes);
    }
}
