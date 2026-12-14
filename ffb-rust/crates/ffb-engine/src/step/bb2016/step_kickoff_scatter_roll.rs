/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepKickoffScatterRoll` (BB2016).
///
/// Rolls the kickoff scatter direction and distance, applies the Kick skill (halves scatter
/// distance by integer division), and sets the ball coordinate for the subsequent
/// catch/touchback.
///
/// BB2016 Kick skill halves `fScatterDistance` (integer division, same as BB2020).
/// `findKickingPlayer()` prefers players in CENTER_FIELD bounds with `canReduceKickDistance`,
/// falling back to the frontmost center-field player, then a random on-field player.
///
/// Expects stepParameter KICKOFF_START_COORDINATE from preceding step.
/// Sets stepParameter KICKING_PLAYER_COORDINATE for all steps on the stack.
/// Sets stepParameter KICKOFF_BOUNDS for all steps on the stack.
/// Sets stepParameter TOUCHBACK for all steps on the stack.
///
/// headless items:
///  - findKickingPlayer: full center-field / frontmost-player logic.
///  - UtilServerDialog.showDialog for Kick choice.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2016.StepKickoffScatterRoll`.
use ffb_model::enums::{Direction, SkillId};
use ffb_model::model::skill_use::SkillUse;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_kickoff_scatter::ReportKickoffScatter;
use ffb_model::events::GameEvent;
use ffb_model::report::report_skill_use::ReportSkillUse;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

pub struct StepKickoffScatterRoll {
    /// Java: fKickoffStartCoordinate
    pub kickoff_start_coordinate: Option<FieldCoordinate>,
    /// Java: fUseKickChoice — None = dialog pending; Some = answered.
    pub use_kick_choice: Option<bool>,
    /// Java: fScatterDirection
    pub scatter_direction: Option<Direction>,
    /// Java: fScatterDistance
    pub scatter_distance: i32,
    /// Raw d8 roll for scatter direction (stored in Phase 1 for use in Phase 2 report).
    pub scatter_direction_roll: i32,
    /// Java: fKickingPlayerCoordinate
    pub kicking_player_coordinate: Option<FieldCoordinate>,
    /// Java: fKickoffBounds
    pub kickoff_bounds: Option<FieldCoordinateBounds>,
    /// Java: fTouchback
    pub touchback: bool,
    /// The kicker shown DialogKickSkillParameter (Java `kickingPlayer`), for the skill report.
    pub kicking_player_id: Option<String>,
}

impl StepKickoffScatterRoll {
    pub fn new() -> Self {
        Self {
            kickoff_start_coordinate: None,
            use_kick_choice: None,
            scatter_direction: None,
            scatter_distance: 0,
            scatter_direction_roll: 0,
            kicking_player_coordinate: None,
            kickoff_bounds: None,
            touchback: false,
            kicking_player_id: None,
        }
    }
}

impl Default for StepKickoffScatterRoll {
    fn default() -> Self { Self::new() }
}

impl Step for StepKickoffScatterRoll {
    fn id(&self) -> StepId { StepId::KickoffScatterRoll }

    /// Java bb2016 `StepKickoffScatterRoll.toJsonValue` (:228-240); `useKickChoice` is a Java
    /// `Boolean` (absent while null), `scatterDistance` a primitive int.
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

