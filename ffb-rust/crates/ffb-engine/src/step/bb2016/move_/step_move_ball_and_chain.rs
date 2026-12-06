/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.move.StepMoveBallAndChain`.
///
/// Handles the BALL_AND_CHAIN skill during movement: rolls the random direction once and
/// publishes COORDINATE_TO and BLOCK_DEFENDER_ID, or jumps to GOTO_LABEL_ON_END /
/// GOTO_LABEL_ON_FALL_DOWN. The BB2016 class extends `AbstractStep`: there is no direction
/// re-roll (no CLIENT_USE_SKILL case, no BALL_AND_CHAIN_RE_ROLL_SETTING, no dialog) and no
/// move square is added for the scattered square; the mixed class (BB2020 + BB2025) has all of
/// those.
///
/// Init parameters (mandatory): GOTO_LABEL_ON_END, GOTO_LABEL_ON_FALL_DOWN.
/// Incoming parameters: COORDINATE_FROM, COORDINATE_TO.
use ffb_model::enums::Direction;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::report_scatter_player::ReportScatterPlayer;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepMoveBallAndChain` (bb2016/move).
#[derive(Debug, Default)]
pub struct StepMoveBallAndChain {
    /// Java: `fGotoLabelOnEnd` — label to jump to when a blocker is found.
    pub goto_label_on_end: String,
    /// Java: `fGotoLabelOnFallDown` — label to jump to when the player goes out of bounds.
    pub goto_label_on_fall_down: String,
    /// Java: `fCoordinateFrom`
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: `fCoordinateTo`
    pub coordinate_to: Option<FieldCoordinate>,
}

impl StepMoveBallAndChain {
    pub fn new() -> Self { Self::default() }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (actingPlayer.getPlayer().hasSkillProperty(NamedProperties.movesRandomly)) { ... }
        //       else NEXT_STEP
        let moves_randomly = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::MOVES_RANDOMLY))
            .unwrap_or(false);
        if !moves_randomly {
            return StepOutcome::next();
        }
        let (Some(coord_from), Some(coord_to)) = (self.coordinate_from, self.coordinate_to) else {
            return StepOutcome::next();
        };

        // Java: int scatterRoll = getGameState().getDiceRoller().rollThrowInDirection();  (a d6)
        let scatter_roll = rng.d6();
        // Java: EAST / WEST / SOUTH / NORTH from fCoordinateFrom against fCoordinateTo
        let base_dir = if coord_from.x < coord_to.x {
            Direction::East
        } else if coord_from.x > coord_to.x {
            Direction::West
        } else if coord_from.y < coord_to.y {
            Direction::South
        } else {
            Direction::North
        };
        let player_scatter = interpret_throw_in_direction(base_dir, scatter_roll);
        // Java: fCoordinateTo = UtilServerCatchScatterThrowIn.findScatterCoordinate(from, scatter, 1);
        let new_coord = scatter_one_square(coord_from, player_scatter);
        self.coordinate_to = Some(new_coord);
        // Java: addReport(new ReportScatterPlayer(from, to, new Direction[]{scatter}, new int[]{roll}))
        game.report_list.add(ReportScatterPlayer::new(
            coord_from, new_coord, vec![player_scatter], vec![scatter_roll], None));

        let pid = game.acting_player.player_id.clone().unwrap_or_default();
        let scatter_event = ffb_model::events::GameEvent::ScatterPlayer {
            player_id: pid,
            coords: vec![new_coord],
        };

        // Java: if (!FieldCoordinateBounds.FIELD.isInBounds(fCoordinateTo)) {
        //           publishParameter(INJURY_TYPE, new InjuryTypeCrowdPush());
        //           GOTO_LABEL fGotoLabelOnFallDown
        if !FieldCoordinateBounds::FIELD.is_in_bounds(new_coord) {
            // The scatter was reported above; its event goes with this outcome too.
            return StepOutcome::goto(&self.goto_label_on_fall_down.clone())
                .with_events(vec![scatter_event])
                .publish(StepParameter::InjuryTypeName("InjuryTypeCrowdPush".into()));
        }

        // Java: publishParameter(COORDINATE_TO, fCoordinateTo);
        //       Player blockDefender = game.getFieldModel().getPlayer(fCoordinateTo);
        //       if (blockDefender != null) { currentMove + 1; setGoingForIt(isNextMoveGoingForIt);
        //           publishParameter(BLOCK_DEFENDER_ID); GOTO_LABEL fGotoLabelOnEnd } else NEXT_STEP
        let block_defender_id = game.field_model.player_at(new_coord).cloned();
        if let Some(bid) = block_defender_id {
            game.acting_player.current_move += 1;
            game.acting_player.goes_for_it =
                ffb_model::util::util_player::UtilPlayer::is_next_move_going_for_it(game);
            return StepOutcome::goto(&self.goto_label_on_end.clone())
                .with_event(scatter_event)
                .publish(StepParameter::CoordinateTo(new_coord))
                .publish(StepParameter::BlockDefenderId(bid));
        }
        StepOutcome::next()
            .with_event(scatter_event)
            .publish(StepParameter::CoordinateTo(new_coord))
    }
}

