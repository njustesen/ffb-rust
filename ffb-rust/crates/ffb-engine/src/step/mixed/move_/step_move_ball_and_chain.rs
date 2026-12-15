/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.move.StepMoveBallAndChain`.
///
/// Handles the BALL_AND_CHAIN skill during movement: rolls a random scatter direction,
/// optionally asks for a re-roll, then publishes COORDINATE_TO and BLOCK_DEFENDER_ID or
/// jumps to GOTO_LABEL_ON_END / GOTO_LABEL_ON_FALL_DOWN as appropriate.
///
/// Init parameters (mandatory): GOTO_LABEL_ON_END, GOTO_LABEL_ON_FALL_DOWN.
/// Incoming parameters: COORDINATE_FROM, COORDINATE_TO, BALL_AND_CHAIN_RE_ROLL_SETTING.
use ffb_model::enums::Direction;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::option::game_option_id;
use ffb_model::report::report_scatter_player::ReportScatterPlayer;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::{ReRollState, find_skill_reroll_source};

/// Java `ReRolledActions.DIRECTION` equivalent name.
const RE_ROLLED_ACTION: &str = "DIRECTION";
/// Java `CommonProperty.SETTING_RE_ROLL_BALL_AND_CHAIN` (its key).
const BALL_AND_CHAIN_MENU_PROPERTY: &str = "setting.reRollBallAndChain";
/// Java `CommonPropertyValue.SETTING_RE_ROLL_BALL_AND_CHAIN_ALWAYS`.
const BALL_AND_CHAIN_DEFAULT_VALUE_KEY: &str = "reRollBallAndChainAlways";

/// Java: `StepMoveBallAndChain` (mixed/move, BB2020 + BB2025).
/// Extends AbstractStepWithReRoll.
#[derive(Debug)]
pub struct StepMoveBallAndChain {
    /// Java: `fGotoLabelOnEnd` — label to jump to when a blocker is found.
    pub goto_label_on_end: String,
    /// Java: `fGotoLabelOnFallDown` — label to jump to when the player goes out of bounds.
    pub goto_label_on_fall_down: String,
    /// Java: `reRollSetting` — player preference for when to ask for a re-roll.
    pub re_roll_setting: Option<String>,
    /// Java: `fCoordinateFrom`
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: `fCoordinateTo`
    pub coordinate_to: Option<FieldCoordinate>,
    /// Java: `originalCoordinateTo`
    pub original_coordinate_to: Option<FieldCoordinate>,
    /// Java: `playerScatter` — the direction actually scattered.
    pub player_scatter: Option<Direction>,
    /// Re-roll tracking (AbstractStepWithReRoll).
    pub re_roll_state: ReRollState,
    /// The skill re-roll source offered by the skill-use dialog, committed only when the coach
    /// uses the skill (Java `setReRollSource(rerollSource)` in handleCommand).
    pub pending_skill_source: Option<ffb_model::enums::ReRollSource>,
}

impl StepMoveBallAndChain {
    pub fn new() -> Self { Self::default() }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (actingPlayer.getPlayer().hasSkillProperty(NamedProperties.movesRandomly)) { ... }
        // — the entire scatter body is gated on the acting player actually being a Ball & Chain
        // carrier; without this guard every ordinary move (COORDINATE_FROM/TO are published for
        // all of them) gets hijacked into a random scatter plus a forced block on landing.
        let moves_randomly = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::MOVES_RANDOMLY))
            .unwrap_or(false);
        if !moves_randomly {
            return StepOutcome::next();
        }

        let coord_from = match self.coordinate_from {
            Some(c) => c,
            None => return StepOutcome::next(),
        };
        let original_coord_to = match self.original_coordinate_to {
            Some(c) => c,
            None => return StepOutcome::next(),
        };

        // Java: boolean doRoll = playerScatter == null ||
        //   (getReRollSource() != null && UtilServerReRoll.useReRoll(this, getReRollSource(), actingPlayer.getPlayer()))
        let do_roll = if self.player_scatter.is_none() {
            true
        } else if let Some(ref src) = self.re_roll_state.re_roll_source.clone() {
            let pid = game.acting_player.player_id.clone().unwrap_or_default();
            crate::step::util_server_re_roll::use_reroll(game, src, &pid, rng)
        } else {
            false
        };

        // FINISH_BACKLOG R2.2b: the ScatterPlayer event goes with the ReportScatterPlayer (one per
        // roll, the re-rolled one included), attached to whichever outcome this call returns. It
        // was raised once per pass through the publish block instead: none for a scatter that
        // returned a re-roll prompt, one for the declined re-entry that reports nothing.
        let mut scatter_event: Option<ffb_model::events::GameEvent> = None;

        if do_roll {
            // Java: int scatterRoll = getGameState().getDiceRoller().rollThrowInDirection()
            // — rollThrowInDirection() is rollDice(6), a d6 (NOT a d8 scatter): the B&C player
            // scatters ONE square in a throw-in direction biased toward the intended move.
            let scatter_roll = rng.d6();

            // Determine base direction from coordinate delta (East/West/South/North)
            let base_dir = if coord_from.x < original_coord_to.x {
                Direction::East
            } else if coord_from.x > original_coord_to.x {
                Direction::West
            } else if coord_from.y < original_coord_to.y {
                Direction::South
            } else {
                Direction::North
            };

            let scatter_dir = interpret_throw_in_direction(base_dir, scatter_roll);
            self.player_scatter = Some(scatter_dir);

            let new_coord = scatter_one_square(coord_from, scatter_dir);
            self.coordinate_to = Some(new_coord);

            // Java: getResult().addReport(new ReportScatterPlayer(fCoordinateFrom, fCoordinateTo, new Direction[]{playerScatter}, new int[]{scatterRoll}))
            game.report_list.add(ReportScatterPlayer::new(coord_from, new_coord, vec![scatter_dir], vec![scatter_roll], None));
            // Java :190 `game.getFieldModel().add(new MoveSquare(fCoordinateTo, 0, 0))`
            game.field_model.add_move_square(ffb_model::types::MoveSquare::new(new_coord, 0, 0));
            scatter_event = Some(ffb_model::events::GameEvent::ScatterPlayer {
                player_id: game.acting_player.player_id.clone().unwrap_or_default(),
                coords: vec![new_coord],
            });

            // Java: if (getReRollSource() == null) { ... askForReRoll? ... }
            // (Java bb2016's own StepMoveBallAndChain has no re-roll dialog at all; it is
            // `step/bb2016/move_/step_move_ball_and_chain.rs`.)
            if self.re_roll_state.re_roll_source.is_none() {
                // §U1.5 DODGE_BLOCK_SETTING (n338 a43be1b60; head bb2025
                // StepMoveBallAndChain.java:191-195): without a reRollBallAndChain setting no
                // re-roll is asked for. bb2025 only (§U1.8): head bb2020
                // StepMoveBallAndChain.java:191 keeps `boolean askForReRoll = true;`.
                let setting_missing = self.re_roll_setting.as_deref().map_or(true, str::is_empty);
                let guard_missing = game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::DODGE_BLOCK_SETTING);
                if !(guard_missing && setting_missing)
                    && should_ask_for_reroll(self.re_roll_setting.as_deref(), game, new_coord) {
                    // Java: `ReRollSource reRollSource = UtilCards.getUnusedRerollSource(actingPlayer,
                    //   RE_ROLLED_ACTION); if (reRollSource != null) { showDialog(...); return; }
                    //   askForReRoll = ALLOW_BALL_AND_CHAIN_RE_ROLL.isEnabled(); if (askForReRoll && ...)`
                    // — a skill-granted reroll source (e.g. WhirlingDervish) is offered
                    // *independent* of the ALLOW_BALL_AND_CHAIN_RE_ROLL option, which only gates
                    // the TRR-backed reroll. `ask_for_reroll_if_available` (below) already checks
                    // the skill source first, so pre-checking here just decides whether we're
                    // allowed to fall through to it for the TRR-only case; a present skill source
                    // always takes this call regardless of the option.
                    let has_skill_source = find_skill_reroll_source(game, RE_ROLLED_ACTION).is_some();
                    // Java: `askForReRoll = ((GameOptionBoolean) game.getOptions()
                    //   .getOptionWithDefault(GameOptionId.ALLOW_BALL_AND_CHAIN_RE_ROLL)).isEnabled();`
                    // — defaults to `false`, so without this gate a TRR-backed reroll was
                    // (incorrectly) always offered even with no skill reroll source present.
                    let option_allows_trr = game.options.is_enabled(game_option_id::ALLOW_BALL_AND_CHAIN_RE_ROLL);

                    if has_skill_source {
                        // Java: `UtilServerDialog.showDialog(new DialogSkillUseParameter(actingPlayer,
                        //   reRollSource.getSkill(game), 0, SETTING_RE_ROLL_BALL_AND_CHAIN, ..ALWAYS))`
                        // -- a SKILL-USE dialog answered with CLIENT_USE_SKILL, not a re-roll offer.
                        // Rust raised the team re-roll offer for it, so the agents answered it with
                        // their re-roll policy while ParityRunner answered Java's SKILL_USE through the
                        // skill-use one (star tier: Fungus the Loon's Whirling Dervish, bb2025).
                        let pid = game.acting_player.player_id.clone().unwrap_or_default();
                        if let Some(sid) = unused_direction_reroll_skill(game, &pid) {
                            self.pending_skill_source = find_skill_reroll_source(game, RE_ROLLED_ACTION);
                            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                                game,
                                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                                    ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                        player_id: Some(pid.clone()),
                                        skill: Some(sid),
                                        minimum_roll: 0,
                                        // Java CommonProperty.SETTING_RE_ROLL_BALL_AND_CHAIN (key)
                                        menu_property: Some("setting.reRollBallAndChain".to_string()),
                                        // Java CommonPropertyValue.SETTING_RE_ROLL_BALL_AND_CHAIN_ALWAYS
                                        default_value_key: Some("reRollBallAndChainAlways".to_string()),
                                        ..Default::default()
                                    },
                                ),
                                false,
                            );
                            return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                                player_id: pid,
                                skill_id: sid as u16,
                                skill_name: format!("{:?}", sid),
                            }).with_events(scatter_event.take().into_iter().collect());
                        }
                    }
                    if !has_skill_source && option_allows_trr {
                        // Java (:225-227): `UtilServerReRoll.askForReRollIfAvailable(gameState,
                        //   actingPlayer.getPlayer(), RE_ROLLED_ACTION, 0, false, null, null,
                        //   CommonProperty.SETTING_RE_ROLL_BALL_AND_CHAIN,
                        //   CommonPropertyValue.SETTING_RE_ROLL_BALL_AND_CHAIN_ALWAYS)` -- the dialog
                        // carries the menu property and its default value.
                        let acting = game.acting_player.player_id.clone();
                        if let Some(prompt) = crate::step::util_server_re_roll::ask_for_reroll_if_available_full(
                            game,
                            acting.as_deref(),
                            RE_ROLLED_ACTION,
                            0,
                            false,
                            None,
                            Some(BALL_AND_CHAIN_MENU_PROPERTY),
                            Some(BALL_AND_CHAIN_DEFAULT_VALUE_KEY),
                            None,
                        ) {
                            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new(RE_ROLLED_ACTION));
                            // Java: `rerollSource` is only committed via `setReRollSource(rerollSource)`
                            // in `handleCommand` once the player accepts (isSkillUsed()==true). We stash
                            // the *offered* source here (mirroring `AgentPrompt::ReRollOffer.source`) so
                            // `handle_command` has something to commit-or-discard based on the reply,
                            // matching the pattern used by e.g. `StepGoForIt::execute_step`.
                            if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                                self.re_roll_state.re_roll_source = Some(source.clone());
                            }
                            return StepOutcome::cont().with_prompt(prompt)
                                .with_events(scatter_event.take().into_iter().collect());
                        }
                    }
                }
            }
        }

        // Java: the in-bounds check, COORDINATE_TO publish, and blocker check are OUTSIDE the
        // `if (doRoll)` block — so when a re-roll is DECLINED (re-entry with playerScatter set
        // and doRoll=false), Java still re-publishes the already-computed fCoordinateTo and
        // re-checks for a blocker. Rust had them INSIDE do_roll, so a declined B&C re-roll
        // returned NEXT_STEP with no COORDINATE_TO — the following StepMove kept InitMoving's
        // ORIGINAL planned square instead of the scattered one, and the multi-square walk
        // forked (goblin bb2020 seed 6 i=103; dormant until ITER13 enabled the re-roll offer).
        // Guard on a computed scatter so an ordinary (non-B&C) move that reached here with no
        // coordinate_to still no-ops.
        let Some(new_coord) = self.coordinate_to else {
            return StepOutcome::next();
        };
        {
            let pid = game.acting_player.player_id.clone().unwrap_or_default();
            let mut outcome = StepOutcome::next()
                .with_events(scatter_event.take().into_iter().collect());
            // Java: if (!FieldCoordinateBounds.FIELD.isInBounds(fCoordinateTo))
            if !is_in_bounds(new_coord) {
                // Java: publishParameter(INJURY_TYPE, new InjuryTypeCrowdPush())
                // Java: setNextAction(GOTO_LABEL, fGotoLabelOnFallDown)
                // The INJURY_TYPE publish was MISSING — StepFallDown then defaulted to
                // InjuryTypeDropGFI (fallingDownCausesTurnover=TRUE), so a Ball & Chain Fanatic
                // wandering off the pitch on its own compulsory move wrongly ended the team's turn
                // (and took the wrong injury) — InjuryTypeCrowdPush.fallingDownCausesTurnover=false,
                // so it is NOT a turnover (goblin seed 27 i=105).
                // The scatter's event goes with it: Java reported the off-pitch scatter above,
                // and this fresh outcome dropped the event (ogre v goblin bb2020 seed 1005246).
                let out = StepOutcome::goto(&self.goto_label_on_fall_down.clone())
                    .with_events(std::mem::take(&mut outcome.events))
                    .publish(StepParameter::InjuryTypeName("InjuryTypeCrowdPush".into()));
                // CROWD_TURNOVER_BB2025 (n147 + n150, 07-18): the bb2025 subclass's
                // leavingPitchCausesTurnover (0909 bb2025/move/StepMoveBallAndChain.java:19-21,
                // mixed :234-236) ends the turn for an acting-team player going into the crowd.
                let acting_team_has_player = if game.home_playing { &game.team_home } else { &game.team_away }
                    .players.iter().any(|p| p.id == pid);
                if game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::CROWD_TURNOVER_BB2025)
                    && acting_team_has_player
                {
                    return out.publish(StepParameter::EndTurn(true));
                }
                return out;
            }

            // Java: publishParameter(COORDINATE_TO, fCoordinateTo)
            outcome = outcome.publish(StepParameter::CoordinateTo(new_coord));

            // Java: Player<?> blockDefender = game.getFieldModel().getPlayer(fCoordinateTo)
            let block_defender_id = game.field_model.player_at(new_coord).cloned();
            if let Some(bid) = block_defender_id {
                // Java: actingPlayer.setCurrentMove(actingPlayer.getCurrentMove() + 1)
                game.acting_player.current_move += 1;
                // Java: actingPlayer.setGoingForIt(UtilPlayer.isNextMoveGoingForIt(game)) — a
                // Ball & Chain mover whose compulsory block lands beyond MA is RUSHING it, and
                // the downstream StepGoForIt rolls the rush d6 off this flag. Missing it, the
                // Fanatic's over-MA block skipped Java's rush roll and desynced the stream
                // (goblin bb2025 seed 87 step 17).
                game.acting_player.goes_for_it =
                    ffb_model::util::util_player::UtilPlayer::is_next_move_going_for_it(game);
                outcome = outcome.publish(StepParameter::BlockDefenderId(bid));
                let lbl = self.goto_label_on_end.clone();
                return StepOutcome::goto(&lbl)
                    .with_events(outcome.events)
                    .with_published(outcome.published);
            }

            outcome
        }
    }
}

