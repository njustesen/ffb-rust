use ffb_model::enums::Direction;
use ffb_model::enums::SkillId;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::mixed::report_event::ReportEvent;
use ffb_model::report::report_id::ReportId;
use ffb_model::report::report_kickoff_scatter::ReportKickoffScatter;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Variant of `StepKickoffScatterRoll` that rolls direction + distance **first**,
/// then shows a dialog asking the kicking coach whether to use the Kick skill to
/// halve the scatter distance.  If no Kick skill is present the dialog is skipped
/// and execution proceeds identically to `StepKickoffScatterRoll`.
///
/// Publishes (same contract as `StepKickoffScatterRoll`):
///  - `KickingPlayerCoordinate`
///  - `KickoffBounds`
///  - `Touchback`
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.kickoff.StepKickoffScatterRollAskAfter`.
pub struct StepKickoffScatterRollAskAfter {
    /// Java: fKickoffStartCoordinate — set by preceding StepKickoff.
    pub kickoff_start_coordinate: Option<FieldCoordinate>,
    /// Java: fUseKickChoice — None until the coach responds (or skill is absent).
    pub use_kick_choice: Option<bool>,
    /// Java: fScatterDirection — rolled d8.
    pub scatter_direction: Option<Direction>,
    /// Java: fScatterDistance — rolled d6 (raw, before Kick halving).
    pub scatter_distance: i32,
    /// Java: fKickingPlayerCoordinate — published downstream.
    pub kicking_player_coordinate: Option<FieldCoordinate>,
    /// Kicking player id, derived from findKickingPlayer(); used to check for the Kick
    /// skill (canReduceKickDistance) and to report skill use.
    pub kicking_player_id: Option<String>,
    /// Java: fKickoffBounds — receiving half or None → touchback.
    pub kickoff_bounds: Option<FieldCoordinateBounds>,
    /// Java: fTouchback.
    pub touchback: bool,
    /// The direction roll of phase 1, kept for the KickoffScatter coverage event (not a Java
    /// field: Java's report carries it, and phase 2 may run on a later call).
    pub scatter_direction_roll: i32,
}

impl StepKickoffScatterRollAskAfter {
    pub fn new() -> Self {
        Self {
            kickoff_start_coordinate: None,
            use_kick_choice: None,
            scatter_direction: None,
            scatter_distance: 0,
            kicking_player_coordinate: None,
            kicking_player_id: None,
            kickoff_bounds: None,
            touchback: false,
            scatter_direction_roll: 0,
        }
    }
}

impl Default for StepKickoffScatterRollAskAfter {
    fn default() -> Self { Self::new() }
}

impl Step for StepKickoffScatterRollAskAfter {
    fn id(&self) -> StepId { StepId::KickoffScatterRollAskAfter }

    /// Java `toJsonValue` (bb2025/kickoff/StepKickoffScatterRollAskAfter.java:216-228):
    /// KICKOFF_START_COORDINATE, USE_KICK_CHOICE (Boolean, absent while null), SCATTER_DIRECTION
    /// (Direction name), SCATTER_DISTANCE (primitive int), KICKING_PLAYER_COORDINATE,
    /// KICKOFF_BOUNDS only when set, TOUCHBACK. `kicking_player_id` and `scatter_direction_roll`
    /// are Rust-only and not written.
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

    /// Java `initFrom` (bb2025/kickoff/StepKickoffScatterRollAskAfter.java:231-245).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.kickoff_start_coordinate = j.coordinate("kickoffStartCoordinate");
        self.use_kick_choice = j.opt_bool("useKickChoice");
        self.scatter_direction = j.opt_str("scatterDirection").and_then(|d| Direction::from_name(&d));
        self.scatter_distance = j.i32("scatterDistance");
        self.kicking_player_coordinate = j.coordinate("kickingPlayerCoordinate");
        self.kickoff_bounds = obj.get("kickoffBounds").and_then(|b| {
            let b = crate::step::step_json::JsonIn(b.as_object()?);
            Some(FieldCoordinateBounds { top_left: b.coordinate("topLeft")?, bottom_right: b.coordinate("bottomRight")? })
        });
        self.touchback = j.bool("touchback");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java CLIENT_USE_SKILL with canReduceKickDistance: capture the choice.
        // Java :90-102: only that command is EXECUTE_STEP. Any other command (or a CLIENT_USE_SKILL
        // of another skill) stays UNHANDLED_COMMAND -- `executeStep()` does not run, so the
        // kick-off is not resolved without the coach's Kick answer.
        if let Action::UseSkill { skill_id, use_skill } = action {
            if skill_id.has_property_in(game.rules, NamedProperties::CAN_REDUCE_KICK_DISTANCE) {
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

impl StepKickoffScatterRollAskAfter {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let start = match self.kickoff_start_coordinate {
            Some(c) => c,
            None => return StepOutcome::cont(),
        };

        // ── Phase 1: roll direction + raw distance (once) ────────────────────
        if self.scatter_direction.is_none() {
            let dir_roll = rng.roll_scatter_direction();
            self.scatter_direction_roll = dir_roll;
            self.scatter_direction = Direction::for_roll(dir_roll);
            self.scatter_distance = rng.d6();

            // Determine kicking player: Java findKickingPlayer() — first filter the
            // kicking team's players in CENTER_FIELD bounds; if none are there, fall
            // back to LOS bounds. Among the resulting candidates, prefer one with the
            // canReduceKickDistance (Kick) skill, else the first candidate.
            let (center_bounds, los_bounds) = if game.home_playing {
                (FieldCoordinateBounds::CENTER_FIELD_HOME, FieldCoordinateBounds::LOS_HOME)
            } else {
                (FieldCoordinateBounds::CENTER_FIELD_AWAY, FieldCoordinateBounds::LOS_AWAY)
            };
            let kicking_team = game.active_team();
            let center_players: Vec<(String, FieldCoordinate)> = kicking_team.players.iter()
                .filter_map(|p| {
                    let coord = game.field_model.player_coordinate(&p.id)?;
                    center_bounds.is_in_bounds(coord).then_some((p.id.clone(), coord))
                })
                .collect();
            let players_on_field = if center_players.is_empty() {
                kicking_team.players.iter()
                    .filter_map(|p| {
                        let coord = game.field_model.player_coordinate(&p.id)?;
                        los_bounds.is_in_bounds(coord).then_some((p.id.clone(), coord))
                    })
                    .collect::<Vec<_>>()
            } else {
                center_players
            };
            let found = players_on_field.iter()
                .find(|(id, _)| {
                    game.player(id)
                        .map(|p| p.has_skill_property(NamedProperties::CAN_REDUCE_KICK_DISTANCE))
                        .unwrap_or(false)
                })
                .or_else(|| players_on_field.first())
                .cloned();

            let default_kicker = if game.home_playing {
                FieldCoordinate::new(0, 7)
            } else {
                FieldCoordinate::new(25, 7)
            };
            match found {
                Some((id, coord)) => {
                    self.kicking_player_id = Some(id);
                    self.kicking_player_coordinate = Some(coord);
                }
                None => {
                    self.kicking_player_id = None;
                    self.kicking_player_coordinate = Some(default_kicker);
                }
            }

            // Java: getResult().addReport(new ReportKickoffScatter(ballCoordinateEnd, fScatterDirection, rollScatterDirection, fScatterDistance))
            let ball_end_report = start.step(self.scatter_direction.unwrap_or(Direction::North), self.scatter_distance);
            game.report_list.add(ReportKickoffScatter::new(
                ball_end_report,
                self.scatter_direction.unwrap_or(Direction::North),
                dir_roll,
                self.scatter_distance,
            ));

            // Java: if kicking player has canReduceKickDistance, show DialogKickSkillParameter
            // and wait for the coach's choice; otherwise fUseKickChoice = false immediately.
            let has_kick = self.kicking_player_id.as_deref()
                .and_then(|pid| game.player(pid))
                .map(|p| p.has_skill_property(NamedProperties::CAN_REDUCE_KICK_DISTANCE))
                .unwrap_or(false);
            if has_kick {
                // Java: showDialog(DialogKickSkillParameter) and wait for CLIENT_USE_SKILL. This was
                // a bare cont() with NO prompt -- the stall shape -- reached as soon as a Kick
                // kicker stands in the centre field (star tier: Dolfar Longstride).
                // Java: ballCoordinateEndWithKick = findScatterCoordinate(start, dir, ceil(dist / 2));
                //       showDialog(new DialogKickSkillParameter(kicker, ballCoordinateEnd, ballCoordinateEndWithKick), false)
                let dir = self.scatter_direction.unwrap_or(Direction::North);
                let ball_end_with_kick = start.step(dir, (self.scatter_distance as f64 / 2.0).ceil() as i32);
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::KickSkill(
                        ffb_model::dialog::dialog_kick_skill_parameter::DialogKickSkillParameter {
                            player_id: self.kicking_player_id.clone(),
                            ball_coordinate: Some(ball_end_report),
                            ball_coordinate_with_kick: Some(ball_end_with_kick),
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::KickSkill {
                    player_id: self.kicking_player_id.clone().unwrap_or_default(),
                });
            }
            self.use_kick_choice = Some(false);
        }

        // ── Phase 2: resolve final distance and place ball ───────────────────
        let direction = match self.scatter_direction {
            Some(d) => d,
            None => Direction::North,
        };
        let use_kick = self.use_kick_choice.unwrap_or(false);
        // Java: Math.ceil(fScatterDistance / 2.0) when Kick is used.
        let distance = if use_kick {
            (self.scatter_distance as f64 / 2.0).ceil() as i32
        } else {
            self.scatter_distance
        };

        let ball_end = start.step(direction, distance);

        // Java: if (fUseKickChoice && skillReduceKickDistance != null) { addReport(ReportSkillUse(...)) }
        if use_kick {
            if let Some(pid) = self.kicking_player_id.clone() {
                let has_kick = game.player(&pid)
                    .map(|p| p.has_skill_property(NamedProperties::CAN_REDUCE_KICK_DISTANCE))
                    .unwrap_or(false);
                if has_kick {
                    game.report_list.add(ReportSkillUse::new(
                        Some(pid),
                        SkillId::Kick,
                        true,
                        SkillUse::HALVE_KICKOFF_SCATTER,
                    ));
                }
            }
        }

        // Walk back until the ball is on the field.
        let mut dist_walk = distance;
        let mut last_valid = ball_end;
        while !FieldCoordinateBounds::FIELD.is_in_bounds(last_valid) {
            dist_walk -= 1;
            last_valid = start.step(direction, dist_walk);
            if dist_walk < 0 {
                last_valid = start;
                break;
            }
        }

        game.field_model.ball_in_play = false;
        game.field_model.ball_coordinate = Some(last_valid);
        game.field_model.ball_moving = true;

        // ── Determine kickoff bounds and touchback ────────────────────────────
        let receiving_half = if game.home_playing {
            FieldCoordinateBounds::HALF_AWAY
        } else {
            FieldCoordinateBounds::HALF_HOME
        };

        if receiving_half.is_in_bounds(ball_end) {
            self.kickoff_bounds = Some(receiving_half);
        } else {
            self.kickoff_bounds = None;
        }
        self.touchback = self.kickoff_bounds.is_none();
        // Java: if (fTouchback) getResult().addReport(new ReportEvent("The ball lands out of bounds -> TOUCHBACK!!"))
        if self.touchback {
            // Java :174 setOutOfBounds(true) (FUMBBL 1964279).
            game.field_model.out_of_bounds = true;
            game.report_list.add(ReportEvent::new(Some("The ball lands out of bounds -> TOUCHBACK!!".into())));
        }

        // ── Publish ────────────────────────────────────────────────────────────
        let kicking_coord = self.kicking_player_coordinate.unwrap();
        let touchback = self.touchback;
        let bounds = self.kickoff_bounds;

        // The ReportKickoffScatter's coverage event, as StepKickoffScatterRoll raises it (bb2025
        // askForKickAfterRoll human_sk: 0 events for 2-4 reports per game).
        let mut outcome = StepOutcome::next()
            .with_event(ffb_model::events::GameEvent::KickoffScatter {
                start: kicking_coord,
                direction: self.scatter_direction_roll,
                distance,
            })
            .publish(StepParameter::KickingPlayerCoordinate(kicking_coord))
            .publish(StepParameter::Touchback(touchback));
        if let Some(b) = bounds {
            outcome = outcome.publish(StepParameter::KickoffBounds(b));
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn start_without_start_coordinate_returns_cont() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn start_with_coordinate_returns_next_step() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java StepKickoffScatterRollAskAfter adds ReportKickoffScatter like StepKickoffScatterRoll;
    /// its coverage event goes with the outcome as the plain step's does (askForKickAfterRoll
    /// gate: the event was never raised).
    #[test]
    fn the_scatter_report_has_its_event() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.events.iter()
            .filter(|e| matches!(e, ffb_model::events::GameEvent::KickoffScatter { .. })).count(), 1);
    }

    #[test]
    fn publishes_kicking_coord_and_touchback() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickingPlayerCoordinate(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(_))));
    }

    /// Java StepKickoffScatterRollAskAfter :173-176: on a touchback the field model goes out of
    /// bounds (`setOutOfBounds(true)`), as in StepKickoffScatterRoll :163 (FUMBBL 1964279).
    #[test]
    fn a_touchback_sets_the_ball_out_of_bounds() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepKickoffScatterRollAskAfter::new();
        // A kick from the kicking team's own half never reaches HALF_AWAY: always a touchback.
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(1, 7));
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(true))), "{out:?}");
        assert!(game.field_model.out_of_bounds);
    }

    #[test]
    fn ball_on_field_after_scatter() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(5));
        if let Some(c) = game.field_model.ball_coordinate {
            assert!(FieldCoordinateBounds::FIELD.is_in_bounds(c), "Ball off-field at {c:?}");
        }
    }

    /// Java `executeStep()`: when the kicking player has `canReduceKickDistance` (the
    /// Kick skill) and `fUseKickChoice` is still null, a `DialogKickSkillParameter` is
    /// shown and the step waits for the coach's answer instead of proceeding straight
    /// through with `fUseKickChoice = false`. Before the fix, this Rust step always
    /// hardcoded `use_kick_choice = Some(false)` on the first pass and never waited,
    /// so this test would have failed (asserting NextStep instead of Continue).
    #[test]
    fn kick_skill_player_waits_for_choice() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;

        let mut game = make_game();
        let p = Player {
            id: "kicker".into(), name: "kicker".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Kick, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        // LOS_HOME is x=12, y=4..=10 — within bounds for the home kicking team's search.
        game.field_model.set_player_coordinate("kicker", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("kicker", PlayerState::new(PS_STANDING));
        game.home_playing = true;

        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "player with Kick skill should wait for choice");
        assert_eq!(step.kicking_player_id.as_deref(), Some("kicker"));
    }

    /// NEVER_REACHED bb2025 dialog kickSkill. Java
    /// bb2025/kickoff/StepKickoffScatterRollAskAfter.java: the scatter is rolled first (:116-118)
    /// and reported (:122-123); a kicking player with canReduceKickDistance (:127) gets
    /// `DialogKickSkillParameter(kicker, ballEnd, ballEndWithKick)` with the halved distance
    /// rounded up (:128-132) and the step waits: fUseKickChoice stays null, so nothing is placed
    /// or published (:147). Only CLIENT_USE_SKILL of that skill is handled (:91-96); the answer
    /// places the ball at the full or the halved distance (:148-158), a used Kick is reported
    /// (:168-171), and the step publishes and goes on (:178-181). No further dice.
    #[test]
    fn a_kick_player_is_asked_after_the_roll_and_both_answers_place_the_ball() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        for use_kick in [true, false] {
            let mut game = make_game();
            let mut p = ffb_model::model::player::Player { id: "kicker".into(), ..Default::default() };
            p.starting_skills = vec![SkillWithValue { skill_id: SkillId::Kick, value: None }];
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("kicker", FieldCoordinate::new(12, 7));
            game.field_model.set_player_state("kicker", PlayerState::new(PS_STANDING));
            game.home_playing = true;
            let mut step = crate::step::driver::make_step_for(StepId::KickoffScatterRollAskAfter, Rules::Bb2025);
            assert!(step.type_name().contains("::bb2025::kickoff::step_kickoff_scatter_roll_ask_after::"), "{}", step.type_name());
            let start = FieldCoordinate::new(19, 7);
            step.set_parameter(&StepParameter::KickoffStartCoordinate(start));
            let mut rng = GameRng::new(3);

            let out = step.start(&mut game, &mut rng);
            assert_eq!(out.action, StepAction::Continue);
            assert_eq!(out.prompt, Some(ffb_model::prompts::AgentPrompt::KickSkill { player_id: "kicker".into() }));
            assert_eq!(rng.call_count, 2, "direction and distance (:116-118)");
            assert!(game.report_list.has_report(ReportId::KICKOFF_SCATTER));
            assert!(out.published.is_empty());
            assert!(game.field_model.ball_coordinate.is_none());
            let (full, halved) = match &game.dialog_parameter {
                Some(DialogParameter::KickSkill(d)) => {
                    assert_eq!(d.player_id.as_deref(), Some("kicker"));
                    (d.ball_coordinate.unwrap(), d.ball_coordinate_with_kick.unwrap())
                }
                other => panic!("no kickSkill dialog: {other:?}"),
            };
            assert_eq!(game.dialog_id, Some(DialogId::KICK_SKILL));
            // Both ends lie on one line from the start; the Kick end at ceil(distance / 2).
            let dist = |c: FieldCoordinate| (c.x - start.x).abs().max((c.y - start.y).abs());
            assert!((1..=6).contains(&dist(full)));
            assert_eq!(dist(halved), (dist(full) + 1) / 2);

            // :90-102 another command is not handled: the kick-off is not resolved without the answer.
            let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
            assert_eq!(out.action, StepAction::Continue);
            assert!(out.published.is_empty());
            assert!(game.field_model.ball_coordinate.is_none());
            let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Block, use_skill: true }, &mut game, &mut rng);
            assert_eq!(out.action, StepAction::Continue, ":93 another skill is not the Kick answer");
            assert!(game.field_model.ball_coordinate.is_none());

            let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Kick, use_skill: use_kick }, &mut game, &mut rng);
            assert_eq!(out.action, StepAction::NextStep);
            assert_eq!(rng.call_count, 2, "the answer rolls nothing");
            let end = if use_kick { halved } else { full };
            if FieldCoordinateBounds::FIELD.is_in_bounds(end) {
                assert_eq!(game.field_model.ball_coordinate, Some(end));
            }
            assert_eq!(game.report_list.has_report(ReportId::SKILL_USE), use_kick, ":168-171");
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::KickingPlayerCoordinate(c) if *c == FieldCoordinate::new(12, 7))));
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(_))));
        }
    }

    #[test]
    fn use_skill_action_sets_kick_choice() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        // Roll first (sets scatter_direction) but not use_kick_choice yet.
        // We can simulate by setting direction manually.
        step.scatter_direction = Some(Direction::East);
        step.scatter_distance = 4;
        step.kicking_player_coordinate = Some(FieldCoordinate::new(0, 7));
        let action = Action::UseSkill { skill_id: ffb_mechanics::skills::SkillId::Kick, use_skill: true };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // With use_kick=true and distance=4, effective distance = ceil(4/2) = 2.
        // Verify the step finished (returns NextStep).
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn report_kickoff_scatter_added_on_start() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::KICKOFF_SCATTER));
    }

    #[test]
    fn no_kickoff_scatter_report_without_start_coordinate() {
        let mut game = make_game();
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::KICKOFF_SCATTER));
    }

    /// Java StepKickoffScatterRollAskAfter.toJsonValue (:216-228) / initFrom (:231-245).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepKickoffScatterRollAskAfter::new();
        step.kickoff_start_coordinate = Some(FieldCoordinate::new(18, 7));
        step.use_kick_choice = Some(true);
        step.scatter_direction = Some(Direction::Northeast);
        step.scatter_distance = 4;
        step.kicking_player_coordinate = Some(FieldCoordinate::new(10, 7));
        step.kickoff_bounds = Some(FieldCoordinateBounds::HALF_HOME);
        step.touchback = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["kickoffStartCoordinate"], serde_json::json!([18, 7]));
        assert_eq!(obj["useKickChoice"], true);
        assert_eq!(obj["scatterDirection"], "Northeast");
        assert_eq!(obj["scatterDistance"], 4);
        assert_eq!(obj["kickingPlayerCoordinate"], serde_json::json!([10, 7]));
        assert_eq!(obj["kickoffBounds"], serde_json::json!({"topLeft": [0, 0], "bottomRight": [12, 14]}));
        assert_eq!(obj["touchback"], true);
        let mut back = StepKickoffScatterRollAskAfter::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.kickoff_start_coordinate, step.kickoff_start_coordinate);
        assert_eq!(back.use_kick_choice, Some(true));
        assert_eq!(back.scatter_direction, Some(Direction::Northeast));
        assert_eq!(back.scatter_distance, 4);
        assert_eq!(back.kicking_player_coordinate, step.kicking_player_coordinate);
        assert_eq!(back.kickoff_bounds, Some(FieldCoordinateBounds::HALF_HOME));
        assert!(back.touchback);
        let mut obj = serde_json::Map::new();
        StepKickoffScatterRollAskAfter::new().json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("useKickChoice") && !obj.contains_key("kickoffBounds"));
    }
}
