use ffb_model::enums::{PlayerAction, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2016::{EndPlayerAction, Pass};
use crate::step::generator::bb2016::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2016::pass::PassParams;
use crate::step::util_server_steps::{change_player_action, check_touchdown};

/// Final step of the bomb sequence (BB2016).
///
/// If the turn is ending, the bomb exploded, or there is no catcher:
///   - Set home_playing from turn mode
///   - Restore turn mode (BLITZ → BLITZ, other bomb → REGULAR)
///   - Push EndPlayerAction(feeding=false, endPlayerAction=true, endTurn)
/// Otherwise (catcher caught the bomb):
///   - Set home_playing from catcher's team
///   - Set acting player = catcher with THROW_BOMB action
///   - Push Pass sequence (re-throw)
/// Always clears pass_coordinate, thrower_id, thrower_action.
///
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.special.StepEndBomb.
pub struct StepEndBomb {
    /// Java: fCatcherId
    pub catcher_id: Option<String>,
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fBombExploded
    pub bomb_exploded: bool,
}

impl StepEndBomb {
    pub fn new() -> Self {
        Self { catcher_id: None, end_turn: false, bomb_exploded: false }
    }

    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: game.setPassCoordinate(null) — done early in BB2016 version
        game.pass_coordinate = None;

        self.end_turn |= check_touchdown(game);

        if std::env::var("FFB_BOMB").is_ok() {
            eprintln!(
                "RENDBOMB tm={:?} home_playing={} end_turn={} catcher={:?} exploded={}",
                game.turn_mode, game.home_playing, self.end_turn, self.catcher_id, self.bomb_exploded
            );
        }
        if self.end_turn || self.catcher_id.is_none() || self.bomb_exploded {
            // Restore home_playing from the bomb turn mode
            game.home_playing = matches!(game.turn_mode, TurnMode::BombHome | TurnMode::BombHomeBlitz);
            // Restore turn_mode
            let mode = if matches!(game.turn_mode, TurnMode::BombHomeBlitz | TurnMode::BombAwayBlitz) {
                TurnMode::Blitz
            } else {
                TurnMode::Regular
            };
            game.set_turn_mode(mode);

            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: false,
                end_player_action: true,
                end_turn: self.end_turn,
            });
            // Java bb2016 StepEndBomb does NOT hand the acting player back to the original
            // bombardier (the mixed class does). The activation that ends here is the last
            // thrower's, and `changeActingPlayer`'s bomb carve-out keeps a catcher who re-threw
            // ACTIVE: THROW_BOMB without an owned, used Bombardier skill is no activation.
            game.thrower_id = None;
            game.thrower_action = None;
            StepOutcome::next().push_seq(seq)
        } else {
            // Catcher re-throws the bomb
            let catcher_id = self.catcher_id.as_ref().unwrap().clone();
            game.home_playing = game.team_home.players.iter().any(|p| p.id == catcher_id);
            change_player_action(game, &catcher_id, PlayerAction::ThrowBomb, false);

            let seq = Pass::build_sequence(&PassParams { target_coordinate: None });
            // Java: second setPassCoordinate(null) + clear thrower
            game.pass_coordinate = None;
            game.thrower_id = None;
            game.thrower_action = None;
            StepOutcome::next().push_seq(seq)
        }
    }
}

impl Default for StepEndBomb {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndBomb {
    fn id(&self) -> StepId { StepId::EndBomb }

