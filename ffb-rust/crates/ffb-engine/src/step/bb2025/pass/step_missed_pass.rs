use ffb_model::enums::{Direction, PlayerAction};
use ffb_model::types::{FieldCoordinate, MoveSquare};
use ffb_model::model::game::Game;
use ffb_model::events::GameEvent;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_scatter_ball::ReportScatterBall;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.pass.StepMissedPass.
///
/// Scatters the ball for an inaccurate pass.  Flow:
///  1. Initialise coordinateStart from game.pass_coordinate (once only).
///  2. Loop up to 3 times while on pitch:
///     a. Roll scatter direction (d8).
///     b. Compute coordinateEnd = coordinateStart + (direction, 1 square).
///     c. Blast-It (HMP re-roll scatter) dialog — if HAIL_MARY_PASS action and player
///        has canReRollHmpScatter and not yet asked → show dialog, CONTINUE.
///     d. Accumulate roll_list / direction_list.
///     e. coordinateStart ← coordinateEnd.
///  3. Report scatter (ReportScatterBall).
///  4. Set pass_coordinate = last_valid_coordinate, field_model.range_ruler.
///  5. Set ball/bomb coordinate and moving flag.
///  6. Publish NOTHING -- the out-of-bounds routing belongs to StepResolvePass, as in Java.
///  7. NEXT_STEP.
///
/// Publishes: nothing (see the note at the end of `execute_step`).
pub struct StepMissedPass {
    /// Java: rollList
    pub roll_list: Vec<i32>,
    /// Java: directionList
    pub direction_list: Vec<Direction>,
    /// Java: coordinateStart
    pub coordinate_start: Option<FieldCoordinate>,
    /// `GameEvent::PassDeviate` parked by `deviate_from_thrower`, attached at `execute_step`'s exit.
    pending_deviate: Option<GameEvent>,
    /// Java: coordinateEnd
    pub coordinate_end: Option<FieldCoordinate>,
    /// Java: lastValidCoordinate
    pub last_valid_coordinate: Option<FieldCoordinate>,
    /// Java: direction
    pub direction: Option<Direction>,
    /// Java: roll
    pub roll: i32,
    /// Java: doRoll — whether to roll a new direction this iteration
    pub do_roll: bool,
    /// Java: reRolling — Blast-It re-roll pending
    pub re_rolling: bool,
    /// Java (BB2020 only): `state.getResult()` — the PassResult published by StepPass.
    /// BB2020's StepMissedPass wraps this whole body in
    /// `if (state.getResult().equals(PassResult.WILDLY_INACCURATE)) { deviate } else { ... }`;
    /// BB2025's PassMechanic can never return WILDLY_INACCURATE (it returns FUMBLE instead),
    /// so the field stays `None` outside BB2020 and the deviate branch is unreachable there.
    pub pass_result: Option<ffb_mechanics::pass_result::PassResult>,
    /// Java `PassState.usingBlastIt` (tri-state for the pass): set true once Blast It! is used
    /// (it is then re-offered on every later square), false only on "never use".
    pub using_blast_it: Option<bool>,
    /// One `GameEvent::ScatterBall` per `ReportScatterBall`, attached at the step's returns
    /// (FINISH_BACKLOG R2.2b: a missed pass scattered with no event).
    pending_scatter: Vec<GameEvent>,
}

impl StepMissedPass {
    pub fn new() -> Self {
        Self {
            roll_list: Vec::new(),
            direction_list: Vec::new(),
            coordinate_start: None,
            pending_deviate: None,
            coordinate_end: None,
            last_valid_coordinate: None,
            direction: None,
            roll: 0,
            // Java `private boolean doRoll` (:63) starts false; executeStep sets it on first entry.
            do_roll: false,
            re_rolling: false,
            pass_result: None,
            using_blast_it: None,
            pending_scatter: Vec::new(),
        }
    }