    /// Java bb2016 `StepKickoffScatterRoll.initFrom` (:243-257): KICKOFF_START_COORDINATE,
    /// USE_KICK_CHOICE (a Boolean), SCATTER_DIRECTION, SCATTER_DISTANCE,
    /// KICKING_PLAYER_COORDINATE, KICKOFF_BOUNDS (assigned only when present, :252), TOUCHBACK.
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
        // Java: CLIENT_USE_SKILL with canReduceKickDistance → sets fUseKickChoice
        // (Java reports the skill use at the end of executeStep, after the scatter report.)
        if let Action::UseSkill { use_skill, .. } = action {
            if self.use_kick_choice.is_none() {
                self.use_kick_choice = Some(*use_skill);
            }
        }
        self.execute_step(game, rng)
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
            None => return StepOutcome::next(),
        };

        // Java Phase 1: if (fUseKickChoice == null) — roll scatter direction & distance
        if self.scatter_direction.is_none() {
            // Java: `Player<?> kickingPlayer = findKickingPlayer();` is the FIRST line of
            // executeStep, BEFORE the scatter dice — and its no-centre-field fallback ROLLS a
            // die (`DiceRoller.randomPlayer` = rollDice(n)). This used to read the acting
            // player instead and never rolled: invisible for as long as every formation had a
            // player in the centre field, which the canonical setup always did. The heuristic
            // setup can put a short-handed kicking team entirely on the LOS and in the wide
            // zones (chaos bb2016 seed 35: 3 on the LOS + 4 wide), and from that kickoff on the
            // two engines read different scatter dice.
            let kicking_player = Self::find_kicking_player(game, rng);

            let dir_roll = rng.roll_scatter_direction();
            let direction = Direction::for_roll(dir_roll).unwrap_or(Direction::North);
            // Java: rollScatterDistance() is rollDice(6) — a plain d6 (1-6), NOT a d8.
            let distance = rng.d6();

            self.scatter_direction = Some(direction);
            self.scatter_distance = distance;
            self.scatter_direction_roll = dir_roll;

            // Java :124-127: the scatter is reported here, on the full distance, BEFORE the Kick
            // dialog -- not after the answer with the halved distance.
            game.report_list.add(ReportKickoffScatter::new(
                start.step(direction, distance),
                direction,
                dir_roll,
                distance,
            ));

            // Java: kicking player coordinate; the (0,7)/(25,7) stub when nobody is on the field.
            let default_kicker = if game.home_playing {
                FieldCoordinate::new(0, 7)
            } else {
                FieldCoordinate::new(25, 7)
            };
            self.kicking_player_coordinate = Some(
                kicking_player
                    .as_deref()
                    .and_then(|id| game.field_model.player_coordinate(id))
                    .unwrap_or(default_kicker),
            );

            // Java: a kicker with canReduceKickDistance standing in its CENTER_FIELD gets
            // DialogKickSkillParameter and the step waits for CLIENT_USE_SKILL; otherwise
            // fUseKickChoice = false. This used to auto-decline with no prompt, which left Java
            // waiting on a dialog the harness never answered (star tier: Dolfar Longstride).
            let center = if game.home_playing {
                FieldCoordinateBounds::CENTER_FIELD_HOME
            } else {
                FieldCoordinateBounds::CENTER_FIELD_AWAY
            };
            let kick_dialog = kicking_player.as_deref()
                .filter(|id| game.player(id).map(|p| p.has_skill_property(
                    ffb_model::model::property::named_properties::NamedProperties::CAN_REDUCE_KICK_DISTANCE)).unwrap_or(false))
                .filter(|id| game.field_model.player_coordinate(id).map(|c| center.is_in_bounds(c)).unwrap_or(false))
                .map(str::to_string);
            if let Some(pid) = kick_dialog {
                self.kicking_player_id = Some(pid.clone());
                // Java :135-138: `showDialog(new DialogKickSkillParameter(kickerId, ballCoordinateEnd,
                // ballCoordinateEndWithKick), false)`, the end square on half the distance.
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::KickSkill(
                        ffb_model::dialog::dialog_kick_skill_parameter::DialogKickSkillParameter {
                            player_id: Some(pid.clone()),
                            ball_coordinate: Some(start.step(direction, distance)),
                            ball_coordinate_with_kick: Some(start.step(direction, distance / 2)),
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::KickSkill { player_id: pid });
            }
            self.use_kick_choice = Some(false);
        }

        // Java Phase 2: if (fUseKickChoice != null) — apply scatter
        if let (Some(direction), Some(use_kick)) = (self.scatter_direction, self.use_kick_choice) {
            // BB2016: halve scatter distance (integer div) when Kick skill used
            let distance = if use_kick { self.scatter_distance / 2 } else { self.scatter_distance };

            let ball_end = start.step(direction, distance);

            // Java: walk back along scatter path until on field
            let mut d = distance;
            let mut last_valid = ball_end;
            while !FieldCoordinateBounds::FIELD.is_in_bounds(last_valid) {
                d -= 1;
                if d < 0 {
                    last_valid = start;
                    break;
                }
                last_valid = start.step(direction, d);
            }

            game.field_model.ball_in_play = false;
            game.field_model.ball_coordinate = Some(last_valid);
            game.field_model.ball_moving = true;

            // Java: determine kickoff bounds (receiving half)
            let receiving_half = if game.home_playing {
                FieldCoordinateBounds::HALF_AWAY
            } else {
                FieldCoordinateBounds::HALF_HOME
            };

            self.kickoff_bounds = if receiving_half.is_in_bounds(ball_end) {
                Some(receiving_half)
            } else {
                None
            };
            self.touchback = self.kickoff_bounds.is_none();
            // Java: game.getFieldModel().setOutOfBounds(touchback)
            game.field_model.out_of_bounds = self.touchback;

            // Java :175-178: `if (fUseKickChoice && skillReduceKickDistance != null)` report the
            // halved scatter, after the scatter report of phase 1.
            if use_kick {
                game.report_list.add(ReportSkillUse::new(
                    self.kicking_player_id.clone(),
                    SkillId::Kick,
                    true,
                    SkillUse::HALVE_KICKOFF_SCATTER,
                ));
            }

            let kicking_coord = self.kicking_player_coordinate.unwrap_or(FieldCoordinate::new(0, 7));
            let touchback = self.touchback;

            return StepOutcome::next()
                // Coverage: mirrors the bb2020/bb2025 twins; BB2016 runs this step instead and so
                // reported zero kickoff scatters. Report-only: no state, no dice.
                .with_event(GameEvent::KickoffScatter {
                    start: kicking_coord,
                    direction: self.scatter_direction_roll,
                    distance: self.scatter_distance,
                })
                .publish(StepParameter::KickingPlayerCoordinate(kicking_coord))
                .publish(StepParameter::KickoffBounds(
                    self.kickoff_bounds.unwrap_or(FieldCoordinateBounds::FIELD),
                ))
                .publish(StepParameter::Touchback(touchback));
        }

        // Dialog pending
        StepOutcome::cont()
    }

    /// Java `findKickingPlayer()`, 1:1: walk the kicking team in roster order; a centre-field
    /// player with `canReduceKickDistance` wins outright, otherwise the centre-field player
    /// nearest the kicking team's own endzone (strict comparison, so the first of equals stays);
    /// with nobody in the centre field, `DiceRoller.randomPlayer(playersOnField)` — one die of
    /// `playersOnField.length` sides — picks any player standing on the pitch. `None` only when
    /// the kicking team has no player on the pitch at all.
    fn find_kicking_player(game: &Game, rng: &mut GameRng) -> Option<String> {
        use ffb_model::model::property::named_properties::NamedProperties;
        let home = game.home_playing;
        let kicking_team = if home { &game.team_home } else { &game.team_away };
        let center = if home {
            FieldCoordinateBounds::CENTER_FIELD_HOME
        } else {
            FieldCoordinateBounds::CENTER_FIELD_AWAY
        };
        let mut kicking: Option<(&str, FieldCoordinate)> = None;
        let mut on_field: Vec<&str> = Vec::new();
        for p in &kicking_team.players {
            let Some(c) = game.field_model.player_coordinate(&p.id) else { continue };
            if !c.is_box_coordinate() {
                on_field.push(&p.id);
            }
            if center.is_in_bounds(c) {
                if p.has_skill_property(NamedProperties::CAN_REDUCE_KICK_DISTANCE) {
                    kicking = Some((&p.id, c));
                    break;
                }
                match kicking {
                    Some((_, kc)) => {
                        if (home && c.x < kc.x) || (!home && c.x > kc.x) {
                            kicking = Some((&p.id, c));
                        }
                    }
                    None => kicking = Some((&p.id, c)),
                }
            }
        }
        if let Some((id, _)) = kicking {
            return Some(id.to_string());
        }
        if on_field.is_empty() {
            return None;
        }
        let idx = rng.die(on_field.len() as u32) - 1;
        Some(on_field[idx as usize].to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2016 StepKickoffScatterRoll.initFrom (:243-257) reads back what toJsonValue
    /// (:228-240) writes.
    #[test]
    fn json_round_trip_restores_the_fields() {
        let rules = ffb_model::enums::Rules::Bb2016;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(6, 7));
        step.use_kick_choice = Some(true);
        step.scatter_direction = Some(Direction::Northeast);
        step.scatter_distance = 4;
        step.kicking_player_coordinate = Some(FieldCoordinate::new(12, 7));
        step.kickoff_bounds = Some(FieldCoordinateBounds::HALF_HOME);
        step.touchback = true;
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepKickoffScatterRoll::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert_eq!(back.use_kick_choice, Some(true));
        assert_eq!(back.scatter_direction, Some(Direction::Northeast));
        assert_eq!(back.scatter_distance, 4);
        assert_eq!(back.kickoff_bounds, Some(FieldCoordinateBounds::HALF_HOME));
        assert!(back.touchback);
    }
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn no_start_coord_returns_next_step() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRoll::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn publishes_touchback_parameter() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(_))));
    }

    #[test]
    fn publishes_kicking_player_coordinate() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickingPlayerCoordinate(_))));
    }

    #[test]
    fn publishes_kickoff_bounds() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickoffBounds(_))));
    }

    /// Java's `findKickingPlayer()` rolls `randomPlayer(playersOnField)` when nobody of the
    /// kicking team stands in the centre field — one die of as many sides as there are
    /// players on the pitch, BEFORE the scatter d8/d6. Three on the LOS and four in the wide
    /// zones is exactly that board (chaos bb2016 seed 35), and the two engines must consume
    /// the same number of dice through it.
    #[test]
    fn no_centre_field_kicker_rolls_the_random_player_die() {
        use ffb_model::model::player::Player;
        let mut home = test_team("home", 0);
        for nr in 1..=7 {
            home.players.push(Player {
                id: format!("home_{nr:02}"),
                nr,
                movement: 6,
                strength: 3,
                agility: 3,
                armour: 8,
                ..Default::default()
            });
        }
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2016);
        game.home_playing = true;
        for (id, c) in [
            ("home_01", (12, 6)), ("home_02", (12, 7)), ("home_03", (12, 8)),
            ("home_04", (10, 3)), ("home_05", (9, 3)), ("home_06", (10, 11)), ("home_07", (9, 11)),
        ] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(c.0, c.1));
        }
        let mut rng = GameRng::new(35);
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(19, 7));
        step.start(&mut game, &mut rng);
        assert_eq!(rng.call_count, 3, "random player d7, then scatter d8 and d6");
        let kc = step.kicking_player_coordinate.unwrap();
        assert!(game.field_model.player_at(kc).is_some(), "the kicker is a player on the pitch");

        // With centre-field players the pick is deterministic (the deepest one) and no die is
        // spent on it.
        game.field_model.set_player_coordinate("home_07", FieldCoordinate::new(8, 7));
        game.field_model.set_player_coordinate("home_06", FieldCoordinate::new(5, 7));
        let mut rng = GameRng::new(35);
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(19, 7));
        step.start(&mut game, &mut rng);
        assert_eq!(rng.call_count, 2, "scatter d8 and d6 only");
        assert_eq!(
            step.kicking_player_coordinate,
            Some(FieldCoordinate::new(5, 7)),
            "home kicks: the smallest x wins"
        );
    }

    #[test]
    fn sets_ball_moving() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn use_kick_choice_halves_distance() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.scatter_direction = Some(Direction::North);
        step.scatter_distance = 8;
        step.use_kick_choice = Some(true); // halved → 4
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2016 StepKickoffScatterRoll:124-178: the scatter is reported when it is rolled, on
    /// the full distance and before the Kick dialog; an accepted Kick adds its skill use at the
    /// end, after it (high_elf_sk bb2016: Rust reported them the other way round).
    #[test]
    fn the_scatter_report_comes_before_the_kick_skill_use() {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let mut home = test_team("home", 0);
        home.players.push(Player {
            id: "kicker".into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Kick, value: None }],
            ..Default::default()
        });
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2016);
        game.home_playing = true;
        game.field_model.set_player_coordinate("kicker", FieldCoordinate::new(8, 7));
        let start = FieldCoordinate::new(19, 7);
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(start);
        let out = step.start(&mut game, &mut GameRng::new(5));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::KickSkill { .. })));
        let ids: Vec<ReportId> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![ReportId::KICKOFF_SCATTER], "reported before the dialog is answered");
        let full_end = start.step(step.scatter_direction.unwrap(), step.scatter_distance);
        let json = game.report_list.get_reports()[0].to_json().expect("json");
        assert_eq!(json["ballCoordinateEnd"], serde_json::json!([full_end.x, full_end.y]), "the full distance");
        // Java :135-138: the DialogKickSkillParameter is on the game, full and halved end squares.
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::KickSkill(p)) => {
                assert_eq!(p.player_id.as_deref(), Some("kicker"));
                assert_eq!(p.ball_coordinate, Some(full_end));
                let half_end = start.step(step.scatter_direction.unwrap(), step.scatter_distance / 2);
                assert_eq!(p.ball_coordinate_with_kick, Some(half_end));
            }
            other => panic!("expected the KickSkill dialog on the game, got {other:?}"),
        }

        step.handle_command(&Action::UseSkill { skill_id: SkillId::Kick, use_skill: true }, &mut game, &mut GameRng::new(5));
        let ids: Vec<ReportId> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![ReportId::KICKOFF_SCATTER, ReportId::SKILL_USE]);
    }

    #[test]
    fn set_parameter_kickoff_start_coord_accepted() {
        let mut step = StepKickoffScatterRoll::new();
        let coord = FieldCoordinate::new(12, 7);
        assert!(step.set_parameter(&StepParameter::KickoffStartCoordinate(coord)));
        assert_eq!(step.kickoff_start_coordinate, Some(coord));
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepKickoffScatterRoll::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn adds_kickoff_scatter_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let _ = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::KICKOFF_SCATTER));
    }

    #[test]
    fn scatter_distance_is_a_d6_roll_not_d8() {
        // Java: DiceRoller.rollScatterDistance() = rollDice(6) — a plain d6 (1-6).
        // Before the fix, the Rust code used rng.d8() (1-8), which could produce an
        // out-of-range distance of 7 or 8 that Java's scatter table can never produce.
        for seed in 0u64..500 {
            let mut game = make_game();
            game.home_playing = true;
            let mut step = StepKickoffScatterRoll::new();
            step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
            step.start(&mut game, &mut GameRng::new(seed));
            assert!(
                (1..=6).contains(&step.scatter_distance),
                "scatter_distance must be a d6 roll (1-6), got {} for seed {}",
                step.scatter_distance, seed
            );
        }
    }

    #[test]
    fn scatter_direction_roll_stored_in_phase1() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRoll::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(42));
        assert!(step.scatter_direction_roll > 0, "scatter_direction_roll should be non-zero after phase 1");
    }
}
