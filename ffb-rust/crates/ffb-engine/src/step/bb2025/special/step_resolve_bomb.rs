use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2025::SpecialEffect;
use crate::step::generator::bb2025::special_effect::SpecialEffectParams;

/// Resolves the bomb explosion: clears the bomb, finds adjacent players,
/// and pushes a SpecialEffect sequence for every player in the blast radius.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.special.StepResolveBomb.
pub struct StepResolveBomb {
    /// Java: fCatcherId (init param / set parameter)
    pub catcher_id: Option<String>,
}

impl StepResolveBomb {
    pub fn new() -> Self {
        Self { catcher_id: None }
    }
}

impl Default for StepResolveBomb {
    fn default() -> Self { Self::new() }
}

impl Step for StepResolveBomb {
    fn id(&self) -> StepId { StepId::ResolveBomb }

    /// Java constructor `super(gameState, StepAction.NEXT_STEP)` (:42).
    fn default_next_action(&self) -> &'static str { "nextStep" }

    /// Java bb2025 `StepResolveBomb.toJsonValue` (:122-127): BOMB_COORDINATE, CATCHER_ID. Java's
    /// `fBombCoordinate` is only assigned inside `executeStep` (:85, from the field model) and the
    /// step never waits after that, so a step on the stack holds null; Rust keeps no such field
    /// (it reads the field model's bomb coordinate at execution) and writes Java's null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("bombCoordinate".into(), serde_json::Value::Null);
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
    }

    /// Java bb2025 `StepResolveBomb.initFrom` (:130-136). BOMB_COORDINATE has no Rust state (it is
    /// re-read from the field model when the step executes, as Java does at :85).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.catcher_id = crate::step::step_json::JsonIn(obj).opt_str("catcherId");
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
            _ => false,
        }
    }
}

impl StepResolveBomb {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: fBombCoordinate = game.fieldModel.getBombCoordinate()
        let bomb_coordinate = match game.field_model.bomb_coordinate {
            Some(c) => c,
            None => return StepOutcome::next(),
        };

        // Java: if fCatcherId is provided → bomb was caught, no explosion
        if self.catcher_id.is_some() {
            return StepOutcome::next();
        }