    /// Java `bb2016.special.StepEndBomb.toJsonValue` (:109-114): CATCHER_ID, END_TURN
    /// (fBombExploded is not written).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (:117-123), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.catcher_id = j.opt_str("catcherId");
        self.end_turn = j.bool("endTurn");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CatcherId(v) => { self.catcher_id = v.clone(); true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::BombExploded(v) => { self.bomb_exploded = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::CatcherId(_) | StepParameter::EndTurn(_)
            | StepParameter::BombExploded(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, StepId, test_team};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2016 StepEndBomb.toJsonValue :109-114, initFrom :117-123.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndBomb::new();
        step.catcher_id = Some("c".into());
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["catcherId"], serde_json::json!("c"));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj.len(), 2);
        let mut back = StepEndBomb::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.catcher_id.as_deref(), Some("c"));
        assert!(back.end_turn);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player(game: &mut Game, team: &str, id: &str) {
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
};
        if team == "home" {
            game.team_home.players.push(p);
        } else {
            game.team_away.players.push(p);
        }
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.special.StepEndBomb`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::EndBomb, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::special::step_end_bomb::"));
    }

    /// Java bb2016 StepEndBomb has no `changePlayerAction(originalBomber, THROW_BOMB)`: when the
    /// bomb sequence ends with the last catcher as acting player, he stays the acting player
    /// (the mixed class hands the slot back to the original bombardier here).
    #[test]
    fn the_acting_player_is_not_handed_back_to_the_original_bombardier() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        add_player(&mut game, "home", "bomber");
        add_player(&mut game, "away", "catcher");
        game.original_bombardier = Some("bomber".into());
        game.acting_player.player_id = Some("catcher".into());
        game.acting_player.player_action = Some(PlayerAction::ThrowBomb);
        let mut step = StepEndBomb::new();
        step.bomb_exploded = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.acting_player.player_id.as_deref(), Some("catcher"));
        assert!(game.home_playing, "BOMB_HOME restores the home team as playing");
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn no_catcher_pushes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitFeeding);
    }

    #[test]
    fn end_turn_pushes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        step.end_turn = true;
        step.catcher_id = Some("foo".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitFeeding);
    }

    #[test]
    fn bomb_exploded_pushes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        step.bomb_exploded = true;
        step.catcher_id = Some("foo".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitFeeding);
    }

    #[test]
    fn bomb_home_sets_home_playing_true() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        game.home_playing = false;
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.home_playing);
    }

    #[test]
    fn bomb_away_sets_home_playing_false() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombAway);
        game.home_playing = true;
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
    }

    #[test]
    fn bomb_home_blitz_restores_blitz_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHomeBlitz);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Blitz);
    }

    #[test]
    fn bomb_away_blitz_restores_blitz_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombAwayBlitz);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Blitz);
    }

    #[test]
    fn bomb_home_non_blitz_restores_regular_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn catcher_present_pushes_pass_sequence() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        add_player(&mut game, "away", "catcher1");
        let mut step = StepEndBomb::new();
        step.catcher_id = Some("catcher1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPassing);
    }

    #[test]
    fn away_catcher_sets_home_playing_false() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        add_player(&mut game, "away", "awaycatcher");
        game.home_playing = true;
        let mut step = StepEndBomb::new();
        step.catcher_id = Some("awaycatcher".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
    }

    #[test]
    fn home_catcher_sets_home_playing_true() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombAway);
        add_player(&mut game, "home", "homecatcher");
        game.home_playing = false;
        let mut step = StepEndBomb::new();
        step.catcher_id = Some("homecatcher".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.home_playing);
    }

    #[test]
    fn clears_pass_coordinate() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        game.pass_coordinate = Some(FieldCoordinate::new(5, 5));
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.pass_coordinate.is_none());
    }

    #[test]
    fn clears_thrower_id_and_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        game.thrower_id = Some("thrower".into());
        game.thrower_action = Some(PlayerAction::ThrowBomb);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.thrower_id.is_none());
        assert!(game.thrower_action.is_none());
    }

    #[test]
    fn set_parameter_catcher_id_accepted() {
        let mut step = StepEndBomb::new();
        assert!(step.set_parameter(&StepParameter::CatcherId(Some("p1".into()))));
        assert_eq!(step.catcher_id, Some("p1".into()));
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndBomb::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_bomb_exploded_accepted() {
        let mut step = StepEndBomb::new();
        assert!(step.set_parameter(&StepParameter::BombExploded(true)));
        assert!(step.bomb_exploded);
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepEndBomb::new();
        assert!(!step.set_parameter(&StepParameter::HomeTeam(true)));
    }
}
