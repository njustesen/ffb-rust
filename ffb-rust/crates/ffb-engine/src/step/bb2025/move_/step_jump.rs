use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::enums::ReRollSource;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::SteadyFootingContext;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::abstract_step_with_re_roll::find_skill_reroll_source;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_ignoring, use_reroll};
use ffb_mechanics::modifiers::jump_modifier_factory::JumpModifierFactory;
use ffb_mechanics::modifiers::jump_context::JumpContext;
use crate::util::util_server_player_move::UtilServerPlayerMove;
use crate::util::jump_modifier_selection_service::{self as jms, JumpMod};
use ffb_model::enums::SkillId;
use ffb_model::model::property::named_properties::NamedProperties;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.move.StepJump.
///
/// Resolves a jump (Leap / VLL): agility roll with tackle-zone modifiers.
/// On success: clears jumping flag, publishes JUMPED(true), NEXT_STEP.
/// On failure: clears jumping flag, publishes COORDINATE_FROM + STEADY_FOOTING_CONTEXT,
///             GoTos failure label.
///
/// If `!actingPlayer.isJumping()` or `!mechanic.canStillJump(game, actingPlayer)` → NEXT_STEP.
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory), MOVE_START (optional).
///
/// Re-roll: TRR offered via ReRollOffer prompt on first failure.
///
/// canStillJump (JumpMechanic) is wired; minimum roll uses player agility (BB2025: ag + modifiers).
/// DiceInterpreter.is_skill_roll_successful used for success check.
///
/// Skill re-roll for JUMP (Leap canRerollJump source) → wired via find_skill_reroll_source.
/// JumpModifierFactory wired: TACKLEZONE (max of from/to zones) and PREHENSILE_TAIL modifiers applied.
/// client-only: DivingTackle dialog (checkDivingTackle, usingDivingTackle) — client-side.
/// client-only: canChooseToIgnoreJumpModifierAfterRoll skill dialog — client-side.
/// Bounding Leap (canIgnoreJumpModifiers / useIgnoreModifierSkill) ported 2026-11-20 (BACKLOG §M 2b(f)).
/// handleFailure: COORDINATE_FROM(null if roll==1), updatePlayerAndBallPosition, updateMoveSquares — all implemented.
/// checkDivingTackle / usingDivingTackle: a successful leap away from an opposing Diving Tackler
/// (canAttemptToTackleJumpingPlayer) offers the leaper a re-roll, then asks the opposing coach.
/// canChooseToIgnoreJumpModifierAfterRoll (Swift As The Breeze) is offered like Java.
/// fSecondGoForIt: handled in StepGoForIt (second_go_for_it field there triggers repeat for jumping players).
pub struct StepJump {
    /// Java: goToLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: moveStart
    pub move_start: Option<FieldCoordinate>,
    /// Java: roll
    pub roll: i32,
    /// Java: usingDivingTackle (Boolean tristate)
    pub using_diving_tackle: Option<bool>,
    /// Java: alreadyReported
    pub already_reported: bool,
    /// Java: useIgnoreModifierAfterRollSkill (Boolean tristate)
    pub use_ignore_modifier_after_roll_skill: Option<bool>,
    /// Java: useIgnoreModifierSkill
    pub use_ignore_modifier_skill: bool,
    /// Java: dtRerollAsked
    pub dt_reroll_asked: bool,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// The DIVING_TACKLE player choice is open.
    waiting_for_diving_tackle: bool,
    /// leap() ran once (Java `status != null`): later passes re-read the roll.
    leapt: bool,
    /// Java `publishParameter(USING_DIVING_TACKLE, true)` -- carried by the next outcome.
    publish_using_diving_tackle: bool,
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS, the 1121 bb2025 jump (n250, n255-n260, n262-n264, n266;
    /// 1121 StepJump.java:93-107): the 1121 flow ran; its JSON keys are written only then.
    pub rework: bool,
    /// 1121 `selectedModifierSkills`.
    pub selected_modifier_skills: Vec<SkillId>,
    /// 1121 `declinedFreeSkills` (n257).
    pub declined_free_skills: Vec<SkillId>,
    /// 1121 `pendingFreeSkill` (n255).
    pub pending_free_skill: Option<SkillId>,
    /// 1121 `modifierChoiceOffered`.
    pub modifier_choice_offered: bool,
    /// 1121 `freeModifiersOptional` (lazily set, n250).
    pub free_modifiers_optional: Option<bool>,
    /// 1121 `modifierChoiceApplied`.
    pub modifier_choice_applied: bool,
    /// 1121 `useIgnoreModifierAfterRollSkill` (a plain boolean there).
    pub use_ignore_after_roll_1121: bool,
    /// 1121 `status` (ActionStatus).
    status_1121: Option<Status1121>,
    /// Rust bridge: the prompt of the dialog the 1121 flow opened last, raised again on a refused
    /// command; and the re-roll skill it offered without a team re-roll.
    last_prompt_1121: Option<ffb_model::prompts::AgentPrompt>,
    offered_re_roll_skill: Option<SkillId>,
}

/// 1121 `ActionStatus` as bb2025 `StepJump` keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status1121 {
    Success,
    Failure,
    WaitingForReRoll,
    WaitingForSkillUse,
}

impl Status1121 {
    fn name(self) -> &'static str {
        match self {
            Status1121::Success => "SUCCESS",
            Status1121::Failure => "FAILURE",
            Status1121::WaitingForReRoll => "WAITING_FOR_RE_ROLL",
            Status1121::WaitingForSkillUse => "WAITING_FOR_SKILL_USE",
        }
    }

    fn for_name(name: &str) -> Option<Self> {
        [Status1121::Success, Status1121::Failure, Status1121::WaitingForReRoll, Status1121::WaitingForSkillUse]
            .into_iter().find(|s| s.name() == name)
    }
}

impl StepJump {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            move_start: None,
            roll: 0,
            using_diving_tackle: None,
            already_reported: false,
            use_ignore_modifier_after_roll_skill: None,
            use_ignore_modifier_skill: false,
            dt_reroll_asked: false,
            re_roll_state: ReRollState::new(),
            waiting_for_diving_tackle: false,
            leapt: false,
            publish_using_diving_tackle: false,
            rework: false,
            selected_modifier_skills: Vec::new(),
            declined_free_skills: Vec::new(),
            pending_free_skill: None,
            modifier_choice_offered: false,
            free_modifiers_optional: None,
            modifier_choice_applied: false,
            use_ignore_after_roll_1121: false,
            status_1121: None,
            last_prompt_1121: None,
            offered_re_roll_skill: None,
        }
    }
}

impl Step for StepJump {
    fn id(&self) -> StepId { StepId::Jump }

    /// Java `toJsonValue` (:390-404) after AbstractStepWithReRoll's keys. USING_DIVING_TACKLE and
    /// both USING_MODIFIER_IGNORING_SKILL keys (Java writes `useIgnoreModifierAfterRollSkill`
    /// under both) are Booleans, absent while null. STATUS (`ActionStatus`, set by the first
    /// leap) has no Rust field: `leapt` records only that it ran, so the key is left out.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        if self.rework {
            return self.json_fields_1121(_rules, obj);
        }
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("moveStart".into(), step_json::coordinate(self.move_start));
        obj.insert("roll".into(), self.roll.into());
        if let Some(v) = self.using_diving_tackle {
            obj.insert("usingDivingTackle".into(), v.into());
        }
        obj.insert("alreadyReported".into(), self.already_reported.into());
        if let Some(v) = self.use_ignore_modifier_after_roll_skill {
            obj.insert("usingModifierIgnoringSkillBeforeRoll".into(), v.into());
            obj.insert("usingModifierIgnoringSkill".into(), v.into());
        }
        obj.insert("dtRerollAsked".into(), self.dt_reroll_asked.into());
    }

    /// Java `bb2025.move.StepJump.initFrom`: AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE, MOVE_START, ROLL, USING_DIVING_TACKLE, ALREADY_REPORTED,
    /// USING_MODIFIER_IGNORING_SKILL(_BEFORE_ROLL) (one Rust field), DT_REROLL_ASKED.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        if obj.contains_key("modifierChoiceOffered") {
            return self.init_json_fields_1121(_rules, obj);
        }
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.move_start = j.coordinate("moveStart");
        self.roll = j.i32("roll");
        self.using_diving_tackle = j.opt_bool("usingDivingTackle");
        self.already_reported = j.bool("alreadyReported");
        self.use_ignore_modifier_after_roll_skill = j.opt_bool("usingModifierIgnoringSkill")
            .or(j.opt_bool("usingModifierIgnoringSkillBeforeRoll"));
        self.dt_reroll_asked = j.bool("dtRerollAsked");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if jms::rework_on(game) {
            return self.execute_step_1121(game, rng);
        }
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if jms::rework_on(game) {
            return self.handle_command_1121(action, game, rng);
        }
        match action {
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
            }
            // Java CLIENT_PLAYER_CHOICE (DIVING_TACKLE): `usingDivingTackle = isProvided(playerId);
            // game.setDefenderId(playerId)`.
            Action::PlayerChoice { player_id, mode, .. } if mode == "DIVING_TACKLE" => {
                let chosen = player_id.clone().filter(|p| !p.is_empty());
                self.using_diving_tackle = Some(chosen.is_some());
                game.defender_id = chosen;
                self.waiting_for_diving_tackle = false;
            }
            Action::SelectPlayer { player_id } if self.waiting_for_diving_tackle => {
                let chosen = Some(player_id.clone()).filter(|p| !p.is_empty());
                self.using_diving_tackle = Some(chosen.is_some());
                game.defender_id = chosen;
                self.waiting_for_diving_tackle = false;
            }
            // Java CLIENT_USE_SKILL with canChooseToIgnoreJumpModifierAfterRoll.
            Action::UseSkill { skill_id, use_skill }
                if skill_id.properties().contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL) =>
            {
                self.use_ignore_modifier_after_roll_skill = Some(*use_skill);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::MoveStart(v) => { self.move_start = Some(*v); true }
            StepParameter::UsingDivingTackle(v) => { self.using_diving_tackle = Some(*v); true }
            _ => false,
        }
    }
}

/// Java `ActionStatus` as `StepJump.leap()` returns it (WAITING_FOR_RE_ROLL carries the prompt).
enum LeapStatus {
    Success,
    Failure,
    WaitingForReRoll(ffb_model::prompts::AgentPrompt),
}

impl StepJump {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: doLeap = actingPlayer.isJumping() && mechanic.canStillJump(game, actingPlayer), the
        // game's own JumpMechanic (bb2020 games run this shared step).
        let mechanic = crate::mechanic::jump_mechanic_for(game.rules);
        let do_leap = game.acting_player.jumping
            && mechanic.can_still_jump(game, &game.acting_player.clone());

