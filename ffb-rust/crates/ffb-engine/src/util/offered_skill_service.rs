//! Upstream `com.fumbbl.ffb.server.util.OfferedSkillService` (added by `d47bab219`, master
//! 2026-10-22; `216388d75` the day after; unchanged to the head). Tells if a skill a client sends
//! was offered by the dialog the game waits for. Used from §U1.5 SWOOP_ANSWER (bb2025 StepSwoop).
//!
//! Ported: `isOffered`, `offeringPlayerId`, and (§U1.5 OPTIONAL_DODGE_MODIFIERS, bb2025
//! StepMoveDodge) `isOfferedModifierOption` and `hasUnused`.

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
            Some(DialogParameter::ReRollModifierChoice(p)) => p.re_roll_skill == Some(skill),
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
            Some(DialogParameter::ReRollModifierChoice(p)) => p.player_id.clone(),
            _ => None,
        }
    }

    /// Java `isOfferedModifierOption(game, playerId, reRolledAction, roll, skills)` (1121 :77-91):
    /// the shown reRollModifierChoice dialog offers this skill set (duplicates count once) for
    /// the player, action (Java name, e.g. "Dodge") and roll.
    pub fn is_offered_modifier_option(
        &self,
        game: &Game,
        player_id: Option<&str>,
        re_rolled_action: &str,
        roll: i32,
        skills: &[SkillId],
    ) -> bool {
        let Some(DialogParameter::ReRollModifierChoice(dialog)) = &game.dialog_parameter else { return false };
        let Some(player_id) = player_id else { return false };
        if skills.is_empty() {
            return false;
        }
        let set: std::collections::HashSet<SkillId> = skills.iter().copied().collect();
        if dialog.re_rolled_action.as_deref() != Some(re_rolled_action) || dialog.roll != roll
            || dialog.player_id.as_deref() != Some(player_id) {
            return false;
        }
        dialog.modifier_options.iter()
            .any(|o| o.get_skills().iter().copied().collect::<std::collections::HashSet<SkillId>>() == set)
    }

    /// Java `hasUnused(game, player, skill)` (1121 :97-104): the player has the skill unused; for
    /// the acting player `ActingPlayer.isSkillUsed` (activation set or `Player.isUsed`).
    pub fn has_unused(&self, game: &Game, player_id: Option<&str>, skill: Option<SkillId>) -> bool {
        let (Some(player_id), Some(skill)) = (player_id, skill) else { return false };
        let Some(player) = game.player(player_id) else { return false };
        if !player.has_skill(skill) {
            return false;
        }
        if game.acting_player.player_id.as_deref() == Some(player_id) {
            !game.acting_player.used_skills.contains(&skill) && !player.used_skills.contains(&skill)
        } else {
            !player.used_skills.contains(&skill)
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
