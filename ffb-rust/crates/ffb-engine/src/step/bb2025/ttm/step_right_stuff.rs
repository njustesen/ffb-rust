use ffb_model::enums::{ApothecaryMode, PlayerState, Rules, PS_FALLING, SkillId};
use ffb_model::enums::PassOutcome as ModelPassResult;
use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::report_right_stuff_roll::ReportRightStuffRoll;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::SteadyFootingContext;
use crate::mechanic::spp_calc::SppCalc;
use crate::step::abstract_step_with_re_roll::{ReRollState, find_skill_reroll_source};
use crate::step::framework::{Step, StepOutcome, CatchScatterThrowInMode};
use crate::step::framework::{DeferredCommand, StepId, StepParameter};
use crate::step::bb2025::command::RightStuffCommand;
use std::sync::Arc;
use crate::step::util_server_injury::{drop_player_rng, handle_injury_by_name};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};
use crate::step::util_server_steps::check_touchdown;
use ffb_mechanics::pass_result::PassResult as MechanicPassResult;
use ffb_mechanics::modifiers::right_stuff_modifier_factory::RightStuffModifierFactory;
use ffb_mechanics::modifiers::right_stuff_context::RightStuffContext;

/// Rolls the Right Stuff landing check for a thrown/kicked player.
// Java executeStep logic (StepRightStuff bb2020, used unchanged by bb2025):
//   thrownPlayer = game.getPlayerById(fThrownPlayerId)
//   playerCoordinate = fieldModel.getPlayerCoordinate(thrownPlayer)
//
//   // Skip if player landed OOB or in box (trap door)
//   if thrownPlayer != null &&
//      (playerState.base == FALLING || playerCoordinate.isBoxCoordinate()):
//     publish END_TURN=fThrownPlayerHasBall; publish THROWN_PLAYER_COORDINATE=null
//     NEXT_STEP; return
//
//   game.fieldModel.setPlayerState(thrownPlayer, oldPlayerState)
//   publish THROWN_PLAYER_STATE=oldPlayerState
//   if fThrownPlayerHasBall: fieldModel.setBallCoordinate(playerCoordinate)
//
//   fumbledKtm = (passResult==FUMBLE && kickedPlayer)
//   doRoll = !fDropThrownPlayer && !fumbledKtm
//
//   if doRoll && re-rolling RIGHT_STUFF:
//     if re_roll_source is None || !useReRoll -> doRoll=false
//
//   if doRoll:
//     modifiers = RightStuffModifierFactory.findModifiers(RightStuffContext(...))
//     minimumRoll = agilityMechanic.minimumRollRightStuff(thrownPlayer, modifiers)
//     roll = diceRoller.rollSkill()
//     successful = DiceInterpreter.isSkillRollSuccessful(roll, minimumRoll)
//     // FumbledPlayerLandsSafely override
//     if passResult==FUMBLE && thrower.hasSkillProperty(fumbledPlayerLandsSafely): successful=true
//
//     if successful:
//       spp.addLanding(playerResult)                        // BB2025: landing = 1 SPP
//       if passResult==ACCURATE && !kickedPlayer:
//         spp.addCompletion(throwerResult)
//       if fThrownPlayerHasBall:
//         if checkTouchdown -> publish END_TURN=true
//       else:
//         if playerCoordinate==ballCoordinate -> publish CATCH_SCATTER_THROW_IN_MODE=SCATTER_BALL
//       publish THROWN_PLAYER_COORDINATE=null
//       GOTO goToOnSuccess
//     else:
//       if not re-rolling:
//         if usingSwoop: setReRoll(RIGHT_STUFF, SWOOP); REPEAT; return
//         else: ask for re-roll(RIGHT_STUFF, minimumRoll)
//
//   if !doRoll:
//     injuryResult = handleInjury(InjuryTypeTTMLanding / InjuryTypeFumbledKtm, ...)
//     publish INJURY_RESULT, dropPlayer params
//     publish THROWN_PLAYER_COORDINATE=null
//     NEXT_STEP
//
// Mirrors Java `com.fumbbl.ffb.server.step.bb2020.ttm.StepRightStuff` (used for BB2025 too).
pub struct StepRightStuff {
    /// Java: fThrownPlayerHasBall (Boolean tristate — None until set)
    pub thrown_player_has_ball: Option<bool>,
    /// Java: fThrownPlayerId
    pub thrown_player_id: Option<String>,
    /// Java: fDropThrownPlayer
    pub drop_thrown_player: bool,
    /// Java: kickedPlayer (init param IS_KICKED_PLAYER)
    pub kicked_player: bool,
    /// Java: usingSwoop
    pub using_swoop: bool,
    /// Java: passResult
    pub pass_result: Option<ModelPassResult>,
    /// Java: goToOnSuccess (init param GOTO_LABEL_ON_SUCCESS)
    pub goto_on_success: String,
    /// Java: oldPlayerState
    pub old_player_state: Option<PlayerState>,
    /// AbstractStepWithReRoll state
    pub re_roll_state: ReRollState,
    /// Cached dice roll (0 = not yet rolled — cleared to 0 on re-roll); 1121 `landingRoll`.
    pub roll: i32,
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS (n248 9e238e2e1; 1121 StepRightStuff.java:88-90): the 1121
    /// rescue flow ran (bb2025 from the switch on); its JSON keys are written only then.
    pub rework: bool,
    /// 1121 `reRollUsed`.
    pub re_roll_used: bool,
    /// 1121 `awaitingRescue`.
    pub awaiting_rescue: bool,
    /// 1121 `selectedModifierSkills`.
    pub selected_modifier_skills: Vec<SkillId>,
    /// Rust bridge: the re-roll skill the open rescue dialog offered without a team re-roll.
    pub offered_re_roll_skill: Option<SkillId>,
}

/// See `fumbled_kick_injury_type_is_edition_specific` — BB2025 and BB2020 name different types.
pub(crate) fn fumbled_kick_injury_type(rules: Rules) -> &'static str {
    "InjuryTypeFumbledKtmApoKo"
}

impl StepRightStuff {
    pub fn new(goto_on_success: String) -> Self {
        Self {
            thrown_player_has_ball: None,
            thrown_player_id: None,
            drop_thrown_player: false,
            kicked_player: false,
            using_swoop: false,
            pass_result: None,
            goto_on_success,
            old_player_state: None,
            re_roll_state: ReRollState::new(),
            roll: 0,
            rework: false,
            re_roll_used: false,
            awaiting_rescue: false,
            selected_modifier_skills: Vec::new(),
            offered_re_roll_skill: None,
        }
    }