        // Java bb2025: fieldModel.setBombMoving(false); fieldModel.setBombCoordinate(null).
        // bb2016/bb2020 explode inside their StepInitBomb, which clears only the coordinate --
        // bombMoving stays as the throw left it (the client sees it until the next bomb).
        if game.rules == ffb_model::enums::Rules::Bb2025 {
            game.field_model.bomb_moving = false;
        }
        game.field_model.bomb_coordinate = None;
        // Java :96: setAnimation(new Animation(BOMB_EXPLOSION, fBombCoordinate)).
        game.step_animation = Some(ffb_model::model::animation::Animation::at(
            ffb_model::model::animation_type::AnimationType::BOMB_EXPLOSION, Some(bomb_coordinate)));
        // Java: fieldModel.add(new BloodSpot(fBombCoordinate, new PlayerState(HIT_BY_BOMB)))
        game.field_model.bloodspots.push(ffb_model::model::blood_spot::BloodSpot::new(bomb_coordinate, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_HIT_BY_BOMB)));

        // Java: targetCoordinates = fieldModel.findAdjacentCoordinates(fBombCoordinate, FIELD, 1, true)
        // `findAdjacentCoordinates` iterates `y` in -1..=1 (outer), `x` in -1..=1 (inner), and
        // includes the center square in-place (since `pWithStartCoordinate=true` bypasses the
        // `x != 0 || y != 0` guard) — so the center lands in the *middle* of the list, not at
        // the end. Bug fix: this previously used `adjacent_on_pitch` (a different 8-neighbour
        // order, no center) plus an appended center at the *end*, which produced a different
        // ordering than Java once the list is reversed below — changing which affected
        // player's SpecialEffect sequence gets pushed (and therefore resolved) first.
        let mut target_coords: Vec<FieldCoordinate> = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let candidate = FieldCoordinate::new(bomb_coordinate.x + dx, bomb_coordinate.y + dy);
                if FieldCoordinateBounds::FIELD.is_in_bounds(candidate) {
                    target_coords.push(candidate);
                }
            }
        }

        // Java: affectedPlayers = players at those coordinates (in reverse order)
        // Collect player ids at each coordinate
        let mut affected_player_ids: Vec<(String, FieldCoordinate)> = target_coords.iter()
            .filter_map(|&coord| {
                game.field_model.player_at(coord)
                    .map(|id| (id.to_string(), coord))
            })
            .collect();
        affected_player_ids.reverse();

        if affected_player_ids.is_empty() {
            return StepOutcome::next().publish(StepParameter::BombExploded(true));
        }

        // Java: for each affected player: rollForEffect = !fBombCoordinate.equals(playerCoordinate)
        let mut outcome = StepOutcome::next();
        for (player_id, player_coord) in affected_player_ids {
            let roll_for_effect = player_coord != bomb_coordinate;
            let seq = SpecialEffect::build_sequence(&SpecialEffectParams {
                special_effect_key: "BOMB".into(),
                player_id,
                roll_for_effect,
                server_revision: game.server_revision,
            });
            outcome = outcome.push_seq(seq);
        }

        outcome.publish(StepParameter::BombExploded(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::Rules;
    use ffb_model::model::player::Player;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn no_bomb_coordinate_returns_next_step_no_push() {
        let mut game = make_game();
        let mut step = StepResolveBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
    }

    #[test]
    fn bomb_with_catcher_returns_next_no_explosion() {
        let mut game = make_game();
        game.field_model.bomb_coordinate = Some(FieldCoordinate::new(5, 5));
        let mut step = StepResolveBomb::new();
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
    }

    #[test]
    fn bomb_explodes_clears_bomb_state() {
        let mut game = make_game();
        game.field_model.bomb_coordinate = Some(FieldCoordinate::new(5, 5));
        game.field_model.bomb_moving = true;
        let mut step = StepResolveBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.bomb_coordinate.is_none());
        assert!(!game.field_model.bomb_moving);
    }

    #[test]
    fn bomb_with_no_players_publishes_bomb_exploded() {
        let mut game = make_game();
        game.field_model.bomb_coordinate = Some(FieldCoordinate::new(5, 5));
        let mut step = StepResolveBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BombExploded(true))));
    }

    #[test]
    fn bomb_with_adjacent_player_pushes_special_effect_sequence() {
        let mut game = make_game();
        let bomb_coord = FieldCoordinate::new(5, 5);
        let player_coord = FieldCoordinate::new(6, 5); // adjacent
        game.field_model.bomb_coordinate = Some(bomb_coord);
        let mut p = Player::default();
        p.id = "p1".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", player_coord);

        let mut step = StepResolveBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.pushes.is_empty(), "should push SpecialEffect sequence");
        assert_eq!(out.pushes[0][0].step_id, StepId::SpecialEffect);
    }

    #[test]
    fn affected_players_are_pushed_in_java_coordinate_order() {
        // Regression: Java's `findAdjacentCoordinates(bombCoord, FIELD, 1, true)` visits
        // squares in row-major order (y=-1..=1 outer, x=-1..=1 inner) WITH the center square
        // included in place (5th of 9), then `executeStep` walks that array *backwards* to
        // build `affectedPlayers`. For players at NW, N, and E of the bomb (none at center),
        // Java's forward order is [NW, N, E] so the reversed affectedPlayers order is
        // [E, N, NW]. The old Rust port used `adjacent_on_pitch` (N, NE, E, SE, S, SW, W, NW)
        // with the center appended at the very *end* instead of the middle, which reverses to
        // a different player order — changing which player's SpecialEffect resolves first.
        let mut game = make_game();
        let bomb_coord = FieldCoordinate::new(10, 7);

        let mut mk = |id: &str| { let mut p = Player::default(); p.id = id.into(); p };
        game.team_home.players.push(mk("nw_player"));
        game.team_home.players.push(mk("n_player"));
        game.team_home.players.push(mk("e_player"));
        game.field_model.bomb_coordinate = Some(bomb_coord);
        game.field_model.set_player_coordinate("nw_player", FieldCoordinate::new(9, 6));  // NW
        game.field_model.set_player_coordinate("n_player", FieldCoordinate::new(10, 6));  // N
        game.field_model.set_player_coordinate("e_player", FieldCoordinate::new(11, 7));  // E

        let mut step = StepResolveBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));

        let pushed_ids: Vec<String> = out.pushes.iter()
            .filter_map(|seq| seq.iter().find(|s| s.step_id == StepId::SpecialEffect))
            .filter_map(|s| s.params.iter().find_map(|p| match p {
                StepParameter::PlayerId(id) => Some(id.clone()),
                _ => None,
            }))
            .collect();

        assert_eq!(pushed_ids, vec!["e_player", "n_player", "nw_player"],
            "affected players must be pushed in Java's reversed row-major coordinate order");
    }

    #[test]
    fn player_at_bomb_square_gets_no_roll_for_effect() {
        let mut game = make_game();
        let bomb_coord = FieldCoordinate::new(5, 5);
        game.field_model.bomb_coordinate = Some(bomb_coord);
        let mut p = Player::default();
        p.id = "p1".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", bomb_coord);

        let mut step = StepResolveBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.pushes.is_empty());
        // Find RollForEffect param in the SpecialEffect step — should be false for center square
        let special_effect_step = out.pushes[0].iter()
            .find(|s| s.step_id == StepId::SpecialEffect);
        if let Some(step) = special_effect_step {
            if let Some(StepParameter::RollForEffect(v)) = step.params.iter().find(|p| matches!(p, StepParameter::RollForEffect(_))) {
                assert!(!v, "player at bomb square should not roll for effect");
            }
        }
    }

    #[test]
    fn set_catcher_id_accepted() {
        let mut step = StepResolveBomb::default();
        assert!(step.set_parameter(&StepParameter::CatcherId(Some("p1".into()))));
        assert_eq!(step.catcher_id.as_deref(), Some("p1"));
    }

    /// Java bb2025 StepResolveBomb.toJsonValue (:122-127) / initFrom (:130-136).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepResolveBomb::new();
        step.catcher_id = Some("c1".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["bombCoordinate"].is_null());
        assert_eq!(obj["catcherId"], "c1");
        let mut back = StepResolveBomb::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.catcher_id.as_deref(), Some("c1"));
    }
}
