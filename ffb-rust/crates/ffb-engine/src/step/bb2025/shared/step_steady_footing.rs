use ffb_model::enums::{ApothecaryMode, PlayerState, PS_FALLING, PS_MOVING, PS_HIT_ON_GROUND, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::mechanics::is_skill_roll_successful;
use crate::action::Action;
use crate::drop_player_context::SteadyFootingContext;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::use_reroll;

/// Minimum d6 roll required for Steady Footing (Java: MINMUM_ROLL = 6).
const MINIMUM_ROLL: i32 = 6;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepSteadyFooting.
///
/// Resolves the Steady Footing skill (canAvoidFallingDown property). Cancels a fall-down
/// result on a roll of 6+ (natural-6 rule from DiceInterpreter.isSkillRollSuccessful).
///
/// Init parameters: GOTO_LABEL_ON_FAILURE, GOTO_LABEL_ON_SUCCESS, APOTHECARY_MODE.
/// Runtime parameters: STEADY_FOOTING_CONTEXT, OLD_DEFENDER_STATE, ATTACKER_ALREADY_DOWN,
///   PUSHED_ON_BALL, BALL_KNOCKED_LOOSE.
///
/// Java: useSkill (Boolean tristate null/true/false):
///   null  → show dialog, wait (CONTINUE)
///   false → skip skill, fail()
///   true  → roll
pub struct StepSteadyFooting {
    /// Java: useSkill (Boolean tristate). None = not yet answered.
    pub use_skill: Option<bool>,
    /// Java: goToLabelOnFailure (init param)
    pub goto_label_on_failure: String,
    /// Java: goToLabelOnSuccess (init param)
    pub goto_label_on_success: String,
    /// Java: apothecaryMode (init param)
    pub apothecary_mode: Option<ApothecaryMode>,
    /// Java: context (SteadyFootingContext)
    pub context: Option<Box<SteadyFootingContext>>,
    /// Java: oldDefenderState
    pub old_defender_state: Option<PlayerState>,
    /// Java: skip — set when ATTACKER_ALREADY_DOWN is published
    pub skip: bool,
    /// Java: playerId — resolved from context
    pub player_id: Option<String>,
    /// Java: removeCatchMode (default true; flipped by PUSHED_ON_BALL / BALL_KNOCKED_LOOSE)
    pub remove_catch_mode: bool,
    /// Java `revertEndTurn = true` (upstream 769f5eae1, 0909; §U1.5 BOMB_TURNOVER_WHEN_DOWN,
    /// read only from that switch on). Not written to the step JSON (the 3.2.0 JSON stays as is).
    pub revert_end_turn: bool,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepSteadyFooting {
    pub fn new(goto_label_on_failure: String, goto_label_on_success: String) -> Self {
        Self {
            use_skill: None,
            goto_label_on_failure,
            goto_label_on_success,
            apothecary_mode: None,
            context: None,
            old_defender_state: None,
            skip: false,
            player_id: None,
            remove_catch_mode: true,
            revert_end_turn: true,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepSteadyFooting {
    fn default() -> Self { Self::new(String::new(), String::new()) }
}

impl Step for StepSteadyFooting {
    fn id(&self) -> StepId { StepId::SteadyFooting }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseSkill { use_skill, .. } => {
                self.use_skill = Some(*use_skill);
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::SteadyFootingContext(ctx) => {
                // Java: only accept if apothecaryMode == null || apothecaryMode == ctx.getApothecaryMode()
                let ctx_apo = ctx.get_apothecary_mode();
                if self.apothecary_mode.is_none() || self.apothecary_mode == Some(ctx_apo) {
                    // Java: derive playerId from whichever sub-field is set
                    self.player_id = ctx.get_player_id().map(str::to_owned);
                    self.context = Some(ctx.clone());
                    return true;
                }
                false
            }
            StepParameter::OldDefenderState(v) => {
                if self.apothecary_mode == Some(ApothecaryMode::Defender) {
                    self.old_defender_state = Some(*v);
                    return true;
                }
                false
            }
            StepParameter::AttackerAlreadyDown(v) => {
                // Java: ATTACKER_ALREADY_DOWN only consumed when apothecaryMode == ATTACKER
                if self.apothecary_mode == Some(ApothecaryMode::Attacker) {
                    self.skip = *v;
                    return true;
                }
                false
            }
            StepParameter::PushedOnBall(v) => {
                self.remove_catch_mode = !v;
                true
            }
            StepParameter::BallKnockedLoose(v) => {
                self.remove_catch_mode = !v;
                true
            }
            StepParameter::PlayerId(v) => {
                self.player_id = Some(v.clone());
                true
            }
            StepParameter::ApothecaryMode(v) => {
                self.apothecary_mode = Some(*v);
                true
            }
            StepParameter::GotoLabelOnFailure(v) => {
                self.goto_label_on_failure = v.clone();
                true
            }
            StepParameter::GotoLabelOnSuccess(v) => {
                self.goto_label_on_success = v.clone();
                true
            }
            // 0909 `StepSteadyFooting.java:81-83`: REVERT_END_TURN (null -> true). Stored always,
            // used only from §U1.5 BOMB_TURNOVER_WHEN_DOWN on (see `succeed`).
            StepParameter::RevertEndTurn(v) => {
                self.revert_end_turn = *v;
                true
            }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys. STEADY_FOOTING_CONTEXT is only consumed
    // when the apothecary mode matches (same guard as set_parameter above); PUSHED_ON_BALL
    // and BALL_KNOCKED_LOSE are consumed unconditionally. OLD_DEFENDER_STATE and
    // ATTACKER_ALREADY_DOWN are set WITHOUT consuming.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        match param {
            StepParameter::SteadyFootingContext(ctx) => {
                self.apothecary_mode.is_none()
                    || self.apothecary_mode == Some(ctx.get_apothecary_mode())
            }
            StepParameter::PushedOnBall(_) | StepParameter::BallKnockedLoose(_) => true,
            _ => false,
        }
    }

    /// Java `toJsonValue` (:279-295): AbstractStepWithReRoll's keys, STEADY_FOOTING_CONTEXT when
    /// set (R5.4b: the context's own JSON is not ported yet), OLD_DEFENDER_STATE, SKILL_USED (a
    /// Boolean: absent while null), APOTHECARY_MODE, GOTO_LABEL_ON_FAILURE / _SUCCESS, PLAYER_ID,
    /// SKIP, REMOVE_CATCH_MODE.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        // Java :282-284: STEADY_FOOTING_CONTEXT when set.
        if let Some(context) = &self.context {
            obj.insert("steadyFootingContext".into(), context.to_json_value(rules));
        }
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_defender_state));
        if let Some(used) = self.use_skill {
            obj.insert("skillUsed".into(), used.into());
        }
        obj.insert("apothecaryMode".into(), self.apothecary_mode.map(|m| m.name()).into());
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.goto_label_on_success));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("skip".into(), self.skip.into());
        obj.insert("removeCatchMode".into(), self.remove_catch_mode.into());
    }

    /// Java `bb2025.shared.StepSteadyFooting.initFrom` (:298-313): AbstractStepWithReRoll's keys,
    /// SKILL_USED, OLD_DEFENDER_STATE, APOTHECARY_MODE, GOTO_LABEL_ON_SUCCESS / _FAILURE,
    /// PLAYER_ID, SKIP, REMOVE_CATCH_MODE, STEADY_FOOTING_CONTEXT
    /// (`SteadyFootingContext::from_json`; see its R5.4c gap on stateful deferred commands).
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.use_skill = j.opt_bool("skillUsed");
        self.old_defender_state = j.player_state("oldDefenderState");
        self.apothecary_mode = j.opt_str("apothecaryMode")
            .and_then(|m| ffb_model::enums::ApothecaryMode::for_name_loaded(&m));
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.player_id = j.opt_str("playerId");
        self.skip = j.bool("skip");
        self.remove_catch_mode = j.bool("removeCatchMode");
        if let Some(context) = obj.get("steadyFootingContext") {
            self.context = SteadyFootingContext::from_json(rules, context).map(Box::new);
        }
    }
}

