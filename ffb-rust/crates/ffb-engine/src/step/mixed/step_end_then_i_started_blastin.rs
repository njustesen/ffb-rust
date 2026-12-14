/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepEndThenIStartedBlastin`.
///
/// Ends the "Then I Started Blastin" sequence.
///
/// Java logic (executeStep):
///   - If `end_turn`, `end_player_action`, player is prone/stunned/ko/casualty:
///     restore the previous TurnMode (or Regular) and push an EndPlayerAction sequence.
///   - Otherwise: update move squares + dice decorations (engine-side view updates only).
///
/// The Rust translation publishes the appropriate EndPlayerAction/EndTurn parameters
/// and moves to the next step; the driver and generator handle the sequence push.
///
/// Java fields: `endPlayerAction`, `endTurn`.
use ffb_model::enums::{PS_KNOCKED_OUT, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepEndThenIStartedBlastin` (mixed, BB2020 + BB2025).
pub struct StepEndThenIStartedBlastin {
    /// Java: `endPlayerAction`
    end_player_action: bool,
    /// Java: `endTurn`
    end_turn: bool,
}

impl StepEndThenIStartedBlastin {
    pub fn new() -> Self {
        Self { end_player_action: false, end_turn: false }
    }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        let acting_id = game.acting_player.player_id.clone();
        let player_state = acting_id.as_deref()
            .and_then(|id| game.field_model.player_state(id));

        let prone_or_worse = player_state.map(|s| {
            s.is_prone_or_stunned() || s.is_casualty() || s.base() == PS_KNOCKED_OUT
        }).unwrap_or(false);

        if self.end_turn || self.end_player_action || prone_or_worse {
            // Java: restore last_turn_mode if it's a basic mode, otherwise set REGULAR
            // Java: `!game.getTurnMode().isBasicMode()` — isBasicMode() is true for both
            // REGULAR and BLITZ, so this must check is_basic_mode(), not `!= Regular`.
            if !game.turn_mode.is_basic_mode() {
                match game.last_turn_mode {
                    Some(ltm) => game.set_turn_mode(ltm),
                    None => game.set_turn_mode(TurnMode::Regular),
                }
            }
            // Java: getGameState().getStepStack().clear() + push EndPlayerAction sequence.
            // Merely publishing the parameters left the activation formally OPEN — nobody
            // consumed them, so the star stayed ACTIVE after his shot (chaos_dwarf bb2025
            // seed 6 i=90: Java a01 inactive, Rust active).
            use crate::step::generator::bb2025::EndPlayerAction;
            use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: false,
                end_player_action: self.end_player_action,
                end_turn: self.end_turn,
                check_forgo: false,
                rules: game.rules, revision: game.server_revision,
            });
            StepOutcome::next().with_clear_stack().push_seq(seq)
        } else {
            // Java :82 `UtilServerPlayerMove.updateMoveSquares(getGameState(), actingPlayer.isJumping())`.
            // NOT view-only: StepInitMoving reads the move square's `isDodging` for the star's
            // move after the shot. Without the refresh the squares dated from before the shot, so
            // a star standing next to the player he had just stunned (KO + apothecary) still
            // rolled a Dodge to walk away (§Q2.8 part 7: Zzharg Madeye, human v orc bb2020 seed 2).
            // `ServerUtilBlock.updateDiceDecorations` is the view part.
            let jumping = game.acting_player.jumping;
            crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, jumping);
            StepOutcome::next()
        }
    }
}

impl Default for StepEndThenIStartedBlastin {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndThenIStartedBlastin {
    fn id(&self) -> StepId { StepId::EndThenIStartedBlastin }

    /// Java `toJsonValue` (StepEndThenIStartedBlastin.java:88-93): END_PLAYER_ACTION, END_TURN.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (StepEndThenIStartedBlastin.java:96-102): END_PLAYER_ACTION, END_TURN.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, PS_STANDING, PS_PRONE, PS_KNOCKED_OUT, PlayerAction};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, id: &str, state: u32) {
        let pos = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(state));
        game.acting_player.set_player(id.into(), PlayerAction::Block);
    }

    #[test]
    fn standing_player_no_flags_returns_next_without_epa() {
        let mut step = StepEndThenIStartedBlastin::new();
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        // No end_player_action published (no flags set, standing player)
        let has_epa_true = out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true)));
        assert!(!has_epa_true);
    }

    /// Java :82 `UtilServerPlayerMove.updateMoveSquares`: the star's move squares are recomputed
    /// after the shot. An opponent next to him who was standing before the shot (a Dodge to leave)
    /// and is Stunned after it (no tackle zone) must no longer mark the squares as dodging.
    #[test]
    fn standing_player_gets_fresh_move_squares_after_the_shot() {
        use crate::util::util_server_player_move::UtilServerPlayerMove;
        let mut step = StepEndThenIStartedBlastin::new();
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        add_player(&mut game, "att", PS_STANDING);
        game.field_model.set_player_state("att", ffb_model::enums::PlayerState::new(PS_STANDING).change_active(true));
        game.acting_player.set_player("att".into(), PlayerAction::Move);
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(4, 5));
        game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(PS_STANDING));
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        assert!(!game.field_model.move_squares.is_empty());
        assert!(game.field_model.move_squares.iter().all(|(_, ms)| ms.is_dodging()), "before the shot: a Dodge to leave");

        game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STUNNED));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.field_model.move_squares.is_empty());
        assert!(game.field_model.move_squares.iter().all(|(_, ms)| !ms.is_dodging()), "after the shot: no tackle zone left");
    }

    #[test]
    fn end_turn_flag_publishes_epa_and_end_turn() {
        let mut step = StepEndThenIStartedBlastin::new();
        step.end_turn = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        // Java clears the stack and pushes the EndPlayerAction sequence directly.
        assert!(out.clear_stack, "should clear the step stack");
        assert!(!out.pushes.is_empty(), "should push the EndPlayerAction sequence");
    }

    #[test]
    fn prone_player_triggers_end_sequence() {
        let mut step = StepEndThenIStartedBlastin::new();
        let mut game = make_game();
        add_player(&mut game, "att", PS_PRONE);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.clear_stack && !out.pushes.is_empty(),
            "prone player should clear the stack and push the EndPlayerAction sequence");
    }

    #[test]
    fn blitz_turn_mode_is_basic_mode_and_is_not_reset() {
        // Java: `isBasicMode()` is true for both REGULAR and BLITZ, so
        // `!game.getTurnMode().isBasicMode()` must be false (and the turn-mode
        // restore block skipped) when turn_mode is BLITZ, even though BLITZ != REGULAR.
        let mut step = StepEndThenIStartedBlastin::new();
        step.end_turn = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        game.set_turn_mode(TurnMode::Blitz);
        game.last_turn_mode = None;
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert_eq!(
            game.turn_mode,
            TurnMode::Blitz,
            "BLITZ is a basic mode; turn mode must not be reset to Regular"
        );
    }

    #[test]
    fn set_parameter_accepts_end_player_action_and_end_turn() {
        let mut step = StepEndThenIStartedBlastin::new();
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(!step.set_parameter(&StepParameter::HomeTeam(true)));
    }

    #[test]
    fn json_round_trip_fields() {
        // Java StepEndThenIStartedBlastin.toJsonValue :90-91.
        let mut step = StepEndThenIStartedBlastin::new();
        step.end_player_action = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["endTurn"], serde_json::json!(false));
        // Java initFrom :99-100.
        let mut back = StepEndThenIStartedBlastin::new();
        back.end_turn = true;
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_player_action);
        assert!(!back.end_turn);
    }
}
