//! Upstream `com.fumbbl.ffb.server.util.OfferedSkillService` (added by `d47bab219`, master
//! 2026-10-22; `216388d75` the day after; unchanged to the head). Tells if a skill a client sends
//! was offered by the dialog the game waits for. Used from §U1.5 SWOOP_ANSWER (bb2025 StepSwoop).
//!
//! Ported: `isOffered` and `offeringPlayerId`. Not yet: `isOfferedModifierOption` (needs
//! DialogReRollModifierChoiceParameter, the optional-roll-modifier group) and `hasUnused` (only
//! d47bab219's step checks call it, which are not ported here). `isOffered`'s
//! DialogReRollModifierChoiceParameter branch waits for the same dialog.

use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;

/// Java `OfferedSkillService`.
#[derive(Debug, Default, Clone, Copy)]
pub struct OfferedSkillService;

impl OfferedSkillService {
    pub fn new() -> Self { Self }

    /// Java `isOffered(game, skill)` (:29-50): the shown dialog offers the skill as the skill in
    /// question, as a re-roll skill or as a skill modifying the roll.
    pub fn is_offered(&self, game: &Game, skill: Option<SkillId>) -> bool {
        let Some(skill) = skill else { return false };
        match &game.dialog_parameter {
            Some(DialogParameter::SkillUse(p)) => p.skill == Some(skill) || p.modifying_skill == Some(skill),
            Some(DialogParameter::ReRoll(p)) => p.re_roll_skill == Some(skill) || p.modifying_skill == Some(skill),
            Some(DialogParameter::ReRollProperties(p)) => p.re_roll_skill == Some(skill) || p.modifying_skill == Some(skill),
            _ => false,
        }
    }

    /// Java `offeringPlayerId(game, skill)` (:56-71): the dialog's player when it offers the skill.
    pub fn offering_player_id(&self, game: &Game, skill: Option<SkillId>) -> Option<String> {
        if !self.is_offered(game, skill) {
            return None;
        }
        match &game.dialog_parameter {
            Some(DialogParameter::SkillUse(p)) => p.player_id.clone(),
            Some(DialogParameter::ReRoll(p)) => p.player_id.clone(),
            Some(DialogParameter::ReRollProperties(p)) => p.player_id.clone(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter;
    use ffb_model::enums::Rules;
    use crate::step::framework::test_team;

    /// OfferedSkillService.java:29-50: only the shown dialog's skill counts; no dialog, nothing.
    #[test]
    fn only_the_dialog_skill_is_offered() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let s = OfferedSkillService::new();
        assert!(!s.is_offered(&game, Some(SkillId::Swoop)));
        game.dialog_parameter = Some(DialogParameter::SkillUse(DialogSkillUseParameter {
            player_id: Some("p".into()), skill: Some(SkillId::Swoop), ..Default::default()
        }));
        assert!(s.is_offered(&game, Some(SkillId::Swoop)));
        assert!(!s.is_offered(&game, Some(SkillId::Dodge)));
        assert!(!s.is_offered(&game, None));
        assert_eq!(s.offering_player_id(&game, Some(SkillId::Swoop)).as_deref(), Some("p"));
        assert_eq!(s.offering_player_id(&game, Some(SkillId::Dodge)), None);
    }
}