impl StepSteadyFooting {
    /// Java: executeStep()
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (context == null) → NEXT_STEP
        if self.context.is_none() {
            return StepOutcome::next();
        }

        // Java executeStep derives the player from the CONTEXT, not a standalone param:
        //   if (dropPlayerContext != null) playerId = dropPlayerContext.getPlayerId();
        //   else if (injuryResult != null) playerId = injuryResult.injuryContext().getDefenderId();
        //   else playerId = game.getActingPlayer().getPlayerId();
        // `context.get_player_id()` returns the DropPlayer/InjuryResult player (None for the
        // InjuryTypeName case, which Java resolves to the acting player). Rust previously required
        // a StepParameter::PlayerId that nothing publishes, so it always fail()'d without rolling —
        // masked for fallers WITHOUT Steady Footing (they fail() anyway), but wrong for one WITH it:
        // a GFI/dodge fall by a Steady Footing player (high_elf Dragon Prince, seed 48 i=1) skipped
        // the d6 avoid-fall roll, consuming one fewer die than Java and desyncing the armour roll.
        let player_id = self.player_id.clone()
            .or_else(|| self.context.as_ref().and_then(|c| c.get_player_id().map(str::to_owned)))
            .or_else(|| game.acting_player.player_id.clone());
        let player_id = match player_id {
            Some(id) => id,
            None => return self.fail(game, rng),
        };

        // Java: Player player = game.getPlayerById(playerId)
        // Java: Optional<Skill> skill = UtilCards.getSkillWithProperty(player, canAvoidFallingDown)
        // Java: UtilCards.getSkillWithProperty(player, NamedProperties.canAvoidFallingDown)
        // Java resolves the SKILL, not just a boolean: the dialog and the ReportSkillUse both
        // name `player.getSkillWithProperty(canAvoidFallingDown)`. SteadyFooting is the only
        // bb2025 skill that REGISTERS the property (bb2025 BallAndChain only lists it as a
        // `registerConflictingProperty`), so the resolved skill is SteadyFooting in practice --
        // but resolve it rather than assume it, exactly as Java does.
        let avoid_fall_skill: Option<ffb_model::enums::SkillId> = game.player(&player_id)
            .and_then(|p| p.all_skill_ids()
                .find(|id| id.properties().contains(&NamedProperties::CAN_AVOID_FALLING_DOWN)));
        let has_steady_footing = avoid_fall_skill.is_some();

        // Java: PlayerState playerState = game.getFieldModel().getPlayerState(player)
        let player_state = game.field_model.player_state(&player_id)
            .unwrap_or_else(|| PlayerState::new(PS_HIT_ON_GROUND));

        // Java: if (skip || !skill.isPresent() || playerState.isHypnotized() ||
        //           playerState.isConfused() || playerState.getBase() == HIT_ON_GROUND)
        //   (3.2.0 StepSteadyFooting.java:181)
        // §U1.5 STEADY_FOOTING_NOT_ON_GROUND (6285f48f7, 07-22; 0909 StepSteadyFooting.java:185):
        //   ... || playerState.isProneOrStunned() -- a player already down (a thrown player's
        //   second landing on him) gets no roll and no dialog.
        let down_already = game.server_revision
            .is_on(ffb_model::model::server_revision::sw::STEADY_FOOTING_NOT_ON_GROUND)
            && player_state.is_prone_or_stunned();
        // §U1.5 STEADY_FOOTING_OWN_ACTIVATION (d2e1502ec, 12-09; head StepSteadyFooting.java:186):
        //   ... || !isDuringActivation(game, player) (:264-270). The stalling rock (the only
        //   InjuryResult-with-commands context, StallingExtension) bypasses Steady Footing at head
        //   (StallingExtension publishes DROP_PLAYER_CONTEXT, "getting hit by the rock is not part
        //   of the player's activation"); here it is dropped by fail() at once.
        let own_activation = game.server_revision
            .is_on(ffb_model::model::server_revision::sw::STEADY_FOOTING_OWN_ACTIVATION);
        let outside_activation = own_activation
            && (!is_during_activation(game, &player_id)
                || self.context.as_ref().is_some_and(|c| c.injury_result().is_some() && !c.deferred_commands.is_empty()));
        if self.skip
            || !has_steady_footing
            || outside_activation
            || player_state.is_hypnotized()
            || player_state.is_confused()
            || player_state.base() == PS_HIT_ON_GROUND
            || down_already
        {
            return self.fail(game, rng);
        }

