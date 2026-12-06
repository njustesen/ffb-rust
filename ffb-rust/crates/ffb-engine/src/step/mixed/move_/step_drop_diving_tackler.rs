/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.move.StepDropDivingTackler`.
///
/// Drops the defender prone when the DivingTackle skill was used, then resets the
/// defender ID.  Expects COORDINATE_FROM and USING_DIVING_TACKLE init parameters.
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::util_server_injury::drop_player_rng;
use crate::util::UtilServerPlayerMove;

/// Java: `StepDropDivingTackler` (mixed/move, BB2020 + BB2025).
pub struct StepDropDivingTackler {
    /// Java: `fUsingDivingTackle`
    using_diving_tackle: bool,
    /// Java: `fCoordinateFrom`
    coordinate_from: Option<FieldCoordinate>,
}

impl StepDropDivingTackler {
    pub fn new() -> Self {
        Self { using_diving_tackle: false, coordinate_from: None }
    }

    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut outcome = StepOutcome::next();

        if self.using_diving_tackle {
            if let Some(defender_id) = game.defender_id.clone() {
                if !defender_id.is_empty() {
                    // Java: if fCoordinateFrom != null → updatePlayerAndBallPosition
                    if let Some(coord) = self.coordinate_from {
                        game.field_model.update_player_and_ball_position(&defender_id, coord);
                        outcome = outcome.publish(StepParameter::PlayerEnteringSquare(defender_id.clone()));
                    }

                    let params = drop_player_rng(game, rng, &defender_id, false, ffb_model::enums::ApothecaryMode::Defender);
                    for p in params {
                        outcome = outcome.publish(p);
                    }
                    // Java: UtilServerPlayerMove.updateMoveSquares(getGameState(), game.getActingPlayer().isJumping())
                    UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
                }
            }
        }

        // Reset DivingTackle & Shadowing attributes: publish defender id, then clear
        let defender_id = game.defender_id.clone();
        outcome = outcome.publish(StepParameter::PlayerId(defender_id.unwrap_or_default()));
        game.defender_id = None;

        outcome
    }
}

impl Default for StepDropDivingTackler {
    fn default() -> Self { Self::new() }
}

impl Step for StepDropDivingTackler {
    fn id(&self) -> StepId { StepId::DropDivingTackler }

    /// Java `toJsonValue` (:100-105): USING_DIVING_TACKLE (a Boolean the move sequence always
    /// sets), COORDINATE_FROM.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("usingDivingTackle".into(), self.using_diving_tackle.into());
        obj.insert("coordinateFrom".into(), crate::step::step_json::coordinate(self.coordinate_from));
    }

    /// Java `initFrom`: USING_DIVING_TACKLE, COORDINATE_FROM.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.using_diving_tackle = j.bool("usingDivingTackle");
        self.coordinate_from = j.coordinate("coordinateFrom");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::UsingDivingTackle(v) => { self.using_diving_tackle = *v; true }
            StepParameter::CoordinateFrom(v)    => { self.coordinate_from = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, PS_STANDING, PS_PRONE};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, id: &str, state: u32) -> FieldCoordinate {
        let pos = FieldCoordinate::new(5, 5);
        game.team_away.players.push(Player {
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
        pos
    }

    #[test]
    fn without_diving_tackle_clears_defender() {
        let mut step = StepDropDivingTackler::new();
        let mut game = make_game();
        add_player(&mut game, "def", PS_STANDING);
        game.defender_id = Some("def".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(game.defender_id.is_none());
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_STANDING, "not dropped without diving tackle");
    }

    #[test]
    fn with_diving_tackle_drops_defender() {
        let mut step = StepDropDivingTackler::new();
        step.set_parameter(&StepParameter::UsingDivingTackle(true));
        let mut game = make_game();
        add_player(&mut game, "def", PS_STANDING);
        game.defender_id = Some("def".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_PRONE, "defender should be dropped");
        assert!(game.defender_id.is_none());
    }

    #[test]
    fn coordinate_from_moves_defender() {
        let mut step = StepDropDivingTackler::new();
        step.set_parameter(&StepParameter::UsingDivingTackle(true));
        let new_pos = FieldCoordinate::new(10, 7);
        step.set_parameter(&StepParameter::CoordinateFrom(Some(new_pos)));
        let mut game = make_game();
        add_player(&mut game, "def", PS_STANDING);
        game.defender_id = Some("def".into());
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        let coord = game.field_model.player_coordinate("def").unwrap();
        assert_eq!(coord, new_pos);
        let has_entering = outcome.published.iter().any(|p| matches!(p, StepParameter::PlayerEnteringSquare(_)));
        assert!(has_entering);
    }

    /// Regression test: Java passes `game.getActingPlayer().isJumping()` into
    /// `UtilServerPlayerMove.updateMoveSquares`, which scans a 2-step (jump) range instead
    /// of a 1-step (normal) range. A prior translation hardcoded `false`, so a jumping
    /// acting player would get the wrong (too-small) set of legal move-continuation
    /// squares after a Diving Tackle drop resets the coordinate.
    #[test]
    fn jumping_acting_player_gets_two_step_move_squares() {
        let mut step = StepDropDivingTackler::new();
        step.set_parameter(&StepParameter::UsingDivingTackle(true));
        let new_pos = FieldCoordinate::new(10, 7);
        step.set_parameter(&StepParameter::CoordinateFrom(Some(new_pos)));
        let mut game = make_game();
        add_player(&mut game, "def", PS_STANDING);
        game.defender_id = Some("def".into());

        // Make the *acting* player (not the defender) jumping and in the middle of a Move
        // action, standing at the reset coordinate, so `update_move_squares` actually scans.
        // Leap is required since update_move_squares now runs Java's addMoveSquare guard
        // (JumpMechanic.isValidJump: distance 2 + canLeap/prone-on-path); the state must be
        // active for UtilPlayer.isNextMovePossible.
        game.team_home.players.push(Player {
            id: "mover".into(), name: "mover".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Leap)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("mover", new_pos);
        game.field_model.set_player_state("mover", ffb_model::enums::PlayerState::new(PS_STANDING).change_active(true));
        game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
        game.acting_player.jumping = true;

        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);

        // A 2-step-away square is only reachable when `jumping == true` was actually threaded
        // through to `update_move_squares` (1-step scan would never include it).
        let two_step_away = new_pos.add(2, 0);
        assert!(
            game.field_model.move_squares.iter().any(|(c, _)| *c == two_step_away),
            "jumping acting player must get 2-step move squares, not the 1-step default"
        );
    }

    #[test]
    fn always_publishes_player_id() {
        let mut step = StepDropDivingTackler::new();
        let mut game = make_game();
        add_player(&mut game, "def", PS_STANDING);
        game.defender_id = Some("def".into());
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        let has_player_id = outcome.published.iter().any(|p| matches!(p, StepParameter::PlayerId(_)));
        assert!(has_player_id);
    }
}