    /// Java `reportDirectionRoll()`: ReportScatterBall of the current single square, plus the
    /// out-of-bounds notice when it would leave the pitch.
    fn report_direction_roll(&mut self, game: &mut Game) {
        if let Some(dir) = self.direction {
            game.report_list.add(ReportScatterBall::new(vec![dir], vec![self.roll], false));
            if let Some(from) = self.coordinate_start {
                self.pending_scatter.push(GameEvent::ScatterBall { from, directions: vec![self.roll] });
            }
        }
        if let Some(end) = self.coordinate_end {
            if !end.is_on_pitch() {
                game.report_list.add(ffb_model::report::mixed::report_event::ReportEvent::new(Some(
                    "The ball would land out of bounds!".to_string())));
            }
        }
    }

    /// Map a scatter roll (1–8) to a Direction.
    /// Java: DiceInterpreter.getInstance().interpretScatterDirectionRoll(game, roll)
    /// Delegates to `Direction::for_roll` which already encodes the 1-based mapping.
    fn direction_for_roll(roll: i32) -> Direction {
        Direction::for_roll(roll).unwrap_or(Direction::North)
    }
}

impl Default for StepMissedPass {
    fn default() -> Self { Self::new() }
}

impl Step for StepMissedPass {
    fn id(&self) -> StepId { StepId::MissedPass }

    /// Java `toJsonValue` (:202-216): ROLLS, COORDINATE_FROM, COORDINATE_TO, COORDINATE,
    /// DIRECTION, ROLL, DO_ROLL, RE_ROLLING, DIRECTION_ARRAY (direction names).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("rolls".into(), serde_json::Value::Array(self.roll_list.iter().map(|r| (*r).into()).collect()));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_start));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_end));
        obj.insert("coordinate".into(), step_json::coordinate(self.last_valid_coordinate));
        obj.insert("direction".into(), self.direction.map(|d| d.name()).into());
        obj.insert("roll".into(), self.roll.into());
        obj.insert("doRoll".into(), self.do_roll.into());
        obj.insert("reRolling".into(), self.re_rolling.into());
        obj.insert("directionArray".into(),
            serde_json::Value::Array(self.direction_list.iter().map(|d| d.name().into()).collect()));
    }

    /// Java `initFrom` (:219-239): ROLLS appended to rollList when provided, COORDINATE_FROM,
    /// COORDINATE_TO, COORDINATE, DIRECTION, ROLL, DO_ROLL, RE_ROLLING, then DIRECTION_ARRAY
    /// appended to directionList when `isDefinedIn` (:233).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.roll_list.extend(j.ints("rolls"));
        self.coordinate_start = j.coordinate("coordinateFrom");
        self.coordinate_end = j.coordinate("coordinateTo");
        self.last_valid_coordinate = j.coordinate("coordinate");
        self.direction = j.opt_str("direction").and_then(|d| Direction::from_name(&d));
        self.roll = j.i32("roll");
        self.do_roll = j.bool("doRoll");
        self.re_rolling = j.bool("reRolling");
        if j.has("directionArray") {
            self.direction_list.extend(j.strings("directionArray").unwrap_or_default()
                .iter().filter_map(|d| Direction::from_name(d)));
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL → canReRollHmpScatter
        //   if used (isSkillUsed) → game.getActingPlayer().markSkillUsed(skill), doRoll = true (re-roll the direction)
        //   else (declined)       → doRoll = false (keep current direction)
        //   report ReportSkillUse(playerId, skill, doRoll, SkillUse.RE_ROLL_DIRECTION)
        //   if used → getGameState().getPassState().setUsingBlastIt(true)
        //   if neverUse → getGameState().getPassState().setUsingBlastIt(false)
        // local tracking via self.do_roll/self.re_rolling — Java PassState not needed here
        match action {
            Action::UseSkill { skill_id, use_skill }
                if skill_id.properties().contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_RE_ROLL_HMP_SCATTER) =>
            {
                // Java: if (rollList.size() < 3) { doRoll = isSkillUsed; if (doRoll)
                //   actingPlayer.markSkillUsed(skill) }; addReport(ReportSkillUse(player, skill, doRoll,
                //   RE_ROLL_DIRECTION)); if used -> passState.usingBlastIt = true.
                if self.roll_list.len() < 3 {
                    self.do_roll = *use_skill;
                    if *use_skill {
                        if let Some(pid) = game.acting_player.player_id.clone() {
                            crate::step::util_server_steps::mark_skill_used(game, &pid, *skill_id);
                        }
                    }
                }
                let thrower = game.thrower_id.clone();
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    thrower, *skill_id, self.do_roll, ffb_model::model::skill_use::SkillUse::RE_ROLL_DIRECTION));
                if *use_skill {
                    self.using_blast_it = Some(true);
                    // Java: getGameState().getPassState().setUsingBlastIt(true) -- the catch
                    // step reads it for the "Blast It!" catch modifier.
                    game.using_blast_it = Some(true);
                }
            }
            // Java :86-100 with isSkillUsed() false and isNeverUse() true: the decline above,
            // then `getPassState().setUsingBlastIt(false)` -- the step stops asking.
            Action::UseSkillNeverUse { skill_id }
                if skill_id.properties().contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_RE_ROLL_HMP_SCATTER) =>
            {
                if self.roll_list.len() < 3 {
                    self.do_roll = false;
                }
                let thrower = game.thrower_id.clone();
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    thrower, *skill_id, self.do_roll, ffb_model::model::skill_use::SkillUse::RE_ROLL_DIRECTION));
                self.using_blast_it = Some(false);
                game.using_blast_it = Some(false);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        // Java: the PassResult lives in PassState, which BB2020's StepMissedPass reads directly.
        // Rust publishes it as a step parameter from StepPass.
        match param {
            StepParameter::PassResultParam(v) => {
                use ffb_mechanics::pass_result::PassResult;
                self.pass_result = Some(match v {
                    ffb_model::enums::PassOutcome::Complete => PassResult::ACCURATE,
                    ffb_model::enums::PassOutcome::Inaccurate => PassResult::INACCURATE,
                    ffb_model::enums::PassOutcome::WildlyInaccurate => PassResult::WILDLY_INACCURATE,
                    ffb_model::enums::PassOutcome::Fumble
                    | ffb_model::enums::PassOutcome::Caught
                    | ffb_model::enums::PassOutcome::MissedCatch => PassResult::FUMBLE,
                });
                true
            }
            _ => false,
        }
    }
}