impl Default for StepMoveBallAndChain {
    fn default() -> Self {
        Self {
            goto_label_on_end: String::new(),
            goto_label_on_fall_down: String::new(),
            re_roll_setting: None,
            coordinate_from: None,
            coordinate_to: None,
            original_coordinate_to: None,
            player_scatter: None,
            re_roll_state: ReRollState::new(),
            pending_skill_source: None,
        }
    }
}

impl Step for StepMoveBallAndChain {
    fn id(&self) -> StepId { StepId::MoveBallAndChain }

    /// Java `toJsonValue` (:254-264) after AbstractStepWithReRoll's keys.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("gotoLabelOnFallDown".into(), step_json::label(&self.goto_label_on_fall_down));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
        obj.insert("direction".into(), self.player_scatter.map(|d| d.name()).into());
        obj.insert("coordinate".into(), step_json::coordinate(self.original_coordinate_to));
        obj.insert("ballAndChainReRollSetting".into(), self.re_roll_setting.as_deref().into());
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_END,
    /// GOTO_LABEL_ON_FALL_DOWN, COORDINATE_FROM, COORDINATE_TO, DIRECTION, COORDINATE,
    /// BALL_AND_CHAIN_RE_ROLL_SETTING — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.goto_label_on_fall_down = j.label("gotoLabelOnFallDown");
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.coordinate_to = j.coordinate("coordinateTo");
        self.player_scatter = j.opt_str("direction").and_then(|d| ffb_model::enums::Direction::from_name(&d));
        self.original_coordinate_to = j.coordinate("coordinate");
        self.re_roll_setting = j.opt_str("ballAndChainReRollSetting");
    }

    /// R5.4e: the skill re-roll source the open skill-use offer would commit.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::step_json::unsaved_put(obj, "pendingSkillSource", &self.pending_skill_source);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        self.pending_skill_source = crate::step::step_json::unsaved_get(obj, "pendingSkillSource").unwrap_or(None);
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL → `clientCommandUseSkill.getSkill().getRerollSource(RE_ROLLED_ACTION)`
        //   != null → setReRolledAction(RE_ROLLED_ACTION);
        //   getResult().addReport(new ReportSkillUse(playerId, skill, skillUsed, SkillUse.RE_ROLL_DIRECTION));
        //   if (skillUsed) setReRollSource(rerollSource).
        //
        // Rust: `ask_for_reroll_if_available` returns `AgentPrompt::ReRollOffer`, and per the
        // engine's uniform agent-response mapping (see `agent.rs`, `AgentPrompt::ReRollOffer =>
        // Action::UseReRoll`), the reply always arrives as `Action::UseReRoll`, never
        // `Action::UseSkill` — matching on `UseSkill` here left this branch permanently
        // unreachable, so the offered `re_roll_source` (stashed in `execute_step` when the
        // prompt was issued) was never committed on accept nor cleared on decline, and the
        // scatter re-roll could never actually be consumed.
        // Java: CLIENT_USE_SKILL for a skill with a DIRECTION re-roll source (the skill-use dialog
        // above): setReRolledAction; addReport(new ReportSkillUse(playerId, skill, skillUsed,
        // RE_ROLL_DIRECTION)); if (skillUsed) setReRollSource(rerollSource).
        if let Action::UseSkill { skill_id, use_skill } = action {
            if skill_id.reroll_sources_for(game.rules).iter().any(|(a, _)| *a == RE_ROLLED_ACTION) {
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new(RE_ROLLED_ACTION));
                let pid = game.acting_player.player_id.clone();
                game.report_list.add(ReportSkillUse::new(pid, *skill_id, *use_skill, SkillUse::RE_ROLL_DIRECTION));
                if *use_skill {
                    self.re_roll_state.re_roll_source = self.pending_skill_source.take();
                }
                self.pending_skill_source = None;
                return self.execute_step(game, rng);
            }
        }
        if let Action::UseReRoll { use_reroll } = action {
            // Java writes `ReportSkillUse(..., RE_ROLL_DIRECTION)` only in its CLIENT_USE_SKILL
            // branch — a SKILL re-roll answered through the use-skill dialog. The prompt Rust
            // raises here is the team re-roll offer, whose Java twin is CLIENT_USE_RE_ROLL and
            // reports nothing; the placeholder `SkillId::Block` report that used to be written
            // here had no Java counterpart (goblin bb2020 report diff, H.50).
            if !use_reroll {
                self.re_roll_state.re_roll_source = None;
            }
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CoordinateFrom(v)        => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v)           => {
                self.coordinate_to = Some(*v);
                self.original_coordinate_to = Some(*v);
                true
            }
            StepParameter::BallAndChainRrSetting(v) => { self.re_roll_setting = v.clone(); true }
            StepParameter::GotoLabelOnEnd(v)         => { self.goto_label_on_end = v.clone(); true }
            StepParameter::GotoLabelOnFallDown(v)    => { self.goto_label_on_fall_down = v.clone(); true }
            _ => false,
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Java: `ThrowInMechanic.interpretThrowInDirectionRoll(baseDir, roll)`.
/// Maps a d8 roll (1-8) to a scatter direction based on the facing direction.
/// The Java implementation uses a fixed lookup table per facing.
fn interpret_throw_in_direction(base: Direction, roll: i32) -> Direction {
    // Mirrors Java ThrowInMechanic.interpretThrowInDirectionRoll(Direction, int) — a d6
    // (roll 1..=6) mapping to a 3-way spread centred on the template direction:
    //   1-2 → left-of-centre, 3-4 → centre, 5-6 → right-of-centre.
    // The B&C step only ever passes EAST/WEST/NORTH/SOUTH as the base.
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

/// Move one square in `dir` from `from`.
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

/// Java: `FieldCoordinateBounds.FIELD.isInBounds(coord)` — the pitch is (0,0)..(25,14).
///
/// This was a hand-rolled copy that allowed `y` up to **16**, i.e. two phantom rows below the
/// bottom sideline. A Ball & Chain player walking down the sideline that scattered off the pitch at
/// y=15 was therefore left standing on a square that does not exist, instead of being pushed into
/// the crowd: Java ran `StepFallDown` with `InjuryTypeCrowdPush` (a crowd injury, then the chain
/// injury from `dropPlayer`) and Rust ran neither, losing 3 dice and desyncing everything after
/// (goblin bb2020 seed 81, rng 67 — the player had walked 8,9,…,14 down the sideline).
fn is_in_bounds(coord: FieldCoordinate) -> bool {
    FieldCoordinateBounds::FIELD.is_in_bounds(coord)
}

/// Java: check the reRollSetting to decide whether to ask the player for a re-roll.
/// Java: `UtilCards.getUnusedRerollSource(actingPlayer, DIRECTION).getSkill(game)` -- the unused
/// skill that provides the DIRECTION re-roll (Whirling Dervish).
fn unused_direction_reroll_skill(game: &Game, player_id: &str) -> Option<SkillId> {
    let p = game.player(player_id)?;
    p.all_skill_ids()
        .filter(|id| !p.used_skills.contains(id))
        .find(|id| id.reroll_sources_for(game.rules).iter().any(|(a, _)| *a == RE_ROLLED_ACTION))
}

fn should_ask_for_reroll(setting: Option<&str>, game: &Game, coord_to: FieldCoordinate) -> bool {
    const NEVER: &str = "reRollBallAndChainNever";
    const TEAM_MATE: &str = "reRollBallAndChainTeamMate";
    const NO_OPPONENT: &str = "reRollBallAndChainNoOpponent";

    match setting {
        Some(s) if s == NEVER => false,
        Some(s) if s == TEAM_MATE => {
            // ask only when about to land on a team-mate
            game.field_model.player_at(coord_to)
                .map_or(false, |pid| is_acting_team(game, pid))
        }
        Some(s) if s == NO_OPPONENT => {
            // ask unless the target square has an opponent
            !game.field_model.player_at(coord_to)
                .map_or(false, |pid| !is_acting_team(game, pid))
        }
        _ => true,
    }
}

/// Returns true if `player_id` belongs to the currently acting team.
fn is_acting_team(game: &Game, player_id: &str) -> bool {
    if game.home_playing {
        game.team_home.players.iter().any(|p| p.id == player_id)
    } else {
        game.team_away.players.iter().any(|p| p.id == player_id)
    }
}

// Extension to add convenience helpers to StepOutcome
trait StepOutcomeBuilder {
    fn with_published(self, params: Vec<StepParameter>) -> Self;
}

impl StepOutcomeBuilder for StepOutcome {
    fn with_published(mut self, params: Vec<StepParameter>) -> Self {
        self.published.extend(params);
        self
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        // The re-roll prompts below are base behaviour (DODGE_BLOCK_SETTING asks none without a setting).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game
    }

    /// Install an acting player at (10,8) carrying the given skills. The step's whole body is
    /// gated on the acting player having `movesRandomly` (Ball & Chain), so every test that
    /// expects a scatter must set up a real carrier.
    fn add_acting_player_with_skills(game: &mut Game, skills: Vec<ffb_model::model::skill_def::SkillWithValue>) {
        use ffb_model::enums::{PlayerType, PlayerGender, PS_STANDING};
        use ffb_model::model::player::Player;
        game.team_home.players.push(Player {
            id: "mover".into(), name: "mover".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: skills,
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("mover", FieldCoordinate::new(10, 8));
        game.field_model.set_player_state("mover", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
    }

    fn add_ball_and_chain_acting_player(game: &mut Game) {
        use ffb_model::model::skill_def::SkillWithValue;
        add_acting_player_with_skills(game, vec![SkillWithValue::new(SkillId::BallAndChain)]);
    }

    #[test]
    fn interpret_throw_in_direction_matches_java_d6_table() {
        // Java ThrowInMechanic.interpretThrowInDirectionRoll(Direction, int): a d6 mapping,
        // 1-2 left-of-centre, 3-4 centre, 5-6 right-of-centre. Regression guard against the
        // old d8 scatter table (which let e.g. an EAST bias scatter NW/W).
        use Direction::*;
        let cases = [
            (East,  [Northeast, Northeast, East, East, Southeast, Southeast]),
            (West,  [Southwest, Southwest, West, West, Northwest, Northwest]),
            (North, [Northwest, Northwest, North, North, Northeast, Northeast]),
            (South, [Southeast, Southeast, South, South, Southwest, Southwest]),
        ];
        for (base, expected) in cases {
            for roll in 1..=6i32 {
                assert_eq!(
                    interpret_throw_in_direction(base, roll), expected[(roll - 1) as usize],
                    "base={base:?} roll={roll}"
                );
            }
        }
    }

    #[test]
    fn no_coords_returns_next() {
        let mut step = StepMoveBallAndChain::new();
        let mut game = make_game();
        let mut rng = GameRng::new(42);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn in_bounds_scatter_produces_coordinate_to_param() {
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();
        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        // Seed 2 → roll_d8 returns a specific value; all in-bounds landing
        let mut rng = GameRng::new(2);
        let out = step.start(&mut game, &mut rng);
        // Should not be Continue (no reroll offer expected without TRR)
        let has_coord_to = out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_)));
        // Either coord_to published (empty target sq) or goto-label (blocker/OOB)
        let meaningful = has_coord_to
            || out.action == StepAction::GotoLabel
            || out.action == StepAction::NextStep;
        assert!(meaningful);
    }

    /// Java `FieldCoordinateBounds.FIELD` is (0,0)..(25,14). This test used to assert (25,16) was
    /// IN bounds — two phantom rows below the bottom sideline — which is what let a Ball & Chain
    /// player scatter off the pitch and keep standing instead of being crowd-pushed.
    #[test]
    fn is_in_bounds_edge_cases() {
        assert!(is_in_bounds(FieldCoordinate::new(0, 0)));
        assert!(is_in_bounds(FieldCoordinate::new(25, 14)));
        assert!(!is_in_bounds(FieldCoordinate::new(-1, 0)));
        assert!(!is_in_bounds(FieldCoordinate::new(26, 0)));
        assert!(!is_in_bounds(FieldCoordinate::new(0, -1)));
        // The bottom sideline: y=15 is the crowd, not the pitch.
        assert!(!is_in_bounds(FieldCoordinate::new(12, 15)));
        assert!(!is_in_bounds(FieldCoordinate::new(0, 17)));
    }

    #[test]
    fn scatter_one_square_directions() {
        let origin = FieldCoordinate::new(5, 5);
        assert_eq!(scatter_one_square(origin, Direction::North),     FieldCoordinate::new(5, 4));
        assert_eq!(scatter_one_square(origin, Direction::East),      FieldCoordinate::new(6, 5));
        assert_eq!(scatter_one_square(origin, Direction::Southwest), FieldCoordinate::new(4, 6));
    }

    #[test]
    fn scatter_player_report_added_on_roll() {
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();
        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        let mut rng = GameRng::new(2);
        step.start(&mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SCATTER_PLAYER));
    }

    /// Java `mixed/move/StepMoveBallAndChain` :187-190: after the scatter report the square the
    /// player scatters to becomes a move square, `fieldModel.add(new MoveSquare(fCoordinateTo, 0,
    /// 0))` (FUMBBL replay 1964763 tape command 34: Rust left it out and the state hash differed).
    #[test]
    fn the_scatter_square_becomes_a_move_square() {
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();
        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        step.start(&mut game, &mut GameRng::new(2));
        let to = step.coordinate_to.expect("scattered");
        let square = game.field_model.move_squares.get(&to).expect("a move square on the scatter square");
        assert_eq!((square.minimum_roll_dodge, square.minimum_roll_gfi), (0, 0));
    }

    /// Java `mixed/move/StepMoveBallAndChain` adds the ReportScatterPlayer inside `if (doRoll)`,
    /// before the `FieldCoordinateBounds.FIELD.isInBounds` check, so an off-pitch scatter is
    /// reported too: its ScatterPlayer event must ride on the crowd-push GOTO (ogre v goblin
    /// bb2020 seed 1005246: rust 15 events, java 16 reports).
    #[test]
    fn off_pitch_scatter_keeps_its_scatter_event() {
        let at = FieldCoordinate::new(10, 0);
        let mut seed = 0u64;
        // moving east along the top sideline: a 1-2 scatters north-east, off the pitch
        while GameRng::new(seed).d6() > 2 { seed += 1; assert!(seed < 500); }
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(at);
        step.coordinate_to = Some(FieldCoordinate::new(11, 0));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 0));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();
        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        game.field_model.set_player_coordinate("mover", at);
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.goto_label.as_deref(), Some("fall"));
        assert_eq!(out.events.iter()
            .filter(|e| matches!(e, ffb_model::events::GameEvent::ScatterPlayer { .. })).count(), 1);
    }

    /// n147 + n150: from CROWD_TURNOVER_BB2025 a bb2025 Ball & Chain player of the acting team
    /// scattering into the crowd publishes END_TURN (0909 mixed StepMoveBallAndChain.java:234-236
    /// via bb2025 leavingPitchCausesTurnover); 3.2.0 and bb2020 do not.
    #[test]
    fn a_ball_and_chain_player_into_the_crowd_ends_the_turn_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let at = FieldCoordinate::new(10, 0);
        let mut seed = 0u64;
        while GameRng::new(seed).d6() > 2 { seed += 1; }
        for (rules, rev, want) in [(Rules::Bb2025, "base", false), (Rules::Bb2025, "0909", true), (Rules::Bb2020, "0909", false)] {
            let mut step = StepMoveBallAndChain::new();
            step.coordinate_from = Some(at);
            step.coordinate_to = Some(FieldCoordinate::new(11, 0));
            step.original_coordinate_to = Some(FieldCoordinate::new(11, 0));
            step.goto_label_on_end = "end".into();
            step.goto_label_on_fall_down = "fall".into();
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.server_revision = ServerRevision::at(rev).unwrap();
            add_ball_and_chain_acting_player(&mut game);
            game.field_model.set_player_coordinate("mover", at);
            let out = step.start(&mut game, &mut GameRng::new(seed));
            assert_eq!(out.goto_label.as_deref(), Some("fall"));
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))), want, "{rules:?} {rev}");
        }
    }

    /// Regression test: Java gates the whole step on
    /// `actingPlayer.getPlayer().hasSkillProperty(NamedProperties.movesRandomly)` — a prior
    /// translation dropped the guard, so EVERY ordinary move (COORDINATE_FROM/TO are published
    /// for all of them by StepInitMoving) was hijacked into a random scatter plus a forced
    /// block on whoever stood on the landing square.
    #[test]
    fn ordinary_mover_without_ball_and_chain_is_skipped() {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();
        let mut game = make_game();
        add_acting_player_with_skills(&mut game, vec![SkillWithValue::new(SkillId::Block)]);
        let mut rng = GameRng::new(2);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SCATTER_PLAYER));
        assert!(out.events.is_empty(), "no ScatterPlayer event for an ordinary mover");
    }

    #[test]
    fn no_scatter_player_report_when_no_coords() {
        let mut step = StepMoveBallAndChain::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SCATTER_PLAYER));
    }

    #[test]
    fn set_parameter_coordinate_to_sets_both() {
        let mut step = StepMoveBallAndChain::new();
        let coord = FieldCoordinate::new(7, 3);
        step.set_parameter(&StepParameter::CoordinateTo(coord));
        assert_eq!(step.coordinate_to, Some(coord));
        assert_eq!(step.original_coordinate_to, Some(coord));
    }

    /// Regression test for the bug where `re_roll_source` was never stashed when the
    /// re-roll offer was made, and `handle_command` matched the wrong `Action` variant
    /// (`UseSkill` instead of the `UseReRoll` the agent actually sends in reply to
    /// `AgentPrompt::ReRollOffer` — see `agent.rs`). Before the fix, accepting the
    /// re-roll offer had no effect: `re_roll_source` stayed `None`, so the next
    /// `execute_step` call's `doRoll` check was always false and the reroll (and its
    /// TRR consumption) never happened.
    #[test]
    fn accepting_reroll_offer_consumes_trr_and_rerolls() {
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();

        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        game.turn_data_home.rerolls = 1;
        game.turn_data_home.reroll_used = false;
        // Java defaults ALLOW_BALL_AND_CHAIN_RE_ROLL to false — the TRR offer only fires
        // once the house rule is turned on.
        game.options.set(game_option_id::ALLOW_BALL_AND_CHAIN_RE_ROLL, "true");

        let mut rng = GameRng::new(2);
        let out = step.start(&mut game, &mut rng);

        // A re-roll offer should have been made and the offered source stashed.
        assert_eq!(out.action, StepAction::Continue);
        assert!(step.re_roll_state.re_roll_source.is_some(), "re_roll_source must be stashed when the offer is issued");
        assert!(step.player_scatter.is_some());

        // Agent accepts the re-roll (Action::UseReRoll, per agent.rs's uniform
        // ReRollOffer -> UseReRoll mapping — never Action::UseSkill for this prompt).
        let out2 = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);

        // The TRR must actually be consumed and the step must not simply bail out to
        // NextStep without re-rolling (the pre-fix behavior).
        assert_eq!(game.turn_data_home.rerolls, 0, "accepting the offer must consume the TRR");
        assert!(out2.action == StepAction::NextStep || out2.action == StepAction::GotoLabel || out2.action == StepAction::Continue);
    }

    /// Java mixed StepMoveBallAndChain :225-227 asks with `askForReRollIfAvailable(gameState, player,
    /// RE_ROLLED_ACTION, 0, false, null, null, CommonProperty.SETTING_RE_ROLL_BALL_AND_CHAIN,
    /// CommonPropertyValue.SETTING_RE_ROLL_BALL_AND_CHAIN_ALWAYS)`, which reaches the dialog
    /// (bb2025 RollMechanic.java:287-288 DialogReRollPropertiesParameter; bb2020
    /// RollMechanic.java:262-264 DialogReRollParameter): `menuProperty` and `defaultValueKey` set.
    #[test]
    fn the_team_re_roll_dialog_carries_the_ball_and_chain_menu_property() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        for rules in [Rules::Bb2025, Rules::Bb2020] {
            let mut step = StepMoveBallAndChain::new();
            step.coordinate_from = Some(FieldCoordinate::new(10, 8));
            step.coordinate_to = Some(FieldCoordinate::new(11, 8));
            step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
            step.goto_label_on_end = "end".into();
            step.goto_label_on_fall_down = "fall".into();
            let mut game = make_game();
            game.rules = rules;
            add_ball_and_chain_acting_player(&mut game);
            game.turn_data_home.rerolls = 1;
            game.options.set(game_option_id::ALLOW_BALL_AND_CHAIN_RE_ROLL, "true");
            let out = step.start(&mut game, &mut GameRng::new(2));
            assert_eq!(out.action, StepAction::Continue, "{rules:?}");
            let (menu, default) = match &game.dialog_parameter {
                Some(DialogParameter::ReRollProperties(p)) => (p.menu_property.clone(), p.default_value_key.clone()),
                Some(DialogParameter::ReRoll(p)) => (p.menu_property.clone(), p.default_value_key.clone()),
                other => panic!("{rules:?}: no re-roll dialog: {other:?}"),
            };
            assert_eq!(menu.as_deref(), Some("setting.reRollBallAndChain"), "{rules:?}");
            assert_eq!(default.as_deref(), Some("reRollBallAndChainAlways"), "{rules:?}");
        }
    }

    #[test]
    fn declining_reroll_offer_clears_source_and_does_not_consume_trr() {
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();

        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        game.turn_data_home.rerolls = 1;
        game.turn_data_home.reroll_used = false;
        game.options.set(game_option_id::ALLOW_BALL_AND_CHAIN_RE_ROLL, "true");

        let mut rng = GameRng::new(2);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(step.re_roll_state.re_roll_source.is_some());

        let out2 = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);

        assert!(step.re_roll_state.re_roll_source.is_none(), "declining must clear the stashed source");
        assert_eq!(game.turn_data_home.rerolls, 1, "declining must not consume the TRR");
        // FINISH_BACKLOG R2.2b: one ScatterPlayer event per ReportScatterPlayer -- the first
        // scatter's event rides with the offer, the declined re-entry reports and raises nothing.
        let scatter = |o: &StepOutcome| o.events.iter()
            .filter(|e| matches!(e, ffb_model::events::GameEvent::ScatterPlayer { .. })).count();
        assert_eq!((scatter(&out), scatter(&out2)), (1, 0));
        let reports = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::SCATTER_PLAYER).count();
        assert_eq!(reports, 1);
    }

    /// Regression test: Java only offers a TRR-backed Ball & Chain reroll when
    /// `ALLOW_BALL_AND_CHAIN_RE_ROLL` is enabled (defaults to `false`). A prior Rust
    /// translation ignored this option entirely and always offered the TRR reroll
    /// whenever one was available.
    #[test]
    fn trr_reroll_not_offered_when_option_disabled() {
        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();

        let mut game = make_game();
        add_ball_and_chain_acting_player(&mut game);
        game.turn_data_home.rerolls = 1;
        game.turn_data_home.reroll_used = false;
        // ALLOW_BALL_AND_CHAIN_RE_ROLL left unset — Java's default is `false`.

        let mut rng = GameRng::new(2);
        let out = step.start(&mut game, &mut rng);

        assert_ne!(out.action, StepAction::Continue, "no reroll offer should be made with the option disabled");
        assert!(step.re_roll_state.re_roll_source.is_none());
        assert_eq!(game.turn_data_home.rerolls, 1, "TRR must be untouched when no offer was made");
    }

    /// Regression test: Java checks `UtilCards.getUnusedRerollSource(actingPlayer,
    /// RE_ROLLED_ACTION)` (e.g. WhirlingDervish's registered DIRECTION reroll)
    /// *independent* of the `ALLOW_BALL_AND_CHAIN_RE_ROLL` option — a skill-granted
    /// reroll is still offered even when the house rule is off. A prior translation's
    /// `find_skill_reroll_source` didn't map "DIRECTION" to any skill at all, so
    /// WhirlingDervish could never reroll Ball & Chain scatter.
    #[test]
    fn whirling_dervish_reroll_offered_even_with_option_disabled() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::{SkillId, PlayerType, PlayerGender, PS_STANDING};
        use ffb_model::model::player::Player;

        let mut step = StepMoveBallAndChain::new();
        step.coordinate_from = Some(FieldCoordinate::new(10, 8));
        step.coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
        step.goto_label_on_end = "end".into();
        step.goto_label_on_fall_down = "fall".into();

        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "mover".into(), name: "mover".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::BallAndChain), SkillWithValue::new(SkillId::WhirlingDervish)],
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("mover", FieldCoordinate::new(10, 8));
        game.field_model.set_player_state("mover", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        // ALLOW_BALL_AND_CHAIN_RE_ROLL left unset/false — must not matter for a skill reroll.

        let mut rng = GameRng::new(2);
        let out = step.start(&mut game, &mut rng);

        assert_eq!(out.action, StepAction::Continue, "a WhirlingDervish skill reroll must be offered regardless of the option");
        // Java offers it as DialogSkillUseParameter (a skill-use prompt); the source is committed
        // only once the coach uses the skill.
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { ref skill_name, .. })
            if skill_name == "WhirlingDervish"), "{:?}", out.prompt);
        assert!(step.re_roll_state.re_roll_source.is_none());
        assert_eq!(step.pending_skill_source.as_ref().map(|s| s.name.as_str()), Some("WhirlingDervish"));
        // Declining reports RE_ROLL_DIRECTION used=false and keeps the scatter.
        let _ = step.handle_command(&Action::UseSkill { skill_id: SkillId::WhirlingDervish, use_skill: false }, &mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
        assert!(step.re_roll_state.re_roll_source.is_none());
    }

    /// §U1.5 DODGE_BLOCK_SETTING (n338 a43be1b60; head bb2025 StepMoveBallAndChain.java:191-195):
    /// without a reRollBallAndChain setting the Whirling Dervish re-roll is not asked for; with
    /// one it is.
    #[test]
    fn whirling_dervish_reroll_needs_a_setting_from_the_switch_on() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::{SkillId, PlayerType, PlayerGender, PS_STANDING};
        use ffb_model::model::player::Player;
        // §U1.8: the guard is bb2025 only. Head bb2020 StepMoveBallAndChain.java:191-195 keeps
        // `boolean askForReRoll = true;` and reads the setting only `if (isProvided(...))`, so a
        // bb2020 Ball & Chain is asked without a setting at every revision.
        for (rules, setting, asked) in [(Rules::Bb2025, None, false), (Rules::Bb2025, Some("reRollBallAndChainAlways"), true),
                                        (Rules::Bb2020, None, true), (Rules::Bb2020, Some("reRollBallAndChainAlways"), true)] {
            let mut step = StepMoveBallAndChain::new();
            step.coordinate_from = Some(FieldCoordinate::new(10, 8));
            step.coordinate_to = Some(FieldCoordinate::new(11, 8));
            step.original_coordinate_to = Some(FieldCoordinate::new(11, 8));
            step.goto_label_on_end = "end".into();
            step.goto_label_on_fall_down = "fall".into();
            step.re_roll_setting = setting.map(str::to_string);
            let mut game = make_game();
            game.rules = rules;
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at("a43be1b60").unwrap();
            game.team_home.players.push(Player {
                id: "mover".into(), name: "mover".into(), nr: 1, position_id: "lineman".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
                starting_skills: vec![SkillWithValue::new(SkillId::BallAndChain), SkillWithValue::new(SkillId::WhirlingDervish)],
                ..Default::default()
            });
            game.field_model.set_player_coordinate("mover", FieldCoordinate::new(10, 8));
            game.field_model.set_player_state("mover", ffb_model::enums::PlayerState::new(PS_STANDING));
            game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
            game.home_playing = true;
            game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
            let out = step.start(&mut game, &mut GameRng::new(2));
            assert_eq!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })), asked, "{rules:?} {setting:?}: {:?}", out.prompt);
        }
    }
}