        // Java: if (useSkill == null) → show dialog, CONTINUE
        if self.use_skill.is_none() {
            // Java:
            //   UtilServerDialog.showDialog(getGameState(),
            //     new DialogSkillUseParameter(player.getId(),
            //       player.getSkillWithProperty(canAvoidFallingDown), MINMUM_ROLL),
            //     !game.getActingTeam().hasPlayer(player));
            //   getResult().setNextAction(StepAction.CONTINUE);
            //
            // Rust used to auto-ACCEPT here, written for the random contract's free always-use
            // answer. Java's ParityRunner SKILL_USE arm routes the dialog through
            // `heuristic.useSkill(skillName)`, which SPENDS TWO SAMPLER DRAWS, so the silent
            // auto-accept left Rust two draws short of Java at the very first Steady Footing
            // fall and split the two random streams for the rest of the game (high_elf bb2025
            // @1.0 seed 1: `JDRAW cls=SKILL_USE total=16 skill=SteadyFooting
            // pid=teamHighElfParity25Home1` with no matching RDRAW — that was every one of the
            // 100 bb2025 sampled reds). Raise the prompt; the answer comes back through
            // `handle_command` as `Action::UseSkill` and re-enters `start`.
            let skill_id = avoid_fall_skill.unwrap_or(ffb_model::enums::SkillId::SteadyFooting);
            let acting_team = if game.home_playing { &game.team_home } else { &game.team_away };
            let stop_timer = !acting_team.players.iter().any(|p| p.id == player_id);
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                    ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                        player_id: Some(player_id.clone()),
                        skill: avoid_fall_skill,
                        minimum_roll: 6, // Java MINMUM_ROLL
                        ..Default::default()
                    },
                ),
                stop_timer,
            );
            return StepOutcome::cont().with_prompt(
                ffb_model::prompts::AgentPrompt::SkillUse {
                    player_id: player_id.clone(),
                    skill_id: skill_id as u16,
                    skill_name: format!("{skill_id:?}"),
                },
            );
        }

        let re_rolled = self.re_rolled_action.as_deref() == Some("STEADY_FOOTING")
            && self.re_roll_source.is_some();

        // Java: if (!reRolled) addReport(ReportSkillUse(playerId, SteadyFooting, useSkill, AVOID_FALLING))
        if !re_rolled {
            use ffb_model::enums::SkillId;
            use ffb_model::model::skill_use::SkillUse;
            use ffb_model::report::report_skill_use::ReportSkillUse;
            game.report_list.add(ReportSkillUse::new(
                // Java: `new ReportSkillUse(player.getId(), skill.get(), useSkill, AVOID_FALLING)`
                // — `skill.get()` is the resolved canAvoidFallingDown skill, not a constant.
                Some(player_id.clone()), avoid_fall_skill.unwrap_or(SkillId::SteadyFooting),
                self.use_skill.unwrap_or(false), SkillUse::AVOID_FALLING,
            ));
        }

        // Java: if (!useSkill) → fail()
        if !self.use_skill.unwrap_or(false) {
            return self.fail(game, rng);
        }

        // Java: if (STEADY_FOOTING == reRolledAction) { if (source == null || !useReRoll) → fail() }
        if self.re_rolled_action.as_deref() == Some("STEADY_FOOTING") {
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if !use_reroll(game, &source, &player_id, rng) {
                    return self.fail(game, rng);
                }
            } else {
                return self.fail(game, rng); // player declined
            }
        }

        let roll = rng.d6();
        let successful = is_skill_roll_successful(roll, MINIMUM_ROLL);

        // Java `StepSteadyFooting:215`:
        //   `addReport(new ReportSteadyFootingRoll(player.getId(), successful, roll, MINMUM_ROLL, reRolled))`.
        // Rust wrote only the `ReportSkillUse` above, so the roll itself reached neither stream.
        game.report_list.add(
            ffb_model::report::bb2025::report_steady_footing_roll::ReportSteadyFootingRoll::new(
                Some(player_id.clone()),
                successful,
                roll,
                MINIMUM_ROLL,
                re_rolled,
            ),
        );

        if successful {
            return self.succeed(game, &player_id, player_state);
        }

        // Java:
        //   if (!reRolled && UtilServerReRoll.askForReRollIfAvailable(getGameState(), player,
        //         ReRolledActions.STEADY_FOOTING, MINMUM_ROLL, false)) { ... }
        //
        // That is the PLAYER overload, and `player` is the FALLER — who is very often on the
        // NON-acting team (a blocked defender). `RollMechanic.isTeamReRollAvailable` gates on
        // `actingTeam.hasPlayer(pPlayer)`, so Java offers nothing there. Rust called the
        // ACTING-PLAYER overload, which skips that membership gate and additionally resolves a
        // re-roll source from the acting player's skills by action — so Rust raised a re-roll
        // offer (2 heuristic sampler draws) for a defender's failed Steady Footing where Java
        // raises none (high_elf bb2025 @1.0 seed 4: `RDRAW cls=reroll total=28
        // action=STEADY_FOOTING` for `away_02` with no matching `JDRAW`, while home was playing).
        if !re_rolled {
            if let Some(prompt) = crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                game, Some(player_id.as_str()), "STEADY_FOOTING", MINIMUM_ROLL, false) {
                self.re_rolled_action = Some("STEADY_FOOTING".into());
                self.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_prompt(prompt);
            }
        }

        self.fail(game, rng)
    }

    /// Java: success path — undoes fall, adjusts player state, routes to success label.
    fn succeed(&self, game: &mut Game, player_id: &str, player_state: PlayerState) -> StepOutcome {
        let mut out = StepOutcome::next();

        // Java: if (game.getActingTeam().hasPlayer(player))
        //         publishParameter(END_TURN, false)
        //         publishParameter(END_PLAYER_ACTION, false)
        // §U1.5 BOMB_TURNOVER_WHEN_DOWN (upstream 769f5eae1, 0909 `StepSteadyFooting.java:223-225`):
        // `if (revertEndTurn && game.getActingTeam().hasPlayer(player))`. The REVERT_END_TURN key
        // is only read from that switch on; 3.2.0 has no such field.
        let revert_end_turn = !game.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_TURNOVER_WHEN_DOWN)
            || self.revert_end_turn;
        if revert_end_turn && game.is_active_team_player(player_id) {
            out = out
                .publish(StepParameter::EndTurn(false))
                .publish(StepParameter::EndPlayerAction(false));
        }

        // Java: if (removeCatchMode && UtilPlayer.hasBall(game, player))
        //         publishParameter(CATCH_SCATTER_THROW_IN_MODE, null)
        // (a null mode is `CatchScatterThrowInModeCleared`, as StepPlaceBall publishes it)
        if self.remove_catch_mode && UtilPlayer::has_ball(game, player_id) {
            out = out.publish(StepParameter::CatchScatterThrowInModeCleared);
        }

        // Java: if (oldDefenderState != null) setPlayerState(player, oldDefenderState)
        let new_state = if let Some(ods) = self.old_defender_state {
            game.field_model.set_player_state(player_id, ods);
            ods
        } else {
            player_state
        };

        // Java: if (apothecaryMode == ATTACKER && playerState.getBase() == FALLING)
        //         setPlayerState(player, state.changeBase(MOVING))
        if self.apothecary_mode == Some(ApothecaryMode::Attacker)
            && new_state.base() == PS_FALLING
        {
            let fixed = new_state.change_base(PS_MOVING);
            game.field_model.set_player_state(player_id, fixed);
        }

        // Java: if (StringTool.isProvided(goToLabelOnSuccess)) GOTO_LABEL else NEXT_STEP
        // The published parameters are the ones gathered above and no others: END_TURN = false
        // goes out for a player of the acting team only. Publishing it for the other team's
        // player undid the turnover of a bomb that had floored its thrower's team-mate
        // (bretonnian + Karla v old_world_alliance_ogre + Cindy bb2025 seed 19).
        if !self.goto_label_on_success.is_empty() {
            let mut goto = StepOutcome::goto(&self.goto_label_on_success);
            for p in out.published {
                goto = goto.publish(p);
            }
            goto
        } else {
            out
        }
    }

    /// Java: fail() — routes to failure label, republishes context-derived parameters.
    fn fail(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut out = if !self.goto_label_on_failure.is_empty() {
            StepOutcome::goto(&self.goto_label_on_failure)
        } else {
            StepOutcome::next()
        };

        // Java: context.getDeferredCommands().forEach(cmd → cmd.execute(this))
        if let Some(ctx) = &self.context {
            for param in ctx.execute_deferred_commands(game, rng) {
                out = out.publish(param);
            }
        }

        if let Some(ctx) = &self.context {
            // Java: if (context.getDropPlayerContext() != null) publishParameter(DROP_PLAYER_CONTEXT, ...)
            if let Some(dpc) = ctx.drop_player_context() {
                out = out.publish(StepParameter::DropPlayerContext(Box::new(dpc.clone())));
            }
            // Java: if (context.getInjuryResult() != null) publishParameter(INJURY_RESULT, ...)
            if let Some(r) = ctx.injury_result() {
                out = out.publish(StepParameter::InjuryResult(Box::new(r.clone())));
            }
            // Java: if (context.getInjuryType() != null) publishParameter(INJURY_TYPE, ...)
            if let Some(name) = ctx.injury_type_name() {
                out = out.publish(StepParameter::InjuryTypeName(name.to_owned()));
            }
        }

        // Java: if (apothecaryMode == ATTACKER) publishParameter(ATTACKER_ALREADY_DOWN, true)
        if self.apothecary_mode == Some(ApothecaryMode::Attacker) {
            out = out.publish(StepParameter::AttackerAlreadyDown(true));
        }

        out
    }
}