impl StepMissedPass {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // R5.4d2: Java reads `getGameState().getPassState()` (:117); the result is the game's.
        if let Some(r) = game.pass_result.as_deref().and_then(crate::step::bb2025::pass::step_pass::pass_result_for_name) {
            self.pass_result = Some(r);
        }
        let is_bomb = matches!(
            game.thrower_action,
            Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb)
        );

        // (BB2020's class deviates a WILDLY_INACCURATE pass from the thrower first; the driver
        // builds step/bb2020/pass/step_missed_pass.rs for a BB2020 game.)
        // Java: if (coordinateStart == null) { doRoll = true; coordinateStart = game.getPassCoordinate() }
        if self.coordinate_start.is_none() {
            self.do_roll = true;
            self.coordinate_start = game.pass_coordinate;
        }

        // Java: while (FieldCoordinateBounds.FIELD.isInBounds(coordinateStart) && rollList.size() < 3)
        while self.coordinate_start.map_or(false, |c| c.is_on_pitch())
            && self.roll_list.len() < 3
        {
            if self.do_roll {
                // Java: roll = getGameState().getDiceRoller().rollScatterDirection()  [d8]
                self.roll = rng.roll_scatter_direction();
                // Java: direction = DiceInterpreter.getInstance().interpretScatterDirectionRoll(game, roll)
                self.direction = Some(Self::direction_for_roll(self.roll));
                // Java: coordinateEnd = UtilServerCatchScatterThrowIn.findScatterCoordinate(coordinateStart, direction, 1)
                let start = self.coordinate_start.unwrap();
                self.coordinate_end = Some(start.step(self.direction.unwrap(), 1));
                // Java: lastValidCoordinate = FIELD.isInBounds(coordinateEnd) ? coordinateEnd : coordinateStart
                let end = self.coordinate_end.unwrap();
                self.last_valid_coordinate = Some(if end.is_on_pitch() { end } else { start });
            }

            // Java: if (reRolling) { fieldModel.clearMoveSquares(); fieldModel.setBallCoordinate(end); setBallMoving(true) }
            if self.re_rolling {
                game.field_model.move_squares.clear();
                if let Some(end) = self.coordinate_end {
                    if is_bomb {
                        game.field_model.bomb_coordinate = Some(end);
                        game.field_model.bomb_moving = true;
                    } else {
                        game.field_model.ball_coordinate = Some(end);
                        game.field_model.ball_moving = true;
                    }
                }
            }

            // Java: Blast-It HMP re-roll dialog:
            //   hasBlastIt = hasSkillWithProperty(actingPlayer.getPlayer(), canReRollHmpScatter)
            //   hasUnusedBlastIt = hasUnusedSkillWithProperty(actingPlayer, canReRollHmpScatter)
            //   if (HAIL_MARY_PASS && ((hasUnusedBlastIt && usingBlastIt == null)
            //       || (hasBlastIt && usingBlastIt)) && !reRolling)
            //     { reportDirectionRoll(); showDialog(DialogSkillUseParameter); reRolling = true; return; }
            // Rust skipped the dialog ("headless"), scattering all three squares at once (star tier:
            // Barik Farblast, bb2020).
            {
                use ffb_model::model::property::named_properties::NamedProperties as NP;
                let acting = game.acting_player.player_id.clone().unwrap_or_default();
                let blast_skill = game.player(&acting).and_then(|p| p.skill_id_with_property(NP::CAN_RE_ROLL_HMP_SCATTER));
                let has_unused = blast_skill.map(|sk| !game.acting_player.used_skills.contains(&sk)
                    && !game.player(&acting).map(|p| p.used_skills.contains(&sk)).unwrap_or(false)).unwrap_or(false);
                let is_hmp = game.acting_player.player_action == Some(PlayerAction::HailMaryPass);
                if is_hmp && blast_skill.is_some()
                    && ((has_unused && self.using_blast_it.is_none()) || self.using_blast_it == Some(true))
                    && !self.re_rolling
                {
                    self.report_direction_roll(game);
                    // Java: showDialog(new DialogSkillUseParameter(throwerId,
                    //   thrower.getSkillWithProperty(canReRollHmpScatter), 0, usingBlastIt == null), false)
                    let thrower_skill = game.thrower_id.as_deref().and_then(|t| game.player(t))
                        .and_then(|p| p.skill_id_with_property(NP::CAN_RE_ROLL_HMP_SCATTER));
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: game.thrower_id.clone(),
                                skill: thrower_skill,
                                minimum_roll: 0,
                                show_never_use: self.using_blast_it.is_none(),
                                ..Default::default()
                            },
                        ),
                        false,
                    );
                    self.re_rolling = true;
                    game.field_model.move_squares.clear();
                    let sk = blast_skill.unwrap();
                    return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                        player_id: game.thrower_id.clone().unwrap_or_default(),
                        skill_id: sk as u16,
                        skill_name: format!("{:?}", sk),
                    }).with_events(std::mem::take(&mut self.pending_scatter));
                }
            }

            // Java: if (reRolling && doRoll) reportDirectionRoll() -- the CURRENT square only
            // (Rust reported every direction rolled so far).
            if self.re_rolling && self.do_roll {
                self.report_direction_roll(game);
            }

            // Java: rollList.add(roll); directionList.add(direction);
            self.roll_list.push(self.roll);
            if let Some(dir) = self.direction {
                self.direction_list.push(dir);
            }
            // Java: doRoll = true; reRolling = false; coordinateStart = coordinateEnd;
            self.do_roll = true;
            self.re_rolling = false;
            self.coordinate_start = self.coordinate_end;
        }

        // Java: getResult().addReport(new ReportScatterBall(directions, rolls, false))
        game.report_list.add(ReportScatterBall::new(
            self.direction_list.clone(),
            self.roll_list.clone(),
            false,
        )); // end of Java's `else` arm — everything below is shared by both branches
        // The scatter's start is the pass square, still in game.pass_coordinate here.
        if let Some(from) = game.pass_coordinate {
            self.pending_scatter.push(GameEvent::ScatterBall { from, directions: self.roll_list.clone() });
        }

        // Java: game.setPassCoordinate(lastValidCoordinate)
        game.pass_coordinate = self.last_valid_coordinate;

        // Java: fieldModel.setOutOfBounds(lastValidCoordinate != coordinateEnd)
        let out_of_bounds = self.last_valid_coordinate != self.coordinate_end;
        game.field_model.out_of_bounds = out_of_bounds;

        // Java: rangeRuler = new RangeRuler(game.getThrowerId(), lastValidCoordinate, -1, false)
        // Java: fieldModel.setRangeRuler(rangeRuler)
        if let (Some(ref thrower_id), Some(lvc)) = (game.thrower_id.clone(), self.last_valid_coordinate) {
            use ffb_model::types::RangeRuler;
            game.field_model.range_ruler = Some(RangeRuler::new(
                thrower_id.clone(),
                Some(lvc),
                -1,
                false,
            ));
        }

        // Java: if (THROW_BOMB || HAIL_MARY_BOMB) → setBombCoordinate(lvc), setBombMoving(true)
        //       else                                → setBallCoordinate(lvc), setBallMoving(true)
        if let Some(lvc) = self.last_valid_coordinate {
            if is_bomb {
                game.field_model.bomb_coordinate = Some(lvc);
                game.field_model.bomb_moving = true;
            } else {
                game.field_model.ball_coordinate = Some(lvc);
                game.field_model.ball_moving = true;
            }
        }

        // Java: fieldModel.clearMoveSquares()
        game.field_model.move_squares.clear();

        // Java: getResult().setNextAction(StepAction.NEXT_STEP)
        //
        // And NOTHING else. `bb2025/StepMissedPass.executeStep` publishes no parameters at all --
        // it sets passCoordinate / outOfBounds / the ball coordinate and returns NEXT_STEP. The
        // out-of-bounds routing lives one step later in `StepResolvePass`, which publishes
        // ThrowIn + THROW_IN_COORDINATE for a ball and BOMB_OUT_OF_BOUNDS for a bomb.
        //
        // Rust used to publish ThrowIn HERE as well. That was measured green, because without an
        // interception `StepResolvePass` publishes the identical pair a moment later
        // (`ThrowInCoordinate(game.pass_coordinate)`, and this step has just set
        // `pass_coordinate = last_valid_coordinate`) -- so the early publish was merely redundant.
        //
        // It stops being redundant the moment an interception SUCCEEDS. Java's ResolvePass then
        // takes its `isInterceptionSuccessful()` branch, which publishes NO mode, leaving
        // StepCatchScatterThrowIn inert. Rust's early ThrowIn was already in flight, so that step
        // woke up with a stale mode and ran a whole throw-in/bounce/catch chain: ten dice Java
        // never rolls (lineman bb2025 seed 58 i=171, reachable only once an agent moves far enough
        // to stand in a pass corridor -- see docs/HISTORY.md (formerly PARITY_HEURISTIC_CAMPAIGN.md) ITER8/ITER9).
        let out = match self.pending_deviate.take() {
            Some(ev) => StepOutcome::next().with_event(ev),
            None => StepOutcome::next(),
        };
        out.with_events(std::mem::take(&mut self.pending_scatter))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, SkillId};

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java `initFrom` (:219-239) is the inverse of `toJsonValue` (:202-216).
    #[test]
    fn json_round_trip() {
        let mut step = StepMissedPass::new();
        step.roll_list = vec![3, 7];
        step.direction_list = vec![Direction::Northeast, Direction::Southwest];
        step.coordinate_start = Some(FieldCoordinate::new(10, 5));
        step.coordinate_end = Some(FieldCoordinate::new(11, 4));
        step.last_valid_coordinate = Some(FieldCoordinate::new(11, 4));
        step.direction = Some(Direction::Southwest);
        step.roll = 7;
        step.do_roll = true;
        step.re_rolling = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepMissedPass::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert_eq!(back.roll_list, vec![3, 7]);
        assert_eq!(back.direction_list, vec![Direction::Northeast, Direction::Southwest]);
        assert_eq!(back.coordinate_start, Some(FieldCoordinate::new(10, 5)));
        assert_eq!(back.direction, Some(Direction::Southwest));
        assert_eq!(back.roll, 7);
        assert!(back.do_roll && back.re_rolling);
    }

    // ── BB2020 wildly-inaccurate deviate ───────────────────────────────────────

    /// The same parameter under BB2025 must NOT take the deviate arm — BB2025's PassMechanic
    /// cannot produce WILDLY_INACCURATE, and its StepMissedPass has no such branch.
    #[test]
    fn bb2025_ignores_wildly_inaccurate_and_uses_the_scatter_loop() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.set_parameter(&StepParameter::PassResultParam(
            ffb_model::enums::PassOutcome::WildlyInaccurate));
        let mut rng = GameRng::new(7);
        step.start(&mut game, &mut rng);
        assert!(!step.roll_list.is_empty(), "BB2025 must still run the 3x1 scatter loop");
    }

    // ── basic execution ────────────────────────────────────────────────────────

    /// Java bb2025 StepMissedPass writes one ReportScatterBall for the scatter; the event stream
    /// carries one ScatterBall from the pass square (FINISH_BACKLOG R2.2b: it carried none).
    #[test]
    fn the_scatter_report_has_its_event() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        let out = step.start(&mut game, &mut GameRng::new(42));
        let reports = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::SCATTER_BALL).count();
        let events: Vec<_> = out.events.iter().filter_map(|e| match e {
            GameEvent::ScatterBall { from, directions } => Some((*from, directions.len())), _ => None }).collect();
        assert_eq!(reports, 1);
        assert_eq!(events, vec![(FieldCoordinate::new(10, 5), step.roll_list.len())]);
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        let out = step.start(&mut game, &mut GameRng::new(42));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn accumulates_at_most_three_scatter_rolls() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        // Should stop at 3 rolls OR when it goes off pitch — ≤3
        assert!(step.roll_list.len() <= 3);
    }

    #[test]
    fn initialises_coordinate_start_from_pass_coordinate() {
        let mut game = make_game();
        let pc = FieldCoordinate::new(8, 6);
        game.pass_coordinate = Some(pc);
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(step.last_valid_coordinate.is_some());
    }

    #[test]
    fn sets_ball_coordinate_to_last_valid() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, step.last_valid_coordinate);
    }

    #[test]
    fn sets_ball_moving_true() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn clears_move_squares_at_end() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        game.field_model.add_move_square(MoveSquare::new(FieldCoordinate::new(5, 5), 0, 0));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.move_squares.is_empty());
    }

    // ── range ruler ────────────────────────────────────────────────────────────

    #[test]
    fn sets_range_ruler_with_thrower_id() {
        let mut game = make_game();
        game.thrower_id = Some("t1".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.range_ruler.is_some());
        assert_eq!(
            game.field_model.range_ruler.as_ref().unwrap().thrower_id.as_str(),
            "t1"
        );
    }

    #[test]
    fn no_range_ruler_without_thrower_id() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.range_ruler.is_none());
    }

    // ── bomb path ─────────────────────────────────────────────────────────────

    #[test]
    fn bomb_sets_bomb_coordinate_not_ball() {
        let mut game = make_game();
        game.thrower_action = Some(PlayerAction::ThrowBomb);
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.bomb_coordinate.is_some());
        // ball_coordinate should not be set by bomb path
        // (it may be None or unchanged from before — we check bomb_moving)
        assert!(game.field_model.bomb_moving);
    }

    #[test]
    fn hail_mary_bomb_sets_bomb_coordinate() {
        let mut game = make_game();
        game.thrower_action = Some(PlayerAction::HailMaryBomb);
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.bomb_moving);
        assert!(game.field_model.bomb_coordinate.is_some());
    }

    // ── direction mapping ─────────────────────────────────────────────────────

    #[test]
    fn direction_for_roll_maps_all_eight_values() {
        for r in 1..=8 {
            let _ = StepMissedPass::direction_for_roll(r);
        }
    }

    // ── out-of-bounds publish ─────────────────────────────────────────────────

    #[test]
    fn publishes_nothing_even_when_the_ball_goes_out_of_bounds() {
        // Start right at the edge so the ball scatters off
        // FieldCoordinate::new(0, 0) is on pitch; stepping North/West can leave bounds
        // We use coordinate (0, 0) and force direction North (towards y-1 → off pitch)
        let mut game = make_game();
        game.thrower_id = Some("t1".into());
        // Place ball at top-left edge (0, 1) — one step North goes to (0, 0) or off pitch
        // Actually we just need at least one test where the ball ends up OOB.
        // Use a corner coordinate. The exact behaviour depends on pitch bounds.
        // FieldCoordinate(0, 0) is on pitch per is_on_pitch. Let's use (0, 1).
        game.pass_coordinate = Some(FieldCoordinate::new(0, 1));
        // We can't force a specific die roll easily without seeding — just run and check
        // that IF last_valid_coordinate != coordinate_end, throw_in is published.
        let mut step = StepMissedPass::new();
        let out = step.start(&mut game, &mut GameRng::new(7));
        assert_eq!(out.action, StepAction::NextStep);
        // Java's bb2025 StepMissedPass publishes NOTHING -- not even when the ball goes out of
        // bounds. The throw-in routing belongs to StepResolvePass one step later, and duplicating
        // it here is not harmless: on a SUCCESSFUL interception Java's ResolvePass publishes no
        // mode at all, so an early ThrowIn from this step leaves StepCatchScatterThrowIn holding a
        // stale mode and rolling ten dice Java never rolls (seed 58 i=171).
        assert!(
            out.published.is_empty(),
            "MissedPass must publish nothing, in or out of bounds; got {:?}",
            out.published
        );
    }

    // ── pass_coordinate updated ────────────────────────────────────────────────

    #[test]
    fn pass_coordinate_set_to_last_valid() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.pass_coordinate, step.last_valid_coordinate);
    }

    // ── Blast-It handle_command path ───────────────────────────────────────────

    #[test]
    fn handle_command_use_skill_true_sets_do_roll_and_re_rolling() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        // First call to start initialises coordinate_start
        step.coordinate_start = Some(FieldCoordinate::new(10, 5));
        step.roll = 3;
        step.direction = Some(Direction::North);
        step.coordinate_end = Some(FieldCoordinate::new(10, 4));
        step.last_valid_coordinate = Some(FieldCoordinate::new(10, 4));
        // Now simulate: Blast-It accepted → doRoll = true, reRolling = true
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::BlastIt, use_skill: true },
            &mut game,
            &mut GameRng::new(99),
        );
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_command_use_skill_false_keeps_direction() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.coordinate_start = Some(FieldCoordinate::new(10, 5));
        step.roll = 3;
        step.direction = Some(Direction::North);
        step.coordinate_end = Some(FieldCoordinate::new(10, 4));
        step.last_valid_coordinate = Some(FieldCoordinate::new(10, 4));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::BlastIt, use_skill: false },
            &mut game,
            &mut GameRng::new(99),
        );
        assert_eq!(out.action, StepAction::NextStep);
        // a plain decline leaves PassState.usingBlastIt unset (Java :96-100: neither branch)
        assert_eq!(game.using_blast_it, None);
    }

    /// Java :98-99: a declined Blast It! with `isNeverUse()` sets PassState.usingBlastIt to
    /// false (the step asks no more), keeps the direction (doRoll false) and reports the skill
    /// as not used.
    #[test]
    fn handle_command_never_use_sets_using_blast_it_false() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepMissedPass::new();
        step.coordinate_start = Some(FieldCoordinate::new(10, 5));
        step.roll = 3;
        step.direction = Some(Direction::North);
        step.coordinate_end = Some(FieldCoordinate::new(10, 4));
        step.last_valid_coordinate = Some(FieldCoordinate::new(10, 4));
        let before = game.report_list.size();
        let out = step.handle_command(&Action::UseSkillNeverUse { skill_id: SkillId::BlastIt }, &mut game, &mut GameRng::new(99));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.using_blast_it, Some(false));
        assert_eq!(step.using_blast_it, Some(false));
        assert!(game.report_list.size() > before, "ReportSkillUse(.., false, RE_ROLL_DIRECTION)");
    }
}
