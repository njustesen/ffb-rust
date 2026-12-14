//! Upstream `com.fumbbl.ffb.server.step.BlockCommandValidator` (added by `dbf7c0891`, master
//! 2026-12-12, in the head). Behind the server revision switch `BLOCK_COMMAND_VALIDATOR`
//! (§U1.5 group 2).

use ffb_model::model::game::Game;

/// Java `BlockCommandValidator`.
#[derive(Debug, Default, Clone, Copy)]
pub struct BlockCommandValidator;

impl BlockCommandValidator {
    pub fn new() -> Self { Self }

    /// Java `isValid(gameState, blockCommand)` (:13-16): `checkCommandWithActingPlayer` and the
    /// command's acting player is not its defender. A Rust block action carries no acting player
    /// id: it is always the acting player's (the steps answer only it; the GUI bridge rejects a
    /// command for another player), so the test is the defender against the acting player.
    pub fn is_valid(&self, game: &Game, defender_id: &str) -> bool {
        game.acting_player.player_id.as_deref() != Some(defender_id)
    }

    /// The step gate: before the switch every block command passes (3.2.0
    /// `checkCommandWithActingPlayer` alone).
    pub fn accepts(game: &Game, defender_id: &str) -> bool {
        !game.server_revision.is_on(ffb_model::model::server_revision::sw::BLOCK_COMMAND_VALIDATOR)
            || Self::new().is_valid(game, defender_id)
    }

    /// The CLIENT_BLOCK arms of StepInitSelecting / StepInitMoving / StepInitBlocking (all three
    /// editions, dbf7c0891): a block command (`Block`, `BlockKind`, `Stab` -- the wire's
    /// CLIENT_BLOCK with its flags) the validator refuses is unhandled. Any other action: false.
    pub fn refuses(game: &Game, action: &crate::action::Action) -> bool {
        use crate::action::Action;
        match action {
            Action::Block { defender_id } | Action::BlockKind { defender_id, .. } | Action::Stab { defender_id } =>
                !Self::accepts(game, defender_id),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, Rules};
    use ffb_model::model::server_revision::ServerRevision;

    /// BlockCommandValidator.java:14-15: a block naming the acting player is invalid; before the
    /// switch (3.2.0) the steps take it.
    #[test]
    fn a_self_block_is_refused_from_the_switch_on() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.acting_player.set_player("a".into(), PlayerAction::Block);
        assert!(!BlockCommandValidator::new().is_valid(&game, "a"));
        assert!(BlockCommandValidator::new().is_valid(&game, "d"));
        assert!(!BlockCommandValidator::accepts(&game, "a"));
        game.server_revision = ServerRevision::at("1121").unwrap();
        assert!(BlockCommandValidator::accepts(&game, "a"), "1121 predates dbf7c0891");
        game.server_revision = ServerRevision::base();
        assert!(BlockCommandValidator::accepts(&game, "a"));
    }
}
