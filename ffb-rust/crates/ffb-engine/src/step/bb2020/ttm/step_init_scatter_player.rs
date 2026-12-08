/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.ttm.StepInitScatterPlayer`.
///
/// Scatters the thrown / kicked player to the landing square. Read against the Java class
/// 2026-12-03 (FINISH_BACKLOG R4.2): no Bullseye, no Steady Footing, no SPP injury types, no
/// swoop re-roll -- those are the bb2025 class's.
use ffb_mechanics::mechanics::scatter_coordinate;
use ffb_model::enums::{ApothecaryMode, Direction, PS_IN_THE_AIR, PS_PICKED_UP, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::option::game_option_id::{END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM, SWOOP_DISTANCE};
use ffb_model::option::util_game_option::{get_int_option, is_option_enabled};
use ffb_model::report::report_pass_deviate::ReportPassDeviate;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
use crate::injury::injuryType::injury_type_ktm_crowd::InjuryTypeKTMCrowd;
use crate::injury::injuryType::injury_type_ttm_hit_player::InjuryTypeTTMHitPlayer;
use crate::step::action::ttm::util_throw_team_mate_sequence::{kick_player, scatter_player, ScatterResult};
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::mixed::ttm::ttm_to_crowd_handler::TtmToCrowdHandler;
use crate::step::util_server_injury;

/// Java: `StepInitScatterPlayer` (bb2020/ttm).
pub struct StepInitScatterPlayer {
    /// Java: thrownPlayerId
    thrown_player_id: Option<String>,
    /// Java: thrownPlayerState
    thrown_player_state: Option<PlayerState>,
    /// Java: thrownPlayerCoordinate
    thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: thrownPlayerHasBall
    thrown_player_has_ball: bool,
    /// Java: throwScatter
    throw_scatter: bool,
    /// Java: deviate (PASS_DEVIATES: a WILDLY_INACCURATE throw)
    pub deviate: bool,
    /// Java: isKickedPlayer
    is_kicked_player: bool,
    /// Java: crashLanding
    pub crash_landing: bool,
    /// Java: swoopDirection
    swoop_direction: Option<Direction>,
}

impl StepInitScatterPlayer {
    pub fn new() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_coordinate: None,
            thrown_player_has_ball: false,
            throw_scatter: false,
            deviate: false,
            is_kicked_player: false,
            crash_landing: false,
            swoop_direction: None,
        }
    }

    /// Java: executeStep()
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (thrownPlayerState != null && base == PICKED_UP) { IN_THE_AIR; setPlayerState }
        if let (Some(id), Some(state)) = (self.thrown_player_id.clone(), self.thrown_player_state) {
            if state.base() == PS_PICKED_UP {
                let new_state = state.change_base(PS_IN_THE_AIR);
                self.thrown_player_state = Some(new_state);
                game.field_model.set_player_state(&id, new_state);
            }
        }

        // Java: if ((thrownPlayer == null) || (thrownPlayerCoordinate == null)) NEXT_STEP
        let thrown_player_id = match &self.thrown_player_id {
            Some(id) if game.player(id).is_some() => id.clone(),
            _ => return StepOutcome::next(),
        };
        let Some(thrown_player_coordinate) = self.thrown_player_coordinate else { return StepOutcome::next() };

        let mut outcome = StepOutcome::next();
        let mut start_coordinate = thrown_player_coordinate;
        if self.deviate {
            // Java: setRangeRuler(null); clearMoveSquares()
            game.field_model.range_ruler = None;
            game.field_model.clear_move_squares();
        } else if self.throw_scatter {
            game.field_model.range_ruler = None;
            game.field_model.clear_move_squares();
            if let Some(pass_coordinate) = game.pass_coordinate {
                start_coordinate = pass_coordinate;
            }
        }
        let scatter_result = if self.is_kicked_player && self.throw_scatter {
            // Java: UtilThrowTeamMateSequence.kickPlayer(this, thrownPlayerCoordinate, startCoordinate)
            kick_player(game, rng, thrown_player_coordinate, start_coordinate)
        } else if self.deviate {
            let (result, published, rolls) = Self::deviate(game, rng, thrown_player_coordinate);
            // FINISH_BACKLOG R2.2b: deviate's ReportPassDeviate had no event.
            outcome = outcome.publish(published).with_event(ffb_model::events::GameEvent::PassDeviate {
                from: thrown_player_coordinate,
                scatter_directions: rolls,
            });
            result
        } else if let Some(direction) = self.swoop_direction {
            let (result, published) = Self::swoop(game, rng, start_coordinate, direction);
            outcome = outcome.publish(published);
            result
        } else {
            scatter_player(game, rng, start_coordinate, self.throw_scatter)
        };
        let end_coordinate = scatter_result.last_valid_coordinate;
        if let Some(ev) = scatter_result.event(Some(&thrown_player_id)) {
            outcome = outcome.with_event(ev);
        }
        // Java bb2020 :205-206: the flight, from startCoordinate for a swoop else the thrown
        // player's square, set before the landing changes his coordinate and state.
        game.step_animation = Some(ffb_model::model::animation::Animation::thrown(
            Some(if self.swoop_direction.is_some() { start_coordinate } else { thrown_player_coordinate }),
            Some(end_coordinate), Some(thrown_player_id.clone()), self.thrown_player_has_ball));

        let mut player_landed_upon: Option<String> = None;
        if scatter_result.in_bounds {
            // Java: playerLandedUpon = fieldModel.getPlayer(endCoordinate), null for the thrown player
            player_landed_upon = game.field_model.player_at(end_coordinate)
                .filter(|id| **id != thrown_player_id)
                .cloned();
            if let Some(ref hit_player_id) = player_landed_upon {
                outcome = outcome.publish(StepParameter::DropThrownPlayer(true));
                let mut injury_type = InjuryTypeTTMHitPlayer::new();
                let injury_result = util_server_injury::handle_injury(
                    game, rng, &mut injury_type, None, hit_player_id, end_coordinate, None, None,
                    ApothecaryMode::HitPlayer);
                outcome = outcome.publish(StepParameter::InjuryResult(Box::new(injury_result)));
                let always_turn_over = is_option_enabled(game, END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM);
                let own_team = if game.home_playing { game.team_home.has_player(hit_player_id) }
                    else { game.team_away.has_player(hit_player_id) };
                if always_turn_over || own_team {
                    outcome = outcome.publish(StepParameter::EndTurn(true));
                }
                // Java: crash landing only happens in empty squares
                self.crash_landing = false;
                // Java: continue loop in end step
                outcome = outcome
                    .publish(StepParameter::ThrownPlayerCoordinate(Some(end_coordinate)))
                    .publish(StepParameter::CrashLanding(false))
                    .publish(StepParameter::PlayerEnteringSquare(thrown_player_id.clone()));
            } else if self.crash_landing {
                self.crash_landing = false;
                outcome = outcome
                    .publish(StepParameter::DropThrownPlayer(true))
                    .publish(StepParameter::ThrownPlayerCoordinate(Some(end_coordinate)))
                    .publish(StepParameter::CrashLanding(false))
                    .publish(StepParameter::PlayerEnteringSquare(thrown_player_id.clone()));
            } else {
                // Java: put thrown player in target coordinate (ball will be handled in right
                // stuff step), end loop
                game.field_model.set_player_coordinate(&thrown_player_id, end_coordinate);
                if let Some(state) = self.thrown_player_state {
                    game.field_model.set_player_state(&thrown_player_id, state);
                }
                game.defender_id = None;
                outcome = outcome
                    .publish(StepParameter::ThrownPlayerCoordinate(None))
                    .publish(StepParameter::PlayerEnteringSquare(thrown_player_id.clone()));
            }
        } else {
            // Java: new TtmToCrowdHandler().handle(game, this, thrownPlayer, endCoordinate,
            //   thrownPlayerHasBall, isKickedPlayer ? new InjuryTypeKTMCrowd() : new InjuryTypeCrowdPush())
            let mut crowd_push = InjuryTypeCrowdPush::new();
            let mut ktm_crowd = InjuryTypeKTMCrowd::new();
            let injury_type: &mut dyn crate::injury::InjuryTypeServer =
                if self.is_kicked_player { &mut ktm_crowd } else { &mut crowd_push };
            for p in TtmToCrowdHandler::handle(
                game, rng, &thrown_player_id, end_coordinate, self.thrown_player_has_ball, injury_type)
            {
                outcome = outcome.publish(p);
            }
        }
        outcome = outcome
            .publish(StepParameter::ThrownPlayerId(self.thrown_player_id.clone()))
            .publish(StepParameter::ThrownPlayerState(self.thrown_player_state.unwrap_or_default()))
            .publish(StepParameter::ThrownPlayerHasBall(self.thrown_player_has_ball))
            .publish(StepParameter::IsKickedPlayer(self.is_kicked_player));
        // Java: if (playerLandedUpon != null) publishParameters(UtilServerInjury.dropPlayer(this,
        //   playerLandedUpon, ApothecaryMode.HIT_PLAYER, true)) -- published LAST: StepParameterSet
        // is a map, so a Ball & Chain player's own INJURY_RESULT replaces the hit-player one
        // (goblin bb2020 seed 83).
        if let Some(ref hit_player_id) = player_landed_upon {
            for p in util_server_injury::drop_player_rng(game, rng, hit_player_id, true, ApothecaryMode::HitPlayer) {
                outcome = outcome.publish(p);
            }
        }
        // Java: game.getFieldModel().setPlayerCoordinate(thrownPlayer, endCoordinate) -- in every
        // case, also for a player thrown into the crowd (the last square on the pitch).
        game.field_model.set_player_coordinate(&thrown_player_id, end_coordinate);
        outcome
    }

    /// Java: deviate(game, throwerCoordinate) -- d8 direction, then d6 distance, from the
    /// THROWN PLAYER's square; publishes THROWN_PLAYER_COORDINATE and reports the deviation.
    fn deviate(game: &mut Game, rng: &mut GameRng, thrower_coordinate: FieldCoordinate) -> (ScatterResult, StepParameter, Vec<i32>) {
        let direction_roll = rng.roll_scatter_direction();
        let distance_roll = rng.d6();
        let direction = Direction::for_roll(direction_roll).expect("d8 is 1..=8");
        let end = |distance: i32| {
            let (x, y) = scatter_coordinate(thrower_coordinate.x, thrower_coordinate.y, direction, distance);
            FieldCoordinate::new(x, y)
        };
        let coordinate_end = end(distance_roll);
        let mut last_valid_coordinate = coordinate_end;
        let mut valid_distance = distance_roll;
        while !last_valid_coordinate.is_on_pitch() && valid_distance > 0 {
            valid_distance -= 1;
            last_valid_coordinate = end(valid_distance);
        }
        game.report_list.add(ReportPassDeviate::new(coordinate_end, direction, direction_roll, distance_roll, true));
        (ScatterResult::new(last_valid_coordinate, coordinate_end.is_on_pitch()),
         StepParameter::ThrownPlayerCoordinate(Some(last_valid_coordinate)),
         vec![direction_roll, distance_roll])
    }

    /// Java: swoop(throwerCoordinate, direction) -- the SWOOP_DISTANCE option, or a d3 when it
    /// is 0; publishes THROWN_PLAYER_COORDINATE and reports `bb2020.ReportSwoopPlayer`.
    fn swoop(game: &mut Game, rng: &mut GameRng, thrower_coordinate: FieldCoordinate, direction: Direction) -> (ScatterResult, StepParameter) {
        let distance = get_int_option(game, SWOOP_DISTANCE);
        let distance_roll = if distance == 0 { rng.d3() } else { distance };
        let end = |distance: i32| {
            let (x, y) = scatter_coordinate(thrower_coordinate.x, thrower_coordinate.y, direction, distance);
            FieldCoordinate::new(x, y)
        };
        let coordinate_end = end(distance_roll);
        let mut last_valid_coordinate = coordinate_end;
        let mut valid_distance = distance_roll;
        while !last_valid_coordinate.is_on_pitch() && valid_distance > 0 {
            valid_distance -= 1;
            last_valid_coordinate = end(valid_distance);
        }
        game.report_list.add(ffb_model::report::bb2020::report_swoop_player::ReportSwoopPlayer::new(
            thrower_coordinate, coordinate_end, direction, distance_roll));
        (ScatterResult::new(last_valid_coordinate, coordinate_end.is_on_pitch()),
         StepParameter::ThrownPlayerCoordinate(Some(last_valid_coordinate)))
    }
}

impl Default for StepInitScatterPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitScatterPlayer {
    fn id(&self) -> StepId { StepId::InitScatterPlayer }

    /// Java bb2020 `StepInitScatterPlayer.toJsonValue` (:305-317): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE, THROW_SCATTER,
    /// IS_KICKED_PLAYER, PASS_DEVIATES (deviate), CRASH_LANDING, SCATTER_DIRECTION
    /// (swoopDirection, `getName()`).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("throwScatter".into(), self.throw_scatter.into());
        obj.insert("isKickedPlayer".into(), self.is_kicked_player.into());
        obj.insert("passDeviates".into(), self.deviate.into());
        obj.insert("crashLanding".into(), self.crash_landing.into());
        obj.insert("scatterDirection".into(), self.swoop_direction.map(|d| d.name()).into());
    }

    /// Java bb2020 `StepInitScatterPlayer.initFrom` (:320-333): the same keys back.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.throw_scatter = j.bool("throwScatter");
        self.is_kicked_player = j.bool("isKickedPlayer");
        self.deviate = j.bool("passDeviates");
        self.crash_landing = j.bool("crashLanding");
        self.swoop_direction = j.opt_str("scatterDirection").and_then(|d| Direction::from_name(&d));
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java: handleCommand -- only `super` (no command of its own).
    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java: init(StepParameterSet) and setParameter (IS_KICKED_PLAYER, DIRECTION).
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerId(v)         => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerId(v)         => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerHasBall(v)    => { self.thrown_player_has_ball = *v; true }
            StepParameter::KickedPlayerHasBall(v)    => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::KickedPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerState(v)      => { self.thrown_player_state = Some(*v); true }
            StepParameter::KickedPlayerState(v)      => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrowScatter(v)           => { self.throw_scatter = *v; true }
            StepParameter::IsKickedPlayer(v)         => { self.is_kicked_player = *v; true }
            StepParameter::PassDeviates(v)           => { self.deviate = *v; true }
            StepParameter::CrashLanding(v)           => { self.crash_landing = *v; true }
            StepParameter::Direction(v)              => { self.swoop_direction = Some(*v); true }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::report::report_id::ReportId;

    /// Java bb2020 `StepInitScatterPlayer.toJsonValue` (:305-317) and `initFrom` (:320-333).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("t2".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(12, 3));
        step.thrown_player_has_ball = true;
        step.throw_scatter = true;
        step.deviate = true;
        step.is_kicked_player = true;
        step.crash_landing = true;
        step.swoop_direction = Some(Direction::Northeast);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["thrownPlayerId"], "t2");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([12, 3]));
        assert_eq!(obj["throwScatter"], true);
        assert_eq!(obj["isKickedPlayer"], true);
        assert_eq!(obj["passDeviates"], true);
        assert_eq!(obj["crashLanding"], true);
        assert_eq!(obj["scatterDirection"], "Northeast");
        let mut back = StepInitScatterPlayer::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t2"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(12, 3)));
        assert!(back.thrown_player_has_ball && back.throw_scatter && back.deviate
            && back.is_kicked_player && back.crash_landing);
        assert_eq!(back.swoop_direction, Some(Direction::Northeast));
    }

    fn make_game() -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.home_playing = true;
        game
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate) {
        let player = Player { id: id.into(), name: id.into(), strength: 3, agility: 3, armour: 8, ..Default::default() };
        if home { game.team_home.players.push(player); } else { game.team_away.players.push(player); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// A step for home player "p1", thrown from (13,7).
    fn thrown(game: &mut Game) -> StepInitScatterPlayer {
        add_player(game, true, "p1", FieldCoordinate::new(13, 7));
        let mut step = StepInitScatterPlayer::new();
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
        step.set_parameter(&StepParameter::ThrownPlayerState(PlayerState::new(PS_PICKED_UP)));
        step.set_parameter(&StepParameter::ThrownPlayerCoordinate(Some(FieldCoordinate::new(13, 7))));
        step
    }

    fn coordinates(out: &StepOutcome) -> Vec<Option<FieldCoordinate>> {
        out.published.iter().filter_map(|p| match p {
            StepParameter::ThrownPlayerCoordinate(c) => Some(*c),
            _ => None,
        }).collect()
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.ttm.StepInitScatterPlayer`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::InitScatterPlayer, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::ttm::step_init_scatter_player::"));
    }

    #[test]
    fn no_thrown_player_returns_next_step() {
        let mut game = make_game();
        let out = StepInitScatterPlayer::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.is_empty());
    }

    /// Java: a PICKED_UP player is IN_THE_AIR from here on; landing in an empty square puts him
    /// there, clears the defender and publishes a null THROWN_PLAYER_COORDINATE (end of loop),
    /// PLAYER_ENTERING_SQUARE and the four always-published parameters -- and nothing of bb2025
    /// (USING_SWOOP, OLD_DEFENDER_STATE, STEADY_FOOTING_CONTEXT).
    #[test]
    fn a_landing_in_an_empty_square_ends_the_loop() {
        let mut game = make_game();
        let mut step = thrown(&mut game);
        game.defender_id = Some("x".into());
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(coordinates(&out), vec![None]);
        assert_eq!(game.field_model.player_state("p1").map(|s| s.base()), Some(PS_IN_THE_AIR));
        assert!(game.defender_id.is_none());
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PlayerEnteringSquare(id) if id == "p1")));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::IsKickedPlayer(false))));
        assert!(!out.published.iter().any(|p| matches!(p,
            StepParameter::UsingSwoop(_) | StepParameter::OldDefenderState(_) | StepParameter::SteadyFootingContext(_))));
    }

    /// Java swoop(): the SWOOP_DISTANCE option or a d3, `bb2020.ReportSwoopPlayer`, and the
    /// landing square published before the landing is resolved.
    #[test]
    fn a_swoop_flies_one_to_three_squares_in_its_direction() {
        for seed in 0..12u64 {
            let mut game = make_game();
            let mut step = thrown(&mut game);
            step.set_parameter(&StepParameter::Direction(Direction::East));
            let distance = GameRng::new(seed).d3();
            let out = step.start(&mut game, &mut GameRng::new(seed));
            let landing = FieldCoordinate::new(13 + distance, 7);
            assert_eq!(coordinates(&out), vec![Some(landing), None], "seed {seed}");
            assert_eq!(game.field_model.player_coordinate("p1"), Some(landing), "seed {seed}");
            assert!(game.report_list.has_report(ReportId::SWOOP_PLAYER));
        }
    }

    /// Java: landing on a player publishes DROP_THROWN_PLAYER, the hit player's INJURY_RESULT
    /// (InjuryTypeTTMHitPlayer, no attacker), END_TURN for a team-mate, the landing square
    /// (the loop goes on), CRASH_LANDING false, and at the end the hit player's dropPlayer.
    #[test]
    fn landing_on_a_team_mate_drops_both_and_ends_the_turn() {
        let mut game = make_game();
        let mut step = thrown(&mut game);
        for (i, x) in (14..=16).enumerate() {
            add_player(&mut game, true, &format!("h{i}"), FieldCoordinate::new(x, 7));
        }
        step.set_parameter(&StepParameter::Direction(Direction::East));
        step.set_parameter(&StepParameter::CrashLanding(true));
        let out = step.start(&mut game, &mut GameRng::new(2));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CrashLanding(false))));
        let injury = out.published.iter().find_map(|p| match p {
            StepParameter::InjuryResult(r) => Some(r.injury_context().clone()),
            _ => None,
        }).expect("the hit player's injury result");
        assert!(injury.attacker_id.is_none());
        assert_eq!(injury.apothecary_mode, ApothecaryMode::HitPlayer);
        let last = coordinates(&out).last().copied().flatten().expect("the loop goes on from the landing square");
        assert_eq!(game.field_model.player_coordinate("p1"), Some(last));
        assert!(!step.crash_landing);
    }

    /// Java `else if (crashLanding)`: a crash landing in an EMPTY square drops the thrown player
    /// and scatters once more from there.
    #[test]
    fn a_crash_landing_in_an_empty_square_scatters_again() {
        let mut game = make_game();
        let mut step = thrown(&mut game);
        step.set_parameter(&StepParameter::Direction(Direction::East));
        step.set_parameter(&StepParameter::CrashLanding(true));
        let out = step.start(&mut game, &mut GameRng::new(2));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CrashLanding(false))));
        assert!(coordinates(&out).last().copied().flatten().is_some());
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }

    /// Java: `if (isKickedPlayer && throwScatter) kickPlayer(this, thrownPlayerCoordinate,
    /// startCoordinate)` -- a kick whose target lies beyond the side line ends in the crowd
    /// (InjuryTypeKTMCrowd), and the player stands on the last square of the pitch until the
    /// injury is applied.
    #[test]
    fn a_player_kicked_over_the_side_line_goes_to_the_crowd() {
        let mut game = make_game();
        add_player(&mut game, true, "p1", FieldCoordinate::new(13, 1));
        game.pass_coordinate = Some(FieldCoordinate::new(13, -2));
        let mut step = StepInitScatterPlayer::new();
        step.set_parameter(&StepParameter::KickedPlayerId(Some("p1".into())));
        step.set_parameter(&StepParameter::KickedPlayerState(PlayerState::new(PS_PICKED_UP)));
        step.set_parameter(&StepParameter::KickedPlayerCoordinate(Some(FieldCoordinate::new(13, 1))));
        step.set_parameter(&StepParameter::ThrowScatter(true));
        step.set_parameter(&StepParameter::IsKickedPlayer(true));
        let out = step.start(&mut game, &mut GameRng::new(0));
        let injury = out.published.iter().find_map(|p| match p {
            StepParameter::InjuryResult(r) => Some(r.injury_context().clone()),
            _ => None,
        }).expect("the crowd injury");
        assert_eq!(injury.apothecary_mode, ApothecaryMode::ThrownPlayer);
        assert_eq!(coordinates(&out), vec![None]);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(13, 0)));
        assert!(!game.report_list.has_report(ReportId::SCATTER_PLAYER), "the walk left the pitch: no scatter");
    }

    /// Java deviate(): d8 direction then d6 distance from the thrown player's own square (the
    /// pass coordinate is not used), reported as a pass deviation.
    #[test]
    fn a_wildly_inaccurate_throw_deviates_from_the_throwers_square() {
        let mut game = make_game();
        let mut step = thrown(&mut game);
        game.pass_coordinate = Some(FieldCoordinate::new(20, 7));
        step.set_parameter(&StepParameter::ThrowScatter(true));
        step.set_parameter(&StepParameter::PassDeviates(true));
        let mut rng = GameRng::new(5);
        let (direction_roll, distance_roll) = (rng.d8(), rng.d6());
        let direction = Direction::for_roll(direction_roll).unwrap();
        let (x, y) = scatter_coordinate(13, 7, direction, distance_roll);
        let out = step.start(&mut game, &mut GameRng::new(5));
        assert!(game.report_list.has_report(ReportId::PASS_DEVIATE));
        assert_eq!(coordinates(&out).first().copied().flatten(), Some(FieldCoordinate::new(x, y)));
    }
}
