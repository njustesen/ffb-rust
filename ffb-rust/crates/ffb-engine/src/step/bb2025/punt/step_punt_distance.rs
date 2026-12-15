use ffb_model::enums::{Direction, ReRollSource};
use ffb_model::report::bb2025::report_punt_distance::ReportPuntDistance;
use ffb_model::report::report_id::ReportId;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// Rolls d6 distance for a punt and advances the ball that many squares.
/// Publishes CatchScatterThrowInMode::CatchPunt or throws into crowd with ThrowIn.
/// Re-roll (skill/team) is supported via UseSkill/UseReRoll actions.
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.punt.StepPuntDistance`.
pub struct StepPuntDistance {
    pub direction: Option<Direction>,
    pub coordinate_from: Option<FieldCoordinate>,
    pub distance: i32,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepPuntDistance {
    pub fn new() -> Self {
        Self { direction: None, coordinate_from: None, distance: 0, re_rolled_action: None, re_roll_source: None }
    }
}

impl Default for StepPuntDistance {
    fn default() -> Self { Self::new() }
}

impl Step for StepPuntDistance {
    fn id(&self) -> StepId { StepId::PuntDistance }

    /// Java `toJsonValue` (bb2025/punt/StepPuntDistance.java:164-170) after
    /// AbstractStepWithReRoll's keys: DIRECTION (name), DISTANCE (primitive int), COORDINATE_FROM.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("direction".into(), self.direction.map(|d| d.name()).into());
        obj.insert("distance".into(), self.distance.into());
        obj.insert("coordinateFrom".into(), crate::step::step_json::coordinate(self.coordinate_from));
    }

    /// Java `initFrom` (bb2025/punt/StepPuntDistance.java:173-180).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.direction = j.opt_str("direction").and_then(|d| Direction::from_name(&d));
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.distance = j.i32("distance");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java :76-85 CLIENT_USE_SKILL: `if (command.isSkillUsed()) setReRollSource(command
            // .getSkill().getRerollSource(getReRolledAction()))`; Java's source is null until then
            // (the skill dialog is shown instead of the re-roll dialog), so a decline leaves none.
            // Rust records "TRR" at the offer: replace it with the skill (Kick → KICK).
            Action::UseSkill { skill_id, use_skill } => {
                self.re_roll_source = use_skill.then(|| format!("{:?}", skill_id));
            }
            Action::UseReRoll { use_reroll: false } => self.re_roll_source = None,
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::Direction(d) => { self.direction = Some(*d); true }
            StepParameter::CoordinateFrom(c) => { self.coordinate_from = *c; true }
            _ => false,
        }
    }
}

impl StepPuntDistance {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: fieldModel.setBallMoving(true);
        game.field_model.ball_moving = true;
        let player_id = game.acting_player.player_id.clone().unwrap_or_default();

        // Java: if (ReRolledActions.PUNT_DISTANCE == getReRolledAction()) {
        //           if (getReRollSource() == null || !UtilServerReRoll.useReRoll(...)) { leave(); return; }
        //       }
        if self.re_rolled_action.as_deref() == Some("PUNT_DISTANCE") {
            match self.re_roll_source.clone() {
                Some(ref source_name) => {
                    let source = ReRollSource::new(source_name.as_str());
                    if !use_reroll(game, &source, &player_id, rng) {
                        return self.leave(game);
                    }
                    // Re-roll consumed — fall through to roll again.
                }
                None => return self.leave(game),
            }
        }

        let direction = match self.direction {
            Some(d) => d,
            None => return StepOutcome::next(),
        };
        let coord_from = match self.coordinate_from {
            Some(c) => c,
            None => return StepOutcome::next(),
        };

        self.distance = rng.d6() as i32;
        let landing = coord_from.step(direction, self.distance);

