//! Upstream `com.fumbbl.ffb.server.step.EndTurnCommandValidator` (added by `17f22662d`, master
//! 2026-09-04; expected turn modes per step from `546c2fbcc`, the same day; unchanged from 0909 to
//! the head). Behind the server revision switch `END_TURN_COMMAND_VALIDATOR` (§U1.5 group 2).
//!
//! The Rust engine does not see who sent a command; `UtilServerSteps.checkCommandIsFromCurrentPlayer`
//! (the validator's third test, :19) is the ffb-server bridge's addressee check
//! (`command_reaches_step`). This file holds the two turn-mode tests and the per-step expected
//! modes of the steps that call it.

use ffb_model::enums::{Rules, TurnMode};
use ffb_model::model::game::Game;
use crate::step::StepId;

/// Java `EndTurnCommandValidator`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EndTurnCommandValidator;

impl EndTurnCommandValidator {
    pub fn new() -> Self { Self }

    /// Java `isValid(gameState, receivedCommand, expectedTurnModes...)` (:16-20) without the sender
    /// test: `isExpectedTurnMode && matchesTurnMode`. `command_turn_mode` is
    /// `ClientCommandEndTurn.getTurnMode()` (null from older clients).
    pub fn is_valid(&self, game: &Game, command_turn_mode: Option<TurnMode>, expected_turn_modes: &[TurnMode]) -> bool {
        Self::is_expected_turn_mode(game, expected_turn_modes) && Self::matches_turn_mode(game, command_turn_mode)
    }

    /// Java `isExpectedTurnMode` (:24-27): no expected modes, or the game's mode is one of them.
    fn is_expected_turn_mode(game: &Game, expected_turn_modes: &[TurnMode]) -> bool {
        expected_turn_modes.is_empty() || expected_turn_modes.contains(&game.turn_mode)
    }

    /// Java `matchesTurnMode` (:30-33): a command without a turn mode passes.
    fn matches_turn_mode(game: &Game, command_turn_mode: Option<TurnMode>) -> bool {
        command_turn_mode.is_none_or(|m| m == game.turn_mode)
    }

    /// The expected turn modes each calling step passes (head, `git grep "EndTurnCommandValidator()"`):
    /// StepSetup (bb2016 :115, bb2020 :107, bb2025 :73) SETUP; StepApplyKickoffResult bb2016 :162
    /// PERFECT_DEFENCE / HIGH_KICK / QUICK_SNAP, bb2020 :195 and bb2025 :185 SOLID_DEFENCE /
    /// HIGH_KICK / QUICK_SNAP; StepSwarming (mixed :72, bb2025 :80) SWARMING; bb2025
    /// StepDwarfenWisdom :117 DWARFEN_WISDOM (the step exists from switch DWARFEN_WISDOM on).
    /// `None`: the step does not use the validator (its CLIENT_END_TURN is unchanged).
    pub fn expected_turn_modes(step: StepId, rules: Rules) -> Option<&'static [TurnMode]> {
        match step {
            StepId::Setup => Some(&[TurnMode::Setup]),
            StepId::ApplyKickoffResult => Some(match rules {
                Rules::Bb2016 => &[TurnMode::PerfectDefence, TurnMode::HighKick, TurnMode::QuickSnap],
                _ => &[TurnMode::SolidDefence, TurnMode::HighKick, TurnMode::QuickSnap],
            }),
            StepId::Swarming => Some(&[TurnMode::Swarming]),
            StepId::DwarfenWisdom => Some(&[TurnMode::DwarfenWisdom]),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;

    fn game(mode: TurnMode) -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        g.turn_mode = mode;
        g
    }

    /// EndTurnCommandValidator.java:24-33: the game's mode must be expected, and the command's
    /// mode, when it has one, must be the game's.
    #[test]
    fn the_turn_modes_must_match() {
        let v = EndTurnCommandValidator::new();
        let g = game(TurnMode::Setup);
        assert!(v.is_valid(&g, None, &[TurnMode::Setup]));
        assert!(v.is_valid(&g, Some(TurnMode::Setup), &[TurnMode::Setup]));
        assert!(!v.is_valid(&g, Some(TurnMode::Kickoff), &[TurnMode::Setup]));
        assert!(!v.is_valid(&game(TurnMode::Kickoff), None, &[TurnMode::Setup]));
        assert!(v.is_valid(&game(TurnMode::Kickoff), None, &[]));
    }

    /// The per-step lists of the calling steps (bb2016 StepApplyKickoffResult :162 has
    /// PERFECT_DEFENCE where bb2020 :195 / bb2025 :185 have SOLID_DEFENCE).
    #[test]
    fn each_step_expects_its_modes() {
        assert_eq!(EndTurnCommandValidator::expected_turn_modes(StepId::Setup, Rules::Bb2016), Some(&[TurnMode::Setup][..]));
        assert!(EndTurnCommandValidator::expected_turn_modes(StepId::ApplyKickoffResult, Rules::Bb2016).unwrap().contains(&TurnMode::PerfectDefence));
        assert!(EndTurnCommandValidator::expected_turn_modes(StepId::ApplyKickoffResult, Rules::Bb2025).unwrap().contains(&TurnMode::SolidDefence));
        assert_eq!(EndTurnCommandValidator::expected_turn_modes(StepId::Swarming, Rules::Bb2020), Some(&[TurnMode::Swarming][..]));
        assert_eq!(EndTurnCommandValidator::expected_turn_modes(StepId::DwarfenWisdom, Rules::Bb2025), Some(&[TurnMode::DwarfenWisdom][..]));
        assert_eq!(EndTurnCommandValidator::expected_turn_modes(StepId::InitSelecting, Rules::Bb2025), None);
    }
}