impl Step for StepMoveBallAndChain {
    fn id(&self) -> StepId { StepId::MoveBallAndChain }

    /// Java bb2016 `StepMoveBallAndChain.toJsonValue` (:169-176).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("gotoLabelOnFallDown".into(), step_json::label(&self.goto_label_on_fall_down));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
    }

    /// Java bb2016 `StepMoveBallAndChain.initFrom` (:179-...): GOTO_LABEL_ON_END,
    /// GOTO_LABEL_ON_FALL_DOWN, COORDINATE_FROM, COORDINATE_TO.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.goto_label_on_fall_down = j.label("gotoLabelOnFallDown");
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.coordinate_to = j.coordinate("coordinateTo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2016 `handleCommand`: `super.handleCommand`, then `executeStep()` on
        // EXECUTE_STEP. The step takes no command of its own (no CLIENT_USE_SKILL case); a
        // command the driver forwards to it executes it, as for every Rust step.
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CoordinateFrom(v)      => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v)        => { self.coordinate_to = Some(*v); true }
            StepParameter::GotoLabelOnEnd(v)      => { self.goto_label_on_end = v.clone(); true }
            StepParameter::GotoLabelOnFallDown(v) => { self.goto_label_on_fall_down = v.clone(); true }
            _ => false,
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Java: `ThrowInMechanic.interpretThrowInDirectionRoll(Direction, int)` — a d6 mapping to a
/// 3-way spread centred on the template direction: 1-2 left of centre, 3-4 centre, 5-6 right.
/// The step only ever passes EAST / WEST / NORTH / SOUTH as the base.
fn interpret_throw_in_direction(base: Direction, roll: i32) -> Direction {
    match base {
        Direction::East | Direction::Northeast | Direction::Southeast => match roll {
            1 | 2 => Direction::Northeast,
            5 | 6 => Direction::Southeast,
            _ => Direction::East,
        },
        Direction::West | Direction::Northwest | Direction::Southwest => match roll {
            1 | 2 => Direction::Southwest,
            5 | 6 => Direction::Northwest,
            _ => Direction::West,
        },
        Direction::North => match roll {
            1 | 2 => Direction::Northwest,
            5 | 6 => Direction::Northeast,
            _ => Direction::North,
        },
        Direction::South => match roll {
            1 | 2 => Direction::Southeast,
            5 | 6 => Direction::Southwest,
            _ => Direction::South,
        },
    }
}