/// Upstream `StepSteadyFooting.isDuringActivation` (d2e1502ec, head :264-270): Steady Footing only
/// during the player's own activation. Pass block and kick-off return moves are no activations
/// although the mover is the acting player; in a bomb turn only the original bombardier is
/// activated, not a player throwing the bomb back.
pub(crate) fn is_during_activation(game: &Game, player_id: &str) -> bool {
    use ffb_model::enums::TurnMode;
    let turn_mode = game.turn_mode;
    game.acting_player.player_id.as_deref() == Some(player_id)
        // head :267 `!turnMode.isPassBlock()` (also DUMP_OFF_PASS_BLOCK, n281).
        && !turn_mode.is_pass_block()
        && turn_mode != TurnMode::KickoffReturn
        && (!turn_mode.is_bomb_turn() || game.original_bombardier.as_deref() == Some(player_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drop_player_context::{DropPlayerContext, SteadyFootingContext};
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{ApothecaryMode, Rules, SkillId, PS_FALLING, PS_STANDING,
                           PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut g = Game::new(home, away, Rules::Bb2025);
        // pinned to base: from STEADY_FOOTING_OWN_ACTIVATION only the acting player is asked
        g.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        g
    }

    fn bare_player(id: &str) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 0, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn add_player_with_steady_footing(game: &mut Game, pid: &str) {
        let mut p = bare_player(pid);
        p.starting_skills.push(SkillWithValue::new(SkillId::SteadyFooting));
        game.team_home.players.push(p);
        game.field_model.set_player_state(pid, PlayerState::new(PS_FALLING));
    }

    /// Helper: create a minimal SteadyFootingContext with the given player id.
    fn make_context(player_id: &str) -> Box<SteadyFootingContext> {
        let dpc = DropPlayerContext { player_id: Some(player_id.to_owned()), ..DropPlayerContext::new() };
        Box::new(SteadyFootingContext::from_drop_player(dpc))
    }

    /// No context → always NEXT_STEP without rolling.
    #[test]
    fn no_context_returns_next_step() {
        let mut game = make_game();
        let mut step = StepSteadyFooting::new("fail".into(), "success".into());
        assert!(step.context.is_none());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// No player_id with context → fail path → goto failure label.
    #[test]
    fn context_no_player_id_goes_to_failure_label() {
        let mut game = make_game();
        let mut step = StepSteadyFooting::new("fail_label".into(), "ok_label".into());
        // Context with no player_id
        step.context = Some(Box::new(SteadyFootingContext::from_drop_player(DropPlayerContext::new())));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail_label"));
    }

    /// Player has SteadyFooting + context set; minimum roll is 6, so only roll=6 succeeds.
    #[test]
    fn success_on_roll_six_returns_next_step() {
        for seed in 0..1000u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() == 6 {
                let mut g = make_game();
                add_player_with_steady_footing(&mut g, "p1");
                let mut s = StepSteadyFooting::new(String::new(), String::new());
                s.context = Some(make_context("p1"));
                s.player_id = Some("p1".into());
                s.use_skill = Some(true);
                let out = s.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::NextStep, "seed={seed}");
                return;
            }
        }
        panic!("could not find a seed producing roll=6");
    }

    /// Player has SteadyFooting + context; roll < 6 → fail path (goto failure label).
    #[test]
    fn failure_on_low_roll_goes_to_failure_label() {
        for seed in 0..200u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() < 6 {
                let mut g = make_game();
                add_player_with_steady_footing(&mut g, "p1");
                let mut s = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
                s.context = Some(make_context("p1"));
                s.player_id = Some("p1".into());
                s.use_skill = Some(true);
                let out = s.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::GotoLabel, "seed={seed}");
                assert_eq!(out.goto_label.as_deref(), Some("fail_lbl"));
                return;
            }
        }
        panic!("could not find a seed producing roll < 6");
    }

    /// Java's failure branch calls the PLAYER overload:
    /// ```java
    /// if (!reRolled && UtilServerReRoll.askForReRollIfAvailable(getGameState(), player,
    ///       ReRolledActions.STEADY_FOOTING, MINMUM_ROLL, false)) { ... }
    /// ```
    /// and `RollMechanic.isTeamReRollAvailable` gates the TRR on
    /// `actingTeam.hasPlayer(pPlayer) && !turnData.isReRollUsed() && amount > 0`. A blocked
    /// DEFENDER is on the non-acting team, so Java raises NO re-roll dialog for their failed
    /// Steady Footing — and the heuristic driver therefore spends no sampler draws on it.
    #[test]
    fn failed_roll_offers_no_reroll_to_a_non_acting_team_faller() {
        for seed in 0..200u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() < 6 {
                // home is playing; the faller is an AWAY player (a blocked defender).
                let mut g = make_game();
                let mut p = bare_player("a1");
                p.starting_skills.push(SkillWithValue::new(SkillId::SteadyFooting));
                g.team_away.players.push(p);
                g.field_model.set_player_state("a1", PlayerState::new(PS_FALLING));
                g.home_playing = true;
                g.turn_data_mut().rerolls = 3;
                g.turn_data_mut().reroll_used = false;

                let mut s = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
                s.context = Some(make_context("a1"));
                s.player_id = Some("a1".into());
                s.use_skill = Some(true);
                let out = s.start(&mut g, &mut GameRng::new(seed));
                assert!(out.prompt.is_none(),
                    "seed={seed}: the acting team does not own the faller, so Java offers no TRR");
                assert_eq!(out.action, StepAction::GotoLabel, "seed={seed}");
                assert_eq!(out.goto_label.as_deref(), Some("fail_lbl"));

                // The SAME faller on the ACTING team IS offered the team re-roll.
                let mut g2 = make_game();
                let mut p2 = bare_player("a1");
                p2.starting_skills.push(SkillWithValue::new(SkillId::SteadyFooting));
                g2.team_away.players.push(p2);
                g2.field_model.set_player_state("a1", PlayerState::new(PS_FALLING));
                g2.home_playing = false;
                g2.turn_data_mut().rerolls = 3;
                g2.turn_data_mut().reroll_used = false;

                let mut s2 = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
                s2.context = Some(make_context("a1"));
                s2.player_id = Some("a1".into());
                s2.use_skill = Some(true);
                let out2 = s2.start(&mut g2, &mut GameRng::new(seed));
                assert_eq!(out2.action, StepAction::Continue, "seed={seed}");
                assert!(matches!(out2.prompt,
                    Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. })),
                    "seed={seed}: got {:?}", out2.prompt);
                return;
            }
        }
        panic!("could not find a seed producing roll < 6");
    }

    /// skip=true → fail path immediately.
    #[test]
    fn skip_true_fails_immediately() {
        let mut game = make_game();
        add_player_with_steady_footing(&mut game, "p1");

        let mut step = StepSteadyFooting::new("fail_skip".into(), "ok".into());
        step.context = Some(make_context("p1"));
        step.player_id = Some("p1".into());
        step.skip = true;

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail_skip"));
    }

    /// No SteadyFooting skill → fail path.
    #[test]
    fn no_skill_fails() {
        let mut game = make_game();
        let p = bare_player("p1"); // no skills
        game.team_home.players.push(p);
        game.field_model.set_player_state("p1", PlayerState::new(PS_FALLING));

        let mut step = StepSteadyFooting::new("fail".into(), "ok".into());
        step.context = Some(make_context("p1"));
        step.player_id = Some("p1".into());

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    /// Java `executeStep`:
    /// ```java
    /// if (useSkill == null) {
    ///   UtilServerDialog.showDialog(getGameState(),
    ///     new DialogSkillUseParameter(player.getId(),
    ///       player.getSkillWithProperty(NamedProperties.canAvoidFallingDown), MINMUM_ROLL),
    ///     !game.getActingTeam().hasPlayer(player));
    ///   getResult().setNextAction(StepAction.CONTINUE);
    ///   return;
    /// }
    /// ```
    /// An UNDECIDED offer must ASK and consume NO die — never auto-accept. `ParityRunner`'s
    /// SKILL_USE arm routes this dialog through `heuristic.useSkill(skillName)`, which spends two
    /// sampler draws, so a silent auto-accept desynchronises the two random streams.
    #[test]
    fn undecided_use_skill_raises_a_skill_use_prompt_and_rolls_nothing() {
        let mut game = make_game();
        add_player_with_steady_footing(&mut game, "p1");

        let mut step = StepSteadyFooting::new("fail".into(), "ok".into());
        step.context = Some(make_context("p1"));
        step.player_id = Some("p1".into());
        assert!(step.use_skill.is_none());

        let mut rng = GameRng::new(0);
        let before = rng.d6();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);

        assert_eq!(out.action, StepAction::Continue, "Java sets CONTINUE and waits for the answer");
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::SkillUse { ref player_id, ref skill_name, .. }) => {
                assert_eq!(player_id, "p1");
                // Java's dialog names getSkillWithProperty(canAvoidFallingDown).
                assert_eq!(skill_name, "SteadyFooting");
            }
            other => panic!("expected a SkillUse prompt, got {other:?}"),
        }
        assert!(step.use_skill.is_none(), "the step must not answer its own dialog");
        assert_eq!(rng.d6(), before, "no die may be drawn before the answer arrives");
    }

    /// The answer arrives as `Action::UseSkill` (Java: `CLIENT_USE_SKILL` →
    /// `useSkill = useSkillCommand.isSkillUsed(); EXECUTE_STEP`) and a DECLINE fails the step.
    #[test]
    fn declined_offer_answer_fails_the_step() {
        let mut game = make_game();
        add_player_with_steady_footing(&mut game, "p1");

        let mut step = StepSteadyFooting::new("fail".into(), "ok".into());
        step.context = Some(make_context("p1"));
        step.player_id = Some("p1".into());
        let mut rng = GameRng::new(0);
        let _ = step.start(&mut game, &mut rng);

        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::SteadyFooting, use_skill: false },
            &mut game, &mut rng);
        assert_eq!(step.use_skill, Some(false));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    /// use_skill = false → fail path.
    #[test]
    fn use_skill_false_fails() {
        let mut game = make_game();
        add_player_with_steady_footing(&mut game, "p1");

        let mut step = StepSteadyFooting::new("fail".into(), "ok".into());
        step.context = Some(make_context("p1"));
        step.player_id = Some("p1".into());
        step.use_skill = Some(false);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    /// Success: acting team player → publishes EndTurn(false) + EndPlayerAction(false).
    #[test]
    fn success_publishes_end_turn_false_for_active_player() {
        for seed in 0..1000u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() == 6 {
                let mut g = make_game();
                add_player_with_steady_footing(&mut g, "p1");
                g.acting_player.player_id = Some("p1".into());

                let mut s = StepSteadyFooting::new(String::new(), String::new());
                s.context = Some(make_context("p1"));
                s.player_id = Some("p1".into());
                s.use_skill = Some(true);

                let out = s.start(&mut g, &mut GameRng::new(seed));
                assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(false))),
                    "seed={seed}");
                assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(false))),
                    "seed={seed}");
                return;
            }
        }
        panic!("no seed rolls 6");
    }

    /// `StepSteadyFooting.java:219-222`: END_TURN = false and END_PLAYER_ACTION = false go out
    /// `if (game.getActingTeam().hasPlayer(player))` and not otherwise, with a success label
    /// (the special-effect sequence) as without one.
    #[test]
    fn success_with_a_label_publishes_end_turn_false_for_the_acting_team_only() {
        let seed = (0..1000u64).find(|s| GameRng::new(*s).d6() == 6).expect("a seed that rolls 6");
        for acting in [true, false] {
            let mut g = make_game();
            add_player_with_steady_footing(&mut g, "p1");
            let own_side = g.is_active_team_player("p1");
            if own_side != acting { g.home_playing = !g.home_playing; }
            assert_eq!(g.is_active_team_player("p1"), acting);

            let mut s = StepSteadyFooting::new(String::new(), "ok".into());
            s.context = Some(make_context("p1"));
            s.player_id = Some("p1".into());
            s.use_skill = Some(true);
            let out = s.start(&mut g, &mut GameRng::new(seed));
            assert_eq!(out.action, StepAction::GotoLabel);
            assert_eq!(out.goto_label.as_deref(), Some("ok"));
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(false))), acting);
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(false))), acting);
        }
    }

    /// §U1.5 BOMB_TURNOVER_WHEN_DOWN: 0909 `StepSteadyFooting.java:81-83, 223-225` (upstream
    /// 769f5eae1): with REVERT_END_TURN = false a successful roll of an acting-team player
    /// publishes no END_TURN / END_PLAYER_ACTION = false. 3.2.0 has no such key: it publishes them.
    #[test]
    fn from_the_switch_revert_end_turn_false_keeps_the_turnover() {
        use ffb_model::model::server_revision::ServerRevision;
        let seed = (0..1000u64).find(|s| GameRng::new(*s).d6() == 6).expect("a seed that rolls 6");
        for (rev, published) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut g = make_game();
            g.server_revision = rev;
            add_player_with_steady_footing(&mut g, "p1");
            if !g.is_active_team_player("p1") { g.home_playing = !g.home_playing; }
            let mut s = StepSteadyFooting::new(String::new(), "ok".into());
            assert!(s.set_parameter(&StepParameter::RevertEndTurn(false)));
            s.context = Some(make_context("p1"));
            s.player_id = Some("p1".into());
            s.use_skill = Some(true);
            let out = s.start(&mut g, &mut GameRng::new(seed));
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(false))), published, "{rev:?}");
        }
    }

    /// §U1.5 STEADY_FOOTING_NOT_ON_GROUND (upstream 6285f48f7, master 07-22). A Steady Footing
    /// player who is already Prone (a thrown player landing on him a second time, tape 1965900):
    /// - 3.2.0 `bb2025/shared/StepSteadyFooting.java:181` fails only for skip / no skill /
    ///   hypnotized / confused / HIT_ON_GROUND, so the coach is asked (`:189-194`, CONTINUE);
    /// - 0909 `StepSteadyFooting.java:185` adds `|| playerState.isProneOrStunned()`: fail() at
    ///   once, to the failure label, no die and no dialog.
    #[test]
    fn a_player_already_down_gets_no_steady_footing_from_the_switch_on() {
        use ffb_model::enums::{PS_PRONE, PS_STUNNED};
        use ffb_model::model::server_revision::ServerRevision;
        for base in [PS_PRONE, PS_STUNNED] {
            // base side: the dialog
            let mut g = make_game();
            g.server_revision = ServerRevision::base();
            add_player_with_steady_footing(&mut g, "p1");
            g.field_model.set_player_state("p1", PlayerState::new(base));
            let mut s = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
            s.context = Some(make_context("p1"));
            let mut rng = GameRng::new(1);
            let out = s.start(&mut g, &mut rng);
            assert_eq!(out.action, StepAction::Continue, "base {base}");
            assert!(out.prompt.is_some(), "base {base}: the Steady Footing dialog");
            assert_eq!(rng.call_count, 0);
            // switch side: straight to the failure label, nothing rolled
            let mut g = make_game();
            g.server_revision = ServerRevision::at("0909").unwrap();
            add_player_with_steady_footing(&mut g, "p1");
            g.field_model.set_player_state("p1", PlayerState::new(base));
            let mut s = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
            s.context = Some(make_context("p1"));
            let mut rng = GameRng::new(1);
            let out = s.start(&mut g, &mut rng);
            assert_eq!(out.action, StepAction::GotoLabel, "0909 {base}");
            assert_eq!(out.goto_label.as_deref(), Some("fail_lbl"));
            assert!(out.prompt.is_none());
            assert_eq!(rng.call_count, 0);
        }
        // a FALLING player (the first landing) is still asked at 0909
        let mut g = make_game();
        g.server_revision = ServerRevision::at("0909").unwrap();
        add_player_with_steady_footing(&mut g, "p1");
        let mut s = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
        s.context = Some(make_context("p1"));
        let out = s.start(&mut g, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::Continue);
    }

    /// `StepSteadyFooting.java:223-225`: on success, `if (removeCatchMode && hasBall(player))
    /// publishParameter(CATCH_SCATTER_THROW_IN_MODE, null)` -- the ball carrier kept their feet,
    /// so the scatter a drop had announced is called off. PUSHED_ON_BALL / BALL_KNOCKED_LOSE = true
    /// turn `removeCatchMode` off.
    #[test]
    fn success_clears_the_catch_mode_for_a_ball_carrier_unless_the_ball_was_knocked_loose() {
        use ffb_model::types::FieldCoordinate;
        let seed = (0..1000u64).find(|s| GameRng::new(*s).d6() == 6).expect("a seed rolling 6");
        let run = |has_ball: bool, knocked_loose: Option<bool>| {
            let mut g = make_game();
            add_player_with_steady_footing(&mut g, "p1");
            g.acting_player.player_id = Some("p1".into());
            let at = FieldCoordinate::new(10, 7);
            g.field_model.set_player_coordinate("p1", at);
            g.field_model.ball_coordinate = Some(if has_ball { at } else { FieldCoordinate::new(3, 3) });
            g.field_model.ball_moving = false;
            g.field_model.ball_in_play = true;
            let mut s = StepSteadyFooting::new(String::new(), String::new());
            s.context = Some(make_context("p1"));
            s.player_id = Some("p1".into());
            s.use_skill = Some(true);
            if let Some(v) = knocked_loose {
                assert!(s.set_parameter(&StepParameter::BallKnockedLoose(v)));
            }
            let out = s.start(&mut g, &mut GameRng::new(seed));
            out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInModeCleared))
        };
        assert!(run(true, None), "ball carrier, default removeCatchMode = true");
        assert!(run(true, Some(false)), "BALL_KNOCKED_LOSE false keeps removeCatchMode");
        assert!(!run(true, Some(true)), "BALL_KNOCKED_LOSE true: the mode stays");
        assert!(!run(false, None), "no ball, nothing to clear");
    }

    /// set_parameter: OldDefenderState accepted only when apothecary_mode == Defender.
    #[test]
    fn set_parameter_old_defender_state_requires_defender_mode() {
        let mut step = StepSteadyFooting::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING))));
        assert!(step.old_defender_state.is_some());
    }

    #[test]
    fn set_parameter_old_defender_state_rejected_without_mode() {
        let mut step = StepSteadyFooting::default();
        assert!(!step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING))));
        assert!(step.old_defender_state.is_none());
    }

    /// set_parameter: PlayerId accepted.
    #[test]
    fn set_parameter_player_id_accepted() {
        let mut step = StepSteadyFooting::default();
        assert!(step.set_parameter(&StepParameter::PlayerId("p42".into())));
        assert_eq!(step.player_id.as_deref(), Some("p42"));
    }

    /// set_parameter: SteadyFootingContext accepted when apothecary_mode matches.
    #[test]
    fn set_parameter_steady_footing_context_accepted() {
        let mut step = StepSteadyFooting::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ctx = SteadyFootingContext::from_drop_player(DropPlayerContext {
            player_id: Some("p1".into()),
            apothecary_mode: Some(ApothecaryMode::Defender),
            ..DropPlayerContext::new()
        });
        assert!(step.set_parameter(&StepParameter::SteadyFootingContext(Box::new(ctx))));
        assert!(step.context.is_some());
        assert_eq!(step.player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_steady_footing_context_rejected_wrong_mode() {
        let mut step = StepSteadyFooting::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ctx = SteadyFootingContext::from_drop_player(DropPlayerContext {
            apothecary_mode: Some(ApothecaryMode::Attacker),
            ..DropPlayerContext::new()
        });
        assert!(!step.set_parameter(&StepParameter::SteadyFootingContext(Box::new(ctx))));
        assert!(step.context.is_none());
    }

    /// fail() publishes DROP_PLAYER_CONTEXT when context holds one.
    #[test]
    fn fail_publishes_drop_player_context() {
        let mut game = make_game();
        let p = bare_player("p1");
        game.team_home.players.push(p);
        game.field_model.set_player_state("p1", PlayerState::new(PS_FALLING));

        let mut step = StepSteadyFooting::new(String::new(), String::new());
        step.context = Some(make_context("p1"));
        step.player_id = Some("p1".into()); // no skill → fail
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))));
    }

    /// Success path with goto_label_on_success set → GotoLabel action.
    #[test]
    fn success_with_goto_label_returns_goto_label() {
        for seed in 0..1000u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() == 6 {
                let mut g = make_game();
                add_player_with_steady_footing(&mut g, "p1");

                let mut s = StepSteadyFooting::new("fail".into(), "success_label".into());
                s.context = Some(make_context("p1"));
                s.player_id = Some("p1".into());
                s.use_skill = Some(true);

                let out = s.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::GotoLabel, "seed={seed}");
                assert_eq!(out.goto_label.as_deref(), Some("success_label"));
                return;
            }
        }
        panic!("no seed rolls 6");
    }

    /// Regression (high_elf seed 48 i=1): an InjuryTypeName context (GFI/dodge fall) carries
    /// NO player id, and nothing publishes StepParameter::PlayerId — Java resolves the faller to
    /// the ACTING player. When that player has Steady Footing the d6 avoid-fall roll MUST happen;
    /// Rust previously bailed to fail() with no roll, consuming one fewer die than Java (armour
    /// roll then landed on the wrong dice). With the acting-player fallback the roll fires.
    #[test]
    fn seed48_injury_type_name_context_resolves_acting_player_and_rolls() {
        // Seed whose first d6 is 6 (Steady Footing success) so we can assert a roll was consumed.
        let mut seed = 0u64;
        while GameRng::new(seed).d6() != 6 { seed += 1; assert!(seed < 1000); }
        let mut g = make_game();
        add_player_with_steady_footing(&mut g, "p1");
        // Acting player = the faller; context is an InjuryTypeName (GFI fall) with NO player id.
        g.acting_player.player_id = Some("p1".into());
        let mut s = StepSteadyFooting::new(String::new(), String::new());
        s.context = Some(Box::new(SteadyFootingContext::from_injury_type_name("InjuryTypeDropGFI".into())));
        // player_id param intentionally NOT set (nothing publishes it for GFI/dodge falls).
        s.use_skill = Some(true);
        s.apothecary_mode = Some(ApothecaryMode::Attacker);
        let mut rng = GameRng::new(seed);
        let before = rng.call_count;
        s.start(&mut g, &mut rng);
        assert_eq!(rng.call_count - before, 1, "Steady Footing must roll one d6 for the acting-player faller");
    }

    /// Attacker apothecary mode: FALLING state gets corrected to MOVING on success.
    #[test]
    fn attacker_mode_corrects_falling_to_moving_on_success() {
        for seed in 0..1000u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() == 6 {
                let mut g = make_game();
                add_player_with_steady_footing(&mut g, "p1");
                g.field_model.set_player_state("p1", PlayerState::new(PS_FALLING));

                let mut s = StepSteadyFooting::new(String::new(), String::new());
                s.context = Some(make_context("p1"));
                s.player_id = Some("p1".into());
                s.use_skill = Some(true);
                s.apothecary_mode = Some(ApothecaryMode::Attacker);

                s.start(&mut g, &mut GameRng::new(seed));

                let state = g.field_model.player_state("p1").unwrap();
                assert_eq!(state.base(), PS_MOVING, "seed={seed}");
                return;
            }
        }
        panic!("no seed rolls 6");
    }

    /// §U1.5 STEADY_FOOTING_OWN_ACTIVATION (d2e1502ec): upstream `StepSteadyFootingTest` --
    /// offered to the acting player in a regular / blitz turn and to the original bombardier;
    /// not to another player, without an acting player, in a pass block, a kick-off return or to
    /// a player throwing the bomb back. At base every case is offered.
    #[test]
    fn steady_footing_only_in_the_players_own_activation_from_the_switch_on() {
        use ffb_model::enums::TurnMode;
        use ffb_model::model::server_revision::ServerRevision;
        let offered = |rev: ServerRevision, mode: TurnMode, acting: Option<&str>, bombardier: Option<&str>| {
            let mut g = make_game();
            g.server_revision = rev;
            add_player_with_steady_footing(&mut g, "p1");
            g.turn_mode = mode;
            g.acting_player.player_id = acting.map(str::to_owned);
            g.original_bombardier = bombardier.map(str::to_owned);
            let mut s = StepSteadyFooting::new("fail_lbl".into(), "ok_lbl".into());
            s.context = Some(make_context("p1"));
            let mut rng = GameRng::new(1);
            let out = s.start(&mut g, &mut rng);
            assert_eq!(rng.call_count, 0);
            match out.action {
                StepAction::Continue => { assert!(out.prompt.is_some()); true }
                StepAction::GotoLabel => { assert_eq!(out.goto_label.as_deref(), Some("fail_lbl")); false }
                a => panic!("{a:?}"),
            }
        };
        let on = ServerRevision::at("d2e1502ec").unwrap();
        let cases: [(TurnMode, Option<&str>, Option<&str>, bool); 8] = [
            (TurnMode::Regular, Some("p1"), None, true),
            (TurnMode::Blitz, Some("p1"), None, true),
            (TurnMode::Regular, Some("other"), None, false),
            (TurnMode::Regular, None, None, false),
            (TurnMode::PassBlock, Some("p1"), None, false),
            (TurnMode::KickoffReturn, Some("p1"), None, false),
            (TurnMode::BombHome, Some("p1"), Some("p1"), true),
            (TurnMode::BombHome, Some("p1"), Some("other"), false),
        ];
        for (mode, acting, bombardier, want) in cases {
            assert!(offered(ServerRevision::base(), mode, acting, bombardier), "base {mode:?} {acting:?}");
            assert_eq!(offered(on, mode, acting, bombardier), want, "on {mode:?} {acting:?} {bombardier:?}");
        }
    }

    /// d2e1502ec `RockBypassesSteadyFootingTest.stallingPlayerIsDroppedDirectly`: the stalling
    /// rock's InjuryResult-with-DropPlayerCommand context fails at once from the switch on, even
    /// for the acting player in his own turn (head StallingExtension.java:140-141).
    #[test]
    fn the_stalling_rock_bypasses_steady_footing_from_the_switch_on() {
        use ffb_model::enums::TurnMode;
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, asked) in [(ServerRevision::base(), true), (ServerRevision::at("d2e1502ec").unwrap(), false)] {
            let mut g = make_game();
            g.server_revision = rev;
            add_player_with_steady_footing(&mut g, "p1");
            g.turn_mode = TurnMode::Regular;
            g.acting_player.player_id = Some("p1".into());
            let mut ir = crate::injury::InjuryResult::new(ApothecaryMode::HitPlayer);
            ir.injury_context.defender_id = Some("p1".into());
            let commands: Vec<std::sync::Arc<dyn crate::step::framework::DeferredCommand>> =
                vec![std::sync::Arc::new(crate::step::bb2025::command::drop_player_command::DropPlayerCommand::new("p1".into(), ApothecaryMode::HitPlayer, true))];
            let mut s = StepSteadyFooting::new(String::new(), "ok_lbl".into());
            s.context = Some(Box::new(SteadyFootingContext::from_injury_result_with_commands(ir, commands)));
            let out = s.start(&mut g, &mut GameRng::new(1));
            assert_eq!(out.prompt.is_some(), asked, "{rev:?}");
        }
    }
}