    /// §U1.5 OPTIONAL_DODGE_MODIFIERS: the 1121 bb2025 StepRightStuff (n248 9e238e2e1, PR #323,
    /// master 10-23). The step serves bb2020 too, so the rework is bb2025-gated.
    fn rework_on(game: &Game) -> bool {
        game.rules == Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
    }

    /// 1121 `offerRescue` (:343-363): the optional modifiers with the re-rolls; a lone Swoop
    /// re-roll is used right away (REPEAT). Some(outcome) = the step waits or repeats; None = the
    /// failed landing resolves.
    fn offer_rescue(&mut self, game: &mut Game, rng: &mut GameRng, player_id: &str, minimum_roll: i32) -> Option<StepOutcome> {
        use crate::util::right_stuff_modifier_selection_service as rms;
        self.re_roll_state.set_re_rolled_action(ReRolledAction::new("RIGHT_STUFF"));
        let pass_result = self.mechanic_pass_result();
        let options = rms::find_options(game, player_id, pass_result, self.roll);
        let swoop = !self.re_roll_used && self.using_swoop
            && game.player(player_id).map(|p| p.has_skill_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION)).unwrap_or(false);
        if options.is_empty() && swoop {
            self.re_roll_state.set_re_roll_source(ReRollSource::new("Swoop"));
            self.awaiting_rescue = true;
            return Some(self.execute_step(game, rng));
        }
        let combinations = rms::find_combinations(game, player_id, pass_result);
        let skill = if swoop {
            game.player(player_id).and_then(|p| p.all_skill_ids()
                .find(|s| s.properties_for(game.rules).contains(&NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION)))
        } else {
            None
        };
        let prompt = crate::step::util_server_re_roll::ask_for_re_roll_modifier_choice_for(
            game, player_id, "RIGHT_STUFF", minimum_roll, skill, &[], None, self.roll, options, combinations,
            !self.re_roll_used);
        self.awaiting_rescue = prompt.is_some();
        let prompt = prompt?;
        self.offered_re_roll_skill = match &prompt {
            ffb_model::prompts::AgentPrompt::ReRollOffer { re_roll_skill: Some(s), team_re_roll_option: false, .. } => Some(*s),
            _ => None,
        };
        self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
        Some(StepOutcome::cont().with_prompt(prompt))
    }

    fn mechanic_pass_result(&self) -> Option<MechanicPassResult> {
        self.pass_result.map(|r| match r {
            ModelPassResult::Fumble | ModelPassResult::MissedCatch => MechanicPassResult::FUMBLE,
            ModelPassResult::Inaccurate => MechanicPassResult::INACCURATE,
            ModelPassResult::WildlyInaccurate => MechanicPassResult::WILDLY_INACCURATE,
            ModelPassResult::Complete | ModelPassResult::Caught => MechanicPassResult::ACCURATE,
        })
    }
}

impl Default for StepRightStuff {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepRightStuff {
    fn id(&self) -> StepId { StepId::RightStuff }

