//! Upstream `com.fumbbl.ffb.server.util.bb2025.TricksterService` (added by `3251a6f1f`, n410,
//! master 2026-12-12, unchanged to the head; §U1.5 TRICKSTER_GAZE). Lets a player targeted by a
//! star player special rule (Black Ink, "Excuse Me, Are You a Zoat?") use Trickster before the
//! rule is resolved. The callers (bb2025 StepBlackInk, StepAutoGazeZoat) ask it only from the
//! switch on.

use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use crate::step::bb2025::block::trickster_trigger::TricksterTrigger;
use crate::step::framework::{SequenceStep, StepId, StepOutcome, StepParameter};
use crate::step::generator::sequence::Sequence;
use crate::util::util_server_dialog::UtilServerDialog;

/// Java `TricksterService`.
#[derive(Debug, Default, Clone, Copy)]
pub struct TricksterService;

impl TricksterService {
    pub fn new() -> Self { Self }

    /// Java `pushTricksterForStarPlayerRule(gameState, target)` (TricksterService.java:26-37): if
    /// the target has Trickster (canMoveBeforeBeingBlocked), hides the dialog, pushes the current
    /// step back on the stack and a TRICKSTER step (TRICKSTER_TRIGGER STAR_PLAYER_RULE,
    /// TARGET_PLAYER_ID target) on top of it, so the calling step starts again once Trickster has
    /// been resolved. Rust: the returned outcome is the caller's NEXT_STEP with `push_self` (Java
    /// `pushCurrentStepOnStack`) and the sequence; `None` is Java's `false`.
    pub fn push_trickster_for_star_player_rule(&self, game: &mut Game, target_id: Option<&str>) -> Option<StepOutcome> {
        // Java :27-29: target == null || !target.hasSkillProperty(canMoveBeforeBeingBlocked).
        let target_id = target_id?;
        let has_trickster = game.player(target_id)
            .is_some_and(|p| p.has_skill_property(NamedProperties::CAN_MOVE_BEFORE_BEING_BLOCKED));
        if !has_trickster {
            return None;
        }
        // Java :30 UtilServerDialog.hideDialog(gameState).
        UtilServerDialog::hide_dialog(game);
        // Java :31-35: pushCurrentStepOnStack(); a sequence with TRICKSTER on top of it.
        Some(StepOutcome::next().push_self().push_seq(Self::trickster_sequence(target_id)))
    }

    /// Java :32-34: `sequence.add(TRICKSTER, from(TRICKSTER_TRIGGER, STAR_PLAYER_RULE),
    /// from(TARGET_PLAYER_ID, target.getId()))`.
    fn trickster_sequence(target_id: &str) -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        seq.add(StepId::Trickster, vec![
            StepParameter::TricksterTrigger(TricksterTrigger::STAR_PLAYER_RULE),
            StepParameter::TargetPlayerId(Some(target_id.to_string())),
        ]);
        seq.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, SkillId};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn game_with(target_skill: Option<SkillId>) -> Game {
        let home = test_team("home", 0);
        let mut away = test_team("away", 0);
        let mut target = Player::default();
        target.id = "target".into();
        if let Some(s) = target_skill {
            target.starting_skills.push(SkillWithValue::new(s));
        }
        away.players.push(target);
        Game::new(home, away, Rules::Bb2025)
    }

    /// TricksterService.java:27-29: no target, or a target without canMoveBeforeBeingBlocked,
    /// pushes nothing (false) and leaves the dialog (upstream `TricksterServiceTest`
    /// doesNothingForTargetWithoutTrickster / doesNothingWithoutTarget).
    #[test]
    fn no_trickster_target_pushes_nothing() {
        let mut game = game_with(None);
        game.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::PickUpChoice(Default::default()));
        assert!(TricksterService::new().push_trickster_for_star_player_rule(&mut game, Some("target")).is_none());
        assert!(TricksterService::new().push_trickster_for_star_player_rule(&mut game, None).is_none());
        assert!(game.dialog_parameter.is_some());
    }

    /// TricksterService.java:30-36: a Trickster target hides the dialog, pushes the current step
    /// back and TRICKSTER(STAR_PLAYER_RULE, TARGET_PLAYER_ID target) on top; NEXT_STEP.
    #[test]
    fn trickster_target_pushes_the_step_over_the_caller() {
        let mut game = game_with(Some(SkillId::Trickster));
        game.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::PickUpChoice(Default::default()));
        let out = TricksterService::new().push_trickster_for_star_player_rule(&mut game, Some("target")).unwrap();
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.push_self, "Java pushCurrentStepOnStack()");
        assert!(game.dialog_parameter.is_none(), "hideDialog");
        assert_eq!(out.pushes.len(), 1);
        let step = &out.pushes[0][0];
        assert_eq!(out.pushes[0].len(), 1);
        assert_eq!(step.step_id, StepId::Trickster);
        assert!(step.params.iter().any(|p| matches!(p, StepParameter::TricksterTrigger(TricksterTrigger::STAR_PLAYER_RULE))));
        assert!(step.params.iter().any(|p| matches!(p, StepParameter::TargetPlayerId(Some(t)) if t == "target")));
    }
}
