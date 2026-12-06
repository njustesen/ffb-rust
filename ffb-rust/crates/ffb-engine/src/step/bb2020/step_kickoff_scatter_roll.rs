use ffb_model::enums::Direction;
use ffb_model::events::GameEvent;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_event::ReportEvent;
use ffb_model::report::report_kickoff_scatter::ReportKickoffScatter;
use ffb_model::report::report_skill_use::ReportSkillUse;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.StepKickoffScatterRoll` (BB2020).
///
/// Differs from the BB2025 class:
/// - the direction (d8) and distance (d6) are rolled and reported BEFORE the Kick question;
/// - the question is a `DialogKickSkillParameter` (both landing squares), not a skill-use dialog;
/// - Kick halves the rolled distance (integer division) instead of rolling a d3;
/// - the skill-use report is written when the scatter is applied, not on the command;
/// - the Master Chef rolls happen here on the first kick-off of a half.
///
/// Expects stepParameter KICKOFF_START_COORDINATE to be set by a preceding step.
/// Sets stepParameter KICKING_PLAYER_COORDINATE for all steps on the stack.
/// Sets stepParameter KICKOFF_BOUNDS for all steps on the stack.
/// Sets stepParameter TOUCHBACK for all steps on the stack.
pub struct StepKickoffScatterRoll {
    /// Java: fKickoffStartCoordinate
    pub kickoff_start_coordinate: Option<FieldCoordinate>,
    /// Java: fUseKickChoice — None = not yet answered (dialog pending)
    pub use_kick_choice: Option<bool>,
    /// Java: fScatterDirection
    pub scatter_direction: Option<Direction>,
    /// Java: fScatterDistance
    pub scatter_distance: i32,
    /// Java: fKickingPlayerCoordinate
    pub kicking_player_coordinate: Option<FieldCoordinate>,
    /// Java: fKickoffBounds
    pub kickoff_bounds: Option<FieldCoordinateBounds>,
    /// Java: fTouchback
    pub touchback: bool,
    /// Raw D8 roll for direction (for event reporting)
    pub scatter_direction_roll: i32,
}

impl StepKickoffScatterRoll {
    pub fn new() -> Self {
        Self {
            kickoff_start_coordinate: None,
            use_kick_choice: None,
            scatter_direction: None,
            scatter_distance: 0,
            kicking_player_coordinate: None,
            kickoff_bounds: None,
            touchback: false,
            scatter_direction_roll: 0,
        }
    }
}

impl Default for StepKickoffScatterRoll {
    fn default() -> Self { Self::new() }
}

impl Step for StepKickoffScatterRoll {
    fn id(&self) -> StepId { StepId::KickoffScatterRoll }

    /// Java bb2020.StepKickoffScatterRoll `toJsonValue` (:222-234): KICKOFF_START_COORDINATE,
    /// USE_KICK_CHOICE (Boolean, absent while null), SCATTER_DIRECTION, SCATTER_DISTANCE,
    /// KICKING_PLAYER_COORDINATE, KICKOFF_BOUNDS when set, TOUCHBACK.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("kickoffStartCoordinate".into(), step_json::coordinate(self.kickoff_start_coordinate));
        if let Some(v) = self.use_kick_choice {
            obj.insert("useKickChoice".into(), v.into());
        }
        obj.insert("scatterDirection".into(), self.scatter_direction.map(|d| d.name()).into());
        obj.insert("scatterDistance".into(), self.scatter_distance.into());
        obj.insert("kickingPlayerCoordinate".into(), step_json::coordinate(self.kicking_player_coordinate));
        if let Some(b) = &self.kickoff_bounds {
            obj.insert("kickoffBounds".into(), step_json::bounds(b));
        }
        obj.insert("touchback".into(), self.touchback.into());
    }

    /// Java bb2020.StepKickoffScatterRoll `initFrom` (:237-251): KICKOFF_START_COORDINATE,
    /// USE_KICK_CHOICE (a Boolean), SCATTER_DIRECTION, SCATTER_DISTANCE,
    /// KICKING_PLAYER_COORDINATE, KICKOFF_BOUNDS (assigned only when present, :246), TOUCHBACK.
    /// The raw direction roll is not in Java's JSON.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.kickoff_start_coordinate = j.coordinate("kickoffStartCoordinate");
        self.use_kick_choice = j.opt_bool("useKickChoice");
        self.scatter_direction = j.opt_str("scatterDirection").and_then(|d| Direction::from_name(&d));
        self.scatter_distance = j.i32("scatterDistance");
        self.kicking_player_coordinate = j.coordinate("kickingPlayerCoordinate");
        if let Some(b) = crate::step::bb2016::json_bounds(obj, "kickoffBounds") {
            self.kickoff_bounds = Some(b);
        }
        self.touchback = j.bool("touchback");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL whose skill has canReduceKickDistance → fUseKickChoice, EXECUTE_STEP.
        // Any other command is UNHANDLED: the step keeps waiting.
        if let Action::UseSkill { skill_id, use_skill } = action {
            if skill_id.properties().contains(&NamedProperties::CAN_REDUCE_KICK_DISTANCE) {
                self.use_kick_choice = Some(*use_skill);
                return self.execute_step(game, rng);
            }
        }
        StepOutcome::cont()
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::KickoffStartCoordinate(v) => { self.kickoff_start_coordinate = Some(*v); true }
            _ => false,
        }
    }
}

impl StepKickoffScatterRoll {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let start = match self.kickoff_start_coordinate {
            Some(c) => c,
            None => return StepOutcome::cont(),
        };

        // Java: Player<?> kickingPlayer = findKickingPlayer();
        let kicking_player_id = Self::find_kicking_player_id(game);
        // Java: skillReduceKickDistance = kickingPlayer.getSkillWithProperty(canReduceKickDistance)
        let skill_reduce_kick_distance = kicking_player_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_REDUCE_KICK_DISTANCE));

        if self.use_kick_choice.is_none() {
            let roll_scatter_direction = rng.roll_scatter_direction();
            let direction = Direction::for_roll(roll_scatter_direction).unwrap_or(Direction::North);
            self.scatter_direction = Some(direction);
            self.scatter_direction_roll = roll_scatter_direction;
            self.scatter_distance = rng.d6();

            let ball_coordinate_end = start.step(direction, self.scatter_distance);
            game.report_list.add(ReportKickoffScatter::new(
                ball_coordinate_end,
                direction,
                roll_scatter_direction,
                self.scatter_distance,
            ));

            if let Some(kicker_id) = kicking_player_id.as_deref() {
                self.kicking_player_coordinate = game.field_model.player_coordinate(kicker_id);
                if skill_reduce_kick_distance.is_some() {
                    let ball_coordinate_end_with_kick = start.step(direction, self.scatter_distance / 2);
                    // Java: showDialog(new DialogKickSkillParameter(kickingPlayer.getId(),
                    //   ballCoordinateEnd, ballCoordinateEndWithKick), false)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::KickSkill(
                            ffb_model::dialog::dialog_kick_skill_parameter::DialogKickSkillParameter {
                                player_id: Some(kicker_id.to_string()),
                                ball_coordinate: Some(ball_coordinate_end),
                                ball_coordinate_with_kick: Some(ball_coordinate_end_with_kick),
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::KickSkill {
                        player_id: kicker_id.to_string(),
                    });
                } else {
                    self.use_kick_choice = Some(false);
                }
            } else {
                self.kicking_player_coordinate = Some(if game.home_playing {
                    FieldCoordinate::new(0, 7)
                } else {
                    FieldCoordinate::new(25, 7)
                });
                self.use_kick_choice = Some(false);
            }
        }

        let use_kick = match self.use_kick_choice {
            Some(v) => v,
            None => return StepOutcome::cont(),
        };
        let direction = self.scatter_direction.unwrap_or(Direction::North);

        // Java: int distance = fUseKickChoice ? fScatterDistance / 2 : fScatterDistance;
        let mut distance = if use_kick { self.scatter_distance / 2 } else { self.scatter_distance };
        let ball_coordinate_end = start.step(direction, distance);
        let mut last_valid_coordinate = ball_coordinate_end;
        while !FieldCoordinateBounds::FIELD.is_in_bounds(last_valid_coordinate) {
            distance -= 1;
            if distance < 0 {
                // Not reachable from a kick-off square on the pitch; Java would loop here.
                last_valid_coordinate = start;
                break;
            }
            last_valid_coordinate = start.step(direction, distance);
        }
        game.field_model.ball_in_play = false;
        game.field_model.ball_coordinate = Some(last_valid_coordinate);
        game.field_model.ball_moving = true;

        if game.home_playing && FieldCoordinateBounds::HALF_AWAY.is_in_bounds(ball_coordinate_end) {
            self.kickoff_bounds = Some(FieldCoordinateBounds::HALF_AWAY);
        }
        if !game.home_playing && FieldCoordinateBounds::HALF_HOME.is_in_bounds(ball_coordinate_end) {
            self.kickoff_bounds = Some(FieldCoordinateBounds::HALF_HOME);
        }
        self.touchback = self.kickoff_bounds.is_none();

        if use_kick {
            if let Some(skill) = skill_reduce_kick_distance {
                // Its SkillUse event is bridged from this report (FINISH_BACKLOG R2.2b).
                game.report_list.add(ReportSkillUse::new(
                    kicking_player_id.clone(),
                    skill,
                    true,
                    SkillUse::HALVE_KICKOFF_SCATTER,
                ));
            }
        }

        if self.touchback {
            game.field_model.out_of_bounds = true;
            game.report_list.add(ReportEvent::new(Some("The ball lands out of bounds -> TOUCHBACK!!".into())));
        }

        let kicking_coord = self.kicking_player_coordinate.unwrap_or(start);
        let mut outcome = StepOutcome::next()
            .with_event(GameEvent::KickoffScatter {
                start: kicking_coord,
                direction: self.scatter_direction_roll,
                distance,
            })
            .publish(StepParameter::KickingPlayerCoordinate(kicking_coord))
            .publish(StepParameter::Touchback(self.touchback));
        if let Some(b) = self.kickoff_bounds {
            outcome = outcome.publish(StepParameter::KickoffBounds(b));
        }

        // Java: if (half < 3 && turnDataHome.getTurnNr() == 0 && turnDataAway.getTurnNr() == 0)
        //   UtilServerGame.handleChefRolls(this, game) — the first kick-off of a half.
        if game.half < 3 && game.turn_data_home.turn_nr == 0 && game.turn_data_away.turn_nr == 0 {
            let events = crate::step::bb2025::start::step_master_chef::StepMasterChef::new()
                .handle_chef_rolls(game, rng);
            outcome = outcome.with_events(events);
        }
        outcome
    }

    /// Java: `findKickingPlayer` — the kicking team's players in CENTER_FIELD bounds (LOS bounds if
    /// there are none); among them the first with `canReduceKickDistance`, else the first.
    fn find_kicking_player_id(game: &Game) -> Option<String> {
        let kicking_team = game.active_team();
        let center_bounds = if game.home_playing {
            FieldCoordinateBounds::CENTER_FIELD_HOME
        } else {
            FieldCoordinateBounds::CENTER_FIELD_AWAY
        };
        let los_bounds = if game.home_playing {
            FieldCoordinateBounds::LOS_HOME
        } else {
            FieldCoordinateBounds::LOS_AWAY
        };

        let center_ids: Vec<String> = kicking_team.players.iter()
            .filter(|p| game.field_model.player_coordinate(&p.id)
                .map(|c| center_bounds.is_in_bounds(c))
                .unwrap_or(false))
            .map(|p| p.id.clone())
            .collect();

        let candidates: Vec<String> = if center_ids.is_empty() {
            kicking_team.players.iter()
                .filter(|p| game.field_model.player_coordinate(&p.id)
                    .map(|c| los_bounds.is_in_bounds(c))
                    .unwrap_or(false))
                .map(|p| p.id.clone())
                .collect()
        } else {
            center_ids
        };

        if candidates.is_empty() {
            return None;
        }

        for id in &candidates {
            if let Some(p) = game.player(id) {
                if p.has_skill_property(NamedProperties::CAN_REDUCE_KICK_DISTANCE) {
                    return Some(id.clone());
                }
            }
        }
        candidates.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2020 StepKickoffScatterRoll.initFrom (:237-251) reads back what toJsonValue
    /// (:222-234) writes.
    #[test]
    fn json_round_trip_restores_the_fields() {
        let rules = ffb_model::enums::Rules::Bb2020;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(6, 7));
        step.use_kick_choice = Some(false);
        step.scatter_direction = Some(Direction::Southwest);
        step.scatter_distance = 5;
        step.kicking_player_coordinate = Some(FieldCoordinate::new(12, 7));
        step.kickoff_bounds = Some(FieldCoordinateBounds::HALF_AWAY);
        step.touchback = true;
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepKickoffScatterRoll::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert_eq!(back.use_kick_choice, Some(false));
        assert_eq!(back.scatter_direction, Some(Direction::Southwest));
        assert_eq!(back.scatter_distance, 5);
        assert_eq!(back.kickoff_bounds, Some(FieldCoordinateBounds::HALF_AWAY));
        assert!(back.touchback);
    }
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, SkillId};
    use ffb_model::model::game::Game;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    fn add_kicker(game: &mut Game) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        game.team_home.players.push(Player {
            id: "kicker".into(), name: "kicker".into(), nr: 1,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Kick, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("kicker", FieldCoordinate::new(6, 7));
        game.field_model.set_player_state("kicker", PlayerState::new(PS_STANDING));
        game.home_playing = true;
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.StepKickoffScatterRoll`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::KickoffScatterRoll, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::step_kickoff_scatter_roll::"));
    }

    /// Java bb2020 :117-132: the d8 and the d6 are rolled and ReportKickoffScatter written BEFORE
    /// the DialogKickSkillParameter is shown.
    #[test]
    fn a_kick_player_is_asked_after_the_roll() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_kicker(&mut game);
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(19, 7));
        let mut rng = GameRng::new(3);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(&out.prompt, Some(ffb_model::prompts::AgentPrompt::KickSkill { player_id }) if player_id == "kicker"));
        assert_eq!(rng.call_count, 2, "direction and distance are rolled before the question");
        assert!(game.report_list.has_report(ReportId::KICKOFF_SCATTER));
        assert!(game.field_model.ball_coordinate.is_none(), "the ball is placed only after the answer");
    }

    /// Java bb2020 :148: `distance = fUseKickChoice ? fScatterDistance / 2 : fScatterDistance` — no
    /// further die — and :168 the skill-use report is written when the scatter is applied.
    #[test]
    fn using_kick_halves_the_rolled_distance_without_a_new_die() {
        use ffb_model::report::report_id::ReportId;
        for use_skill in [true, false] {
            let mut game = make_game();
            add_kicker(&mut game);
            // No Master Chef rolls in this test: not the first kick-off of the half.
            game.turn_data_home.turn_nr = 1;
            let mut step = StepKickoffScatterRoll::new();
            let start = FieldCoordinate::new(19, 7);
            step.kickoff_start_coordinate = Some(start);
            let mut rng = GameRng::new(3);
            step.start(&mut game, &mut rng);
            let rolled = step.scatter_distance;
            let direction = step.scatter_direction.unwrap();
            let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Kick, use_skill }, &mut game, &mut rng);
            assert_eq!(out.action, StepAction::NextStep);
            assert_eq!(rng.call_count, 2, "the answer rolls nothing");
            let expected = start.step(direction, if use_skill { rolled / 2 } else { rolled });
            if FieldCoordinateBounds::FIELD.is_in_bounds(expected) {
                assert_eq!(game.field_model.ball_coordinate, Some(expected));
            }
            assert_eq!(game.report_list.has_report(ReportId::SKILL_USE), use_skill);
        }
    }

    /// Java: a command that is not CLIENT_USE_SKILL for the Kick skill is unhandled.
    #[test]
    fn another_command_keeps_the_step_waiting() {
        let mut game = make_game();
        add_kicker(&mut game);
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(19, 7));
        let mut rng = GameRng::new(3);
        step.start(&mut game, &mut rng);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(rng.call_count, 2);
    }

    #[test]
    fn start_without_coordinate_returns_cont() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRoll::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn start_with_coordinate_returns_next_step() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_accepts_kickoff_start_coordinate() {
        let mut step = StepKickoffScatterRoll::new();
        let coord = FieldCoordinate::new(13, 7);
        assert!(step.set_parameter(&StepParameter::KickoffStartCoordinate(coord)));
        assert_eq!(step.kickoff_start_coordinate, Some(coord));
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn publishes_touchback_and_kicking_coordinate() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(42));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickingPlayerCoordinate(_))));
    }

    #[test]
    fn ball_placed_on_field_after_scatter() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(0));
        let coord = game.field_model.ball_coordinate.expect("ball placed");
        assert!(FieldCoordinateBounds::FIELD.is_in_bounds(coord), "Ball placed off-field at {:?}", coord);
    }

    #[test]
    fn chef_rolls_fire_on_the_very_first_kickoff_of_the_game() {
        // Java: gate is `game.getHalf() < 3 && turnDataHome.getTurnNr() == 0 && turnDataAway.getTurnNr() == 0`.
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;

        fn run(seed: u64) -> i32 {
            let mut game = make_game();
            game.turn_data_home.inducement_set.add_inducement(
                Inducement::new("masterChef", 2, vec![Usage::STEAL_REROLL]),
            );
            game.turn_data_away.rerolls = 3;
            let mut step = StepKickoffScatterRoll::new();
            step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
            step.start(&mut game, &mut GameRng::new(seed));
            game.turn_data_away.rerolls
        }

        let stolen_seed = (0u64..2000).find(|&s| run(s) < 3);
        assert!(stolen_seed.is_some(),
            "master chef rolls must fire on the game's first kickoff and steal an away re-roll");
    }

    #[test]
    fn touchback_state_consistent_with_bounds() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.touchback, step.kickoff_bounds.is_none());
    }
}
