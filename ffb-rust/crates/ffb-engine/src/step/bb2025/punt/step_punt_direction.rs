use ffb_mechanics::bb2025::throw_in_mechanic::ThrowInMechanic;
use ffb_mechanics::throw_in_mechanic::ThrowInMechanic as ThrowInMechanicTrait;
use ffb_model::enums::{Direction, ReRollSource};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::bb2025::report_punt_direction::ReportPuntDirection;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// Rolls the scatter direction for a punt using the BB2025 ThrowInMechanic (1d6 from kicker's
/// direction), then publishes either Direction or throws-in out of bounds.
/// Re-roll (skill or team re-roll) is supported via UseSkill/UseReRoll actions.
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.punt.StepPuntDirection`.
pub struct StepPuntDirection {
    pub goto_label_on_end: String,
    pub direction: Option<Direction>,
    pub coordinate_to: Option<FieldCoordinate>,
    pub coordinate_from: Option<FieldCoordinate>,
    pub out_of_bounds: bool,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepPuntDirection {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            direction: None,
            coordinate_to: None,
            coordinate_from: None,
            out_of_bounds: false,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Step for StepPuntDirection {
    fn id(&self) -> StepId { StepId::PuntDirection }

    /// Java `toJsonValue` (bb2025/punt/StepPuntDirection.java:187-195) after
    /// AbstractStepWithReRoll's keys: DIRECTION (name), COORDINATE_TO, COORDINATE_FROM,
    /// OUT_OF_BOUNDS, GOTO_LABEL_ON_END. Rust keeps no single-use re-roll player (null).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("direction".into(), self.direction.map(|d| d.name()).into());
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("outOfBounds".into(), self.out_of_bounds.into());
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
    }

    /// Java `initFrom` (bb2025/punt/StepPuntDirection.java:198-207).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.direction = j.opt_str("direction").and_then(|d| Direction::from_name(&d));
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.coordinate_to = j.coordinate("coordinateTo");
        self.out_of_bounds = j.bool("outOfBounds");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java :97-104 CLIENT_USE_SKILL: `if (command.isSkillUsed()) setReRollSource(command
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
            // Java init(): GOTO_LABEL_ON_END
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::CoordinateTo(c) => { self.coordinate_to = Some(*c); true }
            StepParameter::CoordinateFrom(c) => { self.coordinate_from = *c; true }
            StepParameter::Touchback(v) => { self.out_of_bounds = *v; true }
            _ => false,
        }
    }
}

