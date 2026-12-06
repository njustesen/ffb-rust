use ffb_model::enums::TurnMode;

/// 1:1 translation of com.fumbbl.ffb.server.admin.GameStateService.
pub struct GameStateService;

impl GameStateService {
    pub fn new() -> Self {
        Self
    }

    /// Java `resetStepStack(gameState)` (:18-51): no acting player, the step stack cleared and a
    /// fresh Select sequence (updatePersistence) pushed and started, REGULAR turn mode with no
    /// last turn mode, no enforced timeout, a new PassState, no blitz turn state, no target
    /// selection.
    pub fn reset_step_stack(&self, game_state: &mut crate::game_state::GameState) -> Result<(), String> {
        // No engine step stack to reset before the game has started.
        let Some(driver) = game_state.driver.as_mut() else {
            return Err("game not started".to_string());
        };
        // UtilActingPlayer.changeActingPlayer(game, null, null, false).
        driver.game.acting_player.clear();
        driver.clear_step_stack();
        driver.push_select_sequence(true);
        driver.run_until_prompt();

        let game = &mut driver.game;
        game.set_turn_mode(TurnMode::Regular);
        game.last_turn_mode = None;
        game.timeout_enforced = false;
        game.reset_pass_state();
        game.blitz_turn_state = None;

        if let Some(target_selection_state) = game.field_model.target_selection_state.clone() {
            if let Some(player_id) = target_selection_state.get_selected_player_id() {
                if let Some(player_state) = game.field_model.player_state(player_id) {
                    game.field_model
                        .set_player_state(player_id, player_state.remove_all_target_selections());
                }
            }
            game.field_model.target_selection_state = None;
        }

        Ok(())
    }
}

impl Default for GameStateService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java resetStepStack (:20-35): the stack holds a fresh Select sequence (its first step,
    /// INIT_SELECTING, waits), the pass state is new, the turn mode REGULAR.
    #[test]
    fn reset_step_stack_starts_a_fresh_select_sequence() {
        let mut game_state = crate::game_state::GameState::new(1);
        game_state.start_game(ffb_model::model::team::Team { id: "home".into(), ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        game_state.get_game_mut().unwrap().pass_result = Some("FUMBLE".into());
        GameStateService::new().reset_step_stack(&mut game_state).unwrap();
        let driver = game_state.driver.as_ref().unwrap();
        assert!(driver.step_stack_digest().starts_with("initselecting:"), "{}", driver.step_stack_digest());
        assert!(driver.game.pass_result.is_none());
        assert_eq!(driver.game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn reset_step_stack_errors_when_game_not_started() {
        let mut game_state = crate::game_state::GameState::new(1);
        let service = GameStateService::new();
        assert!(service.reset_step_stack(&mut game_state).is_err());
    }
}
