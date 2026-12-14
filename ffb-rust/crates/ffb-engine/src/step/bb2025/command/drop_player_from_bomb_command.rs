use ffb_model::enums::ApothecaryMode;
use ffb_model::model::game::Game;
use crate::step::framework::{DeferredCommand, DeferredCommandId, StepParameter};
use crate::step::util_server_injury::drop_player_rng;

/// Drops a player hit by a bomb: runs injury, optionally suppresses the turnover, and preserves
/// the active flag for non-bombardiers. Mirrors Java
/// `com.fumbbl.ffb.server.step.bb2025.command.DropPlayerFromBombCommand`.
pub struct DropPlayerFromBombCommand {
    pub player_id: String,
    pub apothecary_mode: ApothecaryMode,
    pub eligible_for_safe_pair_of_hands: bool,
    pub was_active: bool,
    pub suppress_end_turn: bool,
    /// Java `causesTurnover` (upstream 53afba75b / 1c09490d2, 0909). `None`: the 3.2.0 command
    /// (no such field); `Some(_)`: §U1.5 BOMB_TURNOVER_WHEN_DOWN is on.
    pub causes_turnover: Option<bool>,
}

impl DropPlayerFromBombCommand {
    pub fn new(
        player_id: String,
        apothecary_mode: ApothecaryMode,
        eligible_for_safe_pair_of_hands: bool,
        was_active: bool,
        suppress_end_turn: bool,
    ) -> Self {
        Self { player_id, apothecary_mode, eligible_for_safe_pair_of_hands, was_active, suppress_end_turn, causes_turnover: None }
    }

    /// The 0909 constructor's last argument (`DropPlayerFromBombCommand(..., suppressEndTurn,
    /// causesTurnover)`), §U1.5 BOMB_TURNOVER_WHEN_DOWN.
    pub fn with_causes_turnover(mut self, causes_turnover: bool) -> Self {
        self.causes_turnover = Some(causes_turnover);
        self
    }
}

impl DeferredCommand for DropPlayerFromBombCommand {
    fn id(&self) -> DeferredCommandId { DeferredCommandId::DropPlayerFromBomb }