impl StepPuntDirection {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: fieldModel.setBallMoving(true); game.getTurnData().setPuntUsed(true);
        //       actingPlayer.markSkillUsed(NamedProperties.canPunt);
        game.field_model.ball_moving = true;
        game.turn_data_mut().punt_used = true;
        let player_id = game.acting_player.player_id.clone().unwrap_or_default();
        if let Some(skill_id) = game.player(&player_id)
            .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_PUNT))
        {
            // Java: actingPlayer.markSkillUsed(NamedProperties.canPunt) — the ACTING-player mark
            // is a hasActed() term, which is what retires the punter STANDING+inactive when the
            // activation ends. Game::mark_skill_used wrote only Player.used_skills, so the punter
            // stayed ACTIVE after the punt (dark_elf bb2025 seeds 40/63 + six random-control
            // reds: J a07 active=0 vs R active=1 — the gaze-star fault's fourth copy).
            crate::step::util_server_steps::mark_skill_used(game, &player_id, skill_id);
        }

        if self.out_of_bounds {
            let ball_coord = game.field_model.ball_coordinate;
            game.report_list.add(ReportPuntDirection::new(None, 0, player_id, true));
            return StepOutcome::goto(&self.goto_label_on_end.clone())
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))
                .publish(StepParameter::ThrowInCoordinate(ball_coord.unwrap_or(FieldCoordinate::new(0, 0))));
        }

        // Java: if (ReRolledActions.PUNT_DIRECTION == getReRolledAction()) {
        //           if (getReRollSource() == null || !UtilServerReRoll.useReRoll(...)) { leave(); return; }
        //       }
        if self.re_rolled_action.as_deref() == Some("PUNT_DIRECTION") {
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

        let coord_from = match self.coordinate_from {
            Some(c) => c,
            None => return StepOutcome::next(),
        };
        let coord_to = match self.coordinate_to {
            Some(c) => c,
            None => return StepOutcome::next(),
        };

        // Java: Direction baseDirection = coordinateFrom.getDirection(coordinateTo);
        //       int roll = rollThrowInDirection(); // 1d6
        //       direction = mechanic.interpretThrowInDirectionRoll(baseDirection, roll);
        let base_direction = coord_from.direction_to(coord_to).unwrap_or(Direction::North);
        let roll = rng.d6();
        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RPUNTDIR from={coord_from:?} to={coord_to:?} base={base_direction:?} roll={roll}");
        }
        let direction = ThrowInMechanic::new().interpret_throw_in_direction_roll_with_template(base_direction, roll);
        self.direction = Some(direction);
        let indicator = coord_from.step(direction, 1);
        if indicator.is_on_pitch() {
            game.field_model.ball_coordinate = Some(indicator);
            // §U1.5 PUNT_CLEARS_OUT_OF_BOUNDS (upstream cd255e12b, master 04-15): 0909
            // `StepPuntDirection.java:148` `setOutOfBounds(false)`. 3.2.0 :146-150 leaves the flag
            // as it was (a re-rolled direction that lands in bounds stays out of bounds, the
            // JD-001 shape); the JD-001 opt-in fix clears it as well.
            if game.server_revision.is_on(ffb_model::model::server_revision::sw::PUNT_CLEARS_OUT_OF_BOUNDS)
                || game.defect_fixes.punt_distance_clears_out_of_bounds {
                game.field_model.out_of_bounds = false;
            }
        } else {
            game.field_model.out_of_bounds = true;
        }
        game.report_list.add(ReportPuntDirection::new(
            Some(direction), roll, player_id.clone(), game.field_model.out_of_bounds,
        ));

        // Java: if (getReRolledAction() == null) { setReRolledAction(PUNT_DIRECTION); ... offer re-roll ... }
        if self.re_rolled_action.is_none() {
            self.re_rolled_action = Some("PUNT_DIRECTION".into());
            if let Some(prompt) = ask_for_reroll_if_available(game, "PUNT_DIRECTION", 0, false) {
                // Java: skillReRoll = getUnusedRerollSource(actingPlayer, PUNT_DIRECTION); if != null
                //   showDialog(new DialogSkillUseParameter(actingPlayerId, skillReRoll.getSkill(game), 0,
                //   SkillUse.RE_ROLL_PUNT_DIRECTION), false); else askForReRollIfAvailable(...) (shown
                //   inside the helper).
                crate::step::util_server_re_roll::show_skill_re_roll_dialog(
                    game, "PUNT_DIRECTION", ffb_model::model::skill_use::SkillUse::RE_ROLL_PUNT_DIRECTION);
                self.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_prompt(prompt);
            }
        }
        self.leave(game)
    }

    /// Java: `StepPuntDirection.leave()`.
    fn leave(&mut self, game: &mut Game) -> StepOutcome {
        if game.field_model.out_of_bounds {
            let ball_coord = game.field_model.ball_coordinate;
            StepOutcome::goto(&self.goto_label_on_end.clone())
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))
                .publish(StepParameter::ThrowInCoordinate(ball_coord.unwrap_or(FieldCoordinate::new(0, 0))))
        } else {
            StepOutcome::next()
                .publish(StepParameter::Direction(self.direction.unwrap_or(Direction::North)))
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// A punter with Punt + Kick on the home team, home playing, one team re-roll in the bank.
    pub(crate) fn kick_punter_game() -> Game {
        use ffb_model::enums::SkillId;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "punter".into(), name: "p".into(), nr: 1, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::Punt), SkillWithValue::new(SkillId::Kick)],
            ..Default::default()
        });
        game.home_playing = true;
        game.acting_player.player_id = Some("punter".into());
        game.field_model.set_player_coordinate("punter", FieldCoordinate::new(12, 7));
        game.turn_data_mut().rerolls = 1;
        game
    }

    /// Java bb2025 StepPuntDirection :97-104: CLIENT_USE_SKILL with `isSkillUsed()` sets the
    /// re-roll source to `command.getSkill().getRerollSource(PUNT_DIRECTION)` (Kick :21 → KICK),
    /// and :133-137 `useReRoll(KICK)` spends the skill, not the team re-roll. Rust kept the "TRR"
    /// it recorded at the offer, spent the team re-roll and rolled the Team Captain die (FUMBBL
    /// replay 1965615 tape command 743: one die more than Java).
    #[test]
    fn a_kick_answer_re_rolls_the_direction_with_kick_not_the_team_re_roll() {
        use ffb_model::enums::SkillId;
        let mut game = kick_punter_game();
        let mut rng = GameRng::new(0);
        let mut step = StepPuntDirection::new("end".into());
        step.coordinate_from = Some(FieldCoordinate::new(12, 7));
        step.coordinate_to = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue, "the re-roll is offered");
        step.handle_command(&Action::UseSkill { skill_id: SkillId::Kick, use_skill: true }, &mut game, &mut rng);
        assert_eq!(game.turn_data().rerolls, 1, "the team re-roll stays in the bank");
        // bb2025 RollMechanic.useReRoll :391-395: ReportReRoll(player, KICK, successful, 0). Kick
        // is a REGULAR skill, so :397-404 does not mark it used (the replay uses it twice).
        assert_eq!(game.report_list.get_reports().iter().filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::RE_ROLL).count(), 1);
        assert!(!game.acting_player.used_skills.contains(&SkillId::Kick));
    }

    // 1. out_of_bounds = true → GotoLabel + ThrowIn + EndTurn published
    #[test]
    fn out_of_bounds_flag_goto_label() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(0, 7));
        let mut step = StepPuntDirection::new("end".into());
        step.out_of_bounds = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))));
    }

    // 2. Missing coordinate_from → NextStep (guard)
    #[test]
    fn missing_coord_from_returns_next() {
        let mut game = make_game();
        let mut step = StepPuntDirection::new("end".into());
        step.coordinate_to = Some(FieldCoordinate::new(10, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    // 3. set_parameter accepts CoordinateTo and CoordinateFrom
    #[test]
    fn set_parameter_stores_coordinates() {
        let mut step = StepPuntDirection::new("end".into());
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(6, 5);
        step.set_parameter(&StepParameter::CoordinateFrom(Some(from)));
        step.set_parameter(&StepParameter::CoordinateTo(to));
        assert_eq!(step.coordinate_from, Some(from));
        assert_eq!(step.coordinate_to, Some(to));
    }

    // 4. set_parameter Touchback sets out_of_bounds
    #[test]
    fn set_parameter_touchback_sets_out_of_bounds() {
        let mut step = StepPuntDirection::new("end".into());
        assert!(!step.out_of_bounds);
        step.set_parameter(&StepParameter::Touchback(true));
        assert!(step.out_of_bounds);
    }

    // 5. With both coords provided, direction is rolled and published (on-pitch result)
    //    Use a from-coord that has room for any direction: interior of field.
    #[test]
    fn direction_rolled_and_published_on_pitch() {
        let mut game = make_game();
        // Ball starts in centre; from is interior — most directions stay on pitch.
        let from = FieldCoordinate::new(12, 7);
        let to = FieldCoordinate::new(13, 7);
        game.field_model.ball_coordinate = Some(from);
        let mut step = StepPuntDirection::new("end".into());
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);

        let out = step.start(&mut game, &mut GameRng::new(0));
        // Either stays on pitch (Direction published) or goes out of bounds (GotoLabel)
        // — either is correct; ensure no panic and step terminates
        assert!(out.action == StepAction::NextStep || out.action == StepAction::GotoLabel);
    }

    /// §U1.5 PUNT_CLEARS_OUT_OF_BOUNDS. A stale field outOfBounds (an earlier out-of-bounds roll
    /// re-rolled) and a direction that lands on the pitch: 3.2.0 bb2025 `StepPuntDirection.java:146-150`
    /// leaves the flag set; 0909 `:148` (upstream cd255e12b) clears it.
    #[test]
    fn an_in_bounds_direction_clears_out_of_bounds_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, stays) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            let from = FieldCoordinate::new(12, 7);
            game.field_model.ball_coordinate = Some(from);
            game.field_model.out_of_bounds = true;
            let mut step = StepPuntDirection::new("end".into());
            step.coordinate_from = Some(from);
            step.coordinate_to = Some(FieldCoordinate::new(13, 7));
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.field_model.out_of_bounds, stays, "{rev:?}");
        }
    }

    #[test]
    fn out_of_bounds_flag_adds_punt_direction_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(0, 7));
        let mut step = StepPuntDirection::new("end".into());
        step.out_of_bounds = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PUNT_DIRECTION_ROLL), "expected PUNT_DIRECTION_ROLL report");
    }

    #[test]
    fn on_pitch_roll_adds_punt_direction_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let from = FieldCoordinate::new(12, 7);
        let to = FieldCoordinate::new(13, 7);
        game.field_model.ball_coordinate = Some(from);
        let mut step = StepPuntDirection::new("end".into());
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PUNT_DIRECTION_ROLL), "expected PUNT_DIRECTION_ROLL report after rolling direction");
    }

    // Java: `game.getTurnData().setPuntUsed(true)` — must run on every execute_step entry,
    // including the out-of-bounds branch, not just the successful roll path.
    #[test]
    fn execute_step_marks_punt_used_on_turn_data() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(0, 7));
        assert!(!game.turn_data().punt_used);
        let mut step = StepPuntDirection::new("end".into());
        step.out_of_bounds = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().punt_used, "expected TurnData.puntUsed to be set true");
    }

    // Java: `actingPlayer.markSkillUsed(NamedProperties.canPunt)` — the Punt skill must be
    // marked used on the acting player after the punt direction step executes.
    #[test]
    fn execute_step_marks_punt_skill_used() {
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;

        let mut game = make_game();
        let player = Player {
            id: "punter".into(), name: "p".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::Punt)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.acting_player.player_id = Some("punter".into());
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(0, 7));

        let mut step = StepPuntDirection::new("end".into());
        step.out_of_bounds = true;
        step.start(&mut game, &mut GameRng::new(0));

        // Java: actingPlayer.markSkillUsed — the ACTING-player mark (the hasActed() term that
        // retires the punter); the Player-level mark follows only for usage types tracked
        // outside the activation.
        assert!(
            game.acting_player.used_skills.contains(&SkillId::Punt),
            "expected Punt marked used on the ACTING player (hasActed term)"
        );
    }

    /// Java StepPuntDirection.toJsonValue (:187-195) / initFrom (:198-207).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepPuntDirection::new("END_SELECTING".into());
        step.direction = Some(Direction::East);
        step.coordinate_to = Some(FieldCoordinate::new(9, 9));
        step.coordinate_from = Some(FieldCoordinate::new(5, 9));
        step.out_of_bounds = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["reRolledAction"].is_null() && obj["reRollSource"].is_null());
        assert!(obj["playerIdSingleUseReRoll"].is_null());
        assert_eq!(obj["direction"], "East");
        assert_eq!(obj["coordinateTo"], serde_json::json!([9, 9]));
        assert_eq!(obj["coordinateFrom"], serde_json::json!([5, 9]));
        assert_eq!(obj["outOfBounds"], true);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        let mut back = StepPuntDirection::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.direction, Some(Direction::East));
        assert_eq!(back.coordinate_to, step.coordinate_to);
        assert_eq!(back.coordinate_from, step.coordinate_from);
        assert!(back.out_of_bounds);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
    }
}
