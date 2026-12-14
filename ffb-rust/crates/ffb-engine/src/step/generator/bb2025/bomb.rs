/// BB2025 bomb step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.Bomb`.
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};

#[derive(Debug, Clone, Default)]
pub struct BombParams {
    pub catcher_id: Option<String>,
    pub pass_fumble: bool,
    pub dont_drop_fumble: bool,
    /// The game's upstream server revision (`game.server_revision`): from
    /// `sw::BOMB_RECHECK_EXPLODE_SKILL` on, Java's `Bomb.java` has RECHECK_EXPLODE_SKILL.
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

pub struct Bomb;

impl Bomb {
    pub fn new() -> Self { Self }

    pub fn build_sequence(params: &BombParams) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        // 1 INIT_BOMB
        let mut init_params = vec![
            StepParameter::GotoLabelOnEnd(labels::END_BOMB.into()),
            StepParameter::PassFumble(params.pass_fumble),
            StepParameter::DontDropFumble(params.dont_drop_fumble),
        ];
        if let Some(ref id) = params.catcher_id {
            init_params.push(StepParameter::CatcherId(Some(id.clone())));
        }
        seq.add(StepId::InitBomb, init_params);
        // 2 CATCH_SCATTER_THROW_IN (handles the bomb bounce)
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // §U1.5 BOMB_RECHECK_EXPLODE_SKILL (upstream b7649000c, `bb2025/Bomb.java:33` at 0909):
        // `sequence.add(StepId.RECHECK_EXPLODE_SKILL)` after the bounce. 3.2.0 (`bb2025/Bomb.java:
        // 32-35`) has no step between the bounce and RESOLVE_BOMB.
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_RECHECK_EXPLODE_SKILL) {
            seq.add(StepId::RecheckExplodeSkill, vec![]);
        }
        // 3 RESOLVE_BOMB
        seq.add(StepId::ResolveBomb, vec![]);
        // 4 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 5 END_BOMB [END_BOMB]
        seq.add_labelled(StepId::EndBomb, labels::END_BOMB, vec![]);
        seq.build_logged("push bombSequence onto stack")
    }
}

impl Default for Bomb {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ffb_model::model::server_revision::ServerRevision;

    #[test]
    fn bomb_has_the_five_java_steps() {
        // 3.2.0 `bb2025/Bomb.java:28-35`
        let steps = Bomb::build_sequence(&BombParams { server_revision: ServerRevision::base(), ..Default::default() });
        let ids: Vec<StepId> = steps.iter().map(|s| s.step_id).collect();
        assert_eq!(ids, vec![StepId::InitBomb, StepId::CatchScatterThrowIn, StepId::ResolveBomb,
                             StepId::CatchScatterThrowIn, StepId::EndBomb]);
    }

    /// §U1.5 BOMB_RECHECK_EXPLODE_SKILL: upstream b7649000c `bb2025/Bomb.java:32-33` (0909):
    /// CATCH_SCATTER_THROW_IN (the bounce), RECHECK_EXPLODE_SKILL, RESOLVE_BOMB.
    #[test]
    fn from_the_recheck_switch_bomb_rechecks_kaboom_after_the_bounce() {
        let steps = Bomb::build_sequence(&BombParams {
            server_revision: ServerRevision::at("0909").unwrap(), ..Default::default() });
        let ids: Vec<StepId> = steps.iter().map(|s| s.step_id).collect();
        assert_eq!(ids, vec![StepId::InitBomb, StepId::CatchScatterThrowIn, StepId::RecheckExplodeSkill,
                             StepId::ResolveBomb, StepId::CatchScatterThrowIn, StepId::EndBomb]);
    }

    #[test]
    fn bomb_ends_with_end_bomb_labelled() {
        let steps = Bomb::build_sequence(&BombParams::default());
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::EndBomb);
        assert_eq!(last.label.as_deref(), Some(labels::END_BOMB));
    }

    #[test]
    fn bomb_starts_with_init_bomb() {
        let steps = Bomb::build_sequence(&BombParams::default());
        assert_eq!(steps[0].step_id, StepId::InitBomb);
    }

    #[test]
    fn catcher_id_included_when_some() {
        let params = BombParams { catcher_id: Some("catcher1".into()), ..Default::default() };
        let steps = Bomb::build_sequence(&params);
        let has = steps[0].params.iter().any(|p| matches!(p, StepParameter::CatcherId(Some(id)) if id == "catcher1"));
        assert!(has);
    }

    #[test]
    fn pass_fumble_param_passed() {
        let params = BombParams { pass_fumble: true, ..Default::default() };
        let steps = Bomb::build_sequence(&params);
        let has = steps[0].params.iter().any(|p| matches!(p, StepParameter::PassFumble(true)));
        assert!(has);
    }
}