        if !do_leap {
            return StepOutcome::next();
        }

        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "JUMP").unwrap_or(false);

        // Java: if (JUMP == reRolledAction && !useIgnoreModifierAfterRollSkill && usingDivingTackle==null)
        //         if (!dtRerollAsked && (source==null || !useReRoll(...))) { handleFailure; doLeap=false }
        // After the Diving Tackle re-roll offer (dtRerollAsked) Java spends nothing here: an accepted
        // offer re-rolls in leap() (`reRolled`), a declined one keeps the roll.
        if already_rerolled && self.use_ignore_modifier_after_roll_skill != Some(true)
            && self.using_diving_tackle.is_none() && self.dt_reroll_asked
        {
            if self.re_roll_state.re_roll_source.is_some() {
                self.roll = 0;
            }
        } else if already_rerolled && self.use_ignore_modifier_after_roll_skill != Some(true)
            && self.using_diving_tackle.is_none()
        {
            let pid = game.acting_player.player_id.as_deref().unwrap_or("").to_owned();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, &pid, rng))
                .unwrap_or(false);
            if !consumed {
                // The first leap() published JUMPED before the re-roll was offered (Java); a
                // declined offer fails with it already out.
                return self.handle_failure(game).publish(StepParameter::Jumped(true));
            }
            // Java NEVER clears `roll` when it OFFERS a re-roll: `doRoll` is `reRolled || ...`,
            // so a fresh die is drawn only once a re-roll has actually been CONSUMED. Zeroing it
            // at the offer made a DECLINED offer reach the failure path with `roll == 0`, and the
            // `roll > 1` test there is what decides whether a failed leaper lands on the target
            // square or is put back where he started
            // (`updatePlayerAndBallPosition(player, moveStart)`). Declining a jump re-roll
            // therefore teleported the faller back onto his own square - slann bb2025 seed 22,
            // where Java stunned him at (12,4) and Rust at (13,2).
            self.roll = 0;
        }

        // Java (bb2020 :173, bb2025 :178): Bounding Leap. A jump declared with the skill
        // (StepInitMoving / StepInitSelecting `canIgnoreJumpModifiers` arm) sets
        // `jumpsWithoutModifiers`; the step then reports the use, switches Diving Tackle off and
        // rolls without modifiers.
        self.use_ignore_modifier_skill = game.acting_player.jumps_without_modifiers;
        if self.use_ignore_modifier_skill {
            let pid = game.acting_player.player_id.clone();
            let skill = pid.as_deref().and_then(|id| game.player(id)).and_then(|p| {
                ffb_model::util::util_cards::UtilCards::get_unused_skill_with_property(
                    p, ffb_model::model::property::named_properties::NamedProperties::CAN_IGNORE_JUMP_MODIFIERS)
            });
            match skill {
                None => self.use_ignore_modifier_skill = false,
                Some(skill_id) => {
                    self.using_diving_tackle = Some(false);
                    game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                        pid,
                        skill_id,
                        true,
                        ffb_model::model::skill_use::SkillUse::PASS_JUMP_WITHOUT_MODIFIERS,
                    ));
                }
            }
        }

        let mut events = Vec::new();
        let out = match self.leap(game, rng, &mut events) {
            LeapStatus::Success => {
                game.acting_player.set_jumping(false);
                StepOutcome::next()
                    .publish(StepParameter::Jumped(true))
                    .with_events(events)
            }
            LeapStatus::WaitingForReRoll(prompt) => {
                StepOutcome::cont().with_prompt(prompt).with_events(events)
            }
            LeapStatus::Failure => {
                // Java `leap()` publishes JUMPED before it rolls (`if (!reRolled)`), so a FAILED
                // leap has jumped too and bb2025 StepShadowing stands down (slann + Grak v
                // lizardman bb2025 seed 17: Rust rolled Shadowing after a failed Leap).
                let mut out = self.handle_failure(game).publish(StepParameter::Jumped(true));
                let mut all = events;
                all.append(&mut out.events);
                out.events = all;
                out
            }
        };
        if std::mem::take(&mut self.publish_using_diving_tackle) {
            out.publish(StepParameter::UsingDivingTackle(true))
        } else {
            out
        }
    }

    /// Java `StepJump.leap()` (bb2020 + bb2025 share the shape used here).
    fn leap(
        &mut self,
        game: &mut Game,
        rng: &mut GameRng,
        events: &mut Vec<ffb_model::events::GameEvent>,
    ) -> LeapStatus {
        // Java: reRolled = (reRolledAction == JUMP) && (reRollSource != null)
        let re_rolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "JUMP").unwrap_or(false)
            && self.re_roll_state.re_roll_source.is_some();

        // Java `doRoll`: a fresh die on the first leap and after an accepted re-roll; the Diving
        // Tackle / modifier-ignoring answers re-read the same roll.
        let do_roll = self.roll == 0 || !self.leapt;
        self.leapt = true;
        if self.roll == 0 {
            self.roll = rng.d6();
        }

        let player_id = game.acting_player.player_id.clone();
        let agility = player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.agility_with_modifiers())
            .unwrap_or(3);

        // Java leap(): an accepted Diving Tackle (usingDivingTackle) reports STOP_OPPONENT once,
        // publishes USING_DIVING_TACKLE and adds the skill's +2 jump modifier.
        let mut diving_tackle = false;
        if self.using_diving_tackle == Some(true) {
            let dt_skill = game.defender_id.as_deref().and_then(|d| game.player(d)).and_then(|p|
                p.skill_id_with_property_in(game.rules,
                    ffb_model::model::property::named_properties::NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER));
            if let Some(skill) = dt_skill {
                diving_tackle = true;
                if !self.already_reported {
                    self.already_reported = true;
                    self.publish_using_diving_tackle = true;
                    game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                        game.defender_id.clone(), skill, true, ffb_model::model::skill_use::SkillUse::STOP_OPPONENT));
                }
            }
        }

        // Java: JumpModifierFactory.findModifiers(JumpContext(game, player, moveStart, to)),
        // skipped entirely when the Bounding Leap is in use (`if (!useIgnoreModifierSkill)`).
        // from = move_start (origin of leap); to = current player coordinate.
        let (modifier_total, modifier_names) = if self.use_ignore_modifier_skill {
            (0, vec![])
        } else {
            self.jump_modifiers(game, diving_tackle)
        };
        let minimum_roll = (agility + modifier_total).max(2);

        // Java: `successfulWithoutModifiers = isSkillRollSuccessful(roll, minimumRollJump(player,
        // emptySet()))`; only then an UNUSED canChooseToIgnoreJumpModifierAfterRoll skill counts.
        let successful_without_modifiers = DiceInterpreter::is_skill_roll_successful(self.roll, agility.max(2));
        let after_roll_skill: Option<ffb_model::enums::SkillId> = if successful_without_modifiers {
            player_id.as_deref().and_then(|pid| game.player(pid)).and_then(|p| p.all_skill_ids().find(|id| {
                id.properties().contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL)
                    && !p.used_skills.contains(id) && !game.acting_player.used_skills.contains(id)
            }))
        } else {
            None
        };
        if let (Some(skill), Some(true)) = (after_roll_skill, self.use_ignore_modifier_after_roll_skill) {
            if let Some(pid) = player_id.as_deref() {
                crate::step::util_server_steps::mark_skill_used(game, pid, skill);
                game.acting_player.used_skills.insert(skill);
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    Some(pid.to_string()), skill, true, ffb_model::model::skill_use::SkillUse::PASS_JUMP_WITHOUT_MODIFIERS));
            }
            return LeapStatus::Success;
        }
        let successful = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

        // Java bb2025: if (doRoll) getResult().addReport(new ReportJumpRoll(...)); bb2020 :274 adds
        // it on every leap(), so the re-leap after the Diving Tackle answer reports again.
        if do_roll {
            use ffb_model::report::report_jump_roll::ReportJumpRoll;
            game.report_list.add(ReportJumpRoll::new(
                player_id.clone(),
                successful,
                self.roll,
                minimum_roll,
                re_rolled,
                modifier_names,
            ));
        }

        // `GameEvent::JumpRoll` existed in `ffb-model` with a coverage-report consumer and a wire
        // encoder but NO PRODUCER anywhere in the engine, so `jumpRoll` would have read 0 in every
        // harvest even once the agent learned to declare a jump (BACKLOG E12). Emitted here on the
        // same rule as `StepMoveDodge`'s `DodgeRoll`: one event per RESOLVED roll, the re-rolled
        // resolution producing its own.
        events.push(ffb_model::events::GameEvent::JumpRoll {
            player_id: player_id.clone().unwrap_or_default(),
            target: minimum_roll,
            roll: self.roll,
            success: successful,
        });

        let mut status = if successful { LeapStatus::Success } else { LeapStatus::Failure };
        if successful && self.using_diving_tackle.is_none() {
            status = self.check_diving_tackle(game);
        }
        if !successful {
            // Java: skill = getUnusedSkillWithProperty(actingPlayer, canIgnoreJumpModifiers);
            //       ignoreSkills = {skill}
            let bounding_leap = player_id.as_deref().and_then(|id| game.player(id)).and_then(|p| {
                ffb_model::util::util_cards::UtilCards::get_unused_skill_with_property(
                    p, ffb_model::model::property::named_properties::NamedProperties::CAN_IGNORE_JUMP_MODIFIERS)
            });
            let already_rerolled = self.re_roll_state.re_rolled_action
                .as_ref().map(|a| a.name == "JUMP").unwrap_or(false);
            if !already_rerolled {
                use ffb_model::model::re_rolled_action::ReRolledAction;
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("JUMP"));

                // Java: skillReRollSource = UtilCards.getUnusedRerollSource(actingPlayer, JUMP);
                //   if (skillReRollSource != null && (skill == null
                //       || skill.getRerollSource(JUMP) != skillReRollSource || useIgnoreModifierSkill))
                //     status = leap();          // the skill's own re-roll: no useReRoll, no dialog
                //   else askForReRollIfAvailable(..., ignoreSkills)
                // Bounding Leap is the only skill registering a JUMP re-roll source, so an unused
                // Bounding Leap NOT declared for this jump is never spent as a re-roll: the coach is
                // offered the team re-roll instead, with the skill left out of the dialog.
                let skill_source = find_skill_reroll_source(game, "JUMP");
                let source_is_bounding_leap = match (&skill_source, bounding_leap) {
                    (Some(src), Some(bl)) => {
                        bl.reroll_sources_for(game.rules).iter().any(|(a, _)| *a == "JUMP")
                            && src.name == format!("{:?}", bl)
                    }
                    _ => false,
                };
                if skill_source.is_some()
                    && (bounding_leap.is_none() || !source_is_bounding_leap || self.use_ignore_modifier_skill)
                {
                    self.roll = 0;
                    status = self.leap(game, rng, events);
                } else {
                    let ignore: Vec<ffb_model::enums::SkillId> = bounding_leap.into_iter().collect();
                    if let Some(prompt) = ask_for_reroll_if_available_ignoring(game, "JUMP", minimum_roll, false, &ignore) {
                        // Java askForReRollIfAvailable(..., modificationSkill = the after-roll skill).
                        if let Some(skill) = after_roll_skill {
                            let acting = game.acting_player.player_id.clone();
                            crate::step::util_server_re_roll::show_re_roll_properties_dialog(
                                game, acting.as_deref(), "JUMP", minimum_roll, false, None, Some(skill), Vec::new());
                        }
                        self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                        status = LeapStatus::WaitingForReRoll(prompt);
                    } else if let Some(skill) = after_roll_skill {
                        // Java RollMechanic :280-282: `dialogShown` also holds for a modificationSkill
                        // alone, with no re-roll to offer (FUMBBL 1964934). The coach answers with
                        // the skill (CLIENT_USE_SKILL) or declines.
                        let acting = game.acting_player.player_id.clone();
                        crate::step::util_server_re_roll::show_re_roll_properties_dialog(
                            game, acting.as_deref(), "JUMP", minimum_roll, false, None, Some(skill), Vec::new());
                        let team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
                        status = LeapStatus::WaitingForReRoll(ffb_model::prompts::AgentPrompt::ReRollOffer {
                            source: ReRollSource::new("TRR"),
                            action: "JUMP".into(),
                            team_id,
                            re_roll_skill: None,
                            team_re_roll_option: false,
                        });
                    }
                }
            } else if let (None, Some(skill)) = (self.use_ignore_modifier_after_roll_skill, after_roll_skill) {
                // Java: showDialog(new DialogSkillUseParameter(pid, skill, 0)); WAITING_FOR_SKILL_USE.
                let pid = player_id.clone().unwrap_or_default();
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                        ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                            player_id: Some(pid.clone()), skill: Some(skill), minimum_roll: 0, ..Default::default()
                        }), false);
                return LeapStatus::WaitingForReRoll(ffb_model::prompts::AgentPrompt::SkillUse {
                    player_id: pid, skill_id: skill as u16, skill_name: format!("{skill:?}"),
                });
            }
        }
        // Java: if (useIgnoreModifierSkill) actingPlayer.markSkillUsed(canIgnoreJumpModifiers)
        if self.use_ignore_modifier_skill {
            if let Some(pid) = player_id.as_deref() {
                let skill = game.player(pid).and_then(|p| {
                    p.all_skill_ids().find(|id| id.properties_for(game.rules)
                        .contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_IGNORE_JUMP_MODIFIERS))
                });
                if let Some(skill_id) = skill {
                    crate::step::util_server_steps::mark_skill_used(game, pid, skill_id);
                }
            }
        }
        status
    }

    /// The leap's jump modifiers (JumpModifierFactory over JumpContext(game, player, moveStart, to))
    /// as total and names; `diving_tackle` adds the Diving Tackle modifier (+2) -- Java's
    /// `context.addModifierValue(2)` counts it towards the sum-dependent skill modifiers too.
    fn jump_modifiers(&self, game: &Game, diving_tackle: bool) -> (i32, Vec<String>) {
        let player_id = game.acting_player.player_id.clone();
        let (Some(pid), Some(from)) = (player_id.as_deref(), self.move_start) else { return (0, vec![]) };
        let Some(player) = game.player(pid) else { return (0, vec![]) };
        let to = game.field_model.player_coordinate(pid).unwrap_or(from);
        let ctx = JumpContext::new(game, player, from, to);
        let factory = JumpModifierFactory::for_rules(game.rules);
        let mods = factory.find_applicable(&ctx);
        let dt = if diving_tackle { 2 } else { 0 };
        let accumulated: i32 = mods.iter().map(|m| m.get_modifier()).sum::<i32>() + dt;
        let count = mods.len() as i32 + i32::from(diving_tackle);
        let skill_mods = factory.find_skill_modifiers(&ctx, accumulated, count);
        let all: Vec<&ffb_mechanics::modifiers::jump_modifier::JumpModifier> = mods.iter().copied().chain(skill_mods.iter()).collect();
        let mut total: i32 = all.iter().map(|m| m.get_modifier()).sum();
        let mut names: Vec<String> = all.iter().map(|m| m.get_name().to_owned()).collect();
        if diving_tackle {
            total += 2;
            names.push("Diving Tackle".into());
        }
        (total, names)
    }

    /// Java `checkDivingTackle`: after a successful leap, an opposing Diving Tackler next to the
    /// square left could still make it fail (+2). If it would not, ReportSkillUse(WOULD_NOT_HELP);
    /// otherwise the leaper is first offered a re-roll ("Diving Tackle can make this jump fail"),
    /// then the opposing coach is asked (DialogPlayerChoiceParameter DIVING_TACKLE).
    fn check_diving_tackle(&mut self, game: &mut Game) -> LeapStatus {
        use ffb_model::model::property::named_properties::NamedProperties;
        let Some(pid) = game.acting_player.player_id.clone() else { return LeapStatus::Success };
        let Some(from) = self.move_start else { return LeapStatus::Success };
        let ignores_dt = game.player(&pid).is_some_and(|p|
            p.has_skill_to_cancel_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER));
        if ignores_dt {
            return LeapStatus::Success;
        }
        let to = game.field_model.player_coordinate(&pid).unwrap_or(from);
        let tacklers: Vec<String> = ffb_model::util::util_player::UtilPlayer::find_eligible_jump_tacklers(game, from, to);
        let Some(first) = tacklers.first() else { return LeapStatus::Success };
        let Some(skill) = game.player(first).and_then(|p|
            p.skill_id_with_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER))
        else {
            return LeapStatus::Success;
        };
        let agility = game.player(&pid).map(|p| p.agility_with_modifiers()).unwrap_or(3);
        let (total, _) = self.jump_modifiers(game, true);
        let minimum_roll = (agility + total).max(2);
        if DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll) {
            game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                None, skill, false, ffb_model::model::skill_use::SkillUse::WOULD_NOT_HELP));
            return LeapStatus::Success;
        }
        let already_rerolled = self.re_roll_state.re_rolled_action.as_ref().is_some_and(|a| a.name == "JUMP");
        // The "Diving Tackle can make this jump fail" re-roll offer is bb2025's; bb2020 goes
        // straight to the opposing coach's DIVING_TACKLE choice.
        if !self.dt_reroll_asked && !already_rerolled {
            // Java: askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), JUMP, minimumRoll,
            // false, null, null, null, null, ["Diving Tackle can make this jump fail. Reroll the jump now?"])
            if let Some(prompt) = crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                game, Some(&pid), "JUMP", minimum_roll, false)
            {
                self.dt_reroll_asked = true;
                use ffb_model::model::re_rolled_action::ReRolledAction;
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("JUMP"));
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                return LeapStatus::WaitingForReRoll(prompt);
            }
        }
        let team_id = if game.home_playing { game.team_away.id.clone() } else { game.team_home.id.clone() };
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                    team_id: Some(team_id),
                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::DIVING_TACKLE.get_name().to_string()),
                    player_ids: tacklers.clone(),
                    descriptions: Vec::new(),
                    max_selects: 1,
                    min_selects: 0,
                }), true);
        self.waiting_for_diving_tackle = true;
        LeapStatus::WaitingForReRoll(ffb_model::prompts::AgentPrompt::PlayerChoice {
            eligible_players: tacklers,
            reason: "DIVING_TACKLE".into(),
            descriptions: Vec::new(),
        })
    }

    /// Java bb2020 StepJump: `actingPlayer.setHasJumped(true); actingPlayer.markSkillUsed(canLeap)`
    /// (the latter marks the first unused canLeap skill, if any).
    fn mark_jumped(game: &mut Game) {
        game.acting_player.has_jumped = true;
        let Some(pid) = game.acting_player.player_id.clone() else { return };
        if let Some(skill) = crate::step::util_server_steps::acting_unused_skill_with_property(
            game, &pid, ffb_model::model::property::named_properties::NamedProperties::CAN_LEAP)
        {
            crate::step::util_server_steps::mark_skill_used(game, &pid, skill);
        }
    }

    fn handle_failure(&mut self, game: &mut Game) -> StepOutcome {
        // Java: actingPlayer.setJumping(false)
        game.acting_player.set_jumping(false);
        // Java: publishParameter(STEADY_FOOTING_CONTEXT, new SteadyFootingContext(new InjuryTypeDropJump(defender)))
        // Java passes `game.getDefender()` as the DropJump diving tackler (fallback Arm Bar source).
        let injury_name = match game.defender_id.as_deref() {
            Some(d) if !d.is_empty() => format!("InjuryTypeDropJump#dt:{d}"),
            _ => "InjuryTypeDropJump".to_string(),
        };
        let ctx = SteadyFootingContext::from_injury_type_name(injury_name);
        let label = self.goto_label_on_failure.clone();
        let coord_from = if self.roll > 1 {
            self.move_start
        } else {
            // Java: game.getFieldModel().updatePlayerAndBallPosition(actingPlayer.getPlayer(), moveStart)
            if let (Some(pid), Some(start)) = (
                game.acting_player.player_id.clone(),
                self.move_start,
            ) {
                let old_pos = game.field_model.player_coordinate(&pid);
                if !game.field_model.ball_moving {
                    if let (Some(old), Some(ball)) = (old_pos, game.field_model.ball_coordinate) {
                        if old == ball {
                            game.field_model.ball_coordinate = Some(start);
                        }
                    }
                }
                game.field_model.set_player_coordinate(&pid, start);
            }
            // Java bb2025: UtilServerPlayerMove.updateMoveSquares(getGameState(), actingPlayer.isJumping())
            // (bb2020 handleFailure does not)
            UtilServerPlayerMove::update_move_squares(game, false);
            None
        };
        // Java publishes COORDINATE_FROM in both arms: moveStart, or null on a roll of 1.
        StepOutcome::goto(&label)
            .publish(StepParameter::SteadyFootingContext(Box::new(ctx)))
            .publish(StepParameter::CoordinateFrom(coord_from))
    }
}