        if landing.is_on_pitch() {
            // JD-001 (docs/JAVA_DEFECTS.md). Java's `StepPuntDistance.executeStep` has NO else
            // branch and calls `setOutOfBounds(false)` NOWHERE:
            //
            //     if (!FieldCoordinateBounds.FIELD.isInBounds(ballIndicatorCoordinate)) {
            //         ballIndicatorCoordinate = findLastSquareOnPitch(distance - 1);
            //         fieldModel.setOutOfBounds(true);
            //     }
            //     fieldModel.setBallCoordinate(ballIndicatorCoordinate);
            //
            // so a punt that left the pitch and then has its distance RE-ROLLED onto the pitch
            // keeps `outOfBounds == true` from the first roll. `leave()` then publishes a THROW_IN
            // from an ordinary INTERIOR square and Java's throw-in mechanic, which handles only
            // edge squares, throws `Unable to determine throwInDirection`; the exception is
            // swallowed, the step never sets a next action and the game is stuck (dark_elf bb2025
            // @1.0 seed 28).
            //
            // The defect is the DEFAULT so the two engines stay byte-comparable. The correction is
            // opt-in. Upstream fixed it (§U1.5 PUNT_CLEARS_OUT_OF_BOUNDS, cd255e12b, master 04-15:
            // 0909 `StepPuntDistance.java:110-111` `if (inBounds) setOutOfBounds(false)`).
            if game.defect_fixes.punt_distance_clears_out_of_bounds
                || game.server_revision.is_on(ffb_model::model::server_revision::sw::PUNT_CLEARS_OUT_OF_BOUNDS) {
                game.field_model.out_of_bounds = false;
            }
            game.field_model.ball_coordinate = Some(landing);
        } else {
            // Find last valid square on path.
            let last = find_last_on_pitch(coord_from, direction, self.distance - 1);
            game.field_model.out_of_bounds = true;
            game.field_model.ball_coordinate = last;
        }

        // Java: getResult().addReport(new ReportPuntDistance(distance, fieldModel.isOutOfBounds()))
        game.report_list.add(ReportPuntDistance::new(self.distance, game.field_model.out_of_bounds));

        // Java: if (getReRolledAction() == null) { setReRolledAction(PUNT_DISTANCE); ... offer re-roll ... }
        if self.re_rolled_action.is_none() {
            self.re_rolled_action = Some("PUNT_DISTANCE".into());
            if let Some(prompt) = ask_for_reroll_if_available(game, "PUNT_DISTANCE", 0, false) {
                // Java: skillReRoll = getUnusedRerollSource(actingPlayer, PUNT_DISTANCE); if != null
                //   showDialog(new DialogSkillUseParameter(actingPlayerId, skillReRoll.getSkill(game), 0,
                //   SkillUse.RE_ROLL_PUNT_DISTANCE), false); else askForReRollIfAvailable(...) (shown
                //   inside the helper).
                crate::step::util_server_re_roll::show_skill_re_roll_dialog(
                    game, "PUNT_DISTANCE", ffb_model::model::skill_use::SkillUse::RE_ROLL_PUNT_DISTANCE);
                self.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_prompt(prompt);
            }
        }
        self.leave(game)
    }

    /// Java: `StepPuntDistance.leave()`.
    fn leave(&mut self, game: &mut Game) -> StepOutcome {
        // Java :159: setAnimation(new Animation(PASS, acting player's square, ball square)).
        let from = game.acting_player.player_id.clone().and_then(|id| game.field_model.player_coordinate(&id));
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::PASS, from, game.field_model.ball_coordinate));
        if game.field_model.out_of_bounds {
            let ball_coord = game.field_model.ball_coordinate;
            StepOutcome::next()
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))
                .publish(StepParameter::ThrowInCoordinate(ball_coord.unwrap_or(FieldCoordinate::new(0, 0))))
        } else {
            StepOutcome::next()
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchPunt))
        }
    }
}