    /// Java bb2025 `StepRightStuff.toJsonValue` (:265-276) after AbstractStepWithReRoll's keys:
    /// THROWN_PLAYER_HAS_BALL (Boolean, absent while null), THROWN_PLAYER_ID, DROP_THROWN_PLAYER,
    /// PASS_RESULT (`PassResult.name()`), GOTO_LABEL_ON_SUCCESS, IS_KICKED_PLAYER,
    /// OLD_DEFENDER_STATE, USING_SWOOP. `roll` is a Rust-only cache and is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        if let Some(v) = self.thrown_player_has_ball {
            obj.insert("thrownPlayerHasBall".into(), v.into());
        }
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("dropThrownPlayer".into(), self.drop_thrown_player.into());
        obj.insert("passResult".into(), step_json::pass_result(self.pass_result, false));
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.goto_on_success));
        obj.insert("isKickedPlayer".into(), self.kicked_player.into());
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_player_state));
        obj.insert("usingSwoop".into(), self.using_swoop.into());
        // 1121 toJsonValue (:378-383): RIGHT_STUFF_ROLL, RE_ROLL_USED, AWAITING_RESCUE,
        // SELECTED_AGILITY_MODIFIER_SKILLS.
        if self.rework {
            obj.insert("rightStuffRoll".into(), self.roll.into());
            obj.insert("reRollUsed".into(), self.re_roll_used.into());
            obj.insert("awaitingRescue".into(), self.awaiting_rescue.into());
            obj.insert("selectedAgilityModifierSkills".into(), serde_json::Value::Array(
                self.selected_modifier_skills.iter().map(|s| serde_json::Value::from(s.category_and_name_for(_rules).1)).collect()));
        }
    }

    /// Java bb2025 `StepRightStuff.initFrom` (:279-291).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.init_json(obj);
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_has_ball = j.opt_bool("thrownPlayerHasBall");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.pass_result = j.opt_str("passResult").and_then(|r| match r.as_str() {
            "FUMBLE" | "SAVED_FUMBLE" => Some(ModelPassResult::Fumble),
            "WILDLY_INACCURATE" => Some(ModelPassResult::WildlyInaccurate),
            "INACCURATE" => Some(ModelPassResult::Inaccurate),
            "ACCURATE" => Some(ModelPassResult::Complete),
            other => ModelPassResult::from_name(other),
        });
        self.goto_on_success = j.label("gotoLabelOnSuccess");
        self.kicked_player = j.bool("isKickedPlayer");
        self.drop_thrown_player = j.bool("dropThrownPlayer");
        self.old_player_state = j.player_state("oldDefenderState");
        self.using_swoop = j.bool("usingSwoop");
        // 1121 initFrom (:399-411).
        if obj.contains_key("rightStuffRoll") || obj.contains_key("awaitingRescue") {
            self.rework = true;
            self.roll = obj.get("rightStuffRoll").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            self.re_roll_used = j.bool("reRollUsed");
            self.awaiting_rescue = j.bool("awaitingRescue");
            self.selected_modifier_skills = obj.get("selectedAgilityModifierSkills").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str())
                    .filter_map(|n| ffb_model::factory::skill_factory::SkillFactory::for_name_in(_rules, n)).collect())
                .unwrap_or_default();
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if Self::rework_on(game) {
            match action {
                // 1121 handleModifierChoice (:217-239; the accepted-answer checks :220-226 are
                // command validation).
                Action::ReRollModifierChoice { skills, .. } => {
                    let pid = self.thrown_player_id.clone().unwrap_or_default();
                    for skill in skills {
                        if !self.selected_modifier_skills.contains(skill) {
                            self.selected_modifier_skills.push(*skill);
                            crate::step::util_server_steps::mark_skill_used(game, &pid, *skill);
                            game.report_list.add(ReportSkillUse::new(Some(pid.clone()), *skill, true, SkillUse::ADD_AGILITY_MODIFIER));
                        }
                    }
                    self.awaiting_rescue = false;
                    return self.execute_step(game, rng);
                }
                // AbstractStepWithReRoll CLIENT_USE_RE_ROLL: the named source, a bare accept the
                // offered team re-roll, else the offered re-roll skill.
                Action::UseReRoll { use_reroll } => {
                    self.re_roll_state.re_roll_source = if *use_reroll {
                        Some(game.command_re_roll_source.clone().unwrap_or_else(|| {
                            match self.offered_re_roll_skill.take() {
                                Some(skill) => ReRollSource::new(format!("{:?}", skill)),
                                None => ReRollSource::new("TRR"),
                            }
                        }))
                    } else {
                        None
                    };
                    return self.execute_step(game, rng);
                }
                _ => {}
            }
        }
        match action {
            Action::UseSkill { skill_id, use_skill: true } => {
                // Java: CLIENT_USE_SKILL with ttmScattersInSingleDirection skill:
                //   setReRolledAction(RIGHT_STUFF); setReRollSource(SWOOP)
                // BB2025 only — `bb2020/ttm/StepRightStuff.java` overrides no `handleCommand`
                // CLIENT_USE_SKILL arm, so a BB2020 Swoop must not become a re-roll source here
                // either (same gate, same reason, as the executeStep branch above).
                if skill_id.properties().contains(&NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION) {
                    self.re_roll_state.set_re_rolled_action(ReRolledAction::new("RIGHT_STUFF"));
                    self.re_roll_state.set_re_roll_source(ReRollSource::new("Swoop"));
                }
            }
            Action::UseReRoll { use_reroll: true } => {
                // Java: super.handleCommand(pReceivedCommand) → AbstractStepWithReRoll sets source+action
                // re_roll_source was already set in execute_step before asking
            }
            Action::UseReRoll { use_reroll: false } => {
                // Java: declined re-roll → clear source so useReRoll returns false
                self.re_roll_state.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    /// Java `init()` (bb2020 and bb2025 alike) reads GOTO_LABEL_ON_SUCCESS and IS_KICKED_PLAYER;
    /// `setParameter` accepts neither. A PUBLISHED IS_KICKED_PLAYER therefore never reaches the
    /// step: bb2020 `StepInitScatterPlayer` publishes `false` (its own flag is never set, see
    /// StepDispatchScatterPlayer), and taking it here turned an accurate Kick Team-Mate into a
    /// completion (ogre bb2020 seed 20 i=123: Rust completions=1, Java 0).
    fn init_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_on_success = v.clone(); true }
            StepParameter::IsKickedPlayer(v) => { self.kicked_player = *v; true }
            _ => self.set_parameter(param),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = Some(*v); true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::DropThrownPlayer(v) => { self.drop_thrown_player = *v; true }
            StepParameter::PassResultParam(v) => { self.pass_result = Some(*v); true }
            StepParameter::OldDefenderState(v) => { self.old_player_state = Some(*v); true }
            StepParameter::UsingSwoop(v) => { self.using_swoop = *v; true }
            _ => false,
        }
    }
}

