use ffb_model::enums::ApothecaryMode;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::step::framework::{DeferredCommand, DeferredCommandId, StepParameter};
use crate::step::util_server_injury::drop_player_rng;

/// Drops a player from play: runs the full injury sequence and publishes the resulting parameters.
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.command.DropPlayerCommand`.
pub struct DropPlayerCommand {
    pub player_id: String,
    pub apothecary_mode: ApothecaryMode,
    pub eligible_for_safe_pair_of_hands: bool,
}

impl DropPlayerCommand {
    pub fn new(player_id: String, apothecary_mode: ApothecaryMode, eligible_for_safe_pair_of_hands: bool) -> Self {
        Self { player_id, apothecary_mode, eligible_for_safe_pair_of_hands }
    }
}

impl DeferredCommand for DropPlayerCommand {
    fn id(&self) -> DeferredCommandId { DeferredCommandId::DropPlayer }

    fn execute(&self, game: &mut Game, rng: &mut GameRng) -> Vec<StepParameter> {
        // Java DropPlayerCommand.execute :32-35: `UtilServerInjury.dropPlayer(step, player,
        // apothecaryMode, eligibleForSafePairOfHands)` -- WITH the command's apothecaryMode (a
        // swooped thrown player is dropped in THROWN_PLAYER mode and stays active; goblin_sk bb2025
        // seed 16). `drop_player_rng` is that whole method: the Ball & Chain chain injury
        // (UtilServerInjury :339-342; goblin seed 2 i=16), then the ball handling and
        // `updateMoveSquares` (:392) that run for a Ball & Chain player too. This command used to
        // inline the chain injury and return, so a Ball & Chain attacker's Skull left its move
        // squares on the field (bc RED s1292213, cert30).
        drop_player_rng(game, rng, &self.player_id, self.eligible_for_safe_pair_of_hands,
            self.apothecary_mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, ApothecaryMode};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn execute_returns_empty_stub() {
        let mut game = make_game();
        let cmd = DropPlayerCommand::new("p1".into(), ApothecaryMode::Defender, true);
        let params = cmd.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(params.is_empty());
    }

    #[test]
    fn stores_player_id_and_apothecary_mode() {
        let cmd = DropPlayerCommand::new("player42".into(), ApothecaryMode::Attacker, true);
        assert_eq!(cmd.player_id, "player42");
        assert_eq!(cmd.apothecary_mode, ApothecaryMode::Attacker);
        assert!(cmd.eligible_for_safe_pair_of_hands);
    }

    /// bc RED s1292213 (cert30): a Ball & Chain attacker's Skull. Java DropPlayerCommand.execute
    /// :32-35 is `UtilServerInjury.dropPlayer`, whose Ball & Chain branch (:339-342) rolls the
    /// chain injury and then, like every drop, redoes the acting player's move squares (:392
    /// `updateMoveSquares`: :83 clears them, a non-moving action adds none). The command returned
    /// right after the chain injury and left the squares on the field.
    #[test]
    fn a_ball_and_chain_drop_still_redoes_the_move_squares() {
        use ffb_model::enums::{PlayerAction, PS_FALLING};
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::types::MoveSquare;
        let mut game = make_game();
        let id = "bc".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: id.clone(), name: id.clone(), nr: 1, position_id: "fanatic".into(),
            movement: 3, strength: 7, agility: 3, passing: 0, armour: 10,
            starting_skills: vec![SkillWithValue::new(SkillId::BallAndChain)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&id, FieldCoordinate::new(12, 6));
        game.field_model.set_player_state(&id, ffb_model::enums::PlayerState::new(PS_FALLING));
        game.acting_player.player_id = Some(id.clone());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.field_model.add_move_square(MoveSquare::new(FieldCoordinate::new(11, 6), 0, 0));
        let mut rng = GameRng::new(5);
        let params = DropPlayerCommand::new(id, ApothecaryMode::Attacker, true).execute(&mut game, &mut rng);
        assert!(params.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))), "the chain injury is published");
        assert!(rng.call_count >= 2, "the chain injury's 2d6 are drawn");
        assert!(game.field_model.move_squares.is_empty(), "updateMoveSquares cleared the squares");
    }

    #[test]
    fn execute_with_sph_false_still_returns_empty_stub() {
        let mut game = make_game();
        let cmd = DropPlayerCommand::new("p2".into(), ApothecaryMode::Attacker, false);
        let params = cmd.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(params.is_empty());
    }
}