// -------------------------------------------------------------------------------------------------
// §U1.5 OPTIONAL_DODGE_MODIFIERS: the 1121 bb2025 StepJump (n250 6124c73a1, n255 1a9a8aba5, n256
// 92ffc6710, n257 34e36f1e9, n258 0ecef1a05, n259 7a87d992b, n260 00f0ace62, n262 fd2b24a5c, n263
// 2934cf180, n264 f728404b6, n266 555aceab7; one master merge 2026-10-23, so the intermediate
// states share the switch). Java: 1121 (e078d7989) ffb-server/.../step/bb2025/move/StepJump.java;
// the 3.2.0 flow above is ffb-java/ffb/ffb-server/.../step/bb2025/move/StepJump.java:123-420.
// bb2025 only (`jms::rework_on`); bb2020 games run the 3.2.0 flow of this shared step.
// -------------------------------------------------------------------------------------------------

/// 1121 StepJump.java:83-84.
const STALLING_EXPLANATION: &str =
    "You are only asked because failing the jump would end the turn and skip the stalling roll.";
/// 1121 StepJump.java:86-87.
const PENDING_DIVING_TACKLE_EXPLANATION: &str =
    "Diving Tackle can still be declared, the listed rolls include its modifier.";

impl StepJump {
    fn is_jump_re_rolled_action(&self) -> bool {
        self.re_roll_state.re_rolled_action.as_ref().is_some_and(|a| a.name == "JUMP")
    }