impl StepRightStuff {
    /// Java `executeStep`. `StepRightStuff.java` publishes THROWN_PLAYER_STATE = oldPlayerState
    /// right after it restores the thrown player's state, i.e. on every pass that gets beyond the
    /// "fell / left the pitch" return (a repeated pass publishes it again, as Java's REPEAT does).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let restores_state = self.thrown_player_id.as_deref()
            .filter(|id| game.player(id).is_some())
            .map(|id| {
                let falling = game.field_model.player_state(id).unwrap_or_default().base() == PS_FALLING;
                let boxed = game.field_model.player_coordinate(id)
                    .map(|c| c.is_box_coordinate()).unwrap_or(false);
                !(falling || boxed)
            })
            .unwrap_or(false);
        let old_state = self.old_player_state.unwrap_or_default();
        let mut out = self.execute_step_body(game, rng);
        if restores_state {
            out.published.insert(0, StepParameter::ThrownPlayerState(old_state));
        }
        out
    }

    fn execute_step_body(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: thrownPlayer = game.getPlayerById(fThrownPlayerId)
        let player_id = match self.thrown_player_id.as_deref() {
            Some(id) if game.player(id).is_some() => id.to_string(),
            _ => return StepOutcome::next(),
        };

        let player_coord = game.field_model.player_coordinate(&player_id);
        let player_state = game.field_model.player_state(&player_id).unwrap_or_default();

        // Java: if state.base==FALLING || coord.isBoxCoordinate() → publish + NEXT_STEP
        let is_falling = player_state.base() == PS_FALLING;
        let is_box = player_coord.map(|c| c.is_box_coordinate()).unwrap_or(false);
        if is_falling || is_box {
            // 3.2.0 :173 publishes END_TURN(fThrownPlayerHasBall) (overriding the END_TURN true
            // StepInitScatterPlayer published for a team-mate thrown into the crowd); from
            // TTM_OUT_OF_BOUNDS_ENDS_TURN (upstream 9dbc01c1f, 0909 :173) it is always true.
            let end_turn = game.server_revision
                .is_on(ffb_model::model::server_revision::sw::TTM_OUT_OF_BOUNDS_ENDS_TURN)
                || self.thrown_player_has_ball.unwrap_or(false);
            return StepOutcome::next()
                .publish(StepParameter::EndTurn(end_turn))
                .publish(StepParameter::ThrownPlayerCoordinate(None));
        }

        // Java: setPlayerState(thrownPlayer, oldPlayerState)
        let old_state = self.old_player_state.unwrap_or_default();
        game.field_model.set_player_state(&player_id, old_state);

        // Java: if fThrownPlayerHasBall: setBallCoordinate(playerCoordinate)
        if self.thrown_player_has_ball == Some(true) {
            game.field_model.ball_coordinate = player_coord;
        }

        // Java: fumbledKtm = (passResult==FUMBLE && kickedPlayer)
        let fumbled_ktm = self.pass_result == Some(ModelPassResult::Fumble) && self.kicked_player;
        // Java: autoFailLanding = oldPlayerState != null && (oldPlayerState.isProneOrStunned() || oldPlayerState.isDistracted())
        //
        // BB2025 ONLY. The bb2020 twin's doRoll is plainly `!fDropThrownPlayer && !fumbledKtm` — it
        // has no autoFailLanding term at all, so a BB2020 player thrown while prone, stunned or
        // distracted still gets its Right Stuff landing roll. Applying BB2025's rule under BB2020
        // skipped the roll and sent the player straight to the injury: a swooped Doom Diver ended
        // Prone where Java landed it Standing and moved it again the same turn (goblin bb2020 seed 9
        // i=248 — Java had an activation Rust did not).
        let auto_fail_landing = self.old_player_state
            .map(|s| s.is_prone_or_stunned() || s.is_distracted())
            .unwrap_or(false);
        // Java: doRoll = !dropThrownPlayer && !fumbledKtm && !autoFailLanding
        let mut do_roll = !self.drop_thrown_player && !fumbled_ktm && !auto_fail_landing;

        // Java: if (doRoll && reRolledAction == RIGHT_STUFF) {
        //         if (source == null || !useReRoll) doRoll = false; }
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref()
            .map(|a| a.name == "RIGHT_STUFF")
            .unwrap_or(false);
        let rework = Self::rework_on(game);
        if rework {
            self.rework = true;
        }
        if rework {
            // 1121 :262-271: the answer to the rescue dialog (or the lone Swoop re-roll).
            if do_roll && self.awaiting_rescue {
                self.awaiting_rescue = false;
                let used = !self.re_roll_used && self.re_roll_state.re_roll_source.clone()
                    .map(|s| use_reroll(game, &s, &player_id, rng)).unwrap_or(false);
                if used {
                    self.re_roll_used = true;
                    self.roll = 0;
                } else {
                    do_roll = false;
                }
            }
        } else if do_roll && already_rerolled {
            let consumed = self.re_roll_state.re_roll_source
                .as_ref()
                .map(|s| use_reroll(game, s, &player_id, rng))
                .unwrap_or(false);
            if !consumed {
                do_roll = false;
            }
        }

        if do_roll {
            // Java: `getResult().addReport(new ReportRightStuffRoll(..., modifiers))` — the landing
            // modifier NAMES ("2 Tacklezones", "Subpar Throw"). Rust reported an empty list (H.50).
            let (minimum_roll, right_stuff_modifier_names) = if let Some(player) = game.player(&player_id) {
                let factory = RightStuffModifierFactory::for_rules(game.rules);
                let mechanic_pass_result = self.pass_result.map(|r| match r {
                    ModelPassResult::Fumble | ModelPassResult::MissedCatch => MechanicPassResult::FUMBLE,
                    ModelPassResult::Inaccurate => MechanicPassResult::INACCURATE,
                    ModelPassResult::WildlyInaccurate => MechanicPassResult::WILDLY_INACCURATE,
                    ModelPassResult::Complete | ModelPassResult::Caught => MechanicPassResult::ACCURATE,
                });
                let ctx = RightStuffContext::new_full(game, player, mechanic_pass_result, None);
                let mods = factory.find_applicable(&ctx);
                let names: Vec<String> = mods.iter().map(|m| m.get_name().to_string()).collect();
                if rework {
                    // 1121 :274-277: RightStuffContext with the selected skills.
                    crate::util::right_stuff_modifier_selection_service::find_modifiers(
                        game, &player_id, mechanic_pass_result, &self.selected_modifier_skills)
                } else {
                    (RightStuffModifierFactory::minimum_roll(player.agility_with_modifiers(), &mods), names)
                }
            } else {
                (4, Vec::new())
            };

            // 1121 :278-281: the landing die is rolled only when none is kept.
            let roll_dice = self.roll == 0;
            if roll_dice {
                self.roll = rng.d6();
            }
            let mut successful = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

            // Java: if passResult==FUMBLE && thrower.hasSkillProperty(fumbledPlayerLandsSafely): successful=true
            let thrower_lands_safely = if self.pass_result == Some(ModelPassResult::Fumble) {
                game.thrower_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::FUMBLED_PLAYER_LANDS_SAFELY))
                    .unwrap_or(false)
            } else {
                false
            };
            if thrower_lands_safely {
                // Java: addReport(new ReportSkillUse(game.getThrowerId(), thrower.getSkillWithProperty(fumbledPlayerLandsSafely), true, FUMBLED_PLAYER_LANDS_SAFELY));
                // 1121 :283-289: only on a fresh roll.
                if !rework || roll_dice {
                game.report_list.add(ReportSkillUse::new(
                    game.thrower_id.clone(),
                    SkillId::Reliable,
                    true,
                    SkillUse::FUMBLED_PLAYER_LANDS_SAFELY,
                ));
                }
                successful = true;
            } else if rework && !roll_dice {
                // 1121 :290-293: a kept die is not reported again.
            } else {
                // Java: getResult().addReport(new ReportRightStuffRoll(fThrownPlayerId, successful, roll, minimumRoll, reRolled, modifiers));
                let re_rolled = if rework {
                    self.re_roll_used
                } else {
                    already_rerolled && self.re_roll_state.re_roll_source.is_some()
                };
                game.report_list.add(ReportRightStuffRoll::new(
                    self.thrown_player_id.clone(),
                    successful,
                    self.roll,
                    minimum_roll,
                    re_rolled,
                    right_stuff_modifier_names.clone(),
                ));
            }

            // The RightStuffRoll event is bridged from the report (FINISH_BACKLOG R2.2b).

            if successful {
                // Java bb2025 only: spp.addLanding(playerResult) -- bb2020's StepRightStuff has no
                // landing statistic (the client's PlayerResult.landings stays 0).
                let is_home_player = game.team_home.player(&player_id).is_some();
                let rules = game.rules;
                let team_result = if is_home_player {
                    &mut game.game_result.home
                } else {
                    &mut game.game_result.away
                };
                let pr = team_result.player_results.entry(player_id.clone()).or_default();
                pr.landings += 1;
                pr.spp_gained += SppCalc::landing_spp(rules);

                // Java bb2020: if (passResult==ACCURATE && !kickedPlayer) spp.addCompletion(..);
                // bb2025 drops the !kickedPlayer term -- an accurate Kick Team-Mate is a completion.
                if self.pass_result == Some(ModelPassResult::Complete) {
                    if let Some(thrower_id) = game.thrower_id.clone() {
                        let is_home_thrower = game.team_home.player(&thrower_id).is_some();
                        let thrower_team_id = if is_home_thrower {
                            game.team_home.id.clone()
                        } else {
                            game.team_away.id.clone()
                        };
                        let has_prayer_bonus = game.prayer_state
                            .get_additional_completion_spp_teams()
                            .contains(&thrower_team_id);
                        let team_result = if is_home_thrower {
                            &mut game.game_result.home
                        } else {
                            &mut game.game_result.away
                        };
                        let tpr = team_result.player_results.entry(thrower_id.clone()).or_default();
                        tpr.completions += 1;
                        tpr.spp_gained += SppCalc::completion_spp();
                        if has_prayer_bonus {
                            tpr.completions_with_additional_spp += 1;
                        }
                    }
                }

                let has_ball = self.thrown_player_has_ball.unwrap_or(false);
                let player_coord_after = game.field_model.player_coordinate(&player_id);
                let mut out = StepOutcome::goto(&self.goto_on_success)
                    .publish(StepParameter::ThrownPlayerCoordinate(None));
                if has_ball {
                    if check_touchdown(game) {
                        out = out.publish(StepParameter::EndTurn(true));
                    }
                } else {
                    let ball_coord = game.field_model.ball_coordinate;
                    if player_coord_after.is_some() && player_coord_after == ball_coord {
                        game.field_model.ball_moving = true;
                        out = out.publish(StepParameter::CatchScatterThrowInMode(
                            CatchScatterThrowInMode::ScatterBall));
                    }
                }
                return out;
            }

            // Java: failure branch
            // if (getReRolledAction() != ReRolledActions.RIGHT_STUFF):
            //   setReRolledAction(RIGHT_STUFF)
            //   doRoll = UtilServerReRoll.askForReRollIfAvailable(...)
            if rework {
                // 1121 :322: doRoll = offerRescue(thrownPlayer, minimumRoll).
                if let Some(out) = self.offer_rescue(game, rng, &player_id, minimum_roll) {
                    return out;
                }
            } else if !already_rerolled {
                self.re_roll_state.set_re_rolled_action(ReRolledAction::new("RIGHT_STUFF"));

                // Java: usingSwoop path → setReRollSource(SWOOP); StepAction.REPEAT.
                //
                // BB2025 ONLY. `bb2020/ttm/StepRightStuff.java`'s failure branch is just
                // `setReRolledAction(RIGHT_STUFF); doRoll = askForReRollIfAvailable(...)` — it has
                // no `usingSwoop` field at all, and neither does the bb2016 twin. This shared step
                // serves BB2020 as well (`driver.rs` has no BB2020 RightStuff arm), so an ungated
                // Swoop shortcut SWALLOWED BB2020's re-roll dialog: Java offered a team re-roll on
                // the failed landing and drew for it, Rust silently re-rolled off SWOOP and drew
                // nothing, so the two decision streams desynced one draw inside every BB2020 throw
                // (goblin bb2020 seed 88: Java `RIGHT_STUFF dialog=RE_ROLL`, Rust no prompt;
                // `FFB_CANDSUM` draws 260 vs 258 with identical candidate sets either side).
                if self.using_swoop {
                    self.re_roll_state.set_re_roll_source(ReRollSource::new("Swoop"));
                    self.roll = 0;
                    return self.execute_step(game, rng);
                }

                // Skill re-roll (auto-use)
                let skill_source = find_skill_reroll_source(game, "RIGHT_STUFF");
                if let Some(source) = skill_source {
                    use_reroll(game, &source, &player_id, rng);
                    self.re_roll_state.re_roll_source = Some(source);
                    self.roll = 0;
                    return self.execute_step(game, rng);
                }

                // TRR offer
                // Java: askForReRollIfAvailable(gameState, thrownPlayer, RIGHT_STUFF, ...) -- the PLAYER
            // overload; the acting-player one consulted the THROWER's Thinking Man's Troll
            // (star tier: elf vs ogre bb2025 seed 2, Ripper Bolgrot).
            if let Some(prompt) = ask_for_reroll_if_available_for(game, Some(&player_id), "RIGHT_STUFF", minimum_roll, false) {
                    self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                    self.roll = 0;
                    return StepOutcome::cont().with_prompt(prompt);
                }
            }
            // Re-roll exhausted or declined — fall through to injury
        }

        // Java: !doRoll → handleInjury; publish INJURY_RESULT; dropPlayer params; NEXT_STEP
        // Java: injuryType = fumbledKtm ? new InjuryTypeFumbledKtm() : new InjuryTypeTTMLanding()
        // A fumbled KICK uses a DIFFERENT injury type per edition, and this shared step serves both:
        // bb2025/StepRightStuff:254 uses `InjuryTypeFumbledKtmApoKo`, bb2020/StepRightStuff uses
        // `InjuryTypeFumbledKtm`. They are not interchangeable — the ApoKo variant passes a NULL
        // attacker to the injury-modifier factory, so no attacker skill can modify the roll, while
        // the plain variant passes the attacker and keeps its `affectsEitherArmourOrInjuryOnBlock`
        // modifiers. Using the BB2020 type under BB2025 let the kicker's Mighty Blow add +1, turning
        // a total of 9 into 10 and sending the kicked player to the casualty table where Java
        // stopped at a knock-out (ogre bb2025 seed 2 i=245, state index a07 = player away_08).
        let injury_type = if fumbled_ktm {
            fumbled_kick_injury_type(game.rules)
        } else {
            "InjuryTypeTTMLanding"
        };
        let coord = game.field_model.player_coordinate(&player_id)
            .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));
        // Java: actingPlayer.getPlayer() is the attacker (thrower); thrownPlayer is defender-role
        let attacker_id: Option<String> = game.acting_player.player_id.clone();
        let injury_result = handle_injury_by_name(
            game, rng, injury_type,
            attacker_id.as_deref(), &player_id,
            coord, None, None, ApothecaryMode::ThrownPlayer,
        );
        // Java: RightStuffCommand command = new RightStuffCommand(thrownPlayer.getId(), fThrownPlayerHasBall);
        //       publishParameter(STEADY_FOOTING_CONTEXT, new SteadyFootingContext(injuryResult, [command]));
        // The command runs on StepSteadyFooting's fail path: it drops the thrown player (which bounces a
        // loose ball already moved onto the player's landing square above) and, if the player carried the
        // ball, turns the drive over. Rust previously built the context with NO command, so a fumbled TTM
        // of a ball-carrier neither bounced the ball nor turned over (halfling seed 7 i=9: Java rolled a
        // ball-bounce d8 + flipped to the other team; Rust did neither).
        let has_ball = self.thrown_player_has_ball.unwrap_or(false);

        // BB2020 resolves the failed landing HERE; BB2025 hands it to a following STEADY_FOOTING.
        // The BB2025 tail runs `RIGHT_STUFF -> STEADY_FOOTING`, and it is that step which applies
        // the injury result to the field model. BB2020's tail (Java bb2020/ThrowTeamMate.java:56,
        // mirrored in the generator) ends with a PICK_UP and has no STEADY_FOOTING at all, so under
        // BB2020 the context published below was read by nobody: the thrown player failed its
        // landing roll, took its armour roll, and still stood there unharmed (ogre bb2020 seed 6 —
        // java h09 Prone at 7,6, rust h09 Standing).
        //
        // Java bb2020 StepRightStuff: publish INJURY_RESULT, then `UtilServerInjury.dropPlayer`,
        // dropping the END_TURN param unless the thrown player carried the ball.

        // §U1.5 DWARFEN_GRIT, n124 (upstream 902d80e24, PR #273; 0909 StepRightStuff.java:255-258):
        // the landing goes through a DropPlayerContext (end turn and modified-injury-ends-turn = the
        // thrown player had the ball, no Safe Pair of Hands, THROWN_PLAYER) for the bb2025
        // ThrowTeamMate generator's HANDLE_DROP_PLAYER_CONTEXT step. 3.2.0 StepRightStuff.java:256-257
        // hands the injury result on with a RightStuffCommand.
        let ctx = if game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
        {
            let mut dpc = crate::drop_player_context::DropPlayerContext::with_injury(
                injury_result, player_id.clone(), ApothecaryMode::ThrownPlayer, false);
            dpc.end_turn = has_ball;
            dpc.modified_injury_ends_turn = has_ball;
            SteadyFootingContext::from_drop_player(dpc)
        } else {
            let commands: Vec<Arc<dyn DeferredCommand>> =
                vec![Arc::new(RightStuffCommand::new(player_id.clone(), has_ball))];
            SteadyFootingContext::from_injury_result_with_commands(injury_result, commands)
        };
        let mut out = StepOutcome::next()
            .publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
        out
            .publish(StepParameter::ThrownPlayerCoordinate(None))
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

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let mut step = StepRightStuff::new("success".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_thrown_player_has_ball() {
        let mut step = StepRightStuff::default();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerHasBall(true)));
        assert_eq!(step.thrown_player_has_ball, Some(true));
    }

    #[test]
    fn set_drop_thrown_player() {
        let mut step = StepRightStuff::default();
        assert!(step.set_parameter(&StepParameter::DropThrownPlayer(true)));
        assert!(step.drop_thrown_player);
    }

    /// Java StepRightStuff reads IS_KICKED_PLAYER / GOTO_LABEL_ON_SUCCESS in `init` only; a
    /// published value (bb2020 StepInitScatterPlayer publishes IS_KICKED_PLAYER=false) is ignored.
    #[test]
    fn kicked_flag_is_an_init_parameter_only() {
        let mut step = StepRightStuff::default();
        assert!(step.init_parameter(&StepParameter::IsKickedPlayer(true)));
        assert!(step.init_parameter(&StepParameter::GotoLabelOnSuccess("end".into())));
        assert!(!step.set_parameter(&StepParameter::IsKickedPlayer(false)));
        assert!(!step.set_parameter(&StepParameter::GotoLabelOnSuccess("other".into())));
        assert!(step.kicked_player);
        assert_eq!(step.goto_on_success, "end");
        // the other keys still arrive through init as through a publish
        assert!(step.init_parameter(&StepParameter::DropThrownPlayer(true)));
        assert!(step.drop_thrown_player);
    }

    #[test]
    fn set_using_swoop() {
        let mut step = StepRightStuff::default();
        assert!(step.set_parameter(&StepParameter::UsingSwoop(true)));
        assert!(step.using_swoop);
    }

    #[test]
    fn use_skill_command_sets_reroll_fields() {
        let mut game = make_game();
        let mut step = StepRightStuff::new("ok".into());
        use ffb_mechanics::skills::SkillId;
        step.handle_command(&Action::UseSkill { skill_id: SkillId::Swoop, use_skill: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.re_roll_state.re_rolled_action.as_ref().map(|a| a.name.as_str()), Some("RIGHT_STUFF"));
        assert_eq!(step.re_roll_state.re_roll_source.as_ref().map(|s| s.name.as_str()), Some("Swoop"));
    }

    #[test]
    fn falling_player_publishes_end_turn_and_returns_next_step() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_FALLING, PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        game.team_home.players.push(p);
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_FALLING));
        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(true);
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None))));
        // `StepRightStuff.java:173-177` returns before the state is restored: no THROWN_PLAYER_STATE.
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerState(_))));
    }

    /// 3.2.0 StepRightStuff.java:173: a falling / boxed thrown player publishes
    /// END_TURN(fThrownPlayerHasBall); 0909 (upstream 9dbc01c1f, switch
    /// TTM_OUT_OF_BOUNDS_ENDS_TURN) publishes END_TURN true.
    #[test]
    fn a_ballless_falling_player_ends_the_turn_only_from_the_switch_on() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_FALLING, PS_STANDING, PlayerState};
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::types::FieldCoordinate;
        for (rev, end_turn) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            let mut p = Player::default();
            p.id = "p1".into();
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_FALLING));
            let mut step = StepRightStuff::new("success".into());
            step.thrown_player_id = Some("p1".into());
            step.thrown_player_has_ball = Some(false);
            step.old_player_state = Some(PlayerState::new(PS_STANDING));
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(e) if *e == end_turn)), "{rev:?}");
        }
    }

    /// `StepRightStuff.java:179-180`: `setPlayerState(thrownPlayer, oldPlayerState);
    /// publishParameter(from(THROWN_PLAYER_STATE, oldPlayerState))`.
    #[test]
    fn a_landing_player_publishes_its_restored_state() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_MOVING, PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", PlayerState::new(PS_MOVING));
        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.published.first(),
            Some(StepParameter::ThrownPlayerState(s)) if *s == PlayerState::new(PS_STANDING)),
            "{:?}", out.published);
    }

    /// Java asks `askForReRollIfAvailable(gameState, thrownPlayer, RIGHT_STUFF, …)`: the THROWN
    /// player's skills count, not the thrower's. A thrower holding an unused Thinking Man's Troll
    /// with the team re-rolls spent raises no offer for a skill-less thrown player's failed landing.
    #[test]
    fn failed_landing_ignores_the_throwers_single_die_reroll() {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::{PS_STANDING, PlayerState, SkillId};
        use ffb_model::types::FieldCoordinate;
        for seed in 0..40u64 {
            let mut game = make_game();
            let mut thrower = Player::default();
            thrower.id = "t1".into();
            thrower.starting_skills.push(SkillWithValue::new(SkillId::ThinkingMansTroll));
            game.team_home.players.push(thrower);
            let mut p = Player::default();
            p.id = "p1".into();
            p.agility = 6;
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("t1", FieldCoordinate::new(4, 4));
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
            game.home_playing = true;
            game.acting_player.player_id = Some("t1".into());
            game.turn_data_mut().rerolls = 0;
            let mut step = StepRightStuff::new("success".into());
            step.thrown_player_id = Some("p1".into());
            step.thrown_player_has_ball = Some(false);
            step.old_player_state = Some(PlayerState::new(PS_STANDING));
            let out = step.start(&mut game, &mut GameRng::new(seed));
            assert!(out.prompt.is_none(), "seed {seed}: no re-roll offer expected");
        }
    }

    #[test]
    fn missing_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("nonexistent".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn use_reroll_decline_clears_source() {
        let mut game = make_game();
        let mut step = StepRightStuff::new("ok".into());
        step.re_roll_state.set_re_roll_source(ReRollSource::new("TRR"));
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert!(step.re_roll_state.re_roll_source.is_none());
    }

    // ── report wiring ─────────────────────────────────────────────────────────

    #[test]
    fn right_stuff_roll_report_added_on_normal_roll() {
        use ffb_model::report::report_id::ReportId;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        p.agility = 3;
        game.team_home.players.push(p);
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.home_playing = true;

        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(false);
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::RIGHT_STUFF_ROLL)
            || game.report_list.has_report(ReportId::SKILL_USE),
            "either RIGHT_STUFF_ROLL or SKILL_USE report must be added");
    }

    #[test]
    fn right_stuff_roll_report_present_when_roll_happens() {
        use ffb_model::report::report_id::ReportId;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        // Seed that produces roll=6 (success)
        let mut seed = 0u64;
        loop {
            if GameRng::new(seed).d6() == 6 { break; }
            seed += 1;
        }
        let mut game = make_game();
        game.home_playing = true;
        let mut p = Player::default();
        p.id = "p1".into();
        p.agility = 3;
        game.team_home.players.push(p);
        let coord = FieldCoordinate::new(10, 7);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(false);
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.report_list.has_report(ReportId::RIGHT_STUFF_ROLL),
            "RIGHT_STUFF_ROLL report must be added on a normal d6 roll (no FumbledPlayerLandsSafely)");
    }

    // Java: autoFailLanding = oldPlayerState != null && (oldPlayerState.isProneOrStunned() || oldPlayerState.isDistracted())
    // doRoll = !fDropThrownPlayer && !fumbledKtm && !autoFailLanding
    // A player who was already Stunned before being thrown must auto-fail the Right Stuff
    // roll (no dice roll, straight to injury handling) rather than getting a landing check.
    #[test]
    fn stunned_old_state_auto_fails_landing_without_rolling() {
        use ffb_model::report::report_id::ReportId;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_STANDING, PS_STUNNED, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        p.agility = 3;
        game.team_home.players.push(p);
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(false);
        // oldPlayerState was Stunned before the throw -> auto-fail, no roll.
        step.old_player_state = Some(PlayerState::new(PS_STUNNED));
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep,
            "auto-failed landing must go straight to NEXT_STEP (injury handling), not GOTO success label");
        assert!(!game.report_list.has_report(ReportId::RIGHT_STUFF_ROLL),
            "no dice roll / RIGHT_STUFF_ROLL report should be added when auto-failing due to prior Stunned state");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "auto-fail path must still publish SteadyFootingContext for injury resolution");
    }

    /// §U1.5 DWARFEN_GRIT, n124 (upstream 902d80e24): 0909 StepRightStuff.java:255-258 publishes the
    /// failed landing as `new SteadyFootingContext(new DropPlayerContext(injuryResult, hasBall,
    /// false, null, thrownPlayerId, THROWN_PLAYER, false, false, null, hasBall, false, null))`;
    /// 3.2.0 :256-257 publishes the bare injury result with a RightStuffCommand.
    #[test]
    fn a_failed_landing_is_a_drop_player_context_from_the_switch_on() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_STANDING, PS_STUNNED, PlayerState};
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::types::FieldCoordinate;
        for (rev, dpc_route) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            let mut p = Player::default();
            p.id = "p1".into();
            p.agility = 3;
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
            let mut step = StepRightStuff::new("success".into());
            step.thrown_player_id = Some("p1".into());
            step.thrown_player_has_ball = Some(true);
            step.old_player_state = Some(PlayerState::new(PS_STUNNED)); // auto-fail
            let out = step.start(&mut game, &mut GameRng::new(0));
            let ctx = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(c) => Some(c.clone()),
                _ => None,
            }).expect("SteadyFootingContext");
            match ctx.drop_player_context() {
                Some(dpc) => {
                    assert!(dpc_route);
                    assert!(ctx.deferred_commands.is_empty());
                    assert!(dpc.end_turn && dpc.modified_injury_ends_turn, "the thrown player had the ball");
                    assert!(!dpc.eligible_for_safe_pair_of_hands && !dpc.already_dropped);
                    assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::ThrownPlayer));
                    assert_eq!(dpc.player_id.as_deref(), Some("p1"));
                }
                None => {
                    assert!(!dpc_route);
                    assert!(ctx.injury_result().is_some());
                    assert_eq!(ctx.deferred_commands.len(), 1, "the RightStuffCommand");
                }
            }
        }
    }

    #[test]
    fn auto_fail_landing_is_bb2025_only() {
        use ffb_model::report::report_id::ReportId;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PS_STANDING, PS_STUNNED, PlayerState};
        use ffb_model::types::FieldCoordinate;
        for (rules, expect_roll) in [(Rules::Bb2025, false)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            let mut p = Player::default();
            p.id = "p1".into();
            p.agility = 3;
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

            let mut step = StepRightStuff::new("success".into());
            step.thrown_player_id = Some("p1".into());
            step.thrown_player_has_ball = Some(false);
            step.old_player_state = Some(PlayerState::new(PS_STUNNED));
            step.start(&mut game, &mut GameRng::new(0));

            assert_eq!(game.report_list.has_report(ReportId::RIGHT_STUFF_ROLL), expect_roll,
                "{rules:?}: a player thrown while stunned must {} roll for the landing",
                if expect_roll { "still" } else { "NOT" });
        }
    }

    #[test]
    fn minimum_roll_uses_agility_with_modifiers_not_raw_agility() {
        // Java: AgilityMechanic.minimumRollRightStuff(Player, modifiers) uses
        // player.getAgilityWithModifiers(), not the raw AG stat. A temporary AG
        // penalty (e.g. from a spell/skill effect) must lower the effective
        // agility used for the Right Stuff minimum-roll calculation.
        use ffb_model::model::player::{Player, STAT_AG};
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        p.agility = 6;
        // Raw agility 6 → minimum roll 6 (fails on a roll of 5).
        // Effective agility (with -2 penalty) is 4 → minimum roll 4 (succeeds on a roll of 5).
        p.add_temporary_stat_mod("test", STAT_AG, -2);
        game.team_home.players.push(p);
        let coord = FieldCoordinate::new(10, 7);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(false);
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        step.roll = 5;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel,
            "roll of 5 must succeed against the agility-with-modifiers threshold of 4, \
             not fail against the raw-agility threshold of 6");
    }

    /// Java bb2025 StepRightStuff.toJsonValue (:265-276) / initFrom (:279-291).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::PS_PRONE;
        let mut step = StepRightStuff::new("END_SELECTING".into());
        step.thrown_player_has_ball = Some(true);
        step.thrown_player_id = Some("t1".into());
        step.drop_thrown_player = true;
        step.pass_result = Some(ModelPassResult::Complete);
        step.kicked_player = true;
        step.old_player_state = Some(PlayerState::new(PS_PRONE));
        step.using_swoop = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["reRolledAction"].is_null());
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["dropThrownPlayer"], true);
        assert_eq!(obj["passResult"], "ACCURATE");
        assert_eq!(obj["gotoLabelOnSuccess"], "endSelecting");
        assert_eq!(obj["isKickedPlayer"], true);
        assert_eq!(obj["oldDefenderState"], PlayerState::new(PS_PRONE).0);
        assert_eq!(obj["usingSwoop"], true);
        let mut back = StepRightStuff::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.thrown_player_has_ball, Some(true));
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert!(back.drop_thrown_player && back.kicked_player && back.using_swoop);
        assert_eq!(back.pass_result, Some(ModelPassResult::Complete));
        assert_eq!(back.goto_on_success, "END_SELECTING");
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_PRONE)));
        // THROWN_PLAYER_HAS_BALL is a Boolean: absent while null
        let mut obj = serde_json::Map::new();
        StepRightStuff::new("END_SELECTING".into()).json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("thrownPlayerHasBall"));
    }
}