/// Java: `UtilServerCatchScatterThrowIn.findScatterCoordinate(from, direction, 1)`.
fn scatter_one_square(from: FieldCoordinate, dir: Direction) -> FieldCoordinate {
    let (dx, dy): (i32, i32) = match dir {
        Direction::North     => (0, -1),
        Direction::Northeast => (1, -1),
        Direction::East      => (1,  0),
        Direction::Southeast => (1,  1),
        Direction::South     => (0,  1),
        Direction::Southwest => (-1, 1),
        Direction::West      => (-1, 0),
        Direction::Northwest => (-1,-1),
    };
    FieldCoordinate::new(from.x + dx, from.y + dy)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, Rules, SkillId, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn game_with_mover(skills: Vec<SkillWithValue>, at: FieldCoordinate) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.team_home.players.push(Player {
            id: "mover".into(), name: "mover".into(), nr: 1, movement: 3, starting_skills: skills,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("mover", at);
        game.field_model.set_player_state("mover", PlayerState::new(PS_STANDING));
        game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        game
    }

    fn fanatic(at: FieldCoordinate) -> Game {
        game_with_mover(vec![SkillWithValue::new(SkillId::BallAndChain)], at)
    }

    fn step(from: FieldCoordinate, to: FieldCoordinate) -> StepMoveBallAndChain {
        let mut step = StepMoveBallAndChain::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::GotoLabelOnFallDown("fall".into()));
        step.set_parameter(&StepParameter::CoordinateFrom(Some(from)));
        step.set_parameter(&StepParameter::CoordinateTo(to));
        step
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.move.StepMoveBallAndChain`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::MoveBallAndChain, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::move_::step_move_ball_and_chain::"));
    }

    #[test]
    fn a_player_without_ball_and_chain_moves_on() {
        let at = FieldCoordinate::new(10, 8);
        let mut game = game_with_mover(vec![], at);
        let mut rng = GameRng::new(0);
        let out = step(at, FieldCoordinate::new(11, 8)).start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count, 0);
        assert!(out.published.is_empty());
    }

    /// One d6, one square, one of the three squares ahead; COORDINATE_TO published; a report.
    #[test]
    fn the_direction_is_rolled_once_and_published() {
        let at = FieldCoordinate::new(10, 8);
        for seed in 0..12u64 {
            let mut game = fanatic(at);
            let mut rng = GameRng::new(seed);
            let mut s = step(at, FieldCoordinate::new(11, 8));
            let out = s.start(&mut game, &mut rng);
            assert_eq!(rng.call_count, 1, "exactly the throw-in direction d6");
            assert_eq!(out.action, StepAction::NextStep);
            let to = s.coordinate_to.unwrap();
            assert_eq!(to.x, 11, "moving east: the three squares ahead");
            assert!((7..=9).contains(&to.y));
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(c) if *c == to)));
            assert_eq!(game.report_list.get_reports().len(), 1);
            assert!(out.prompt.is_none(), "bb2016 offers no direction re-roll");
        }
    }

    /// A player on the scattered square is the block defender: current move + 1 and GOTO end.
    #[test]
    fn a_player_in_the_way_is_blocked() {
        let at = FieldCoordinate::new(10, 8);
        let mut game = fanatic(at);
        for (i, y) in (7..=9).enumerate() {
            let id = format!("opp{i}");
            game.team_away.players.push(Player { id: id.clone(), name: id.clone(), nr: i as i32 + 1, ..Default::default() });
            game.field_model.set_player_coordinate(&id, FieldCoordinate::new(11, y));
            game.field_model.set_player_state(&id, PlayerState::new(PS_STANDING));
        }
        let out = step(at, FieldCoordinate::new(11, 8)).start(&mut game, &mut GameRng::new(3));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert_eq!(game.acting_player.current_move, 1);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(_))));
    }

    /// Off the pitch: INJURY_TYPE crowd push and GOTO fall-down, no COORDINATE_TO.
    #[test]
    fn off_the_pitch_is_a_crowd_push() {
        let at = FieldCoordinate::new(10, 0);
        let mut seed = 0u64;
        // moving east along the top sideline: a 1-2 scatters north-east, off the pitch
        while GameRng::new(seed).d6() > 2 { seed += 1; assert!(seed < 500); }
        let mut game = fanatic(at);
        let out = step(at, FieldCoordinate::new(11, 0)).start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fall"));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::InjuryTypeName(n) if n == "InjuryTypeCrowdPush")));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))));
        // Java adds the ReportScatterPlayer before the in-bounds check, so the off-pitch scatter
        // is reported; its ScatterPlayer event rides on this outcome.
        assert_eq!(out.events.iter()
            .filter(|e| matches!(e, ffb_model::events::GameEvent::ScatterPlayer { .. })).count(), 1);
    }

    /// Java bb2016 `setParameter` has no BALL_AND_CHAIN_RE_ROLL_SETTING case.
    #[test]
    fn the_re_roll_setting_is_not_taken() {
        let mut s = StepMoveBallAndChain::new();
        assert!(!s.set_parameter(&StepParameter::BallAndChainRrSetting(Some("x".into()))));
    }
}
