use ffb_model::enums::{Direction, PlayerAction, PlayerState, Rules};
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};
use crate::util::util_server_player_swoop::UtilServerPlayerSwoop;

/// Handles the Swoop skill: deflects a scattered TTM player toward a chosen target square.
///
/// Java executeStep logic:
///   thrownPlayer = game.getPlayerById(thrownPlayerId)
///   if thrownPlayer==null || thrownPlayerCoordinate==null -> NEXT_STEP; return
///
///   if usingSwoop==null:
///     showDialog(DialogSkillUseParameter(thrownPlayer, swoopSkill))
///     return (wait for CLIENT_USE_SKILL)
///
///   if !usingSwoop:
///     publish USING_SWOOP=false; NEXT_STEP; return
///
///   passCoordinate = game.passCoordinate
///   if throwScatter:
///     game.fieldModel.setRangeRuler(null); clearMoveSquares
///     // client-only: render animation(thrownPlayerCoordinate -> passCoordinate)
///     // client-only: syncGameModel
///     setPlayerCoordinate(thrownPlayer, passCoordinate)
///     UtilActingPlayer.changeActingPlayer(thrownPlayerId, SWOOP) — ported (retires the thrower)
///     if blitzTurnState != null: blitzTurnState.changeActingPlayer() — ported (§Q3.7)
///     if thrownPlayerHasBall: setBallCoordinate(passCoordinate)
///     setCurrentMove(thrownPlayer.movementWithModifiers - 3)
///     publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
///     // client-only: syncGameModel
///
///   if coordinateTo==null:
///     UtilServerPlayerSwoop.updateSwoopSquares(thrownPlayer)
///     publish USING_SWOOP=true
///     return (wait for CLIENT_SWOOP)
///   // else: coordinateTo was set by CLIENT_SWOOP -> executeSwoop hook runs
///
/// handleCommand additionally handles:
///   CLIENT_USE_SKILL -> usingSwoop = isSkillUsed -> executeStep
///   CLIENT_SWOOP -> coordinateTo = swoopCommand.targetCoordinate -> executeSwoop()
///   CLIENT_USE_RE_ROLL -> reRollSource / reRolledAction -> executeSwoop()
///
/// executeSwoop delegates to: getGameState().executeStepHooks(this, state)
///
/// Unported utilities (all documented, out-of-scope structural gaps — not invented workarounds):
///   client-only: UtilServerDialog.showDialog (Swoop skill dialog) — headless waits via `Continue`.
///   (RESOLVED) UtilActingPlayer.changeActingPlayer(game, thrownPlayerId, SWOOP) is ported as
///     `util_server_steps::change_acting_player` and called here, so the outgoing thrower is
///     retired (STANDING + INACTIVE once he has acted) exactly as Java retires him.
///   client-only: fieldModel animation, syncGameModel — client rendering/sync, no server-state effect.
///   (RESOLVED, §Q3.7) game.blitzTurnState.changeActingPlayer() is called when a blitz turn is running.
///   (RESOLVED, R4.3b) executeSwoop dispatches the hooks: bb2025 SwoopBehaviour.
///   convention: coordinate transform for away-team CLIENT_SWOOP command — this crate has no network
///     session layer, so "is the command from the home coach" (Java's `checkCommandIsFromHomePlayer`,
///     which checks WebSocket session identity) is approximated as "is the thrown player on the home
///     team", the same convention used by every other away-team-coordinate-transform in this crate
///     (see `step_init_throw_team_mate.rs`, `step_wizard.rs`, etc.).
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.ttm.StepSwoop`.
pub struct StepSwoop {
    /// Java: state.status (ActionStatus)
    pub status: Option<String>,
    /// Java: state.thrownPlayerId (mandatory init param)
    pub thrown_player_id: Option<String>,
    /// Java: state.thrownPlayerState (mandatory init param)
    pub thrown_player_state: Option<PlayerState>,
    /// Java: state.thrownPlayerHasBall (init param)
    pub thrown_player_has_ball: bool,
    /// Java: state.thrownPlayerCoordinate (mandatory init param)
    pub thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: state.throwScatter (init param)
    pub throw_scatter: bool,
    /// Java: state.coordinateFrom (set by COORDINATE_FROM parameter)
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: state.coordinateTo (set by CLIENT_SWOOP command)
    pub coordinate_to: Option<FieldCoordinate>,
    /// Java: state.goToLabelOnFallDown (mandatory init param)
    pub goto_label_on_fall_down: String,
    /// Java: state.usingSwoop (Boolean tristate — None=not yet asked)
    pub using_swoop: Option<bool>,
    /// Java: state.swoopDirection (Direction enum)
    pub swoop_direction: Option<Direction>,
    /// Java: state.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: state.reRollSource
    pub re_roll_source: Option<String>,
    /// Upstream (§U1.5 BULLSEYE_SCATTER_CHOICE, 3d4a1f1db; head StepSwoop state.passResult): the
    /// throw's result, PASS_RESULT from StepDispatchScatterPlayer.
    pub pass_result: Option<ffb_model::enums::PassOutcome>,
}

impl StepSwoop {
    pub fn new(goto_label_on_fall_down: String) -> Self {
        Self {
            status: None,
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_has_ball: false,
            thrown_player_coordinate: None,
            throw_scatter: false,
            coordinate_from: None,
            coordinate_to: None,
            goto_label_on_fall_down,
            using_swoop: None,
            swoop_direction: None,
            re_rolled_action: None,
            re_roll_source: None,
            pass_result: None,
        }
    }
}

impl Default for StepSwoop {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepSwoop {
    fn id(&self) -> StepId { StepId::Swoop }

    /// Java bb2025 `StepSwoop.toJsonValue` (:258-272): the StepState fields THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE, THROW_SCATTER,
    /// COORDINATE_FROM, COORDINATE_TO, USING_SWOOP (Boolean, absent while null), DIRECTION
    /// (swoopDirection name), RE_ROLLED_ACTION, RE_ROLL_SOURCE (Java names). Java writes neither
    /// `status` nor `goToLabelOnFallDown`.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        use ffb_model::model::{re_roll_sources, re_rolled_actions};
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("throwScatter".into(), self.throw_scatter.into());
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
        if let Some(v) = self.using_swoop {
            obj.insert("usingSwoop".into(), v.into());
        }
        obj.insert("direction".into(), self.swoop_direction.map(|d| d.name()).into());
        obj.insert("reRolledAction".into(), self.re_rolled_action.as_deref()
            .map(|a| re_rolled_actions::java_name(a).unwrap_or(a)).into());
        obj.insert("reRollSource".into(), self.re_roll_source.as_deref()
            .map(|s| re_roll_sources::java_name(s).unwrap_or(s)).into());
        // Head (BULLSEYE_SCATTER_CHOICE) PASS_RESULT, in data of a revision that has it only.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
        {
            obj.insert("passResult".into(), step_json::pass_result(self.pass_result, false));
        }
    }

    /// Java bb2025 `StepSwoop.initFrom` (:275-290).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.throw_scatter = j.bool("throwScatter");
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.coordinate_to = j.coordinate("coordinateTo");
        self.using_swoop = j.opt_bool("usingSwoop");
        self.swoop_direction = j.opt_str("direction").and_then(|d| Direction::from_name(&d));
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.pass_result = j.opt_str("passResult").as_deref().and_then(|n| match n {
            "FUMBLE" | "SAVED_FUMBLE" => Some(ffb_model::enums::PassOutcome::Fumble),
            "INACCURATE" => Some(ffb_model::enums::PassOutcome::Inaccurate),
            "ACCURATE" => Some(ffb_model::enums::PassOutcome::Complete),
            _ => None,
        });
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseSkill { skill_id, use_skill } => {
                // Upstream 1a1594a2e (§U1.5 SWOOP_ANSWER) `isSkillChoiceAllowed` :209-216: the
                // answer counts once (usingSwoop still null) and only for a skill the shown dialog
                // offers (OfferedSkillService); otherwise the command is unhandled. Its third
                // check, checkCommandIsFromCurrentPlayer, is the sender's and lives in ffb-server.
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::SWOOP_ANSWER)
                    && (self.using_swoop.is_some()
                        || !crate::util::offered_skill_service::OfferedSkillService::new().is_offered(game, Some(*skill_id)))
                {
                    return StepOutcome::cont();
                }
                // §U1.5 BULLSEYE_SCATTER_CHOICE (n401 47f9fcbb4; head StepSwoop.java:221-231
                // handleSkillChoice): on a superb throw the coach decides about Swoop and the
                // reduced scatter of Bullseye at once -- the Bullseye answer is no swoop; without
                // a swoop the Bullseye choice is reported and published as USING_BULLSEYE.
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE) {
                    let bullseye = self.find_bullseye(game);
                    let using_bullseye = bullseye.is_some() && *use_skill && bullseye == Some(*skill_id);
                    let using_swoop = *use_skill && !using_bullseye;
                    self.using_swoop = Some(using_swoop);
                    let mut out = self.execute_step(game, rng);
                    if let Some(b) = bullseye {
                        if !using_swoop {
                            game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                                game.acting_player.player_id.clone(), b, using_bullseye,
                                ffb_model::model::skill_use::SkillUse::REDUCE_TTM_SCATTER));
                            out = out.publish(StepParameter::UsingBullseye(using_bullseye));
                        }
                    }
                    return out;
                }
                // Java: CLIENT_USE_SKILL -> usingSwoop = isSkillUsed -> EXECUTE_STEP
                self.using_swoop = Some(*use_skill);
            }
            // Java (bb2016/bb2020 `StepSwoop`): CLIENT_SWOOP sets coordinateTo (un-mirrored for the
            // away coach) and then runs executeSwoop → the edition's SwoopBehaviour hook, which
            // rolls a throw-in direction and publishes DIRECTION for StepInitScatterPlayer.
            Action::Swoop { coord } => {
                let is_home_player = self.thrown_player_id.as_deref()
                    .map(|id| game.team_home.player(id).is_some())
                    .unwrap_or(game.home_playing);
                let to = if is_home_player { *coord } else { coord.transform() };
                self.coordinate_to = Some(to);
                // Java bb2025 StepSwoop: executeSwoop() → bb2025 SwoopBehaviour hook.
                return self.execute_swoop_bb2025(game, rng);
            }
            // Java bb2025 StepSwoop CLIENT_USE_RE_ROLL: reRollSource / reRolledAction from the
            // command, then executeSwoop(). A declined offer carries no source.
            Action::UseReRoll { use_reroll } => {
                self.re_rolled_action = Some("SWOOP_DIRECTION".into());
                if !*use_reroll {
                    self.re_roll_source = None;
                }
                return self.execute_swoop_bb2025(game, rng);
            }
            // §Q3.7: the old `Action::Pass` arm (a no-op NEXT_STEP that skipped the hook) and the
            // non-bb2025 re-roll arm are gone: CLIENT_SWOOP is `Action::Swoop` (above), and Java's
            // bb2016/bb2020 StepSwoop (mixed/ttm) has no CLIENT_USE_RE_ROLL arm at all.
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java init(): THROWN_PLAYER_ID, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE,
            //              THROWN_PLAYER_STATE, THROW_SCATTER (mandatory), GOTO_LABEL_ON_FALL_DOWN
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerState(v) => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrowScatter(v) => { self.throw_scatter = *v; true }
            StepParameter::GotoLabelOnFallDown(v) => { self.goto_label_on_fall_down = v.clone(); true }
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v) => { self.coordinate_to = Some(*v); true }
            // Head StepSwoop (BULLSEYE_SCATTER_CHOICE): PASS_RESULT. Only published while this
            // step is on the stack from the switch on (StepDispatchScatterPlayer).
            StepParameter::PassResultParam(v) => { self.pass_result = Some(*v); true }
            _ => false,
        }
    }
}

impl StepSwoop {
    /// Head `StepSwoop.findBullseye` (:236-240): the acting thrower's Bullseye on an ACCURATE
    /// throw (the 3.2.0 Bullseye property; head renames it reducesTtmScatterOnSuperbThrow).
    fn find_bullseye(&self, game: &Game) -> Option<ffb_model::enums::SkillId> {
        if self.pass_result != Some(ffb_model::enums::PassOutcome::Complete) {
            return None;
        }
        game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
    }

    /// Java bb2025 `executeSwoop()` = `executeStepHooks(this, state)`, which runs
    /// `skillbehaviour/bb2025/SwoopBehaviour` (ported as `SwoopStepModifier`): roll the throw-in
    /// direction against the chosen square's template, report `swoopDirectionRoll`, offer a
    /// SWOOP_DIRECTION re-roll, then publish DIRECTION + USING_SWOOP. The swooping player is the
    /// ACTING player (`changeActingPlayer(thrownPlayerId, SWOOP)` above).
    fn execute_swoop_bb2025(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        use crate::skill_behaviour::bb2025::swoop_behaviour::SwoopStepHookState;
        let mut state = SwoopStepHookState {
            using_swoop: self.using_swoop.unwrap_or(false),
            coordinate_from: self.coordinate_from,
            coordinate_to: self.coordinate_to,
            swoop_direction: self.swoop_direction,
            re_rolled_action: self.re_rolled_action.clone(),
            re_roll_source: self.re_roll_source.clone(),
            player_id: game.acting_player.player_id.clone(),
            outcome: None,
        };
        // Java: `getGameState().executeStepHooks(this, state)`.
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::Swoop, &mut state);
        self.coordinate_from = state.coordinate_from;
        self.swoop_direction = state.swoop_direction;
        match state.outcome {
            Some(out) => {
                if out.prompt.is_some() {
                    // The offered re-roll: the agent's accept spends the team re-roll (the
                    // StepPuntDirection / StepGoForIt convention).
                    self.re_roll_source = Some("TRR".into());
                }
                out
            }
            // Java: the hook set no next action — the step keeps waiting.
            None => StepOutcome::cont(),
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: thrownPlayer = game.getPlayerById(state.thrownPlayerId)
        // Java: if (thrownPlayer == null || state.thrownPlayerCoordinate == null) -> NEXT_STEP
        let player_id = match self.thrown_player_id.as_deref() {
            Some(id) if game.player(id).is_some() => id.to_string(),
            _ => return StepOutcome::next(),
        };
        if self.thrown_player_coordinate.is_none() {
            return StepOutcome::next();
        }

        // Java: if (state.usingSwoop == null):
        //   UtilServerDialog.showDialog(gameState, DialogSkillUseParameter(...))
        //   return  // wait for CLIENT_USE_SKILL
        // Surface the skill-use dialog as an AgentPrompt (a bare cont() with no prompt reads as a
        // stall to the headless driver, which breaks its loop → the throw is abandoned, goblin
        // seed 3 i=194). Java shows a DialogSkillUseParameter for the thrown player's
        // ttmScattersInSingleDirection skill (Swoop); the parity agent (and ParityRunner) DECLINE
        // it — using Swoop opens a CLIENT_SWOOP target dialog the harness can't drive (STUCK_STEP
        // → force-ended game), so both engines decline and the thrown player lands normally.
        // BB2016/BB2020 have NO skill-use offer here: their Swoop step is
        // `ffb-server/.../step/mixed/ttm/StepSwoop.java`, which goes straight to the swoop squares
        // and waits for a CLIENT_SWOOP naming one. Only BB2025's twin asks "use Swoop?" first — the
        // offer the parity agents decline. Running BB2025's optional shape under BB2020 meant Rust
        // declined and moved on while Java sat waiting for a square that never came, spinning until
        // the harness abandoned the game (`STUCK_STEP: SWOOP`, goblin bb2020 seeds 9/29/31/...,
        // reachable only once BB2020 could throw a Doom Diver at all).
        if self.using_swoop.is_none() {
            // Java shows the dialog UNCONDITIONALLY (thrownPlayer.getSkillWithProperty(
            // ttmScattersInSingleDirection)); the step is only pushed for Swoop players, so the
            // property lookup normally succeeds — fall back to SkillId::Swoop so a synthetic
            // no-skill case still WAITS (Continue) like Java rather than silently advancing.
            let sk = game.player(&player_id)
                .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION))
                .unwrap_or(ffb_model::enums::SkillId::Swoop);
            // Java: showDialog(new DialogSkillUseParameter(thrownPlayer.getId(),
            //   thrownPlayer.getSkillWithProperty(ttmScattersInSingleDirection), 0),
            //   !game.getActingTeam().hasPlayer(thrownPlayer))
            let dialog_skill = game.player(&player_id)
                .and_then(|p| p.skill_id_with_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION));
            let stop = !game.active_team().has_player(&player_id);
            // §U1.5 BULLSEYE_SCATTER_CHOICE (head StepSwoop.java:256-263): the thrower's Bullseye
            // is the dialog's modifying skill (the alternative answer), and with it the dialog
            // carries one message (head :258-259: "Swoop replaces the scatter, " +
            // bullseye.getName() + " scatters the player only twice."), which the tape records.
            let modifying_skill = if game.server_revision
                .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
            {
                self.find_bullseye(game)
            } else {
                None
            };
            let messages = modifying_skill.map(|b| vec![format!(
                "Swoop replaces the scatter, {} scatters the player only twice.",
                b.category_and_name_for(game.rules).1)]);
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                    ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                        player_id: Some(player_id.clone()),
                        skill: dialog_skill,
                        minimum_roll: 0,
                        modifying_skill,
                        messages,
                        ..Default::default()
                    },
                ),
                stop,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                player_id: player_id.clone(),
                skill_id: sk as u16,
                skill_name: sk.class_name().to_string(),
            });
        }

        // Java: if (!state.usingSwoop):
        //   publishParameter(USING_SWOOP, false); NEXT_STEP; return
        if !self.using_swoop.unwrap_or(false) {
            return StepOutcome::next().publish(StepParameter::UsingSwoop(false));
        }

        // usingSwoop == true
        // Java: if (state.throwScatter):
        //   fieldModel.setRangeRuler(null); fieldModel.clearMoveSquares()
        //   passCoordinate = game.getPassCoordinate()
        //   [animation — client-only]
        //   [syncGameModel — client-only]
        //   fieldModel.setPlayerCoordinate(thrownPlayer, passCoordinate)
        //   [UtilActingPlayer.changeActingPlayer — implemented: sets acting_player.player_id/action]
        //   if blitzTurnState != null: blitzTurnState.changeActingPlayer()
        //   if thrownPlayerHasBall: setBallCoordinate(passCoordinate)
        //   actingPlayer.setCurrentMove(thrownPlayer.movementWithModifiers - 3)
        //   publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
        //   [syncGameModel — client-only]
        let mut outcome = StepOutcome::cont();
        if self.throw_scatter {
            game.field_model.range_ruler = None;
            game.field_model.clear_move_squares();
            // Java :226-228: the flying animation, thrown player's square to the pass square.
            game.step_animation = Some(ffb_model::model::animation::Animation::thrown(
                self.thrown_player_coordinate, game.pass_coordinate, self.thrown_player_id.clone(),
                self.thrown_player_has_ball));
            if let Some(pass_coord) = game.pass_coordinate {
                // Move player to the pass coordinate
                game.field_model.set_player_coordinate(&player_id, pass_coord);
                // Java: UtilActingPlayer.changeActingPlayer(game, thrownPlayerId, SWOOP, false)
                //
                // That helper does more than set the acting-player fields: it records the old state,
                // sets `standingUp`, and shows the new acting player as MOVING (preserving every
                // other bit, ACTIVE included). Setting only the ids left the swooping player's state
                // untouched, so it came out of the landing inactive where Java's came out active —
                // invisible to the compared hash, which encodes only the BASE state, but decisive
                // for the agents: Java offered the landed player another activation and Rust's
                // inactive-skip rejected it, burning an extra decisionRng draw and picking a
                // different player from there on (goblin bb2020 seed 9 i=248).
                // Hand-setting those fields was still not the helper: Java's
                // `UtilActingPlayer.changeActingPlayer` FIRST retires the OUTGOING acting player —
                // the thrower, who is MOVING and hasActed, so he leaves STANDING **and INACTIVE**
                // — then runs the un-acted granted-skill cleanup and the transient
                // BLOCKED/MOVING reset. Skipping that left the Troll ACTIVE for the rest of the
                // drive; the state hash sees the ACTIVE bit, so every bb2020 goblin TTM seed went
                // red one step after the throw (seed 88 i=24: Java `a00:...,0`, Rust `a00:...,1`).
                // Java calls the bare `UtilActingPlayer` helper here, NOT
                // `UtilServerSteps.changePlayerAction`, so no move-square/dice refresh.
                crate::step::util_server_steps::change_acting_player(
                    game, &player_id, PlayerAction::Swoop, false);
                // Java: `if (gameState.getBlitzTurnState() != null) blitzTurnState.changeActingPlayer()`
                // (§Q3.7: was a no-op; the mixed twin already did this).
                if let Some(ref mut bts) = game.blitz_turn_state {
                    bts.change_acting_player();
                }
                if self.thrown_player_has_ball {
                    game.field_model.ball_coordinate = Some(pass_coord);
                }
                // setCurrentMove(thrownPlayer.movementWithModifiers - 3)
                let movement = game.player(&player_id)
                    .map(|p| p.movement_with_modifiers())
                    .unwrap_or(0);
                game.acting_player.current_move = movement - 3;
            }
            // publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
            outcome = outcome
                .publish(StepParameter::ThrownPlayerId(self.thrown_player_id.clone()))
                .publish(StepParameter::ThrownPlayerState(self.thrown_player_state.unwrap_or_default()))
                .publish(StepParameter::ThrownPlayerHasBall(self.thrown_player_has_ball));
        }

        // Java: if (state.coordinateTo == null):
        //   UtilServerPlayerSwoop.updateSwoopSquares(gameState, thrownPlayer)
        //   publishParameter(USING_SWOOP, true)
        //   [implicit wait for CLIENT_SWOOP]
        if self.coordinate_to.is_none() {
            UtilServerPlayerSwoop::update_swoop_squares(game, &player_id);
            // BB2016/BB2020: Java WAITS here for CLIENT_SWOOP, so the agent must be asked. Surface
            // the offered squares (a bare `cont()` with no prompt reads as a stall to the headless
            // driver and abandons the throw).
            // BB2025 waits the same way once Swoop is accepted (both agents accept it since §M,
            // and ParityRunner answers the SWOOP wait with sendSwoopTarget in every edition).
            let squares: Vec<ffb_model::types::FieldCoordinate> =
                game.field_model.move_squares.keys().copied().collect();
            return outcome
                .publish(StepParameter::UsingSwoop(true))
                .with_prompt(AgentPrompt::SwoopTarget {
                    player_id: player_id.clone(),
                    squares,
                });
        }

        // Java executeStep sets no next action once coordinateTo is known: the hook runs from the
        // CLIENT_SWOOP / CLIENT_USE_RE_ROLL arms (execute_swoop_bb2025 / execute_swoop), not here.
        // Only an unrelated command reaches this point; Rust advances where Java would keep
        // waiting (no agent sends one, and a bare cont() reads as a driver stall).
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// bb2025: an accepted Swoop WAITS for the target square (SwoopTarget prompt), and the
    /// CLIENT_SWOOP that answers it runs the bb2025 SwoopBehaviour hook — throw-in direction
    /// roll, `swoopDirectionRoll` report, DIRECTION + USING_SWOOP published (no re-roll here:
    /// the team has none). The hook was ported but never called, so the swoop stalled.
    #[test]
    fn bb2025_swoop_waits_for_target_then_rolls_direction() {
        use ffb_model::enums::{PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player(&mut game, "thrower");
        add_player(&mut game, "thrown");
        game.team_home.players[1].starting_skills = vec![SkillWithValue::new(SkillId::Swoop)];
        game.home_playing = true;
        game.field_model.set_player_coordinate("thrown", FieldCoordinate { x: 4, y: 3 });
        game.field_model.set_player_state("thrown", PlayerState::new(PS_STANDING).change_active(true));
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMate);
        game.pass_coordinate = Some(FieldCoordinate { x: 8, y: 6 });

        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 4, y: 3 });
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.throw_scatter = true;
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Swoop, use_skill: true }, &mut game, &mut rng);
        assert!(matches!(out.prompt, Some(AgentPrompt::SwoopTarget { .. })),
            "bb2025 waits for CLIENT_SWOOP, got {:?}", out.prompt);
        let out = step.handle_command(
            &Action::Swoop { coord: FieldCoordinate { x: 9, y: 6 } }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Direction(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingSwoop(true))));
        assert!(game.report_list.has_report(ReportId::SWOOP_DIRECTION_ROLL));
    }

    #[test]
    fn start_no_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepSwoop::new("fall".into());
        // thrown_player_id is None -> guard -> NEXT_STEP
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    fn add_player(game: &mut Game, id: &str) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, FieldCoordinate { x: 3, y: 3 });
    }

    /// Java `StepSwoop.executeStep`, the `throwScatter` branch, line-for-line:
    ///
    /// ```java
    /// game.getFieldModel().setPlayerCoordinate(thrownPlayer, passCoordinate);
    /// UtilActingPlayer.changeActingPlayer(game, state.thrownPlayerId, PlayerAction.SWOOP, false);
    /// ```
    ///
    /// and `UtilActingPlayer.changeActingPlayer`'s `oldPlayer != newPlayer` branch:
    ///
    /// ```java
    /// if (currentState.getBase() == PlayerState.MOVING) {
    ///   if (actingPlayer.hasActed() && ...) {
    ///     setPlayerState(oldPlayer, currentState.changeBase(STANDING).changeActive(false));
    /// ```
    ///
    /// So the THROWER — MOVING and `hasActed()` after his throw — must come out of the landing
    /// STANDING and INACTIVE, and the thrown player must take the acting slot as MOVING with
    /// `currentMove = MA - 3`. Rust hand-set only the new acting player's fields and never retired
    /// the old one, so the Troll stayed ACTIVE for the rest of the drive (goblin bb2020 seed 88
    /// i=24: Java `a00:14,8,Standing,4/5/5/10,0`, Rust `...,1`).
    #[test]
    fn a_landing_swoop_retires_the_thrower_standing_and_inactive() {
        use ffb_model::enums::{PS_MOVING, PS_STANDING};
        let mut game = make_game();
        add_player(&mut game, "thrower");
        add_player(&mut game, "thrown");
        game.field_model.set_player_coordinate("thrower", FieldCoordinate { x: 3, y: 3 });
        game.field_model.set_player_coordinate("thrown", FieldCoordinate { x: 4, y: 3 });
        game.field_model.set_player_state("thrower", PlayerState::new(PS_MOVING).change_active(true));
        game.field_model.set_player_state("thrown", PlayerState::new(PS_STANDING).change_active(true));
        // The thrower is mid-activation and HAS acted (he threw).
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMate);
        game.acting_player.has_passed = true;
        assert!(game.acting_player.acted());
        game.pass_coordinate = Some(FieldCoordinate { x: 8, y: 6 });

        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 4, y: 3 });
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.throw_scatter = true;
        step.using_swoop = Some(true);
        // coordinateTo already set → Java falls straight through the CLIENT_SWOOP wait.
        step.coordinate_to = Some(FieldCoordinate { x: 8, y: 6 });
        step.start(&mut game, &mut GameRng::new(0));

        let thrower_state = game.field_model.player_state("thrower").unwrap();
        assert_eq!(thrower_state.base(), PS_STANDING, "the thrower leaves MOVING for STANDING");
        assert!(!thrower_state.is_active(),
            "an acted thrower must be retired INACTIVE by changeActingPlayer");
        assert_eq!(game.acting_player.player_id.as_deref(), Some("thrown"),
            "the thrown player takes the acting slot");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Swoop));
        assert_eq!(game.field_model.player_state("thrown").unwrap().base(), PS_MOVING,
            "the new acting player shows as MOVING");
        assert!(game.field_model.player_state("thrown").unwrap().is_active(),
            "the landing player stays ACTIVE (goblin bb2020 seed 9 i=248)");
        assert_eq!(game.acting_player.current_move, 6 - 3,
            "setCurrentMove(movementWithModifiers - 3)");
    }

    #[test]
    fn seed3_swoop_wait_emits_skill_use_prompt_and_decline_advances() {
        // goblin seed 3 i=194: a thrown Doom Diver (Swoop) reaches StepSwoop with using_swoop=None.
        // Java shows a DialogSkillUseParameter; Rust must surface it as an AgentPrompt::SkillUse
        // (a bare cont() with no prompt stalled the headless driver → the whole throw was
        // abandoned). The parity agent + ParityRunner DECLINE Swoop (its CLIENT_SWOOP target dialog
        // is undriveable → STUCK_STEP force-end), so use_skill=false → publish USING_SWOOP(false)
        // + NEXT_STEP and the thrown player lands normally.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        let mut game = make_game();
        let mut p = Player {
            id: "diver".into(), name: "diver".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 3, passing: 4, armour: 7,
            ..Default::default()
        };
        p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue::new(SkillId::Swoop));
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("diver", FieldCoordinate { x: 5, y: 5 });

        // using_swoop == None → must surface a SkillUse{Swoop} prompt (Continue).
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("diver".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(AgentPrompt::SkillUse { ref player_id, ref skill_name, .. }) => {
                assert_eq!(player_id, "diver");
                assert_eq!(skill_name, "Swoop");
            }
            ref other => panic!("expected SkillUse(Swoop) prompt, got {other:?}"),
        }

        // Decline (use_skill=false) → publish USING_SWOOP(false) + NEXT_STEP (lands normally).
        let out2 = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Swoop, use_skill: false },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(out2.action, StepAction::NextStep);
        assert!(out2.published.iter().any(|p| matches!(p, StepParameter::UsingSwoop(false))));
    }

    #[test]
    fn start_with_player_but_no_swoop_decision_waits() {
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        // using_swoop is None -> must show dialog -> Continue
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    /// Upstream 1a1594a2e StepSwoop :79-85 + `isSkillChoiceAllowed` :209-216: with the Swoop
    /// dialog up, an answer naming another skill is unhandled, the Swoop answer is taken, and a
    /// second answer is unhandled (usingSwoop is set).
    #[test]
    fn swoop_answer_is_taken_once_and_only_for_the_offered_skill() {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::newest();
        add_player(&mut game, "p1");
        game.team_home.players[0].starting_skills = vec![ffb_model::model::skill_def::SkillWithValue::new(SkillId::Swoop)];
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        assert_eq!(step.start(&mut game, &mut GameRng::new(0)).action, StepAction::Continue);
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Dodge, use_skill: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(step.using_swoop, None);
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Swoop, use_skill: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.using_swoop, Some(false));
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Swoop, use_skill: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(step.using_swoop, Some(false));
    }

    /// 3.2.0 StepSwoop :79-82 takes any CLIENT_USE_SKILL, dialog or not.
    #[test]
    fn use_skill_false_stores_decision() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        add_player(&mut game, "p1");
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        use ffb_mechanics::skills::SkillId;
        step.handle_command(&Action::UseSkill { skill_id: SkillId::Swoop, use_skill: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.using_swoop, Some(false));
    }

    #[test]
    fn use_skill_false_publishes_using_swoop_false() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        add_player(&mut game, "p1");
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        use ffb_mechanics::skills::SkillId;
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Swoop, use_skill: false },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingSwoop(false))));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_coordinate_from_accepted() {
        let mut step = StepSwoop::default();
        let c = FieldCoordinate { x: 1, y: 2 };
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(c))));
        assert_eq!(step.coordinate_from, Some(c));
    }

    #[test]
    fn set_coordinate_to_accepted() {
        let mut step = StepSwoop::default();
        let c = FieldCoordinate { x: 3, y: 4 };
        assert!(step.set_parameter(&StepParameter::CoordinateTo(c)));
        assert_eq!(step.coordinate_to, Some(c));
    }

    #[test]
    fn using_swoop_true_with_no_coord_to_publishes_using_swoop_true() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;
        let mut game = make_game();
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", FieldCoordinate { x: 5, y: 5 });
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        step.using_swoop = Some(true);
        // coordinate_to is None -> should publish UsingSwoop(true) and wait
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingSwoop(true))));
    }

    /// Java bb2025 StepSwoop.toJsonValue (:258-272) / initFrom (:275-290).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::PS_STANDING;
        let mut step = StepSwoop::new(String::new());
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_has_ball = true;
        step.thrown_player_coordinate = Some(FieldCoordinate::new(5, 5));
        step.throw_scatter = true;
        step.coordinate_from = Some(FieldCoordinate::new(4, 5));
        step.coordinate_to = Some(FieldCoordinate::new(7, 5));
        step.using_swoop = Some(true);
        step.swoop_direction = Some(Direction::East);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([5, 5]));
        assert_eq!(obj["throwScatter"], true);
        assert_eq!(obj["coordinateFrom"], serde_json::json!([4, 5]));
        assert_eq!(obj["coordinateTo"], serde_json::json!([7, 5]));
        assert_eq!(obj["usingSwoop"], true);
        assert_eq!(obj["direction"], "East");
        assert!(obj["reRolledAction"].is_null() && obj["reRollSource"].is_null());
        let mut back = StepSwoop::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert!(back.thrown_player_has_ball && back.throw_scatter);
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(5, 5)));
        assert_eq!(back.coordinate_from, Some(FieldCoordinate::new(4, 5)));
        assert_eq!(back.coordinate_to, Some(FieldCoordinate::new(7, 5)));
        assert_eq!(back.using_swoop, Some(true));
        assert_eq!(back.swoop_direction, Some(Direction::East));
        // USING_SWOOP is a Boolean: absent while null
        let mut obj = serde_json::Map::new();
        StepSwoop::new(String::new()).json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("usingSwoop"));
    }

    /// §U1.5 BULLSEYE_SCATTER_CHOICE (n401 47f9fcbb4; head StepSwoop.java:221-263, upstream
    /// StepSwoopTest): on a superb throw the Swoop dialog carries the thrower's Bullseye as the
    /// alternative; choosing it is no swoop, reported (REDUCE_TTM_SCATTER) and published as
    /// USING_BULLSEYE; choosing Swoop publishes nothing about Bullseye.
    #[test]
    fn swoop_or_bullseye_is_one_choice_from_the_switch_on() {
        use ffb_model::enums::{PassOutcome, PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let setup = || {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at("93d2af347").unwrap();
            add_player(&mut game, "thrower");
            add_player(&mut game, "thrown");
            game.team_home.players[0].starting_skills = vec![SkillWithValue::new(SkillId::Bullseye)];
            game.team_home.players[1].starting_skills = vec![SkillWithValue::new(SkillId::Swoop)];
            game.home_playing = true;
            game.field_model.set_player_coordinate("thrown", FieldCoordinate { x: 4, y: 3 });
            game.field_model.set_player_state("thrown", PlayerState::new(PS_STANDING));
            game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMate);
            game.pass_coordinate = Some(FieldCoordinate { x: 8, y: 6 });
            let mut step = StepSwoop::new("fall".into());
            step.thrown_player_id = Some("thrown".into());
            step.thrown_player_coordinate = Some(FieldCoordinate { x: 4, y: 3 });
            step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
            step.throw_scatter = true;
            step.set_parameter(&StepParameter::PassResultParam(PassOutcome::Complete));
            (game, step)
        };
        let (mut game, mut step) = setup();
        step.start(&mut game, &mut GameRng::new(0));
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(d)) => {
                assert_eq!(d.skill, Some(SkillId::Swoop));
                assert_eq!(d.modifying_skill, Some(SkillId::Bullseye));
                // head StepSwoop.java:258-259: the dialog's one message names the thrower's skill
                assert_eq!(d.messages, Some(vec![
                    "Swoop replaces the scatter, Bullseye scatters the player only twice.".to_string()]));
            }
            other => panic!("{other:?}"),
        }
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Bullseye, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.using_swoop, Some(false));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingBullseye(true))));
        assert!(game.report_list.get_reports().iter().any(|r| (r.as_ref() as &dyn std::any::Any)
            .downcast_ref::<ffb_model::report::report_skill_use::ReportSkillUse>()
            .is_some_and(|u| u.skill_use == ffb_model::model::skill_use::SkillUse::REDUCE_TTM_SCATTER && u.used)));

        let (mut game, mut step) = setup();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Swoop, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.using_swoop, Some(true));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::UsingBullseye(_))));

        // declining both: no swoop, Bullseye declined
        let (mut game, mut step) = setup();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Swoop, use_skill: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.using_swoop, Some(false));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingBullseye(false))));
    }
}