    fn set_re_rolled_jump(&mut self) {
        self.re_roll_state.re_rolled_action =
            Some(ffb_model::model::re_rolled_action::ReRolledAction::new("JUMP"));
    }

    /// Java `UtilCards.getUnusedSkillWithProperty(actingPlayer, property)`.
    fn unused_skill_with_property(game: &Game, player_id: &str, property: &str) -> Option<SkillId> {
        let player = game.player(player_id)?;
        player.all_skill_ids().find(|s| s.properties_for(game.rules).contains(&property)
            && !crate::step::util_server_steps::acting_skill_used(game, player_id, *s))
    }

    fn report_skill_use(game: &mut Game, player_id: Option<String>, skill: SkillId, used: bool,
        skill_use: ffb_model::model::skill_use::SkillUse)
    {
        game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(player_id, skill, used, skill_use));
    }

    /// The jumper, the square left (`moveStart`) and the square jumped to.
    fn jump_squares(&self, game: &Game) -> (String, FieldCoordinate, FieldCoordinate) {
        let pid = game.acting_player.player_id.clone().unwrap_or_default();
        let to = game.field_model.player_coordinate(&pid).or(self.move_start).unwrap_or(FieldCoordinate::new(0, 0));
        (pid, self.move_start.unwrap_or(to), to)
    }

    /// 1121 handleCommand (:147-181) after AbstractStepWithReRoll's CLIENT_USE_RE_ROLL arm
    /// (`setReRolledAction(command action); setReRollSource(command source)`, EXECUTE_STEP).
    fn handle_command_1121(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll } => {
                self.set_re_rolled_jump();
                // The source the command names (driver: skill / Mascot / Pro); a bare accept is the
                // offered team re-roll, else the offered re-roll skill.
                self.re_roll_state.re_roll_source = if *use_reroll {
                    Some(game.command_re_roll_source.clone().unwrap_or_else(|| match self.offered_re_roll_skill {
                        Some(skill) => ReRollSource::new(format!("{:?}", skill)),
                        None => ReRollSource::new("TRR"),
                    }))
                } else {
                    None
                };
                self.offered_re_roll_skill = None;
                self.execute_step_1121(game, rng)
            }
            // :151-158 CLIENT_PLAYER_CHOICE (DIVING_TACKLE).
            Action::PlayerChoice { player_id, mode, .. } if mode == "DIVING_TACKLE" => {
                let chosen = player_id.clone().filter(|p| !p.is_empty());
                self.using_diving_tackle = Some(chosen.is_some());
                game.defender_id = chosen;
                self.waiting_for_diving_tackle = false;
                self.execute_step_1121(game, rng)
            }
            Action::SelectPlayer { player_id } if self.waiting_for_diving_tackle => {
                let chosen = Some(player_id.clone()).filter(|p| !p.is_empty());
                self.using_diving_tackle = Some(chosen.is_some());
                game.defender_id = chosen;
                self.waiting_for_diving_tackle = false;
                self.execute_step_1121(game, rng)
            }
            // :159-167 CLIENT_USE_SKILL: only the pending free modifier skill (n260).
            Action::UseSkill { skill_id, use_skill } => {
                if self.is_pending_free_skill(game, *skill_id) {
                    self.commit_free_modifier_skill(game, *use_skill);
                    return self.execute_step_1121(game, rng);
                }
                StepOutcome::cont()
            }
            // :168-172 CLIENT_RE_ROLL_MODIFIER_CHOICE.
            Action::ReRollModifierChoice { player_id, skills, re_rolled_action } => {
                if self.commit_modifier_choice(game, player_id.as_deref(), skills, re_rolled_action.as_deref()) {
                    self.execute_step_1121(game, rng)
                } else {
                    StepOutcome::cont()
                }
            }
            _ => StepOutcome::cont(),
        }
    }

    /// 1121 isPendingFreeSkill (:186-193); the command's player is the acting one.
    fn is_pending_free_skill(&self, game: &Game, skill: SkillId) -> bool {
        let acting = game.acting_player.player_id.clone();
        self.pending_free_skill == Some(skill) && acting.is_some()
            && crate::util::offered_skill_service::OfferedSkillService::new().offering_player_id(game, Some(skill)) == acting
    }

    /// 1121 commitModifierChoice (:206-236).
    fn commit_modifier_choice(&mut self, game: &mut Game, player_id: Option<&str>, skills: &[SkillId],
        re_rolled_action: Option<&str>) -> bool
    {
        use crate::util::offered_skill_service::OfferedSkillService;
        let Some(pid) = game.acting_player.player_id.clone() else { return false };
        let jump_name = crate::step::util_server_re_roll::java_re_rolled_action_name(game.rules, "JUMP");
        let is_jump = re_rolled_action.is_some_and(|a| Some(a) == jump_name || a == "JUMP");
        let service = OfferedSkillService::new();
        if game.player(&pid).is_none() || !is_jump || player_id != Some(pid.as_str())
            || !service.is_offered_modifier_option(game, Some(&pid), jump_name.unwrap_or("Jump"), self.roll, skills)
            || skills.iter().any(|s| !service.has_unused(game, Some(&pid), Some(*s)))
        {
            return false;
        }
        let mut chosen: Vec<SkillId> = Vec::new();
        for s in skills {
            if !chosen.contains(s) {
                chosen.push(*s);
            }
        }
        let ignoring = Self::unused_skill_with_property(game, &pid,
            NamedProperties::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL);
        // :221-224 without the modifiers the roll still has to succeed
        if ignoring.is_some_and(|s| chosen.contains(&s)) && !self.succeeds_without_modifiers(game, &pid) {
            return false;
        }
        for skill in chosen {
            if Some(skill) == ignoring {
                self.use_ignore_after_roll_1121 = true;
            } else if !self.selected_modifier_skills.contains(&skill) {
                self.selected_modifier_skills.push(skill);
                crate::step::util_server_steps::mark_skill_used(game, &pid, skill);
                Self::report_skill_use(game, Some(pid.clone()), skill, true,
                    ffb_model::model::skill_use::SkillUse::ADD_AGILITY_MODIFIER);
            }
        }
        self.modifier_choice_applied = true;
        self.modifier_choice_offered = true;
        true
    }

    /// 1121 succeedsWithoutModifiers (:241-245).
    fn succeeds_without_modifiers(&self, game: &Game, player_id: &str) -> bool {
        DiceInterpreter::is_skill_roll_successful(self.roll, jms::minimum_roll_jump(game, player_id, &[]))
    }

    /// 1121 commitFreeModifierSkill (:251-263).
    fn commit_free_modifier_skill(&mut self, game: &mut Game, used: bool) {
        let Some(skill) = self.pending_free_skill.take() else { return };
        let target = if used { &mut self.selected_modifier_skills } else { &mut self.declined_free_skills };
        if !target.contains(&skill) {
            target.push(skill);
        }
        self.modifier_choice_applied = true;
        let pid = game.acting_player.player_id.clone();
        Self::report_skill_use(game, pid, skill, used, ffb_model::model::skill_use::SkillUse::ADD_AGILITY_MODIFIER);
    }

    /// 1121 executeStep (:278-327).
    fn execute_step_1121(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.rework = true;
        let mechanic = crate::mechanic::jump_mechanic_for(game.rules);
        let mut do_leap = game.acting_player.jumping && mechanic.can_still_jump(game, &game.acting_player.clone());
        if !do_leap {
            return StepOutcome::next();
        }
        let mut failed = None;
        // :285-293
        if self.is_jump_re_rolled_action() && !self.use_ignore_after_roll_1121
            && self.using_diving_tackle.is_none() && !self.modifier_choice_applied && !self.dt_reroll_asked
        {
            let pid = game.acting_player.player_id.clone().unwrap_or_default();
            let consumed = match self.re_roll_state.re_roll_source.clone() {
                Some(source) => use_reroll(game, &source, &pid, rng),
                None => false,
            };
            if !consumed {
                // the first leap() published JUMPED before the re-roll was offered
                failed = Some(self.handle_failure(game).publish(StepParameter::Jumped(true)));
                do_leap = false;
            }
        }
        // :294-307 the Bounding Leap declaration is resolved once, before the first roll (n259)
        if self.status_1121.is_none() {
            self.use_ignore_modifier_skill = game.acting_player.jumps_without_modifiers;
            if self.use_ignore_modifier_skill {
                let pid = game.acting_player.player_id.clone().unwrap_or_default();
                match Self::unused_skill_with_property(game, &pid, NamedProperties::CAN_IGNORE_JUMP_MODIFIERS) {
                    None => self.use_ignore_modifier_skill = false,
                    Some(skill) => Self::report_skill_use(game, Some(pid), skill, true,
                        ffb_model::model::skill_use::SkillUse::PASS_JUMP_WITHOUT_MODIFIERS),
                }
            }
        }
        if !do_leap {
            return failed.unwrap_or_else(StepOutcome::next);
        }
        let mut events = Vec::new();
        let out = match self.leap_1121(game, rng, &mut events) {
            Status1121::Success => {
                game.acting_player.set_jumping(false);
                StepOutcome::next().publish(StepParameter::Jumped(true)).with_events(events)
            }
            Status1121::Failure => {
                let mut out = self.handle_failure(game).publish(StepParameter::Jumped(true));
                let mut all = events;
                all.append(&mut out.events);
                out.events = all;
                out
            }
            Status1121::WaitingForReRoll | Status1121::WaitingForSkillUse => {
                let out = StepOutcome::cont().with_events(events);
                match self.last_prompt_1121.take() {
                    Some(prompt) => out.with_prompt(prompt),
                    None => out,
                }
            }
        };
        if std::mem::take(&mut self.publish_using_diving_tackle) {
            out.publish(StepParameter::UsingDivingTackle(true))
        } else {
            out
        }
    }

    /// 1121 leap (:344-487).
    fn leap_1121(&mut self, game: &mut Game, rng: &mut GameRng, events: &mut Vec<ffb_model::events::GameEvent>) -> Status1121 {
        use ffb_model::model::skill_use::SkillUse;
        let re_rolled = self.is_jump_re_rolled_action() && self.re_roll_state.re_roll_source.is_some();
        let (pid, from, to) = self.jump_squares(game);
        let free_optional = self.free_modifiers_optional(game);
        // :358-376 an accepted Diving Tackle
        let mut diving_tackle_modifiers: Vec<JumpMod> = Vec::new();
        if self.using_diving_tackle == Some(true) {
            let skill = game.defender_id.as_deref().and_then(|d| game.player(d))
                .and_then(|p| p.skill_id_with_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER));
            if let Some(skill) = skill {
                if !self.already_reported {
                    self.publish_using_diving_tackle = true;
                    self.already_reported = true;
                    let defender = game.defender_id.clone();
                    Self::report_skill_use(game, defender, skill, true, SkillUse::STOP_OPPONENT);
                }
                diving_tackle_modifiers.push(JumpMod::diving_tackle());
            }
        }
        // :377-384
        let mut jump_modifiers: Vec<JumpMod> = Vec::new();
        if !self.use_ignore_modifier_skill {
            jump_modifiers = jms::find_declared(game, &pid, from, to, &self.selected_modifier_skills, free_optional,
                jms::sum(&diving_tackle_modifiers), diving_tackle_modifiers.len() as i32);
            jump_modifiers.extend(diving_tackle_modifiers.iter().cloned());
        }
        let minimum_roll = jms::minimum_roll_jump(game, &pid, &jump_modifiers);
        // :386-394
        let do_roll = !self.modifier_choice_applied
            && (self.using_diving_tackle.is_none() || self.use_ignore_modifier_skill)
            && (re_rolled || (matches!(self.status_1121, None | Some(Status1121::WaitingForReRoll)) && !self.dt_reroll_asked));
        self.modifier_choice_applied = false;
        if do_roll {
            self.roll = rng.d6();
            self.modifier_choice_offered = false;
        }
        // :398-415 the after-roll modifier-ignoring skill (Swift As The Breeze, n262)
        if self.use_ignore_after_roll_1121 {
            if let Some(skill) = Self::unused_skill_with_property(game, &pid,
                NamedProperties::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL)
            {
                crate::step::util_server_steps::mark_skill_used(game, &pid, skill);
                Self::report_skill_use(game, Some(pid.clone()), skill, true, SkillUse::PASS_JUMP_WITHOUT_MODIFIERS);
            }
            let status = if self.using_diving_tackle.is_none() {
                self.check_diving_tackle_1121(game, &pid, from, to, free_optional)
            } else {
                Status1121::Success
            };
            self.status_1121 = Some(status);
            return status;
        }
        // :417-424
        let successful = if self.use_ignore_modifier_skill {
            self.succeeds_without_modifiers(game, &pid)
        } else {
            DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll)
        };
        if do_roll {
            game.report_list.add(ffb_model::report::report_jump_roll::ReportJumpRoll::new(
                Some(pid.clone()), successful, self.roll, minimum_roll, re_rolled,
                jump_modifiers.iter().map(|m| m.name.clone()).collect()));
            // Rust coverage event, one per rolled die (see `leap`).
            events.push(ffb_model::events::GameEvent::JumpRoll {
                player_id: pid.clone(), target: minimum_roll, roll: self.roll, success: successful,
            });
        }
        let mut status;
        if successful {
            status = if self.using_diving_tackle.is_none() {
                self.check_diving_tackle_1121(game, &pid, from, to, free_optional)
            } else {
                Status1121::Success
            };
        } else {
            // :433-481
            status = Status1121::Failure;
            let ignore_skills = self.re_roll_skills_to_ignore(game, &pid);
            // n264: the Diving Tackle an opponent could still declare
            let pending_diving_tackle = if self.using_diving_tackle.is_none() {
                jms::diving_tackle_jump_modifiers(game, &pid, from, to)
            } else {
                diving_tackle_modifiers.clone()
            };
            // n257: a declined free modifier fails the jump on purpose
            let rescue_declined = !self.declined_free_skills.is_empty();
            let options = if rescue_declined {
                Vec::new()
            } else {
                self.find_options_1121(game, &pid, from, to, &pending_diving_tackle, free_optional)
            };
            let combinations = if options.is_empty() {
                Vec::new()
            } else {
                jms::find_combinations(game, &pid, from, to, &self.selected_modifier_skills, &pending_diving_tackle, free_optional)
            };
            let messages = if options.is_empty() || self.using_diving_tackle.is_some() || pending_diving_tackle.is_empty() {
                None
            } else {
                Some(vec![PENDING_DIVING_TACKLE_EXPLANATION.to_string()])
            };
            if self.ask_for_free_modifier_skill(game, &pid, from, to, &pending_diving_tackle, free_optional) {
                status = Status1121::WaitingForSkillUse;
            } else if rescue_declined {
                status = Status1121::Failure;
            } else if !self.is_jump_re_rolled_action() {
                self.set_re_rolled_jump();
                let skill_re_roll_source = crate::step::abstract_step_with_re_roll::get_unused_reroll_source(game, "JUMP");
                // :467 (n260/n266) the declared Bounding Leap's re-roll is used by itself
                let automatic_re_roll = skill_re_roll_source.is_some() && self.use_ignore_modifier_skill;
                if automatic_re_roll {
                    self.status_1121 = Some(Status1121::WaitingForReRoll);
                    status = self.leap_1121(game, rng, events);
                } else {
                    let has_options = !options.is_empty();
                    if self.ask_for_rescue(game, &pid, minimum_roll, options, combinations, true, &ignore_skills, messages) {
                        self.modifier_choice_offered = has_options;
                        status = Status1121::WaitingForReRoll;
                    }
                }
            } else if !options.is_empty()
                && self.ask_for_rescue(game, &pid, minimum_roll, options, combinations, false, &ignore_skills, messages)
            {
                // the re-roll is gone, but optional modifiers can still save the jump
                self.modifier_choice_offered = true;
                status = Status1121::WaitingForReRoll;
            }
        }
        // :483-485
        if self.use_ignore_modifier_skill {
            if let Some(skill) = game.player(&pid).and_then(|p| p.all_skill_ids()
                .find(|s| s.properties_for(game.rules).contains(&NamedProperties::CAN_IGNORE_JUMP_MODIFIERS)))
            {
                crate::step::util_server_steps::mark_skill_used(game, &pid, skill);
            }
        }
        self.status_1121 = Some(status);
        status
    }

    /// 1121 findOptions (:489-496).
    fn find_options_1121(&self, game: &Game, player_id: &str, from: FieldCoordinate, to: FieldCoordinate,
        extra: &[JumpMod], free_optional: bool) -> Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>
    {
        if self.modifier_choice_offered || self.use_ignore_modifier_skill {
            return Vec::new();
        }
        jms::find_options(game, player_id, from, to, &self.selected_modifier_skills, extra, free_optional, self.roll)
    }

    /// 1121 reRollSkillsToIgnore (:509-517): the Bounding Leap is never offered after a roll (n260).
    fn re_roll_skills_to_ignore(&self, game: &Game, player_id: &str) -> Vec<SkillId> {
        Self::unused_skill_with_property(game, player_id, NamedProperties::CAN_IGNORE_JUMP_MODIFIERS).into_iter().collect()
    }

    /// 1121 askForRescue (:524-538): the modifier options and the re-rolls in one dialog, else the
    /// plain re-roll request.
    #[allow(clippy::too_many_arguments)]
    fn ask_for_rescue(&mut self, game: &mut Game, player_id: &str, minimum_roll: i32,
        options: Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>,
        combinations: Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>,
        re_roll_possible: bool, ignore_skills: &[SkillId], messages: Option<Vec<String>>) -> bool
    {
        let prompt = if !options.is_empty() || !re_roll_possible {
            crate::step::util_server_re_roll::ask_for_re_roll_modifier_choice_for(game, player_id, "JUMP", minimum_roll,
                None, ignore_skills, messages, self.roll, options, combinations, re_roll_possible)
        } else {
            crate::step::util_server_re_roll::ask_for_reroll_if_available_request_with_messages(game, player_id, "JUMP",
                minimum_roll, false, ignore_skills, messages)
        };
        match prompt {
            Some(prompt) => {
                self.offered_re_roll_skill = match &prompt {
                    ffb_model::prompts::AgentPrompt::ReRollOffer { re_roll_skill, team_re_roll_option: false, .. } => *re_roll_skill,
                    _ => None,
                };
                self.last_prompt_1121 = Some(prompt);
                true
            }
            None => false,
        }
    }

    /// 1121 askForFreeModifierSkill (:547-565, n255): Leap, Very Long Legs and Pogo, asked one by
    /// one with a skill use dialog when failing the jump would skip a stalling roll.
    fn ask_for_free_modifier_skill(&mut self, game: &mut Game, player_id: &str, from: FieldCoordinate,
        to: FieldCoordinate, extra: &[JumpMod], free_optional: bool) -> bool
    {
        if self.pending_free_skill.is_some() || self.use_ignore_modifier_skill || !free_optional {
            return false;
        }
        let candidate = jms::find_free_skills(game, player_id, from, to, &self.selected_modifier_skills, extra, true, self.roll)
            .into_iter().find(|s| !self.declined_free_skills.contains(s));
        let Some(skill) = candidate else { return false };
        self.pending_free_skill = Some(skill);
        let mut with_skill = self.selected_modifier_skills.clone();
        if !with_skill.contains(&skill) {
            with_skill.push(skill);
        }
        let minimum_roll = jms::minimum_roll(game, player_id, from, to, &with_skill, extra, true);
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                    player_id: Some(player_id.to_string()),
                    skill: Some(skill),
                    minimum_roll,
                    messages: Some(vec![STALLING_EXPLANATION.to_string()]),
                    ..Default::default()
                }), false);
        self.last_prompt_1121 = Some(ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: player_id.to_string(), skill_id: skill as u16, skill_name: format!("{skill:?}"),
        });
        true
    }

    /// 1121 freeModifiersOptional (:571-577, n250).
    fn free_modifiers_optional(&mut self, game: &Game) -> bool {
        if self.free_modifiers_optional.is_none() {
            let pid = game.acting_player.player_id.clone();
            self.free_modifiers_optional = Some(crate::step::bb2025::shared::stalling_extension::StallingExtension::new()
                .would_end_of_turn_trigger_stalling_roll(game, pid.as_deref()));
        }
        self.free_modifiers_optional.unwrap_or(false)
    }

    /// 1121 checkDivingTackle (:579-645, n258): the opposing coach is always asked when a tackler
    /// is eligible, the dialog saying whether Diving Tackle can still trip the jumper.
    fn check_diving_tackle_1121(&mut self, game: &mut Game, player_id: &str, from: FieldCoordinate,
        to: FieldCoordinate, free_optional: bool) -> Status1121
    {
        if game.player(player_id).is_some_and(|p|
            p.has_skill_to_cancel_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER))
        {
            return Status1121::Success;
        }
        let tacklers: Vec<String> = ffb_model::util::util_player::UtilPlayer::find_eligible_jump_tacklers(game, from, to);
        let Some(first) = tacklers.first() else { return Status1121::Success };
        if game.player(first).and_then(|p|
            p.skill_id_with_property_in(game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER)).is_none()
        {
            return Status1121::Success;
        }
        let dt = [JumpMod::diving_tackle()];
        let mut jump_modifiers = jms::find_declared(game, player_id, from, to, &self.selected_modifier_skills,
            free_optional, jms::sum(&dt), 1);
        jump_modifiers.extend(dt.iter().cloned());
        let minimum_roll = jms::minimum_roll_jump(game, player_id, &jump_modifiers);
        // :606-607 a skill ignoring the modifiers also ignores Diving Tackle's
        let trips_jumper = !self.use_ignore_modifier_skill && !self.use_ignore_after_roll_1121
            && !DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);
        if trips_jumper && !self.dt_reroll_asked && !self.modifier_choice_offered {
            if self.ask_for_free_modifier_skill(game, player_id, from, to, &dt, free_optional) {
                return Status1121::WaitingForSkillUse;
            }
            if self.declined_free_skills.is_empty() {
                let options = self.find_options_1121(game, player_id, from, to, &dt, free_optional);
                let combinations = if options.is_empty() {
                    Vec::new()
                } else {
                    jms::find_combinations(game, player_id, from, to, &self.selected_modifier_skills, &dt, free_optional)
                };
                let re_roll_possible = !self.is_jump_re_rolled_action();
                let messages = Some(vec![if options.is_empty() {
                    "Diving Tackle can make this jump fail. Reroll the jump now?"
                } else {
                    "Diving Tackle can make this jump fail."
                }.to_string()]);
                let ignore_skills = self.re_roll_skills_to_ignore(game, player_id);
                if (!options.is_empty() || re_roll_possible)
                    && self.ask_for_rescue(game, player_id, minimum_roll, options, combinations, re_roll_possible,
                        &ignore_skills, messages)
                {
                    self.dt_reroll_asked = true;
                    self.modifier_choice_offered = true;
                    return Status1121::WaitingForReRoll;
                }
            }
        }
        // :639-644
        let description = if trips_jumper {
            "This will trip the jumper."
        } else {
            "This will NOT trip the jumper, the jump will still succeed."
        }.to_string();
        let team_id = if game.home_playing { game.team_away.id.clone() } else { game.team_home.id.clone() };
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                    team_id: Some(team_id),
                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::DIVING_TACKLE.get_name().to_string()),
                    player_ids: tacklers.clone(),
                    descriptions: vec![description.clone()],
                    max_selects: 1,
                    min_selects: 0,
                }), true);
        self.waiting_for_diving_tackle = true;
        self.last_prompt_1121 = Some(ffb_model::prompts::AgentPrompt::PlayerChoice {
            eligible_players: tacklers,
            reason: "DIVING_TACKLE".into(),
            descriptions: vec![description],
        });
        Status1121::WaitingForSkillUse
    }

    fn skill_names(rules: ffb_model::enums::Rules, skills: &[SkillId]) -> serde_json::Value {
        serde_json::Value::Array(skills.iter().map(|s| serde_json::Value::from(s.category_and_name_for(rules).1)).collect())
    }

    /// 1121 toJsonValue (:656-681); USING_MODIFIER_IGNORING_SKILL_BEFORE_ROLL holds
    /// `useIgnoreModifierSkill` (the n259 fix).
    fn json_fields_1121(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("moveStart".into(), step_json::coordinate(self.move_start));
        obj.insert("roll".into(), self.roll.into());
        if let Some(v) = self.using_diving_tackle {
            obj.insert("usingDivingTackle".into(), v.into());
        }
        obj.insert("alreadyReported".into(), self.already_reported.into());
        obj.insert("usingModifierIgnoringSkillBeforeRoll".into(), self.use_ignore_modifier_skill.into());
        obj.insert("usingModifierIgnoringSkill".into(), self.use_ignore_after_roll_1121.into());
        if let Some(status) = self.status_1121 {
            obj.insert("status".into(), status.name().into());
        }
        obj.insert("dtRerollAsked".into(), self.dt_reroll_asked.into());
        obj.insert("modifierChoiceOffered".into(), self.modifier_choice_offered.into());
        if let Some(v) = self.free_modifiers_optional {
            obj.insert("freeModifiersOptional".into(), v.into());
        }
        obj.insert("selectedAgilityModifierSkills".into(), Self::skill_names(rules, &self.selected_modifier_skills));
        obj.insert("declinedAgilityModifierSkills".into(), Self::skill_names(rules, &self.declined_free_skills));
        obj.insert("pendingAgilityModifierSkill".into(), match self.pending_free_skill {
            Some(s) => serde_json::Value::from(s.category_and_name_for(rules).1),
            None => serde_json::Value::Null,
        });
    }

    /// 1121 initFrom (:683-722).
    fn init_json_fields_1121(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.rework = true;
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.move_start = j.coordinate("moveStart");
        self.roll = j.i32("roll");
        self.using_diving_tackle = j.opt_bool("usingDivingTackle");
        self.already_reported = j.bool("alreadyReported");
        self.use_ignore_after_roll_1121 = j.bool("usingModifierIgnoringSkill");
        self.use_ignore_modifier_skill = j.bool("usingModifierIgnoringSkillBeforeRoll");
        self.status_1121 = obj.get("status").and_then(|v| v.as_str()).and_then(Status1121::for_name);
        self.dt_reroll_asked = j.bool("dtRerollAsked");
        self.modifier_choice_offered = j.bool("modifierChoiceOffered");
        self.free_modifiers_optional = j.opt_bool("freeModifiersOptional");
        let read = |key: &str| -> Vec<SkillId> {
            obj.get(key).and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str())
                    .filter_map(|n| ffb_model::factory::skill_factory::SkillFactory::for_name_in(rules, n)).collect())
                .unwrap_or_default()
        };
        self.selected_modifier_skills = read("selectedAgilityModifierSkills");
        self.declined_free_skills = read("declinedAgilityModifierSkills");
        self.pending_free_skill = obj.get("pendingAgilityModifierSkill").and_then(|v| v.as_str())
            .filter(|n| !n.is_empty())
            .and_then(|n| ffb_model::factory::skill_factory::SkillFactory::for_name_in(rules, n));
        self.waiting_for_diving_tackle = self.using_diving_tackle.is_none()
            && self.status_1121 == Some(Status1121::WaitingForSkillUse) && self.pending_free_skill.is_none();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, TurnMode};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::SkillId;
    use ffb_model::util::rng::GameRng;

    /// The 3.2.0 flow; the 1121 one is tested in `optional_jump_modifiers`.
    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game
    }

    fn make_game_with_leaper() -> Game {
        let mut game = make_game();

        let mut player = Player::default();
        player.id = "p1".into();
        player.agility = 3;
        player.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("p1", ffb_model::types::FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.jumping = true;
        game
    }

    #[test]
    fn not_jumping_returns_next_step() {
        let mut game = make_game();
        game.acting_player.jumping = false;
        let mut step = StepJump::new("fail".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn jumping_but_cannot_still_jump_returns_next_step() {
        let mut game = make_game();
        game.acting_player.jumping = true;
        let mut step = StepJump::new("fail".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn success_clears_jumping_flag() {
        let mut game = make_game_with_leaper();
        let mut step = StepJump::new("fail".into());
        step.roll = 4; // ag=3, min_roll=3, 4 >= 3 → success
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.jumping);
    }

    #[test]
    fn success_publishes_jumped_true() {
        let mut game = make_game_with_leaper();
        let mut step = StepJump::new("fail".into());
        step.roll = 4;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Jumped(true))));
    }

    // (JD-004 is a defect of the bb2020 class: its test, src/java_defects/jd004_jump.rs, is
    // included by step/bb2020/move_/step_jump.rs.)

    #[test]
    fn failure_goes_to_failure_label() {
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
        // Java leap(): JUMPED is published before the roll, whatever it shows.
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Jumped(true))));
    }

    #[test]
    fn failure_roll_2_below_ag3_goes_to_label() {
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 2;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn failure_roll_gt_1_publishes_coordinate_from() {
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let start = FieldCoordinate::new(4, 4);
        let mut step = StepJump::new("fail".into());
        step.roll = 2;
        step.move_start = Some(start);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(_))));
    }

    #[test]
    fn failure_roll_1_no_coordinate_from() {
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        step.move_start = Some(FieldCoordinate::new(4, 4));
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Java handleFailure, roll 1: `publishParameter(COORDINATE_FROM, null)` -- published,
        // and null (this test used to assert that nothing was published).
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(None))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(Some(_)))));
    }

    #[test]
    fn failure_with_trr_offers_reroll_prompt() {
        let mut game = make_game_with_leaper();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    #[test]
    fn decline_reroll_goes_to_failure_label() {
        let mut game = make_game_with_leaper();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn accept_reroll_with_success_returns_next_step() {
        let mut game = make_game_with_leaper();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1; // first roll fails
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        step.roll = 5; // success on re-roll (ag=3, min=3)
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_move_start_accepted() {
        let mut step = StepJump::new("fail".into());
        let coord = FieldCoordinate::new(4, 4);
        assert!(step.set_parameter(&StepParameter::MoveStart(coord)));
        assert_eq!(step.move_start, Some(coord));
    }

    #[test]
    fn set_parameter_goto_label_on_failure_accepted() {
        let mut step = StepJump::new("old".into());
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("new".into())));
        assert_eq!(step.goto_label_on_failure, "new");
    }

    #[test]
    fn failure_publishes_steady_footing_context_drop_jump() {
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    #[test]
    fn high_agility_lowers_minimum_roll() {
        let mut game = make_game();
        let mut player = Player::default();
        player.id = "p2".into();
        player.agility = 2; // 2+ target
        player.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("p2", ffb_model::types::FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p2".into());
        game.acting_player.jumping = true;

        let mut step = StepJump::new("fail".into());
        step.roll = 2;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "AG2 player should succeed on roll 2");
    }

    #[test]
    fn tackle_zone_at_destination_increases_minimum_roll() {
        // AG3 player jumping TO a square adjacent to an opponent with TZ.
        // Without TZ: min_roll = 3. With 1 TZ: min_roll = 4.
        // Roll of 3 should fail when there's a TZ opponent at the landing square.
        use ffb_model::enums::PS_STANDING;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();

        let mut leaper = Player::default();
        leaper.id = "leaper".into();
        leaper.agility = 3;
        leaper.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.team_home.players.push(leaper);

        // Place leaper at (5,5) — this is the "to" (current) coordinate.
        game.field_model.set_player_coordinate("leaper", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("leaper", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("leaper".into());
        game.acting_player.jumping = true;

        // Opponent adjacent to (5,5) at (5,6) — creates a tackle zone at the "to" square.
        let mut opp = Player::default();
        opp.id = "opp".into();
        opp.agility = 3;
        game.team_away.players.push(opp);
        game.field_model.set_player_coordinate("opp", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("opp", ffb_model::enums::PlayerState::new(PS_STANDING));

        // move_start = (3,3) — the "from" coordinate (no adjacent opponents there).
        let mut step = StepJump::new("fail".into());
        step.move_start = Some(FieldCoordinate::new(3, 3));
        step.roll = 3; // Exactly meets ag=3 if no modifiers; fails with +1 from 1 TZ.
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;

        let out = step.start(&mut game, &mut GameRng::new(0));
        // With 1 tackle zone at "to": min_roll = 3 + 1 = 4, so roll 3 fails.
        assert_eq!(out.action, StepAction::GotoLabel,
            "roll=3 should fail when 1 TZ at landing square (min_roll=4)");
    }

    #[test]
    fn no_tackle_zones_roll_equals_agility_succeeds() {
        // AG3 player with no adjacent opponents: min_roll = 3, roll=3 → success.
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game_with_leaper(); // p1 at (5,5), ag=3, no opponents

        let mut step = StepJump::new("fail".into());
        step.move_start = Some(FieldCoordinate::new(3, 3));
        step.roll = 3;

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep,
            "roll=3 should succeed when no TZ (min_roll=3)");
    }

    #[test]
    fn success_adds_jump_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_leaper();
        let mut step = StepJump::new("fail".into());
        step.roll = 4; // ag=3, min_roll=3, success
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::JUMP_ROLL),
            "JUMP_ROLL report must be added on success");
    }

    /// Rowana-like leaper (Leap + Bounding Leap) at (5,5) with an opponent on (5,6), jumping from
    /// (3,3): one tackle zone on the landing square, so a 3 fails WITH modifiers.
    fn make_game_with_bounding_leaper() -> Game {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game_with_leaper();
        game.team_home.players[0].starting_skills.push(SkillWithValue::new(SkillId::BoundingLeap));
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        let mut opp = Player::default();
        opp.id = "opp".into();
        opp.agility = 3;
        game.team_away.players.push(opp);
        game.field_model.set_player_coordinate("opp", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("opp", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game
    }

    fn count_reports(game: &Game, id: ffb_model::report::report_id::ReportId) -> usize {
        game.report_list.get_reports().iter().filter(|r| r.get_id() == id).count()
    }

    /// Java StepJump: a jump declared WITH Bounding Leap (`jumpsWithoutModifiers`) reports
    /// PASS_JUMP_WITHOUT_MODIFIERS, rolls against the bare agility and spends the skill.
    #[test]
    fn bounding_leap_ignores_modifiers_and_is_spent() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_bounding_leaper();
        game.acting_player.set_jumps_without_modifiers(true);
        assert!(game.acting_player.jumping, "Java setJumpsWithoutModifiers(true) sets jumping");
        let mut step = StepJump::new("fail".into());
        step.move_start = Some(FieldCoordinate::new(3, 3));
        step.roll = 3; // fails at 4+ with the tackle zone, passes at the bare 3+
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::SKILL_USE));
        assert!(game.team_home.players[0].used_skills.contains(&SkillId::BoundingLeap));
        assert!(!game.acting_player.jumping && !game.acting_player.jumps_without_modifiers);
    }

    /// Java StepJump.leap(): with Bounding Leap in use, a failed roll is re-rolled at once by the
    /// skill's own re-roll source (`status = leap()`) -- two jump rolls, no dialog.
    #[test]
    fn bounding_leap_failure_rerolls_without_a_dialog() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_bounding_leaper();
        game.turn_data_home.rerolls = 1;
        game.acting_player.set_jumps_without_modifiers(true);
        let mut step = StepJump::new("fail".into());
        step.move_start = Some(FieldCoordinate::new(3, 3));
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_ne!(out.action, StepAction::Continue, "no re-roll dialog");
        assert!(out.prompt.is_none());
        assert_eq!(count_reports(&game, ReportId::JUMP_ROLL), 2);
        assert_eq!(game.turn_data_home.rerolls, 1, "team re-roll untouched");
        assert!(game.team_home.players[0].used_skills.contains(&SkillId::BoundingLeap));
    }

    /// Java StepJump.leap(): an unused Bounding Leap NOT declared for this jump is never spent as
    /// the jump re-roll (`skill.getRerollSource(JUMP) == skillReRollSource`): the team re-roll is
    /// offered and the skill stays unused.
    #[test]
    fn undeclared_bounding_leap_is_not_a_reroll() {
        let mut game = make_game_with_bounding_leaper();
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.move_start = Some(FieldCoordinate::new(3, 3));
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
        assert!(!game.team_home.players[0].used_skills.contains(&SkillId::BoundingLeap));
    }

    #[test]
    fn failure_adds_jump_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1; // failure
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::JUMP_ROLL),
            "JUMP_ROLL report must be added on failure");
    }

    /// Java checkDivingTackle: a leap that succeeds only without the Diving Tackle +2, away from an
    /// opposing Diving Tackler, asks the OPPOSING coach (DIVING_TACKLE player choice; no team
    /// re-roll to offer first). Accepting it re-reads the same roll with the +2 and fails the jump.
    #[test]
    fn diving_tackle_can_stop_a_leap() {
        let mut asked = false;
        for roll in 2..=6 {
            let mut game = make_game_with_leaper();
            game.home_playing = true;
            game.set_turn_mode(TurnMode::Regular);
            game.turn_data_home.rerolls = 0;
            // The leaper started next to an away Diving Tackler and landed two squares away.
            let mut tackler = Player::default();
            tackler.id = "dt".into();
            tackler.starting_skills.push(SkillWithValue::new(SkillId::DivingTackle));
            game.team_away.players.push(tackler);
            game.field_model.set_player_state("dt", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
            game.field_model.set_player_coordinate("dt", ffb_model::types::FieldCoordinate::new(4, 5));
            game.field_model.set_player_coordinate("p1", ffb_model::types::FieldCoordinate::new(7, 5));
            let mut step = StepJump::new("fail".into());
            step.move_start = Some(ffb_model::types::FieldCoordinate::new(5, 5));
            step.roll = roll;
            let out = step.start(&mut game, &mut GameRng::new(0));
            let is_dt_prompt = matches!(&out.prompt, Some(ffb_model::prompts::AgentPrompt::PlayerChoice { reason, eligible_players, .. })
                if reason == "DIVING_TACKLE" && eligible_players == &vec!["dt".to_string()]);
            if !is_dt_prompt {
                continue;
            }
            asked = true;
            let out = step.handle_command(&Action::PlayerChoice { player_id: Some("dt".into()),
                player_ids: vec!["dt".into()], mode: "DIVING_TACKLE".into() }, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::GotoLabel, "roll {roll}: the +2 fails the leap");
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingDivingTackle(true))));
            assert_eq!(game.defender_id.as_deref(), Some("dt"));
        }
        assert!(asked, "some roll passes the leap but not the Diving Tackle +2");
    }

    /// Java bb2025 RollMechanic.askForReRollIfAvailable :280-282: `dialogShown` holds when a
    /// `modificationSkill` is passed, even with no re-roll to offer. StepJump.leap() passes its
    /// unused canChooseToIgnoreJumpModifierAfterRoll skill (Swift As The Breeze), so a leap failed
    /// by the Diving Tackle +2 waits for the coach instead of failing (FUMBBL 1964934 cmd 393).
    #[test]
    fn an_after_roll_skill_keeps_the_failed_leap_waiting_without_re_rolls() {
        let mut game = make_game_with_leaper();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        game.team_home.players[0].starting_skills.push(SkillWithValue::new(SkillId::SwiftAsTheBreeze));
        let mut tackler = Player::default();
        tackler.id = "dt".into();
        tackler.starting_skills.push(SkillWithValue::new(SkillId::DivingTackle));
        game.team_away.players.push(tackler);
        game.field_model.set_player_state("dt", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate("dt", ffb_model::types::FieldCoordinate::new(4, 5));
        game.field_model.set_player_coordinate("p1", ffb_model::types::FieldCoordinate::new(7, 5));
        game.defender_id = Some("dt".into());
        let mut step = StepJump::new("fail".into());
        step.move_start = Some(ffb_model::types::FieldCoordinate::new(5, 5));
        step.using_diving_tackle = Some(true); // the opposing coach took the Diving Tackle
        step.leapt = true;
        step.roll = 3; // agility 3: passes unmodified, fails with the +2
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "{:?}", out.prompt);
        assert!(game.acting_player.jumping);
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollProperties(ref p))
                if p.modifying_skill == Some(SkillId::SwiftAsTheBreeze)), "{:?}", game.dialog_parameter);
    }
}