/// §U1.5 OPTIONAL_DODGE_MODIFIERS (n248 9e238e2e1; 1121 bb2025 StepRightStuff executeStep
/// :259-325, offerRescue :343-363, handleModifierChoice :217-239).
#[cfg(test)]
mod optional_right_stuff_modifiers {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::PS_STANDING;
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::FieldCoordinate;

    fn landing(rev: ServerRevision, seed: u64) -> (Game, StepRightStuff, StepOutcome) {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = rev;
        game.home_playing = true;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), agility: 3,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::ConsummateProfessional, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        let mut step = StepRightStuff::new("success".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(false);
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(seed));
        (game, step, out)
    }

    fn rolls(game: &Game) -> usize {
        game.report_list.get_reports().iter().filter(|r| r.get_id() == ReportId::RIGHT_STUFF_ROLL).count()
    }

    /// A landing failed by one (a 2 against 3+) is rescued by Consummate Professional's optional
    /// -1 at 1121: the dialog lists it, the choice evaluates the kept die again (no new die, no
    /// new report) and the player lands; at the base the step goes to the injury.
    #[test]
    fn consummate_professional_rescues_the_kept_landing_die() {
        let seed = (0..300u64).find(|s| landing(ServerRevision::at("1121").unwrap(), *s).1.roll == 2)
            .expect("a seed with a 2");
        let (_, _, base_out) = landing(ServerRevision::base(), seed);
        assert_ne!(base_out.action, StepAction::GotoLabel, "base: the failed landing is not rescued");
        let (mut game, mut step, out) = landing(ServerRevision::at("1121").unwrap(), seed);
        assert!(out.prompt.is_some());
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollModifierChoice(p)) =>
                assert_eq!(p.modifier_options[0].get_skills(), &[SkillId::ConsummateProfessional]),
            other => panic!("expected the modifier choice dialog, got {other:?}"),
        }
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::ReRollModifierChoice {
            player_id: Some("p1".into()), skills: vec![SkillId::ConsummateProfessional], re_rolled_action: None,
        }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(rng.call_count, 0);
        assert_eq!(rolls(&game), 1);
    }

    /// 1121 toJsonValue / initFrom (:378-383, :399-411); 3.2.0 writes none of the keys.
    #[test]
    fn the_rescue_state_round_trips_in_json() {
        let mut step = StepRightStuff::new("success".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("rightStuffRoll"));
        step.rework = true;
        step.roll = 3;
        step.re_roll_used = true;
        step.awaiting_rescue = true;
        step.selected_modifier_skills = vec![SkillId::Catch];
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepRightStuff::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.rework && back.re_roll_used && back.awaiting_rescue);
        assert_eq!(back.roll, 3);
        assert_eq!(back.selected_modifier_skills, vec![SkillId::Catch]);
    }
}