    fn execute(&self, game: &mut Game, rng: &mut ffb_model::util::rng::GameRng) -> Vec<StepParameter> {
        // Java: UtilServerInjury.dropPlayer(step, player, apothecaryMode, eligibleForSafePairOfHands)
        // MUST be the rng-aware entry point: Java's dropPlayer rolls a full InjuryTypeBallAndChain
        // injury when the dropped player has placedProneCausesInjuryRoll (a goblin Fanatic caught
        // in a bomb blast). The rng-less drop_player silently skips that roll — goblin bb2016
        // seed 7 step 33: Java rolled 2 extra injury dice for the Fanatic, so every later die was
        // shifted and the streams silently desynced while the state hash still matched.
        let mut params = drop_player_rng(
            game, rng, &self.player_id, self.eligible_for_safe_pair_of_hands, self.apothecary_mode,
        );

        // Java:
        //   PlayerState newState = game.getFieldModel().getPlayerState(player);
        //   if (!player.getId().equalsIgnoreCase(originalBombardier) && newState.isProneOrStunned())
        //       game.getFieldModel().setPlayerState(player, newState.changeActive(wasActive));
        if let Some(new_state) = game.field_model.player_state(&self.player_id) {
            let is_original_bombardier = game
                .original_bombardier
                .as_deref()
                .map(|id| id.eq_ignore_ascii_case(&self.player_id))
                .unwrap_or(false);
            if !is_original_bombardier && new_state.is_prone_or_stunned() {
                game.field_model
                    .set_player_state(&self.player_id, new_state.change_active(self.was_active));
            }
        }

        match self.causes_turnover {
            // 3.2.0: if (suppressEndTurn) parameterSet.remove(END_TURN)
            None => {
                if self.suppress_end_turn {
                    params.retain(|p| !matches!(p, StepParameter::EndTurn(_)));
                }
            }
            // §U1.5 BOMB_TURNOVER_WHEN_DOWN, 0909 DropPlayerFromBombCommand.java:47-53:
            //   boolean droppedBall = parameterSet.remove(END_TURN);
            //   step.publishParameters(parameterSet);
            //   if (causesTurnover || (droppedBall && !suppressEndTurn)) publish(END_TURN, true)
            Some(causes_turnover) => {
                let dropped_ball = params.iter().any(|p| matches!(p, StepParameter::EndTurn(_)));
                params.retain(|p| !matches!(p, StepParameter::EndTurn(_)));
                if causes_turnover || (dropped_ball && !self.suppress_end_turn) {
                    params.push(StepParameter::EndTurn(true));
                }
            }
        }
        params
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, ApothecaryMode};

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn execute_returns_empty_stub() {
        let mut game = make_game();
        let cmd = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::Defender, true, false, false);
        let params = cmd.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(params.is_empty());
    }

    #[test]
    fn suppress_end_turn_removes_end_turn_param() {
        let mut game = make_game();
        let cmd = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::Defender, true, false, true);
        let params = cmd.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(!params.iter().any(|p| matches!(p, StepParameter::EndTurn(_))));
    }

    /// §U1.5 BOMB_TURNOVER_WHEN_DOWN, 0909 `DropPlayerFromBombCommand.java:47-53`: once the
    /// player actually goes down the command itself raises END_TURN when `causesTurnover`, even
    /// if he did not drop the ball; 3.2.0 only passes on (or suppresses) dropPlayer's END_TURN.
    #[test]
    fn from_the_switch_a_downed_acting_team_player_raises_the_turnover() {
        let mut game = make_game();
        add_stunned_player(&mut game, "p1", true);
        let base = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::SpecialEffect, true, true, false);
        let params = base.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(!params.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        let new = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::SpecialEffect, true, true, false)
            .with_causes_turnover(true);
        let params = new.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(params.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        let new = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::SpecialEffect, true, true, true)
            .with_causes_turnover(false);
        let params = new.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(!params.iter().any(|p| matches!(p, StepParameter::EndTurn(_))));
    }

    #[test]
    fn stores_all_fields() {
        let cmd = DropPlayerFromBombCommand::new("bomb_victim".into(), ApothecaryMode::Attacker, true, true, true);
        assert_eq!(cmd.player_id, "bomb_victim");
        assert_eq!(cmd.apothecary_mode, ApothecaryMode::Attacker);
        assert!(cmd.eligible_for_safe_pair_of_hands);
        assert!(cmd.was_active);
        assert!(cmd.suppress_end_turn);
    }

    fn add_stunned_player(game: &mut Game, id: &str, active: bool) {
        use ffb_model::enums::{PlayerGender, PlayerState, PlayerType, PS_STUNNED};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        game.team_home.players.push(Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![],
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let pos = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate(id, pos);
        let state = PlayerState::new(PS_STUNNED).change_active(active);
        game.field_model.set_player_state(id, state);
    }

    #[test]
    fn restores_active_flag_for_non_bombardier_prone_or_stunned_player() {
        // Java: DropPlayerFromBombCommand.execute — for a player who is NOT the original
        // bombardier and ends up prone/stunned after the drop, the active flag is restored to
        // `wasActive` rather than left as whatever dropPlayer's own deactivation logic set it to.
        let mut game = make_game();
        add_stunned_player(&mut game, "p1", false);
        game.original_bombardier = Some("someone_else".into());
        let cmd = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::Defender, false, true, false);
        cmd.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        let state = game.field_model.player_state("p1").unwrap();
        assert!(state.is_active(), "active flag should be restored to was_active=true");
    }

    #[test]
    fn does_not_restore_active_flag_for_original_bombardier() {
        // Java: the changeActive restoration is skipped when the dropped player IS the
        // original bombardier (equalsIgnoreCase match), leaving dropPlayer's own deactivation
        // in place.
        let mut game = make_game();
        add_stunned_player(&mut game, "p1", false);
        game.original_bombardier = Some("p1".into());
        let cmd = DropPlayerFromBombCommand::new("p1".into(), ApothecaryMode::Defender, false, true, false);
        cmd.execute(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        let state = game.field_model.player_state("p1").unwrap();
        assert!(!state.is_active(), "bombardier's active flag should not be restored");
    }
}