/// §U1.5 OPTIONAL_DODGE_MODIFIERS: the 1121 bb2025 StepJump (n250, n255, n257, n258, n262, n264).
#[cfg(test)]
mod optional_jump_modifiers {
    use super::*;
    use crate::step::framework::{test_team, StepAction, StepParameter};
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::{PlayerState, Rules, SkillId, TurnMode, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::prompts::AgentPrompt;
    use ffb_model::report::report_id::ReportId;

    fn add(game: &mut Game, home: bool, id: &str, skills: &[SkillId], at: FieldCoordinate) {
        let mut p = Player::default();
        p.id = id.into();
        p.agility = 3;
        p.movement = 6;
        p.strength = 3;
        p.armour = 8;
        for s in skills {
            p.starting_skills.push(SkillWithValue::new(*s));
        }
        if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
        game.field_model.set_player_coordinate(id, at);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
    }

    /// p1 (AG3, `skills`) jumped from (3,3) to (5,5); `tz` opponents next to the landing square.
    fn jump_game(skills: &[SkillId], tz: usize) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = ServerRevision::newest();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add(&mut game, true, "p1", skills, FieldCoordinate::new(5, 5));
        for (i, at) in [FieldCoordinate::new(5, 6), FieldCoordinate::new(6, 6)].into_iter().take(tz).enumerate() {
            add(&mut game, false, &format!("o{i}"), &[], at);
        }
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.jumping = true;
        game
    }