fn find_last_on_pitch(from: FieldCoordinate, dir: Direction, dist: i32) -> Option<FieldCoordinate> {
    if dist <= 0 { return None; }
    let c = from.step(dir, dist);
    if c.is_on_pitch() { Some(c) } else { find_last_on_pitch(from, dir, dist - 1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, Direction};

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java bb2025 StepPuntDistance :76-85: CLIENT_USE_SKILL with `isSkillUsed()` sets the
    /// re-roll source to `command.getSkill().getRerollSource(PUNT_DISTANCE)` (Kick :22 → KICK);
    /// :99-103 `useReRoll(KICK)` spends the skill, not the team re-roll.
    #[test]
    fn a_kick_answer_re_rolls_the_distance_with_kick_not_the_team_re_roll() {
        use ffb_model::enums::SkillId;
        let mut game = crate::step::bb2025::punt::step_punt_direction::tests::kick_punter_game();
        let mut rng = GameRng::new(0);
        let mut step = StepPuntDistance::new();
        step.direction = Some(Direction::East);
        step.coordinate_from = Some(FieldCoordinate::new(5, 7));
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue, "the re-roll is offered");
        step.handle_command(&Action::UseSkill { skill_id: SkillId::Kick, use_skill: true }, &mut game, &mut rng);
        assert_eq!(game.turn_data().rerolls, 1, "the team re-roll stays in the bank");
        // bb2025 RollMechanic.useReRoll :391-395: ReportReRoll(player, KICK, successful, 0). Kick
        // is a REGULAR skill, so :397-404 does not mark it used.
        assert_eq!(game.report_list.get_reports().iter().filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::RE_ROLL).count(), 1);
        assert!(!game.acting_player.used_skills.contains(&SkillId::Kick));
    }

    // 1. Missing direction → NextStep (guard)
    #[test]
    fn missing_direction_returns_next() {
        let mut game = make_game();
        let mut step = StepPuntDistance::new();
        step.coordinate_from = Some(FieldCoordinate::new(12, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    // 2. Missing coordinate_from → NextStep (guard)
    #[test]
    fn missing_coord_from_returns_next() {
        let mut game = make_game();
        let mut step = StepPuntDistance::new();
        step.direction = Some(Direction::East);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    // 3. set_parameter stores direction and coordinate_from
    #[test]
    fn set_parameter_stores_fields() {
        let mut step = StepPuntDistance::new();
        let coord = FieldCoordinate::new(5, 7);
        step.set_parameter(&StepParameter::Direction(Direction::North));
        step.set_parameter(&StepParameter::CoordinateFrom(Some(coord)));
        assert_eq!(step.direction, Some(Direction::North));
        assert_eq!(step.coordinate_from, Some(coord));
    }

    // 4. On-pitch landing → NextStep + CatchPunt mode
    //    Centre field + East direction: d6 ∈ [1,6], all land on pitch from x=12.
    #[test]
    fn on_pitch_publishes_catch_punt() {
        let mut game = make_game();
        let from = FieldCoordinate::new(5, 7); // East: x+d ≤ 11 still on pitch (25 wide)
        let mut step = StepPuntDistance::new();
        step.direction = Some(Direction::East);
        step.coordinate_from = Some(from);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchPunt))));
    }

    // 5. find_last_on_pitch helper: boundary from coord going West off pitch
    #[test]
    fn find_last_on_pitch_stops_at_boundary() {
        // Start at x=2 going West (dx=-1); dist=3 would reach x=-1 (out of bounds)
        let from = FieldCoordinate::new(2, 7);
        let result = find_last_on_pitch(from, Direction::West, 3);
        // last valid square going West from x=2 is x=0 (dist=2) since x=-1 is off pitch
        assert!(result.is_some());
        let c = result.unwrap();
        assert!(c.is_on_pitch());
    }

    #[test]
    fn report_punt_distance_added_on_valid_step() {
        let mut game = make_game();
        let from = FieldCoordinate::new(5, 7);
        let mut step = StepPuntDistance::new();
        step.direction = Some(Direction::East);
        step.coordinate_from = Some(from);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PUNT_DISTANCE_ROLL));
    }

    #[test]
    fn no_punt_distance_report_without_direction() {
        let mut game = make_game();
        let mut step = StepPuntDistance::new();
        step.coordinate_from = Some(FieldCoordinate::new(5, 7));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PUNT_DISTANCE_ROLL));
    }

    /// §U1.5 PUNT_CLEARS_OUT_OF_BOUNDS. A stale outOfBounds and an on-pitch landing, the JD-001
    /// fix off: 3.2.0 bb2025 `StepPuntDistance.java:110-113` keeps the flag (a throw-in from
    /// mid-pitch); 0909 `:110-111` (upstream cd255e12b) clears it (no throw-in).
    #[test]
    fn an_on_pitch_landing_clears_out_of_bounds_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, stays) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.defect_fixes.punt_distance_clears_out_of_bounds = false;
            game.field_model.out_of_bounds = true;
            let mut step = StepPuntDistance::new();
            step.direction = Some(Direction::East);
            step.coordinate_from = Some(FieldCoordinate::new(5, 7));
            let out = step.start(&mut game, &mut GameRng::new(0));
            let throw_in = out.published.iter().any(|p| matches!(
                p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn)));
            assert_eq!((game.field_model.out_of_bounds, throw_in), (stays, stays), "{rev:?}");
        }
    }

    /// The Java-defect test of this step lives in `src/java_defects/` (docs/JAVA_DEFECTS.md).
    mod java_defect {
        use super::*;
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/java_defects/jd001_punt_distance.rs"));
    }

    /// Java StepPuntDistance.toJsonValue (:164-170) / initFrom (:173-180).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepPuntDistance::new();
        step.direction = Some(Direction::South);
        step.distance = 5;
        step.coordinate_from = Some(FieldCoordinate::new(5, 7));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["reRolledAction"].is_null());
        assert_eq!(obj["direction"], "South");
        assert_eq!(obj["distance"], 5);
        assert_eq!(obj["coordinateFrom"], serde_json::json!([5, 7]));
        let mut back = StepPuntDistance::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.direction, Some(Direction::South));
        assert_eq!(back.distance, 5);
        assert_eq!(back.coordinate_from, Some(FieldCoordinate::new(5, 7)));
    }
}
