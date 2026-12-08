/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.special.StepInitBomb`.
///
/// Initialization step of the bomb sequence (BB2016 Bombardier skill).
///
/// If catcher_id is set (bomb caught cleanly) → goto `goto_label_on_end`.
/// Otherwise (pass_fumble or bomb_out_of_bounds or dropped) → resolve bomb explosion:
/// - Clear range_ruler.
/// - Get bomb_coordinate from FieldModel; if null → ReportBombOutOfBounds + NEXT_STEP.
/// - Otherwise: clear bomb_coordinate, find adjacent players, push SpecialEffect sequences.
/// - Publish BOMB_EXPLODED(true).
/// - NEXT_STEP.
///
/// Init params: GOTO_LABEL_ON_END (mandatory), CATCHER_ID (optional), PASS_FUMBLE (mandatory).
/// Optional init: BOMB_OUT_OF_BOUNDS (consumed).
/// Param: BOMB_OUT_OF_BOUNDS.
/// Publishes: CATCHER_ID, BOMB_EXPLODED.
///
/// client-only: BloodSpot / PS_HIT_BY_BOMB — field model visual decoration, client display only.
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_bomb_out_of_bounds::ReportBombOutOfBounds;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
// Java: `factory.forName(SequenceGenerator.Type.SpecialEffect.name())` in a BB2016 game is
// `generator.bb2016.SpecialEffect` (SPECIAL_EFFECT, APOTHECARY, NEXT_STEP; no PLACE_BALL, no
// STEADY_FOOTING).
use crate::step::generator::bb2016::special_effect::{SpecialEffect as SpecialEffectGenerator, SpecialEffectParams};

/// Java: `StepInitBomb` (bb2016/special).
pub struct StepInitBomb {
    /// Java: `fGotoLabelOnEnd` — mandatory init param.
    goto_label_on_end: String,
    /// Java: `fCatcherId` — optional init param.
    catcher_id: Option<String>,
    /// Java: `fPassFumble` — mandatory init param.
    pass_fumble: bool,
    /// Java: `fBombCoordinate` — computed at runtime.
    bomb_coordinate: Option<ffb_model::types::FieldCoordinate>,
    /// Java: `fBombOutOfBounds`
    bomb_out_of_bounds: bool,
}

impl StepInitBomb {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            catcher_id: None,
            pass_fumble: false,
            bomb_coordinate: None,
            bomb_out_of_bounds: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        game.field_model.range_ruler = None;
        // If fumbled or out-of-bounds: clear catcher.
        if self.pass_fumble || self.bomb_out_of_bounds {
            self.catcher_id = None;
        }
        if self.catcher_id.is_none() {
            // Bomb hit the ground — resolve explosion.
            self.bomb_coordinate = game.field_model.bomb_coordinate;
            let out = if self.bomb_coordinate.is_none() {
                // Bomb went out of bounds with no landing square.
                // Java: getResult().addReport(new ReportBombOutOfBounds())
                game.report_list.add(ReportBombOutOfBounds::new());
                StepOutcome::next()
                    .with_event(GameEvent::BombOutOfBounds { coord: ffb_model::types::FieldCoordinate::new(0, 0) })
                    .publish(StepParameter::CatcherId(None))
            } else {
                // Clear bomb from field.
                let coord = self.bomb_coordinate.unwrap();
                game.field_model.bomb_coordinate = None;
                // Java bb2016: setAnimation(new Animation(BOMB_EXPLOSION, fBombCoordinate)).
                game.step_animation = Some(ffb_model::model::animation::Animation::at(
                    ffb_model::model::animation_type::AnimationType::BOMB_EXPLOSION, Some(coord)));
                // Java: game.getFieldModel().add(new BloodSpot(fBombCoordinate, new PlayerState(HIT_BY_BOMB)))
                game.field_model.bloodspots.push(ffb_model::model::blood_spot::BloodSpot::new(coord, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_HIT_BY_BOMB)));

                // Java: targetCoordinates = findAdjacentCoordinates(fBombCoordinate, FIELD, 1, true)
                // -- y outer, x inner, the bomb square in its place in the MIDDLE of the list --
                // walked from the END (`for (i = length - 1; i >= 0; i--)`), one SpecialEffect
                // sequence pushed per player found. The order decides whose armour is rolled
                // first (the same walk as bb2025 StepResolveBomb).
                use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
                let mut target_coords: Vec<FieldCoordinate> = Vec::new();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let candidate = FieldCoordinate::new(coord.x + dx, coord.y + dy);
                        if FieldCoordinateBounds::FIELD.is_in_bounds(candidate) {
                            target_coords.push(candidate);
                        }
                    }
                }
                let mut affected: Vec<(String, FieldCoordinate)> = target_coords.iter()
                    .filter_map(|&c| game.field_model.player_at(c).map(|id| (id.to_string(), c)))
                    .collect();
                affected.reverse();

                // Java: publishParameter(BOMB_EXPLODED, true), then leaveStep(null) publishes
                // CATCHER_ID.
                let mut out = StepOutcome::next();
                for (player_id, player_coord) in affected {
                    // Java: rollForEffect = !fBombCoordinate.equals(getPlayerCoordinate(player))
                    // — the player standing directly on the bomb square is always affected
                    // (no roll); only players on adjacent squares roll for effect.
                    let roll_for_effect = player_coord != coord;
                    let seq = SpecialEffectGenerator::build_sequence(&SpecialEffectParams {
                        special_effect: Some("BOMB".to_string()),
                        player_id: Some(player_id),
                        roll_for_effect,
                    });
                    out = out.push_seq(seq);
                }
                out.publish(StepParameter::BombExploded(true))
                    .publish(StepParameter::CatcherId(None))
            };
            return out;
        }
        // Bomb caught → goto the pass-catch label.
        StepOutcome::goto(&self.goto_label_on_end)
            .publish(StepParameter::CatcherId(self.catcher_id.clone()))
    }
}

impl Default for StepInitBomb {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitBomb {
    fn id(&self) -> StepId { StepId::InitBomb }

    /// Java `bb2016.special.StepInitBomb.toJsonValue` (:186-193): GOTO_LABEL_ON_END, CATCHER_ID,
    /// PASS_FUMBLE, BOMB_COORDINATE (fBombOutOfBounds is not written).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
        obj.insert("passFumble".into(), self.pass_fumble.into());
        obj.insert("bombCoordinate".into(), step_json::coordinate(self.bomb_coordinate));
    }

    /// Java `initFrom` (:196-204), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.catcher_id = j.opt_str("catcherId");
        self.pass_fumble = j.bool("passFumble");
        self.bomb_coordinate = j.coordinate("bombCoordinate");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(s)   => { self.goto_label_on_end = s.clone(); true }
            StepParameter::CatcherId(v)        => { self.catcher_id = v.clone(); true }
            StepParameter::PassFumble(v)       => { self.pass_fumble = *v; true }
            StepParameter::BombOutOfBounds(v)  => { self.bomb_out_of_bounds = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2016 StepInitBomb.toJsonValue :186-193, initFrom :196-204.
    #[test]
    fn json_round_trip() {
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "END_BOMB".into();
        step.catcher_id = Some("c".into());
        step.pass_fumble = true;
        step.bomb_coordinate = Some(FieldCoordinate::new(4, 5));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endBomb"));
        assert_eq!(obj["catcherId"], serde_json::json!("c"));
        assert_eq!(obj["passFumble"], serde_json::json!(true));
        assert_eq!(obj["bombCoordinate"], serde_json::json!([4, 5]));
        let mut back = StepInitBomb::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.goto_label_on_end, "END_BOMB");
        assert_eq!(back.catcher_id.as_deref(), Some("c"));
        assert!(back.pass_fumble);
        assert_eq!(back.bomb_coordinate, Some(FieldCoordinate::new(4, 5)));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.special.StepInitBomb`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::InitBomb, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::special::step_init_bomb::"));
    }

    /// Java bb2016 StepInitBomb never calls `setBombUsed(true)` (bb2020 and bb2025 do): a
    /// second Bombardier may throw in the same turn.
    #[test]
    fn bomb_used_is_never_set() {
        let mut game = make_game();
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "end".into();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.turn_data().bomb_used);
    }

    /// Java bb2016 StepInitBomb explodes the bomb itself: `findAdjacentCoordinates(bomb, FIELD,
    /// 1, true)` walked from the end, one SpecialEffect sequence per player, the player ON the
    /// bomb square without a roll; BOMB_EXPLODED is published.
    #[test]
    fn the_explosion_pushes_one_special_effect_sequence_per_player_in_reversed_walk_order() {
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let bomb = FieldCoordinate::new(5, 5);
        game.field_model.bomb_coordinate = Some(bomb);
        for (id, c) in [("first", FieldCoordinate::new(4, 4)), ("centre", bomb), ("last", FieldCoordinate::new(6, 6))] {
            game.team_home.players.push(Player { id: id.into(), ..Default::default() });
            game.field_model.set_player_coordinate(id, c);
        }
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "end".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.field_model.bomb_coordinate.is_none());
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BombExploded(true))));
        let order: Vec<(String, bool)> = out.pushes.iter().map(|seq| {
            let params = &seq[0].params;
            let id = params.iter().find_map(|p| match p {
                StepParameter::PlayerId(id) => Some(id.clone()), _ => None }).unwrap();
            let roll = params.iter().any(|p| matches!(p, StepParameter::RollForEffect(true)));
            (id, roll)
        }).collect();
        assert_eq!(order, vec![("last".to_string(), true), ("centre".to_string(), false), ("first".to_string(), true)]);
    }

    #[test]
    fn no_catcher_no_bomb_coord_returns_next() {
        let mut game = make_game();
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // bomb_coordinate == None → out of bounds path → NEXT_STEP.
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn catcher_present_goto_label() {
        let mut game = make_game();
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        step.catcher_id = Some("c1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::GotoLabel));
        assert_eq!(out.goto_label.as_deref(), Some("catch"));
    }

    #[test]
    fn pass_fumble_clears_catcher() {
        let mut game = make_game();
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        step.catcher_id = Some("c1".into());
        step.pass_fumble = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Fumble clears catcher → NEXT_STEP, not GOTO.
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn bomb_coordinate_clears_and_publishes_exploded() {
        let mut game = make_game();
        game.field_model.bomb_coordinate = Some(FieldCoordinate { x: 10, y: 7 });
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BombExploded(true))));
        assert!(game.field_model.bomb_coordinate.is_none());
    }

    #[test]
    fn set_parameter_goto_label_on_end() {
        let mut step = StepInitBomb::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("x".into())));
        assert_eq!(step.goto_label_on_end, "x");
    }

    #[test]
    fn no_bomb_coord_adds_bomb_out_of_bounds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        // bomb_coordinate is None → OOB path
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::BOMB_OUT_OF_BOUNDS),
            "bomb OOB with no coordinate should add ReportBombOutOfBounds"
        );
    }

    #[test]
    fn bomb_coordinate_present_does_not_add_bomb_out_of_bounds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.field_model.bomb_coordinate = Some(FieldCoordinate { x: 10, y: 7 });
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            !game.report_list.has_report(ReportId::BOMB_OUT_OF_BOUNDS),
            "bomb explosion with coordinate should NOT add ReportBombOutOfBounds"
        );
    }

    /// Java: `rollForEffect = !fBombCoordinate.equals(getPlayerCoordinate(player))`.
    /// The player standing directly on the bomb square must NOT roll for effect
    /// (guaranteed hit); a player on an adjacent square must roll for effect.
    #[test]
    fn player_on_bomb_square_does_not_roll_for_effect_but_adjacent_player_does() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        use std::collections::HashSet;
        use crate::step::framework::StepParameter;

        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        game.field_model.bomb_coordinate = Some(coord);

        let make_player = |id: &str| Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };

        // Direct hit: standing exactly on the bomb square.
        game.team_home.players.push(make_player("direct"));
        game.field_model.set_player_coordinate("direct", coord);
        // Adjacent: standing one square away.
        game.team_home.players.push(make_player("adjacent"));
        let adjacent_coord = FieldCoordinate::new(coord.x + 1, coord.y);
        game.field_model.set_player_coordinate("adjacent", adjacent_coord);

        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        let out = step.start(&mut game, &mut GameRng::new(0));

        // Find the RollForEffect param published inside each pushed sub-sequence for each player.
        let find_roll_for_effect = |player_id: &str| -> bool {
            out.pushes.iter().flatten().find_map(|entry| {
                let has_player = entry.params.iter().any(|p| matches!(p, StepParameter::PlayerId(pid) if pid == player_id));
                if !has_player { return None; }
                entry.params.iter().find_map(|p| match p {
                    StepParameter::RollForEffect(v) => Some(*v),
                    _ => None,
                })
            }).expect("expected RollForEffect param for player")
        };

        assert!(!find_roll_for_effect("direct"), "player directly on bomb square must not roll for effect");
        assert!(find_roll_for_effect("adjacent"), "player on adjacent square must roll for effect");
    }

    #[test]
    fn bomb_on_occupied_square_pushes_special_effect_sequence() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        use std::collections::HashSet;
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        game.field_model.bomb_coordinate = Some(coord);
        // Place a player at the bomb square.
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate("p1", coord);
        let mut step = StepInitBomb::new();
        step.goto_label_on_end = "catch".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.pushes.is_empty(), "should push SpecialEffect sequence for player at bomb square");
    }
}
