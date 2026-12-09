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
        // Java :20 UtilActingPlayer.changeActingPlayer(game, null, null, false): the old acting
        // player leaves MOVING (STANDING, inactive when he has acted, or PRONE) before the reset.
        ffb_engine::step::util_server_steps::change_player_action_to_none(&mut driver.game);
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

    /// Java resetStepStack :20 -> UtilActingPlayer.changeActingPlayer(null): a MOVING acting
    /// player is set back to STANDING, not left MOVING with no acting player.
    #[test]
    fn reset_step_stack_retires_the_moving_acting_player() {
        let mut game_state = crate::game_state::GameState::new(1);
        let player = ffb_model::model::player::Player { id: "p1".into(), ..Default::default() };
        game_state.start_game(ffb_model::model::team::Team { id: "home".into(), players: vec![player], ..Default::default() },
            ffb_model::model::team::Team { id: "away".into(), ..Default::default() },
            ffb_model::enums::Rules::Bb2025, 3);
        {
            let game = game_state.get_game_mut().unwrap();
            game.field_model.set_player_coordinate("p1", ffb_model::types::FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_MOVING));
            game.acting_player.player_id = Some("p1".into());
        }
        GameStateService::new().reset_step_stack(&mut game_state).unwrap();
        let game = game_state.get_game().unwrap();
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), ffb_model::enums::PS_STANDING);
        assert!(game.acting_player.player_id.is_none());
    }

    #[test]
    fn reset_step_stack_errors_when_game_not_started() {
        let mut game_state = crate::game_state::GameState::new(1);
        let service = GameStateService::new();
        assert!(service.reset_step_stack(&mut game_state).is_err());
    }
}