    fn step(roll: i32) -> StepJump {
        let mut s = StepJump::new("fail".into());
        s.move_start = Some(FieldCoordinate::new(3, 3));
        // a die already on the table: the first leap re-reads it (`status == null` rolls, so
        // the test sets the roll through a seeded rng instead when it matters)
        s.roll = roll;
        s
    }

    /// The rng seed whose first d6 is `value`.
    fn rng_for(value: i32) -> GameRng {
        GameRng::new((0u64..10_000).find(|s| GameRng::new(*s).d6() == value).expect("seed"))
    }

    /// 1121 StepJump.leap :433-481 / askForRescue :524-538 (n250): a failed jump offers Consummate
    /// Professional with the re-rolls in the reRollModifierChoice dialog; picking it re-reads the die
    /// with the -1 (commitModifierChoice :206-236). At 3.2.0 there is no such dialog.
    #[test]
    fn consummate_professional_rescues_a_failed_jump() {
        // one tackle zone: 4+; the die shows 3; with CP 3+
        let mut game = jump_game(&[SkillId::Leap, SkillId::ConsummateProfessional], 1);
        let mut s = step(0);
        let out = s.start(&mut game, &mut rng_for(3));
        assert_eq!(out.action, StepAction::Continue);
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollModifierChoice(p)) => {
                assert_eq!(p.roll, 3);
                assert_eq!(p.re_rolled_action.as_deref(), Some("Jump"));
                assert!(p.modifier_options.iter().any(|o| o.get_skills() == [SkillId::ConsummateProfessional]));
            }
            other => panic!("expected the modifier choice dialog, got {other:?}"),
        }
        let out = s.handle_command(&Action::ReRollModifierChoice {
            player_id: Some("p1".into()), skills: vec![SkillId::ConsummateProfessional], re_rolled_action: Some("Jump".into()),
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Jumped(true))));
        assert!(game.acting_player.used_skills.contains(&SkillId::ConsummateProfessional));
        assert_eq!(game.report_list.get_reports().iter().filter(|r| r.get_id() == ReportId::JUMP_ROLL).count(), 1);

        let mut game = jump_game(&[SkillId::Leap, SkillId::ConsummateProfessional], 1);
        game.server_revision = ServerRevision::base();
        let mut s = step(0);
        s.start(&mut game, &mut rng_for(3));
        assert!(!matches!(game.dialog_parameter, Some(DialogParameter::ReRollModifierChoice(_))));
    }

    /// 1121 executeStep :285-293: declining the rescue (no source) fails the jump.
    #[test]
    fn a_declined_rescue_fails_the_jump() {
        let mut game = jump_game(&[SkillId::Leap, SkillId::ConsummateProfessional], 1);
        let mut s = step(0);
        s.start(&mut game, &mut rng_for(3));
        let out = s.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
        assert!(!game.acting_player.used_skills.contains(&SkillId::ConsummateProfessional));
    }

    /// 1121 askForRescue / leap :462-475: with a team re-roll and no modifier option the plain
    /// re-roll request is shown; accepting it spends the re-roll and rolls again.
    #[test]
    fn the_team_re_roll_is_offered_and_rolls_again() {
        let mut game = jump_game(&[SkillId::Leap], 1);
        game.turn_data_home.rerolls = 1;
        let mut s = step(0);
        let out = s.start(&mut game, &mut rng_for(3));
        assert!(matches!(out.prompt, Some(AgentPrompt::ReRollOffer { .. })), "{:?}", out.prompt);
        let out = s.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut rng_for(6));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_data_home.rerolls, 0);
        assert_eq!(game.report_list.get_reports().iter().filter(|r| r.get_id() == ReportId::JUMP_ROLL).count(), 2);
    }

    /// 1121 leap :398-415 and commitModifierChoice :219-224 (n262): Swift As The Breeze is a
    /// modifier option, accepted when the unmodified roll succeeds; it is spent and reported.
    #[test]
    fn swift_as_the_breeze_is_a_modifier_option() {
        let mut game = jump_game(&[SkillId::Leap, SkillId::SwiftAsTheBreeze], 1);
        let mut s = step(0);
        s.start(&mut game, &mut rng_for(3));
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollModifierChoice(p)) =>
                assert!(p.modifier_options.iter().any(|o| o.get_skills() == [SkillId::SwiftAsTheBreeze])),
            other => panic!("expected the modifier choice dialog, got {other:?}"),
        }
        let out = s.handle_command(&Action::ReRollModifierChoice {
            player_id: Some("p1".into()), skills: vec![SkillId::SwiftAsTheBreeze], re_rolled_action: Some("Jump".into()),
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.acting_player.used_skills.contains(&SkillId::SwiftAsTheBreeze)
            || game.team_home.players[0].used_skills.contains(&SkillId::SwiftAsTheBreeze));
    }

    /// Adds a Diving Tackler next to the square left (3,3).
    fn add_diving_tackler(game: &mut Game) {
        add(game, false, "dt", &[SkillId::DivingTackle], FieldCoordinate::new(2, 3));
    }

    /// 1121 checkDivingTackle :639-644 (n258): the opposing coach is asked even when Diving Tackle
    /// cannot trip the jumper, and the dialog says so; 3.2.0 reports WOULD_NOT_HELP instead.
    #[test]
    fn diving_tackle_is_always_asked() {
        let mut game = jump_game(&[SkillId::Leap], 0);
        add_diving_tackler(&mut game);
        let mut s = step(0);
        let out = s.start(&mut game, &mut rng_for(6));
        match &out.prompt {
            Some(AgentPrompt::PlayerChoice { reason, descriptions, .. }) => {
                assert_eq!(reason, "DIVING_TACKLE");
                assert_eq!(descriptions, &vec!["This will NOT trip the jumper, the jump will still succeed.".to_string()]);
            }
            other => panic!("expected the Diving Tackle choice, got {other:?}"),
        }
        let out = s.handle_command(&Action::PlayerChoice { player_id: Some("dt".into()),
            player_ids: vec!["dt".into()], mode: "DIVING_TACKLE".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingDivingTackle(true))));

        let mut game = jump_game(&[SkillId::Leap], 0);
        game.server_revision = ServerRevision::base();
        add_diving_tackler(&mut game);
        let mut s = step(0);
        let out = s.start(&mut game, &mut rng_for(6));
        assert_eq!(out.action, StepAction::NextStep, "3.2.0: WOULD_NOT_HELP, no dialog");
    }

    /// 1121 leap :437-455 (n264): on a failed jump the options are rated with the modifier of a
    /// Diving Tackle not yet declared. A plain opponent next to the square left lets Consummate
    /// Professional turn a 3 into a success (4+ -> 3+); the same opponent with Diving Tackle makes
    /// it 5+, so nothing is offered and, without a re-roll, the jump fails.
    #[test]
    fn an_undeclared_diving_tackle_counts_in_the_rescue_options() {
        for diving_tackle in [false, true] {
            let mut game = jump_game(&[SkillId::Leap, SkillId::ConsummateProfessional], 0);
            let skills: &[SkillId] = if diving_tackle { &[SkillId::DivingTackle] } else { &[] };
            add(&mut game, false, "dt", skills, FieldCoordinate::new(2, 3));
            let mut s = step(0);
            s.start(&mut game, &mut rng_for(3));
            let offered = matches!(&game.dialog_parameter, Some(DialogParameter::ReRollModifierChoice(p))
                if p.modifier_options.iter().any(|o| o.get_skills() == [SkillId::ConsummateProfessional]));
            assert_eq!(offered, !diving_tackle, "{:?}", game.dialog_parameter);
        }
    }

    /// A team-mate carrying the ball with an open path to the end zone: the end of the turn would
    /// trigger his stalling roll (StallingExtension.wouldEndOfTurnTriggerStallingRoll).
    fn add_staller(game: &mut Game) {
        add(game, true, "c1", &[], FieldCoordinate::new(21, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(21, 7));
    }

    /// 1121 freeModifiersOptional :571-577 / askForFreeModifierSkill :547-565 (n250, n255): when
    /// failing would skip a stalling roll, Leap is not applied unless chosen and is asked for with a
    /// skill use dialog carrying the explanation. Using it rescues the jump.
    #[test]
    fn a_free_jump_skill_is_asked_when_a_stalling_roll_is_at_stake() {
        // two tackle zones: 5+, with Leap 4+; the die shows 4
        let mut game = jump_game(&[SkillId::Leap], 2);
        add_staller(&mut game);
        let mut s = step(0);
        let out = s.start(&mut game, &mut rng_for(4));
        assert!(matches!(&out.prompt, Some(AgentPrompt::SkillUse { skill_name, .. }) if skill_name == "Leap"), "{:?}", out.prompt);
        match &game.dialog_parameter {
            Some(DialogParameter::SkillUse(p)) => {
                assert_eq!(p.skill, Some(SkillId::Leap));
                assert_eq!(p.minimum_roll, 4);
                assert_eq!(p.messages, Some(vec![STALLING_EXPLANATION.to_string()]));
            }
            other => panic!("expected the skill use dialog, got {other:?}"),
        }
        let out = s.handle_command(&Action::UseSkill { skill_id: SkillId::Leap, use_skill: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::SKILL_USE));

        // without the stalling condition Leap simply applies: 4+ is made
        let mut game = jump_game(&[SkillId::Leap], 2);
        let out = step(0).start(&mut game, &mut rng_for(4));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// 1121 leap :443-461 (n257): declining the free skill is a deliberate failure, nothing else is
    /// offered, not even the team re-roll.
    #[test]
    fn a_declined_free_skill_fails_the_jump() {
        let mut game = jump_game(&[SkillId::Leap], 2);
        game.turn_data_home.rerolls = 1;
        add_staller(&mut game);
        let mut s = step(0);
        s.start(&mut game, &mut rng_for(4));
        let out = s.handle_command(&Action::UseSkill { skill_id: SkillId::Leap, use_skill: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    /// 1121 toJsonValue / initFrom (:656-722).
    #[test]
    fn the_1121_state_round_trips_in_json() {
        let mut s = step(4);
        s.rework = true;
        s.status_1121 = Some(Status1121::WaitingForSkillUse);
        s.selected_modifier_skills = vec![SkillId::Catch];
        s.declined_free_skills = vec![SkillId::Leap];
        s.pending_free_skill = Some(SkillId::VeryLongLegs);
        s.modifier_choice_offered = true;
        s.free_modifiers_optional = Some(true);
        s.use_ignore_modifier_skill = true;
        let mut obj = serde_json::Map::new();
        s.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["status"], "WAITING_FOR_SKILL_USE");
        assert_eq!(obj["usingModifierIgnoringSkillBeforeRoll"], true);
        assert_eq!(obj["usingModifierIgnoringSkill"], false);
        let mut back = StepJump::new("x".into());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.status_1121, Some(Status1121::WaitingForSkillUse));
        assert_eq!(back.selected_modifier_skills, vec![SkillId::Catch]);
        assert_eq!(back.declined_free_skills, vec![SkillId::Leap]);
        assert_eq!(back.pending_free_skill, Some(SkillId::VeryLongLegs));
        assert!(back.modifier_choice_offered && back.use_ignore_modifier_skill && back.rework);
        assert_eq!(back.free_modifiers_optional, Some(true));
        assert_eq!(back.roll, 4);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
    }
}
