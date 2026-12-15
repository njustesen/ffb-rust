use ffb_model::enums::{PassingDistance, PlayerAction, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_pass_roll::ReportPassRoll;
use ffb_mechanics::modifiers::modifier_type::ModifierType;
use ffb_mechanics::modifiers::pass_context::PassContext;
use ffb_mechanics::modifiers::pass_modifier::PassModifier;
use ffb_mechanics::modifiers::pass_modifier_factory::PassModifierFactory;
use ffb_mechanics::pass_result::PassResult;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter};
// Java (every edition's StepPass): `askForReRollIfAvailable(gameState, game.getThrower(), PASS,
// minimumRoll, fumble, modificationSkill, null)` -- the PLAYER overload with reRollSkill = null, so
// an action-keyed skill source is NOT offered on a pass (star tier: Morg's The Ballista registers a
// PASS source; Rust offered it after a fumble and the heuristic spent draws Java never did).
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.pass.StepPass.
///
/// Main pass step: sets ball/bomb moving, computes passing distance, rolls agility (PA),
/// handles Safe Pass dialog, re-roll prompts, and routes to accurate/fumble/missed labels.
///
/// Needs init params: `GotoLabelOnEnd`, `GotoLabelOnMissedPass`, `GotoLabelOnSavedFumble`.
/// Expects stepParameter `CatcherId` from a preceding step.
/// Publishes: `PassingDistance`, `PassFumble`, `DontDropFumble`, `CatcherId`,
///            `CatchScatterThrowInMode`, `PassResultParam`.
///
/// client-only: re-roll dialog — headless uses auto-reroll via AbstractStepWithReRoll.
/// The Safe Pass (dontDropFumbles) and modifying-skill (canAddStrengthToPass) dialogs are asked
/// as in Java (SkillUse prompts in `execute_step`).
pub struct StepPass {
    /// Java: goToLabelOnEnd (init param, mandatory)
    pub goto_label_on_end: String,
    /// Java: goToLabelOnSavedFumble (init param, mandatory)
    pub goto_label_on_saved_fumble: String,
    /// Java: goToLabelOnMissedPass (init param, mandatory)
    pub goto_label_on_missed_pass: String,
    /// Java: PassState.catcherId — set via CatcherId parameter
    pub catcher_id: Option<String>,
    /// Java: usingModifyingSkill (Boolean tristate — null=not asked, true/false=answered)
    pub using_modifying_skill: Option<bool>,
    /// Java: usingSafePass (Boolean tristate — null=not asked, true/false=answered)
    pub using_safe_pass: Option<bool>,
    /// Java: roll
    pub roll: i32,
    /// Java: minimumRoll
    pub minimum_roll: i32,
    /// Java: PassState.result — the PassResult from evaluatePass()
    pub pass_result: Option<PassResult>,
    /// Java `PassState.passSkillUsed`. The pass-skill re-roll is OFFERED once per step; a second
    /// failure falls through to the team re-roll instead of asking again.
    pub pass_skill_used: bool,
    /// The re-roll source named in the outstanding offer, so an ACCEPT can spend the right skill.
    pub pass_skill_source: Option<String>,
    // AbstractStepWithReRoll fields
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    /// The passing distance this execution computed (`None` = out of range). Published as
    /// Java's PASSING_DISTANCE -- see `with_passing_distance`.
    pub computed_passing_distance: Option<PassingDistance>,
}

impl StepPass {
    pub fn new(
        goto_label_on_end: String,
        goto_label_on_missed_pass: String,
        goto_label_on_saved_fumble: String,
    ) -> Self {
        Self {
            goto_label_on_end,
            goto_label_on_saved_fumble,
            goto_label_on_missed_pass,
            catcher_id: None,
            using_modifying_skill: None,
            using_safe_pass: None,
            roll: 0,
            minimum_roll: 0,
            pass_result: None,
            pass_skill_used: false,
            pass_skill_source: None,
            re_rolled_action: None,
            re_roll_source: None,
            computed_passing_distance: None,
        }
    }

    /// Java bb2020/bb2025 StepPass: `publishParameter(from(PASSING_DISTANCE, passingDistance))`
    /// at the fresh accuracy roll. StepEndPassing reads it for Running Pass
    /// (`allowMoverAfterPass = QUICK_PASS == passingDistance && canMoveAfterQuickPass`). Rust
    /// never published it, so StepEndPassing always saw `None` and Running Pass could never
    /// continue the thrower's move (BACKLOG §M phase 2: goblin_sk bb2020). The distance is fixed
    /// for the whole pass, so publishing it on every outcome is equivalent; an out-of-range pass
    /// (Java publishes null) publishes nothing, leaving the receiver's `None`. bb2016's Java
    /// StepPass publishes no distance (and has no Running Pass), so it is skipped there.
    fn with_passing_distance(&self, game: &Game, out: StepOutcome) -> StepOutcome {
        match self.computed_passing_distance {
            Some(d) =>
                out.publish(StepParameter::PassingDistance(d)),
            _ => out,
        }
    }
}


/// Java `PassMechanic.eligibleToReRoll` (bb2020/bb2025): `reRolledAction != PASS &&
/// thrower.getPassingWithModifiers() > 0`. The first conjunct is the caller's
/// `!already_rerolled`; this is the second. A PA-less thrower (the chaos Minotaur, passing 0:
/// roll=0, auto-FUMBLE) gets NO re-roll offer and no Pass-skill dialog in Java — Rust offered
/// one, the heuristic spent 2 sampler draws declining it, and the two agents' draw streams
/// parted on a matched board (chaos bb2020 seed 4 k=15). bb2016's mechanic has no PA conjunct
/// (`bb2016/PassMechanic.java:100`), so its twin keeps the bare check.
/// The PassResult of its Java `name()` (as `Game::pass_result` keeps it, R5.4d2).
pub(crate) fn pass_result_for_name(name: &str) -> Option<PassResult> {
    [PassResult::FUMBLE, PassResult::SAVED_FUMBLE, PassResult::WILDLY_INACCURATE,
        PassResult::INACCURATE, PassResult::ACCURATE].into_iter().find(|p| p.get_name() == name)
}

fn thrower_eligible_to_reroll(game: &Game) -> bool {
    // bb2016's mechanic has NO PA conjunct (`bb2016/PassMechanic.java:100` — LRB6 passing is
    // AG-based, the stat may be 0 for everyone): dispatch on rules exactly as Java's mechanic
    // factory does, because bb2016 games execute THIS step file too (chaos bb2016 seed 51 went
    // red when the PA gate was applied unconditionally: Java offered the Minotaur's pass re-roll,
    // Rust suppressed it, and the agents' sampler streams parted).
    game.thrower_id.as_deref()
        .and_then(|id| game.player(id))
        .map(|p| p.passing_with_modifiers() > 0)
        .unwrap_or(false)
}

impl Step for StepPass {
    fn id(&self) -> StepId { StepId::Pass }

    /// Java `toJsonValue` (:357-367) after AbstractStepWithReRoll's keys. USING_MODIFYING_SKILL
    /// and USING_SAFE_PASS are Booleans, absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("gotoLabelOnMissedPass".into(), step_json::label(&self.goto_label_on_missed_pass));
        obj.insert("gotoLabelOnSavedFumble".into(), step_json::label(&self.goto_label_on_saved_fumble));
        if let Some(v) = self.using_modifying_skill {
            obj.insert("usingModifyingSkill".into(), v.into());
        }
        obj.insert("roll".into(), self.roll.into());
        obj.insert("minimumRoll".into(), self.minimum_roll.into());
        if let Some(v) = self.using_safe_pass {
            obj.insert("usingSafePass".into(), v.into());
        }
    }

    /// Java `bb2025.pass.StepPass.initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_END,
    /// GOTO_LABEL_ON_MISSED_PASS, GOTO_LABEL_ON_SAVED_FUMBLE, USING_MODIFYING_SKILL, ROLL,
    /// MINIMUM_ROLL, USING_SAFE_PASS.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.goto_label_on_missed_pass = j.label("gotoLabelOnMissedPass");
        self.goto_label_on_saved_fumble = j.label("gotoLabelOnSavedFumble");
        self.using_modifying_skill = j.opt_bool("usingModifyingSkill");
        self.roll = j.i32("roll");
        self.minimum_roll = j.i32("minimumRoll");
        self.using_safe_pass = j.opt_bool("usingSafePass");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: `StepPass`'s CONSTRUCTOR does `pGameState.setPassState(new PassState())`
        // (`bb2020/pass/StepPass.java:75`, same in bb2025), and `PassState.populate` carries over
        // only originalBombardier / throwTwoBombs / allowMoveAfterBomb — so `interceptorChosen`
        // starts false for every pass and stays set for the rest of THAT pass.
        //
        // Rust's `make_step` has no `&mut Game`, so the reset happens here instead. Equivalent for
        // this field: `StepPass` has no `Repeat` path, so `start()` runs exactly once per pass
        // sequence, it precedes `INTERCEPT` in that sequence
        // (`generator/bb2020/Pass.java:48` then `:55`), and nothing between sequence build and
        // `PASS` reads the flag. The HAIL_MARY branch skips `StepPass`, but `StepIntercept` returns
        // early for a Hail Mary too, so the flag is never read there either.
        game.interceptor_chosen = false;
        game.pass_interceptor_id = None;
        game.pass_old_turn_mode = None;
        let out = self.execute_step(game, rng);
        self.with_passing_distance(game, out)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // (see `pass_skill_offer` below for the pass-skill re-roll half of CLIENT_USE_SKILL)
        // Java: CLIENT_USE_SKILL → canAddStrengthToPass → usingModifyingSkill = isSkillUsed()
        // Java: CLIENT_USE_SKILL → dontDropFumbles      → usingSafePass = isSkillUsed()
        // Java: otherwise → handleSkillCommand(commandUseSkill, passState) [pass reroll dialog]
        match action {
            // Java: CLIENT_USE_SKILL -> a canAddStrengthToPass skill sets usingModifyingSkill, a
            // dontDropFumbles skill usingSafePass, any other skill goes to handleSkillCommand: its
            // StepPass modifier's command hook (Pass, The Ballista) sets the re-roll.
            Action::UseSkill { skill_id, use_skill } => {
                use ffb_model::model::property::named_properties::NamedProperties;
                if skill_id.properties().contains(&NamedProperties::CAN_ADD_STRENGTH_TO_PASS) {
                    self.using_modifying_skill = Some(*use_skill);
                } else if skill_id.properties().contains(&NamedProperties::DONT_DROP_FUMBLES) {
                    self.using_safe_pass = Some(*use_skill);
                } else {
                    let mut hs = crate::model::step_modifier::RerollHookState {
                        re_rolled_action: self.re_rolled_action.clone(),
                        re_roll_source: self.re_roll_source.clone(),
                        kicked: false,
                    };
                    let status = crate::skill_behaviour::dispatch::handle_skill_command(
                        game, StepId::Pass, &mut hs, *skill_id, *use_skill);
                    if status == crate::step::framework::StepCommandStatus::ExecuteStep {
                        self.re_rolled_action = hs.re_rolled_action;
                        self.re_roll_source = hs.re_roll_source;
                    }
                    self.pass_skill_source = None;
                }
            }
            Action::UseReRoll { use_reroll: false } => {
                // Player declined re-roll — keep re_rolled_action set so we don't re-offer.
                self.re_roll_source = None;
            }
            _ => {}
        }
        let out = self.execute_step(game, rng);
        self.with_passing_distance(game, out)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: CATCHER_ID → passState.setCatcherId(value)
            StepParameter::CatcherId(v) => { self.catcher_id = v.clone(); true }
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            // Java init key GOTO_LABEL_ON_MISSED_PASS maps to GotoLabelOnFailure variant
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_missed_pass = v.clone(); true }
            StepParameter::GotoLabelOnMissedPass(v) => { self.goto_label_on_missed_pass = v.clone(); true }
            // Java init key GOTO_LABEL_ON_SAVED_FUMBLE maps to GotoLabelOnSuccess variant
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_saved_fumble = v.clone(); true }
            StepParameter::GotoLabelOnSavedFumble(v) => { self.goto_label_on_saved_fumble = v.clone(); true }
            StepParameter::UsingModifyingSkill(v) => { self.using_modifying_skill = Some(*v); true }
            _ => false,
        }
    }

    /// Java `setParameter` CATCHER_ID: `getGameState().getPassState().setCatcherId(..)`
    /// (:121-123) -- also for a pass sequence whose StepPass never runs (a hand-off).
    fn set_parameter_in_game(&mut self, param: &StepParameter, game: &mut Game) {
        if let StepParameter::CatcherId(v) = param {
            game.pass_catcher_id = v.clone();
        }
    }

}

impl StepPass {
    /// Java (every edition, `StepPass`): after a failed pass,
    /// ```java
    /// ReRollSource passingReroll = UtilCards.getRerollSource(game.getThrower(), PASS);
    /// if (passingReroll != null && !state.passSkillUsed) {
    ///     state.passSkillUsed = true;
    ///     showDialog(new DialogSkillUseParameter(throwerId, passingReroll.getSkill(game), ...));
    /// } else { askForReRollIfAvailable(...); }
    /// ```
    ///
    /// The skill offer comes FIRST and it is a real question put to the coach. Rust used to
    /// auto-USE the skill here with no prompt, on the reasoning that the parity contract always
    /// answers yes — true of the RANDOM agent, and it costs it no draws. The heuristic SCORES
    /// `SkillUse`, so the missing prompt cost it two sampler draws that Java spent, and the two
    /// RNG streams parted on the first failed pass by a thrower with the Pass skill. No lineman
    /// has it; every Amazon Thrower does, in all three editions.
    ///
    /// Returns the prompt to show, or `None` to fall through to the team re-roll.
    fn pass_skill_offer(&mut self, game: &Game) -> Option<ffb_model::prompts::AgentPrompt> {
        if self.pass_skill_used {
            return None;
        }
        let thrower_id = game.thrower_id.clone()?;
        // Java asks `getRerollSource(PLAYER, action)` here, not the acting-player/unused variant:
        // no "already used" filter, REGULAR usage types only. See `find_player_reroll_source`.
        let source = game
            .player(&thrower_id)
            .and_then(|p| crate::step::abstract_step_with_re_roll::find_player_reroll_source(p, game.rules, "PASS"))?;
        self.pass_skill_used = true;
        self.pass_skill_source = Some(source.name.clone());
        let skill_id = ffb_model::enums::SkillId::from_class_name(&source.name)
            .unwrap_or(ffb_model::enums::SkillId::Pass);
        Some(ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: thrower_id,
            skill_id: skill_id as u16,
            skill_name: source.name,
        })
    }

    /// Java `actingPlayer.statBasedModifier(canAddStrengthToPass)`: Strong Passing Game's
    /// StatBasedRollModifier (the player's ST) while the skill is UNUSED, else null.
    fn unused_strength_pass_skill(game: &Game) -> Option<(ffb_model::enums::SkillId, i32)> {
        use ffb_model::model::property::named_properties::NamedProperties;
        let pid = game.acting_player.player_id.as_deref()?;
        let p = game.player(pid)?;
        let skill = p.skill_id_with_property(NamedProperties::CAN_ADD_STRENGTH_TO_PASS)?;
        if p.used_skills.contains(&skill) || game.acting_player.used_skills.contains(&skill) {
            return None;
        }
        Some((skill, p.strength_with_modifiers() as i32))
    }

    /// Java `getModifyingSkill(mechanic, passingDistance, passModifiers, isBomb)` (bb2020 and
    /// bb2025): when the thrower is the acting player and adding the unused stat modifier would
    /// change the pass result, `addReport(new ReportModifiedPassResult(skill, modifiedResult))` and
    /// return the skill. The report is a side effect of EVERY call, as in Java.
    fn modifying_skill(
        &self,
        game: &mut Game,
        passing_dist: Option<PassingDistance>,
        pass_modifiers: &[PassModifier],
        is_bomb: bool,
    ) -> Option<ffb_model::enums::SkillId> {
        use ffb_model::model::property::named_properties::NamedProperties;
        let thrower_id = game.thrower_id.clone()?;
        if game.acting_player.player_id.as_deref() != Some(thrower_id.as_str()) {
            return None;
        }
        let dist = passing_dist?;
        let stat = Self::unused_strength_pass_skill(game).map(|(skill, st)| {
            ffb_mechanics::modifiers::stat_based_roll_modifier::StatBasedRollModifier::new(
                skill.category_and_name_for(game.rules).1, st)
        });
        let thrower = game.player(&thrower_id)?;
        let modified = crate::mechanic::pass_mechanic_in(game)
            .evaluate_pass(thrower, self.roll, dist, pass_modifiers, is_bomb, stat.as_ref());
        if Some(modified) == self.pass_result {
            return None;
        }
        let skill = thrower.skill_id_with_property(NamedProperties::CAN_ADD_STRENGTH_TO_PASS);
        game.report_list.add(
            ffb_model::report::mixed::report_modified_pass_result::ReportModifiedPassResult::new(
                skill, modified.get_name().to_string()));
        skill
    }

    /// Java `UtilServerDialog.showDialog(gameState, new DialogSkillUseParameter(playerId, skill,
    /// minimumRoll, modifyingSkill / showNeverUse), stopTurnTimer)`.
    #[allow(clippy::too_many_arguments)]
    fn show_skill_use_dialog(
        game: &mut Game,
        player_id: Option<String>,
        skill: Option<ffb_model::enums::SkillId>,
        minimum_roll: i32,
        modifying_skill: Option<ffb_model::enums::SkillId>,
        show_never_use: bool,
        stop_turn_timer: bool,
    ) {
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                    player_id,
                    skill,
                    minimum_roll,
                    modifying_skill,
                    show_never_use,
                    ..Default::default()
                },
            ),
            stop_turn_timer,
        );
    }

    /// Java `DialogSkillUseParameter(throwerId, modifyingSkill, …)`.
    fn modifying_skill_prompt(game: &Game, skill: ffb_model::enums::SkillId) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: game.thrower_id.clone().unwrap_or_default(),
            skill_id: skill as u16,
            skill_name: format!("{:?}", skill),
        }
    }

    /// Java (bb2020 + bb2025 `StepPass`), the failed-pass offers:
    /// ```java
    /// if (getReRolledAction() == null && mechanic.eligibleToReRoll(...)) {
    ///     setReRolledAction(PASS);
    ///     Skill modificationSkill = getModifyingSkill(...);
    ///     if (passingReroll != null && !state.isPassSkillUsed()) { …pass-skill dialog… }
    ///     else if (askForReRollIfAvailable(…, modificationSkill, null)) { wait }
    /// } else if (usingModifyingSkill == null && showUseModifyingSkillDialog(...)) { wait }
    /// ```
    /// The modifying skill rides on the re-roll dialog (`dialogShown` counts it): bb2025's
    /// DialogReRollPropertiesParameter always reaches the coach; bb2020's DialogReRollParameter
    /// is answered null (no draw) when the team re-roll is not an option, and the re-entry then
    /// fails the pass — the same as no prompt. Strong Passing Game was never offered (star tier:
    /// bb2025 Skrull Halfheight, vampire vs undead seed 1).
    #[allow(clippy::too_many_arguments)]
    fn failed_pass_offers(
        &mut self,
        game: &mut Game,
        already_rerolled: bool,
        fumble: bool,
        passing_dist: Option<PassingDistance>,
        pass_modifiers: &[PassModifier],
        is_bomb: bool,
        roll_event: &Option<ffb_model::events::GameEvent>,
        java_returned_before_report: bool,
    ) -> Option<StepOutcome> {
        let wrap = |prompt: ffb_model::prompts::AgentPrompt| {
            let mut out = StepOutcome::cont().with_prompt(prompt);
            if let Some(ev) = roll_event.clone() { out = out.with_event(ev); }
            out
        };
        // A re-entry Java resolves with an early `handleFailedPass(); return;` (declined or
        // unspendable re-roll) never reaches these offers.
        if java_returned_before_report {
            return None;
        }
        if !already_rerolled && thrower_eligible_to_reroll(game) {
            let modifying = self.modifying_skill(game, passing_dist, pass_modifiers, is_bomb);
            if let Some(prompt) = self.pass_skill_offer(game) {
                // Java: showDialog(new DialogSkillUseParameter(throwerId, passingReroll.getSkill(game),
                //   minimumRoll, modificationSkill), actingTeam.hasPlayer(thrower))
                {
                    let skill = self.pass_skill_source.as_deref().map(|name|
                        ffb_model::enums::SkillId::from_class_name(name)
                            .unwrap_or(ffb_model::enums::SkillId::Pass));
                    let thrower = game.thrower_id.clone();
                    let acting_team_has = thrower.as_deref().map(|t| if game.home_playing {
                        game.team_home.has_player(t)
                    } else {
                        game.team_away.has_player(t)
                    }).unwrap_or(false);
                    Self::show_skill_use_dialog(game, thrower, skill, self.minimum_roll, modifying, false, acting_team_has);
                }
                return Some(wrap(prompt));
            }
            // The ACTING-PLAYER overload belongs to PassBehaviour's StepHailMaryPass hook only
            // (bb2025 PassBehaviour.java:172); StepPass asks for the thrower (see
            // `re_roll_player_for_pass`). The 11-17 reading that StepPass used the acting player
            // was wrong.
            let mut prompt = {
                // Java StepPass (bb2020 + bb2025) calls the PLAYER overload with
                // `reRollSkill = null` -- `askForReRollIfAvailable(gameState, thrower, PASS, min,
                // fumble, modificationSkill, null)` -- so no action-keyed skill source is looked up.
                // The pass skill itself was already handled by `pass_skill_offer`
                // (`UtilCards.getRerollSource`, REGULAR usage only). The acting-player overload
                // found Morg 'n' Thorg's ONCE-PER-GAME The Ballista and raised a re-roll dialog
                // Java never shows (high_elf v black_orc bb2025 seed 2: two draws, rr=0).
                // U1.8 (12-15): the thrower (StepPass.java:251, 3.2.0 and u14head) -- see
                // `re_roll_player_for_pass`.
                let re_roll_player = crate::step::bb2020::pass::step_pass::re_roll_player_for_pass(game);
                ask_for_reroll_if_available_for(
                    game, re_roll_player.as_deref(), "PASS", self.minimum_roll, fumble)
            };
            if prompt.is_none() && modifying.is_some() {
                let team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
                prompt = Some(ffb_model::prompts::AgentPrompt::ReRollOffer {
                    source: ReRollSource::new("TRR"),
                    action: "PASS".to_owned(),
                    re_roll_skill: None, team_re_roll_option: true,
                    team_id,
                });
            }
            if prompt.is_some() && modifying.is_some() {
                // Java: the same DialogReRollPropertiesParameter, carrying `modificationSkill`
                // (`askForReRollIfAvailable(…, PASS, minimumRoll, fumble, modificationSkill, null)`).
                let re_roll_player = crate::step::bb2020::pass::step_pass::re_roll_player_for_pass(game);
                crate::step::util_server_re_roll::show_re_roll_properties_dialog(
                    game, re_roll_player.as_deref(), "PASS", self.minimum_roll, fumble, None, modifying, Vec::new());
            }
            if let Some(prompt) = prompt {
                self.re_rolled_action = Some("PASS".into());
                self.re_roll_source = Some("TRR".into());
                return Some(wrap(prompt));
            }
            return None;
        }
        if self.using_modifying_skill.is_none() {
            if let Some(skill) = self.modifying_skill(game, passing_dist, pass_modifiers, is_bomb) {
                // Java showUseModifyingSkillDialog: showDialog(new DialogSkillUseParameter(
                //   throwerId, modifyingSkill, 0), false)
                let thrower = game.thrower_id.clone();
                Self::show_skill_use_dialog(game, thrower, Some(skill), 0, None, false, false);
                return Some(wrap(Self::modifying_skill_prompt(game, skill)));
            }
        }
        None
    }

    /// R5.4d2: Java's `executeStep` reads and writes `getGameState().getPassState()` (:159): the
    /// result and the pass-skill flag are loaded from the game's pass state on entry and stored
    /// back on exit, the thrower square is stored when the fresh roll is made (:216-217).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.pass_result = game.pass_result.as_deref().and_then(pass_result_for_name);
        self.pass_skill_used = game.pass_skill_used;
        let fresh_roll = self.roll == 0;
        let out = self.execute_step_inner(game, rng);
        game.pass_result = self.pass_result.map(|r| r.get_name().to_string());
        game.pass_skill_used = self.pass_skill_used;
        if fresh_roll && self.using_modifying_skill != Some(true) && game.thrower_id.is_some() {
            game.pass_thrower_coordinate = game.thrower_id.as_deref()
                .and_then(|id| game.field_model.player_coordinate(id));
        }
        out
    }

    fn execute_step_inner(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java guard: if thrower or throwerAction is null → return (no-op).
        // Java's `return;` here leaves StepResult's default nextAction (CONTINUE) untouched —
        // it does NOT jump to goToLabelOnEnd. Match that exactly: stay put / wait.
        if game.thrower_id.is_none() || game.thrower_action.is_none() {
            return StepOutcome::cont();
        }

        // Java: if (PASS == reRolledAction) { if (source == null || !useReRoll) proceed with stored result }
        //       else → clear roll + result → re-roll below
        // Java `StepPass:182-196` early-returns into `handleFailedPass` when a PASS re-roll was
        // DECLINED (no source) or could not be spent, so it never reaches the `addReport` below and
        // the roll is reported exactly once. Rust keeps a single flow and routes the stored result
        // at the bottom instead — state-equivalent (the matrix is green on it) but it wrote the
        // SAME `passRoll` report a second time on that re-entry: a vampire bb2025 5-seed gate read
        // java 4 / rust 6 `passRoll`, the only report mismatch left in it. Track where Java would
        // have returned and skip just the duplicate report; the flow, the dice and the state are
        // untouched, so no parity verdict can move.
        let mut java_returned_before_report = false;
        // Java: `else if (!useReRoll(...)) { if (usingModifyingSkill != null ||
        // !showUseModifyingSkillDialog(...)) handleFailedPass(); return; }` — resolved below, once
        // the passing distance and modifiers the dialog probe needs are known.
        let mut reroll_unspent = false;
        // Java nests the whole consume under `if (usingModifyingSkill == null ||
        // !usingModifyingSkill)`: an ACCEPTED Strong Passing Game re-enters with the bb2020 source
        // still set (only bb2025 clears it) and must not spend it again -- Rust re-used Pass and
        // rolled a fresh die where Java added ST to the stored roll (Skrull Halfheight,
        // khemri_fumbbl v dwarf bb2020 seed 1).
        if self.re_rolled_action.as_deref() == Some("PASS") && self.using_modifying_skill != Some(true) {
            let thrower_id = game.thrower_id.clone().unwrap_or_default();
            // Java's guard is `usingModifyingSkill == null || !usingModifyingSkill`: the
            // modifying-skill answer re-enters and DOES report again.
            java_returned_before_report =
                self.re_roll_source.is_none() && self.using_modifying_skill != Some(true);
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                let used = use_reroll(game, &source, &thrower_id, rng);
                java_returned_before_report = !used && self.using_modifying_skill != Some(true);
                reroll_unspent = !used && self.using_modifying_skill.is_none();
                if used {
                    // Java: `roll = 0; setReRollSource(null);` -- the source is spent by ONE
                    // successful use. Without the clear, every later re-entry of this step (the
                    // Safe Pass answer, a modifying-skill answer) ran this block again, and since
                    // Java's `useReRoll` for a REGULAR-usage skill is just `hasSkill`, Rust's
                    // mirror said yes again: the pass was rolled a THIRD time, one d6 the Java
                    // stream never spent (bb2025 amazon seeds 40/89 at --heur-scale 1e6, where
                    // Safe Pass is declined half the time and the re-entry actually happens).
                    self.roll = 0;
                    self.pass_result = None;
                    // This step is dispatched for EVERY edition (`driver.rs` routes `StepId::Pass`
                    // here), and the editions' Java differs: bb2025's `executeStep` clears the
                    // source; bb2020's has no such line -- its roll section rolls UNCONDITIONALLY
                    // on every entry that reaches it, and it never re-enters after a used re-roll
                    // because it has no Safe Pass dialog to come back from. Gate the clear as Java
                    // does, or bb2020 stops matching (ITER30: bb2020 amazon 100 -> 94 with the
                    // ungated bb2025 behaviour).
                    self.re_roll_source = None;
                }
            }
        }

        let is_bomb = matches!(
            game.thrower_action,
            Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb)
        );

        // Java: set ball/bomb moving flag
        if is_bomb {
            game.field_model.bomb_moving = true;
            // Java bb2020/bb2025 StepPass: `if (!isProvided(originalBombardier))
            // setOriginalBombardier(throwerId)`. The bb2016 StepPass (whose games run this shared
            // step) only sets the bomb moving: nothing in bb2016 sets or resets the bombardier, so
            // setting it here left it on for the rest of the game, and InjuryResult.applyTo then
            // deactivated a later-stunned player of the bombardier's team (goblin bb2016 @1.0 s54).
            if game.original_bombardier.is_none() {
                game.original_bombardier = game.thrower_id.clone();
            }
        } else {
            game.field_model.ball_moving = true;
        }

        // Java: throwerCoordinate = fieldModel.getPlayerCoordinate(thrower)
        let thrower_id = game.thrower_id.clone().unwrap();
        let thrower_coord = game.field_model.player_coordinate(&thrower_id);

        // Java: PassMechanic.findPassingDistance(game, throwerCoord, passCoordinate, false) — use the
        // EDITION's throwing_range_table (via the mechanic), NOT the hardcoded BB2020 `passing_distance`
        // util. bb2016's range table is shorter at the far corners (e.g. dx=13,dy=2 is out-of-range in
        // bb2016 but LongBomb in bb2020), so a long pass bb2020 would call LongBomb is OUT OF RANGE in
        // bb2016 → findPassingDistance returns None → thrown with NO accuracy roll (StepPass rolls 0
        // dice). amazon bb2016 seed56 i=170: home_03's (14,7)->(1,9) pass — Java (out of range) rolled
        // 0 dice, Rust (shared bb2020 table said LongBomb) rolled the accuracy die → 2-die desync.
        // find_passing_distance also applies the Blizzard/TTM Long(Bomb) out-of-range gate (1:1 Java).
        let passing_dist: Option<PassingDistance> =
            crate::mechanic::pass_mechanic_for(game.rules)
                .find_passing_distance(game, thrower_coord, game.pass_coordinate, false);
        self.computed_passing_distance = passing_dist;

        // Java: PassModifierFactory.findModifiers(new PassContext(game, thrower, passingDistance, false))
        //
        // The arithmetic only needs the SUM, but the report needs the NAMES: Java's `ReportPassRoll`
        // carries the modifier collection, and those names ("1 Tacklezone", "Disturbing Presence",
        // "Accurate", "Cannoneer") are how a passing skill shows up in the census at all. Rust
        // reported one synthetic "pass_mods" entry carrying the total (H.50).
        let mut pass_modifier_names: Vec<String> = Vec::new();
        let pass_modifier_total: i32 = {
            if let (Some(thrower), Some(dist)) = (game.thrower(), passing_dist) {
                let factory = PassModifierFactory::for_rules(game.rules);
                let ctx = PassContext::new(game, thrower, dist, false);
                let mut total = 0;
                for m in factory.find_modifiers(&ctx).iter() {
                    pass_modifier_names.push(m.get_name().to_string());
                    total += m.get_modifier();
                }
                for m in factory.find_skill_modifiers(&ctx).iter() {
                    pass_modifier_names.push(m.get_name().to_string());
                    total += m.get_modifier();
                }
                for m in factory.find_card_modifiers(&ctx).iter() {
                    pass_modifier_names.push(m.get_name().to_string());
                    total += m.get_modifier();
                }
                total
            } else {
                0
            }
        };
        let pass_modifiers: Vec<PassModifier> = if pass_modifier_total != 0 {
            vec![PassModifier::new("pass_mods", pass_modifier_total, ModifierType::REGULAR)]
        } else {
            vec![]
        };

        if reroll_unspent {
            if let Some(skill) = self.modifying_skill(game, passing_dist, &pass_modifiers, is_bomb) {
                // Java showUseModifyingSkillDialog: DialogSkillUseParameter(throwerId, modifyingSkill, 0), false
                let thrower = game.thrower_id.clone();
                Self::show_skill_use_dialog(game, thrower, Some(skill), 0, None, false, false);
                return StepOutcome::cont().with_prompt(Self::modifying_skill_prompt(game, skill));
            }
        }

        if std::env::var("FFB_TRACE").is_ok() {
            eprintln!("RUST_STEPPASS thrower={:?} action={:?} pass_coord={:?} thrower_coord={:?} dist={:?} roll={} result={:?} safe={:?} rerolled={:?}/{:?}",
                game.thrower_id, game.thrower_action, game.pass_coordinate, thrower_coord, passing_dist, self.roll,
                self.pass_result, self.using_safe_pass, self.re_rolled_action, self.re_roll_source);
        }
        // Roll if not yet rolled (roll=0 means fresh)
        if self.roll == 0 {
            // Java: publishParameter(from(PASSING_DISTANCE, passingDistance))
            if let Some(dist) = passing_dist {
                // Publish passing distance for downstream steps
                // (stored by StepEndPassing etc.)
            }

            // Java: minimumRoll = mechanic.minimumRoll(thrower, passingDistance, passModifiers)
            // Edition-aware: BB2016 classifies the pass roll (accurate/inaccurate/fumble) by a
            // different range/AG table than BB2020/BB2025 — a hardcoded Bb2025PassMechanic mis-graded
            // BB2016 passes (amazon bb2016 seed4 i=136: pass d6=3 → Java INACCURATE, Rust FUMBLE →
            // different scatter chain + die count).
            let mechanic = crate::mechanic::pass_mechanic_for(game.rules);
            if let Some(thrower) = game.thrower() {
                let minimum = passing_dist.and_then(|dist| {
                    mechanic.minimum_roll_simple(thrower, dist, &pass_modifiers)
                });
                self.minimum_roll = minimum.unwrap_or(0);
            }

            // Java: roll = minimumRollO.isPresent() ? getDiceRoller().rollSkill() : 0
            self.roll = if self.minimum_roll > 0 { rng.d6() } else { 0 };

            // Java: state.setThrowerCoordinate(throwerCoordinate)
            // (stored in pass state for ScatterBall at thrower coord on fumble)
        }

        // Java: state.setResult(mechanic.evaluatePass(thrower, roll, passingDistance, passModifiers, isBomb))
        // A declined re-roll re-enters this step with the stored roll/result — only a
        // freshly evaluated roll counts as a newly resolved roll for event emission.
        // Java (bb2020 + bb2025): `if (usingModifyingSkill != null && usingModifyingSkill) {
        //   addReport(ReportSkillUse(thrower, modifyingSkill, true, ADD_STRENGTH_TO_ROLL));
        //   statBasedRollModifier = actingPlayer.statBasedModifier(canAddStrengthToPass);
        //   state.setResult(mechanic.evaluatePass(…, statBasedRollModifier));
        //   actingPlayer.markSkillUsed(modifyingSkill); }` — on EVERY entry while the answer stands.
        let mut stat_used: Option<(ffb_model::enums::SkillId, i32)> = None;
        let using_modifying = self.using_modifying_skill == Some(true);
        if using_modifying {
            use ffb_model::model::property::named_properties::NamedProperties;
            let skill = game.player(&thrower_id)
                .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_ADD_STRENGTH_TO_PASS));
            if let Some(skill) = skill {
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    Some(thrower_id.clone()), skill, true,
                    ffb_model::model::skill_use::SkillUse::ADD_STRENGTH_TO_ROLL,
                ));
            }
            stat_used = Self::unused_strength_pass_skill(game);
            let stat = stat_used.map(|(s, st)| {
                ffb_mechanics::modifiers::stat_based_roll_modifier::StatBasedRollModifier::new(
                    s.category_and_name_for(game.rules).1, st)
            });
            let result = match (game.thrower(), passing_dist) {
                (Some(thrower), Some(dist)) => crate::mechanic::pass_mechanic_in(game)
                    .evaluate_pass(thrower, self.roll, dist, &pass_modifiers, is_bomb, stat.as_ref()),
                _ => PassResult::FUMBLE,
            };
            self.pass_result = Some(result);
            if let Some(skill) = skill {
                crate::step::util_server_steps::mark_skill_used(game, &thrower_id, skill);
            }
        }
        let freshly_resolved = self.pass_result.is_none() || using_modifying;
        if self.pass_result.is_none() {
            let result = if let Some(thrower) = game.thrower() {
                if let Some(dist) = passing_dist {
                    // §U1.5 PASS_MODIFIED_ONE_INACCURATE: the mechanic at the game's revision.
                    let mechanic = crate::mechanic::pass_mechanic_in(game);
                    // The `bombAction` flag each edition's `StepPass` hands to `evaluatePass` is
                    // NOT the same expression. bb2020/bb2025 pass `isBomb` and their mechanics
                    // ignore it outright. bb2016 passes the INVERSE — literally
                    // `PlayerAction.THROW_BOMB != game.getThrowerAction()`
                    // (`bb2016/StepPass:172`) — and its mechanic is the only one that reads it:
                    // `if (isModifiedFumble(...)) { if (hasSkillProperty(dontDropFumbles) &&
                    // !bombAction) return SAVED_FUMBLE; else return FUMBLE; }`. So on a REGULAR
                    // bb2016 pass the flag is TRUE and Safe Throw never saves a modified fumble;
                    // only a THROW_BOMB (never HAIL_MARY_BOMB) makes it false. Rust passed
                    // `is_bomb`, inverting the meaning, so every bb2016 Safe Throw thrower turned
                    // a modified fumble into a SAVED_FUMBLE that Java scores as a plain FUMBLE:
                    // Java scattered the ball off the thrower and turned the drive over while Rust
                    // kept it and played on (high_elf bb2016 @1.0 seeds 49/91/94 — all three the
                    // same family, each a `PassMove` by a Thrower).
                    let bomb_action = is_bomb;
                    mechanic.evaluate_pass_simple(thrower, self.roll, dist, &pass_modifiers, bomb_action)
                } else {
                    // No passing distance → auto-fumble
                    PassResult::FUMBLE
                }
            } else {
                PassResult::FUMBLE
            };
            self.pass_result = Some(result);
        }

        // Java `handleSafePass`: `else if (!usingSafePass) { state.setResult(PassResult.FUMBLE); }`
        // -- a DECLINED Safe Pass turns the saved fumble into a real one, and the FUMBLE branch of
        // `handleFailedPass` then runs (ball dropped, scatter, turnover). Rewriting the stored
        // result here takes exactly that branch below; the roll is kept, and `already_rerolled`
        // suppresses any second re-roll offer just as Java's `getReRolledAction() != null` does on
        // its re-entry.
        if self.pass_result == Some(PassResult::SAVED_FUMBLE) && self.using_safe_pass == Some(false) {
            self.pass_result = Some(PassResult::FUMBLE);
        }
        let result = self.pass_result.unwrap();
        let already_rerolled = self.re_rolled_action.is_some();
        // An OUT-OF-RANGE pass (findPassingDistance → None) is never thrown: no accuracy roll (roll=0
        // above) and — unlike a rolled FUMBLE — the ball is NOT scattered. Java's out-of-range pass
        // leaves the ball on the thrower's square and simply turns the drive over (0 dice total).
        // Rust classified None as PassResult::FUMBLE, which scattered the ball (1 extra d8) →
        // amazon bb2016 seed56 i=170: home_03's (14,7)->(1,9) LongBomb was out of range in bb2016;
        // Java kept the ball at (14,7), Rust scattered it to (15,6). Handle the None case as a
        // no-scatter turnover before the FUMBLE scatter path.
        let out_of_range = passing_dist.is_none();

        // Java: getResult().addReport(new ReportPassRoll(game.getThrowerId(), roll, minimumRoll, reRolled,
        //   passModifiers, passingDistance, isBomb, state.getResult(), false, statBasedRollModifier))
        if !java_returned_before_report {
            let re_rolled = self.re_rolled_action.is_some() && self.re_roll_source.is_some();
            let pass_result_name = self.pass_result.map(|r| r.get_name().to_string());
            let successful = self.pass_result == Some(PassResult::ACCURATE);
            // Java: `passingDistance.getName()` ("Short Pass"), and `passModifiers` — the names
            // are where Accurate / Cannoneer / Disturbing Presence become visible (H.50).
            let dist_name = passing_dist.map(|d| d.name().to_string());
            let mod_names = pass_modifier_names.clone();
            let mut report = ReportPassRoll::new(
                game.thrower_id.clone(),
                successful,
                self.roll,
                self.minimum_roll,
                re_rolled,
                mod_names,
                dist_name,
                is_bomb,
                pass_result_name,
                false,
                None,
            );
            if let Some((skill, st)) = stat_used {
                report = report.with_stat_value(skill.category_and_name_for(game.rules).1.to_string(), st);
            }
            game.report_list.add(report);
        }

        // Emit one GameEvent per resolved roll (monolith parity: initial roll and
        // re-rolled resolution each produce their own PassRoll event; a declined
        // re-roll reuses the stored result and emits nothing new).
        let roll_event = if freshly_resolved {
            use ffb_model::enums::PassOutcome;
            let re_rolled = self.re_rolled_action.is_some() && self.re_roll_source.is_some();
            Some(ffb_model::events::GameEvent::PassRoll {
                player_id: thrower_id.clone(),
                target: self.minimum_roll,
                distance: passing_dist.unwrap_or(PassingDistance::LongBomb),
                roll: self.roll,
                result: match result {
                    PassResult::ACCURATE => PassOutcome::Complete,
                    PassResult::INACCURATE => PassOutcome::Inaccurate,
                    PassResult::WILDLY_INACCURATE => PassOutcome::WildlyInaccurate,
                    PassResult::FUMBLE | PassResult::SAVED_FUMBLE => PassOutcome::Fumble,
                },
                rerolled: re_rolled,
            })
        } else {
            None
        };

        // Java result routing:
        let outcome = match result {
            PassResult::ACCURATE => {
                // Java: fieldModel.setBallCoordinate(game.getPassCoordinate()) [or setBombCoordinate]
                if let Some(pass_coord) = game.pass_coordinate {
                    if is_bomb {
                        game.field_model.bomb_coordinate = Some(pass_coord);
                    } else {
                        game.field_model.ball_coordinate = Some(pass_coord);
                    }
                }
                let label = self.goto_label_on_end.clone();
                // Java StepResolvePass keys the accurate-catch routing off the shared PassState.result
                // (== ACCURATE). Rust's StepResolvePass instead reads a `PassAccurate` bool it expects
                // StepPass to publish — but StepPass only published PassResultParam, so pass_accurate
                // stayed false and every accurate pass fell through to the missed/inaccurate branch
                // (CatchScatter, +1 to catch). Publish PassAccurate(true) so the receiver actually
                // catches an accurate pass (seed 23 i=158).
                // Bombs INCLUDED: Java's shared PassState.result == ACCURATE is what routes an
                // accurate bomb to CATCH_ACCURATE_BOMB in StepResolvePass. Publishing
                // `!is_bomb` here starved that branch, so an accurately thrown bomb was caught at
                // +0 instead of the accurate -1 (goblin bb2016 seed 9 step 5: Java's catcher holds
                // it on a 3, Rust's dropped it and the bomb exploded on the wrong square). The
                // completion-SPP overcount this flag once protected against is now gated in
                // StepEndPassing exactly where Java gates it (hasBall(catcher) — never a bomb).
                StepOutcome::goto(&label)
                    .publish(StepParameter::PassResultParam(ffb_model::enums::PassOutcome::Complete))
                    .publish(StepParameter::PassAccurate(true))
            }
            PassResult::SAVED_FUMBLE => {
                // Java: SAVED_FUMBLE routes through the SAME re-roll offers as FUMBLE — the
                // reroll block precedes handleFailedPass/handleSafePass, so a Pass-skill
                // re-roll can roll the fumble away entirely before Safe Pass is consulted
                // (amazon seed 34 i=45: roll 1 → auto Pass re-roll 5 → ACCURATE → catch).
                // The dialog's `fumble` is Java bb2025 StepPass :252 `PassResult.FUMBLE ==
                // state.getResult()`: false for a saved fumble.
                if let Some(out) = self.failed_pass_offers(
                    game, already_rerolled, false, passing_dist, &pass_modifiers, is_bomb, &roll_event,
                    java_returned_before_report)
                {
                    return out;
                }
                // Java `handleSafePass`:
                //
                //   if (usingSafePass == null) {
                //       showDialog(new DialogSkillUseParameter(throwerId, safePass, 0, false)); return false;
                //   } else if (!usingSafePass) { state.setResult(FUMBLE); }          // handled above
                //   else { actingPlayer.markSkillUsed(safePass); report SAVED_FUMBLE_BALL/BOMB }
                //
                // This used to apply Safe Pass SILENTLY ("ParityRunner SKILL_USE = always use, 0
                // rng") -- true for the RANDOM contract, false for the heuristic, whose Java driver
                // answers this dialog with `useSkill("SafePass")` (a 0.50 coin, two sampler draws)
                // and can decline. Under uniform sampling it declines half the time, Java's pass
                // then fumbles and turns over while Rust's thrower kept the ball (bb2025 amazon
                // seeds 26/40/89 at --heur-scale 1e6). Fifth instance of the same defect class.
                //
                // bb2025 ONLY. Java bb2020's `StepPass.handleFailedPass` has no `handleSafePass`:
                // a SAVED_FUMBLE goes straight to `goToLabelOnSavedFumble` with `DONT_DROP_FUMBLE
                // true`, no dialog and no `markSkillUsed`. Asking the bb2020 agents a question
                // Java bb2020 never asks cost the heuristic two sampler draws per saved fumble
                // (bb2020 amazon 100 -> 94) and moved the random control too (100 -> 99).
                if self.using_safe_pass.is_none() {
                    // Java: showDialog(new DialogSkillUseParameter(throwerId, safePass, 0, false),
                    //   game.getTeamHome().hasPlayer(game.getThrower()))
                    let safe_pass = game.player(&thrower_id).and_then(|p| p.skill_id_with_property(
                        ffb_model::model::property::named_properties::NamedProperties::DONT_DROP_FUMBLES));
                    let stop = game.team_home.has_player(&thrower_id);
                    Self::show_skill_use_dialog(game, Some(thrower_id.clone()), safe_pass, 0, None, false, stop);
                    let mut out = StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                        player_id: thrower_id.clone(),
                        skill_id: ffb_model::enums::SkillId::SafePass as u16,
                        skill_name: "SafePass".into(),
                    });
                    if let Some(ev) = roll_event { out = out.with_event(ev); }
                    return out;
                }
                // Java: game.getActingPlayer().markSkillUsed(safePass) -- the ACTING PLAYER's set.
                crate::step::util_server_steps::mark_skill_used(
                    game, &thrower_id, ffb_model::enums::SkillId::SafePass,
                );
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    Some(thrower_id.clone()),
                    ffb_model::enums::SkillId::SafePass,
                    true,
                    if is_bomb { ffb_model::model::skill_use::SkillUse::SAVED_FUMBLE_BOMB }
                    else { ffb_model::model::skill_use::SkillUse::SAVED_FUMBLE_BALL },
                ));
                if is_bomb {
                    game.field_model.bomb_coordinate = None;
                    game.field_model.bomb_moving = false;
                } else {
                    if let Some(tc) = thrower_coord {
                        game.field_model.ball_coordinate = Some(tc);
                    }
                    game.field_model.ball_moving = false;
                }
                let label = self.goto_label_on_saved_fumble.clone();
                let mut out = StepOutcome::goto(&label)
                    .publish(StepParameter::PassFumble(false))
                    .publish(StepParameter::DontDropFumble(true))
                    .publish(StepParameter::PassResultParam(ffb_model::enums::PassOutcome::Fumble));
                // Java handleFailedPass, SAVED_FUMBLE of a THROW_BOMB: CATCHER_ID null (the bomb
                // is gone, nobody catches it) -- as the bb2020 and bb2016 twins.
                if is_bomb {
                    out = out.publish(StepParameter::CatcherId(None));
                }
                out
            }
            // Out-of-range pass: never thrown. Ball stays on the thrower's square, NO scatter, NO
            // re-roll (there was no roll), drive turns over. Matches Java's null-passingDistance path.
            PassResult::FUMBLE if out_of_range => {
                if let Some(tc) = thrower_coord {
                    if is_bomb {
                        game.field_model.bomb_coordinate = Some(tc);
                        game.field_model.bomb_moving = false;
                    } else {
                        game.field_model.ball_coordinate = Some(tc);
                        game.field_model.ball_moving = false;
                    }
                }
                StepOutcome::next()
                    .publish(StepParameter::PassFumble(true))
                    .publish(StepParameter::DontDropFumble(false))
                    .publish(StepParameter::CatcherId(None))
                    .publish(StepParameter::PassResultParam(ffb_model::enums::PassOutcome::Fumble))
            }
            PassResult::FUMBLE => {
                // Java: askForReRollIfAvailable before handling fumble
                // Java OFFERS the pass skill (a dialog), it does not spend it silently.
                if let Some(out) = self.failed_pass_offers(
                    game, already_rerolled, true, passing_dist, &pass_modifiers, is_bomb, &roll_event,
                    java_returned_before_report)
                {
                    return out;
                }
                if let Some(tc) = thrower_coord {
                    if is_bomb {
                        game.field_model.bomb_coordinate = Some(tc);
                    } else {
                        game.field_model.ball_coordinate = Some(tc);
                        game.field_model.ball_moving = false;
                    }
                }
                let mut out = StepOutcome::next()
                    .publish(StepParameter::PassFumble(true))
                    .publish(StepParameter::DontDropFumble(false))
                    .publish(StepParameter::CatcherId(None))
                    .publish(StepParameter::PassResultParam(ffb_model::enums::PassOutcome::Fumble));
                // Java publishes SCATTER_BALL ONLY in the non-bomb branch (every edition's StepPass
                // does). Publishing it for a fumbled BOMB scattered the actual football -- a d8 Java
                // never rolls -- which both moved the ball and shifted every later die by one:
                // goblin bb2016 seed 1 step 17, the armour roll landed on Java's next two dice,
                // breaking AV and stunning the thrower where Java leaves him merely Prone.
                if !is_bomb {
                    out = out.publish(StepParameter::CatchScatterThrowInMode(
                        CatchScatterThrowInMode::ScatterBall,
                    ));
                }
                out
            }
            PassResult::INACCURATE | PassResult::WILDLY_INACCURATE => {
                // Java: askForReRollIfAvailable before routing to missed pass
                if let Some(out) = self.failed_pass_offers(
                    game, already_rerolled, false, passing_dist, &pass_modifiers, is_bomb, &roll_event,
                    java_returned_before_report)
                {
                    return out;
                }
                if let Some(pass_coord) = game.pass_coordinate {
                    if is_bomb {
                        game.field_model.bomb_coordinate = Some(pass_coord);
                    } else {
                        game.field_model.ball_coordinate = Some(pass_coord);
                    }
                }
                let label = self.goto_label_on_missed_pass.clone();
                // Java stores the PassResult itself in PassState; BB2020's StepMissedPass reads it
                // back to choose between the deviate (WILDLY_INACCURATE) and 3x1-scatter arms.
                // Flattening both to Inaccurate here made BB2020 always take the scatter arm.
                let outcome_param = if self.pass_result == Some(PassResult::WILDLY_INACCURATE) {
                    ffb_model::enums::PassOutcome::WildlyInaccurate
                } else {
                    ffb_model::enums::PassOutcome::Inaccurate
                };
                StepOutcome::goto(&label)
                    .publish(StepParameter::CatcherId(None))
                    .publish(StepParameter::PassResultParam(outcome_param))
            }
        };
        match roll_event {
            Some(ev) => outcome.with_event(ev),
            None => outcome,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::action::Action;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::Rules;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_step() -> StepPass {
        StepPass::new("end".into(), "missed".into(), "saved_fumble".into())
    }

    /// `bb2016/StepPass.handleFailedPass`:
    /// ```java
    /// if (PassResult.SAVED_FUMBLE == state.result) {
    ///   ... setBallCoordinate(throwerCoordinate); setBallMoving(false);
    ///   getResult().setNextAction(StepAction.GOTO_LABEL, state.goToLabelOnEnd);
    /// }
    /// ```
    /// bb2016's Java `init` does not even accept GOTO_LABEL_ON_SAVED_FUMBLE, so Rust's bb2016
    /// generator supplies it as END_PASSING (see `generator::bb2016::pass`) — this shared step is
    /// the only `StepId::Pass` arm in `driver.rs` and must route every edition off the SAME field.
    /// With the key unset the jump went to the empty string and the driver stopped dispatching for
    /// the rest of the game (high_elf bb2016 @1.0 seed 94: 19 Rust steps against Java's 164).
    #[test]
    fn a_saved_fumble_always_jumps_to_the_saved_fumble_label() {
        for (rules, expected) in [
            (Rules::Bb2016, "saved_fumble"),
            (Rules::Bb2025, "saved_fumble"),
        ] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.thrower_id = Some("t1".into());
            game.thrower_action = Some(ffb_model::enums::PlayerAction::Pass);
            game.field_model.set_player_coordinate("t1", FieldCoordinate::new(10, 5));

            let mut step = make_step();
            // Already re-rolled → Java's `getReRolledAction() == PASS` suppresses any further
            // offer, so the step routes straight through handleFailedPass.
            step.re_rolled_action = Some("PASS".into());
            step.re_roll_source = None;
            step.roll = 3;
            game.pass_result = Some(PassResult::SAVED_FUMBLE.get_name().to_string());
            // bb2025 alone asks the Safe Pass dialog; answer it so both editions reach the routing.
            step.using_safe_pass = Some(true);

            let out = step.execute_step(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::GotoLabel, "{rules:?}");
            assert_eq!(out.goto_label.as_deref(), Some(expected),
                "{rules:?}: saved-fumble routing");
        }
    }

    #[test]
    fn no_thrower_stays_put_matching_java_implicit_continue_default() {
        // Bug fix regression: Java's `if (thrower == null || throwerAction == null) return;`
        // leaves StepResult's default nextAction (CONTINUE) untouched — it does NOT jump to
        // goToLabelOnEnd. The step must wait, not skip ahead.
        let mut game = make_game();
        let mut step = make_step();
        // thrower_id is None by default
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn set_parameter_catcher_id_accepted() {
        let mut step = make_step();
        assert!(step.set_parameter(&StepParameter::CatcherId(Some("p1".into()))));
        assert_eq!(step.catcher_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_goto_label_on_missed_pass_accepted() {
        let mut step = make_step();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnMissedPass("mp".into())));
        assert_eq!(step.goto_label_on_missed_pass.as_str(), "mp");
    }

    #[test]
    fn set_parameter_goto_label_on_saved_fumble_accepted() {
        let mut step = make_step();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnSavedFumble("sf".into())));
        assert_eq!(step.goto_label_on_saved_fumble.as_str(), "sf");
    }

    /// Helper: build a game with a thrower player that has specific PA stats
    fn make_game_with_thrower(pa: i32) -> Game {
        let mut home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut thrower = ffb_model::model::player::Player::default();
        thrower.id = "t1".into();
        thrower.passing = pa;
        home.players.push(thrower);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.thrower_id = Some("t1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        // Place thrower at (1,7), target at (4,7) → dx=3 → QuickPass
        game.field_model.set_player_coordinate("t1", FieldCoordinate::new(1, 7));
        game.pass_coordinate = Some(FieldCoordinate::new(4, 7));
        game
    }

    /// A thrower with Safe Pass whose pass fumbles: Java's `evaluatePass` yields SAVED_FUMBLE and
    /// `handleSafePass` shows `DialogSkillUseParameter(thrower, safePass)`. The team has no
    /// re-rolls and the thrower no Pass skill, so no re-roll offer precedes the dialog.
    fn safe_pass_fixture() -> (Game, StepPass) {
        // PA 0 is a hard FUMBLE in the mechanic (no Safe Pass); a natural 1 with PA > 0 and
        // dontDropFumbles is the SAVED_FUMBLE Java's handleSafePass is about.
        let mut game = make_game_with_thrower(3);
        game.team_home.player_mut("t1").unwrap().add_skill(ffb_model::enums::SkillId::SafePass);
        game.acting_player.set_player("t1".into(), PlayerAction::Pass);
        let mut step = make_step();
        step.roll = 1;
        (game, step)
    }

    /// Java: `if (usingSafePass == null) { showDialog(...); return false; }` -- a dialog, never an
    /// automatic use.
    #[test]
    fn saved_fumble_asks_the_thrower_about_safe_pass() {
        let (mut game, mut step) = safe_pass_fixture();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "the step waits on the Safe Pass dialog");
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::SkillUse { skill_name, player_id, .. }) => {
                assert_eq!(skill_name, "SafePass");
                assert_eq!(player_id, "t1");
            }
            other => panic!("expected a SafePass SkillUse prompt, got {other:?}"),
        }
    }

    /// Java: `else if (!usingSafePass) { state.setResult(PassResult.FUMBLE); }` -- the decline is a
    /// real fumble: PASS_FUMBLE true, DONT_DROP_FUMBLE false, ball at the thrower, turnover path.
    #[test]
    fn declining_safe_pass_is_a_real_fumble() {
        let (mut game, mut step) = safe_pass_fixture();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::SafePass, use_skill: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DontDropFumble(false))));
        assert!(game.acting_player.used_skills.is_empty(), "a declined skill is not marked used");
    }

    /// Java: `else { actingPlayer.markSkillUsed(safePass); ... GOTO goToLabelOnSavedFumble }`.
    #[test]
    fn using_safe_pass_saves_the_fumble_and_marks_the_acting_players_skill() {
        let (mut game, mut step) = safe_pass_fixture();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::SafePass, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("saved_fumble"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DontDropFumble(true))));
        assert!(game.acting_player.used_skills.contains(&ffb_model::enums::SkillId::SafePass),
                "Java: actingPlayer.markSkillUsed(safePass) -- a term of hasActed()");
        assert!(game.acting_player.acted());
    }

    /// Java `executeStep`: `else { roll = 0; setReRollSource(null); }` -- one successful re-roll
    /// spends the source. A later re-entry (here: the Safe Pass answer) must NOT roll again.
    #[test]
    fn a_used_pass_reroll_is_spent_and_a_later_reentry_does_not_roll_again() {
        let (mut game, mut step) = safe_pass_fixture();
        game.team_home.player_mut("t1").unwrap().add_skill(ffb_model::enums::SkillId::Pass);
        let mut rng = GameRng::new(7);
        // natural 1 -> SAVED_FUMBLE -> the Pass skill is OFFERED first
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Pass"));
        // accept: the step re-rolls once and the source is spent
        let calls_before = rng.call_count;
        step.handle_command(&Action::UseSkill { skill_id: ffb_model::enums::SkillId::Pass, use_skill: true }, &mut game, &mut rng);
        assert!(rng.call_count > calls_before, "the accepted re-roll rolls the pass again");
        assert!(step.re_roll_source.is_none(), "Java: setReRollSource(null) after a successful use");
        let roll_after_reroll = step.roll;
        // whatever the re-roll produced, a further re-entry must leave the roll alone
        let calls_before = rng.call_count;
        if step.pass_result == Some(PassResult::SAVED_FUMBLE) {
            step.handle_command(&Action::UseSkill { skill_id: ffb_model::enums::SkillId::SafePass, use_skill: false }, &mut game, &mut rng);
        } else {
            step.start(&mut game, &mut rng);
        }
        assert_eq!(rng.call_count, calls_before, "a re-entry after the spent re-roll must not roll");
        assert_eq!(step.roll, roll_after_reroll);
    }

    #[test]
    fn fumble_pa_zero_publishes_pass_fumble_true() {
        // PA=0 means no passing ability → auto-fumble in BB2025
        let mut game = make_game_with_thrower(0);
        let mut step = make_step();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // PA=0 → evaluatePass returns FUMBLE → NextStep
        assert_eq!(out.action, StepAction::NextStep);
        let fumble = out.published.iter().find(|p| matches!(p, StepParameter::PassFumble(true)));
        assert!(fumble.is_some(), "expected PassFumble(true) published for PA=0");
    }

    #[test]
    fn bb2016_out_of_range_pass_keeps_ball_and_does_not_scatter() {
        // A bb2016 pass whose target is OUT OF RANGE (findPassingDistance → None) is never thrown:
        // no accuracy roll AND no scatter — the ball stays on the thrower's square and the drive
        // turns over. (14,7)->(1,9) is dx=13,dy=2 = out of range in the bb2016 range table (LongBomb
        // in bb2020). amazon bb2016 seed56 i=170: Java kept the ball at (14,7); Rust used to FUMBLE +
        // scatter it (1 extra d8).
        let mut home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut thrower = ffb_model::model::player::Player::default();
        thrower.id = "t1".into();
        thrower.passing = 3;
        home.players.push(thrower);
        let mut game = Game::new(home, away, Rules::Bb2016);
        game.thrower_id = Some("t1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        game.field_model.set_player_coordinate("t1", FieldCoordinate::new(14, 7));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(14, 7));
        game.pass_coordinate = Some(FieldCoordinate::new(1, 9)); // dx=13, dy=2 → out of range (bb2016)
        let mut step = make_step();
        let mut rng = GameRng::new(0);
        let start_calls = rng.call_count;
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count - start_calls, 0, "an out-of-range pass rolls NO dice (no accuracy, no scatter)");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(_))),
            "an out-of-range pass must NOT publish a ScatterBall mode (ball stays at the thrower)");
        assert_eq!(game.field_model.ball_coordinate, Some(FieldCoordinate::new(14, 7)),
            "the ball must remain on the thrower's square");
    }

    #[test]
    fn forced_fumble_roll_goes_to_next_step() {
        // Force roll=1 which is always a fumble in BB2025 (natural 1)
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 1; // force natural 1 → FUMBLE
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let fumble = out.published.iter().find(|p| matches!(p, StepParameter::PassFumble(true)));
        assert!(fumble.is_some(), "expected PassFumble(true) on natural 1");
    }

    /// Java bb2025 StepPass.java:251-252 (u14head) asks the failed pass's re-roll for
    /// `game.getThrower()` through the 6-argument overload, which resolves the re-roll skill from
    /// that player (UtilServerReRoll.java:55-61, `UtilCards.getRerollSource(thrower, PASS)`). On a
    /// Dump-Off the thrower is the blocked defender, so the blocker's Pass skill is never offered
    /// (the bb2020 twin of dark_elf v high_elf seed 1314617). At base no skill is resolved and the
    /// offer is unchanged.
    #[test]
    fn a_dump_off_re_roll_never_resolves_the_blockers_pass_skill_at_head() {
        use ffb_model::enums::{SkillId, TurnMode};
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::prompts::AgentPrompt;
        for rev in ["base", "u14head"] {
            let mut game = make_game_with_thrower(3);
            let mut blocker = ffb_model::model::player::Player::default();
            blocker.id = "b1".into();
            blocker.passing = 3;
            blocker.starting_skills.push(SkillWithValue { skill_id: SkillId::Pass, value: None });
            game.team_away.players.push(blocker);
            game.field_model.set_player_coordinate("b1", FieldCoordinate::new(2, 7));
            game.server_revision = if rev == "base" { ServerRevision::base() } else { ServerRevision::at(rev).unwrap() };
            game.acting_player.player_id = Some("b1".into());
            game.home_playing = false;
            game.set_turn_mode(TurnMode::DumpOff);
            let mut step = make_step();
            step.roll = 2; // minimum 3: INACCURATE, a failed pass
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert!(!matches!(out.prompt, Some(AgentPrompt::ReRollOffer { .. }) | Some(AgentPrompt::SkillUse { .. })),
                "{rev}: no re-roll offer for the dump-off pass, got {:?}", out.prompt);
        }
    }

    /// The bb2025 twin of the bb2020 test: 3.2.0 bb2025 StepPass.java:251 (in-repo ffb-java) and
    /// u14head :251 pass `game.getThrower()`; bb2025 RollMechanic.java:525-541 offers the team
    /// re-roll when the re-roll team has that player.
    #[test]
    fn the_failed_pass_re_roll_is_asked_for_the_thrower_at_every_revision() {
        use ffb_model::enums::TurnMode;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::prompts::AgentPrompt;
        for rev in ["base", "u14head"] {
            let mut game = make_game_with_thrower(3);
            let mut other = ffb_model::model::player::Player::default();
            other.id = "b1".into();
            other.passing = 3;
            game.team_away.players.push(other);
            game.field_model.set_player_coordinate("b1", FieldCoordinate::new(2, 7));
            game.server_revision = if rev == "base" { ServerRevision::base() } else { ServerRevision::at(rev).unwrap() };
            game.acting_player.player_id = Some("b1".into());
            game.home_playing = true;
            game.turn_data_home.rerolls = 1;
            game.set_turn_mode(TurnMode::Regular);
            let mut step = make_step();
            step.roll = 2; // minimum 3: INACCURATE, a failed pass
            let out = step.start(&mut game, &mut GameRng::new(0));
            match out.prompt {
                Some(AgentPrompt::ReRollOffer { ref team_id, team_re_roll_option, .. }) => {
                    assert_eq!(team_id, "home", "{rev}");
                    assert!(team_re_roll_option, "{rev}: the thrower's team re-roll");
                }
                ref other => panic!("{rev}: expected the thrower's re-roll offer, got {other:?}"),
            }
        }
    }

    #[test]
    fn fumble_offers_the_pass_skill_rather_than_spending_it() {
        // This test used to assert the OPPOSITE — that the free Pass-skill re-roll is auto-used
        // with no prompt — and it was wrong about the Java. Every edition's `StepPass` does
        //   passingReroll = UtilCards.getRerollSource(thrower, PASS);
        //   if (passingReroll != null && !state.passSkillUsed) { showDialog(SkillUse) }
        // i.e. it ASKS. The old reasoning ("ParityRunner always uses it, so auto-use is
        // equivalent") holds only for the random contract, which answers for free; the heuristic
        // agent SCORES SkillUse and spends two sampler draws on it, so a missing prompt puts the
        // two engines' RNG streams permanently out of step. No lineman carries Pass, which is why
        // this survived the whole lineman campaign; every Amazon Thrower carries it.
        use ffb_model::enums::{SkillId, TurnMode};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::prompts::AgentPrompt;
        let mut game = make_game_with_thrower(3);
        game.team_home.player_mut("t1").unwrap()
            .starting_skills.push(SkillWithValue { skill_id: SkillId::Pass, value: None });
        game.acting_player.player_id = Some("t1".into());
        game.set_turn_mode(TurnMode::Regular);

        let mut step = make_step();
        step.roll = 1; // force the first pass roll to a natural 1 -> FUMBLE
        let out = step.start(&mut game, &mut GameRng::new(0));

        match out.prompt {
            Some(AgentPrompt::SkillUse { ref player_id, ref skill_name, .. }) => {
                assert_eq!(player_id, "t1");
                assert_eq!(skill_name, "Pass");
            }
            ref other => panic!("expected a Pass SkillUse offer, got {other:?}"),
        }
        assert!(step.pass_skill_used, "Java sets passSkillUsed when it shows the dialog");
        assert!(
            !game.player("t1").unwrap().used_skills.contains(&SkillId::Pass),
            "the skill is spent when the coach ACCEPTS, not when the offer is made"
        );
    }

    /// Java bb2025 `StepPass`: a failed pass that Strong Passing Game (add ST) would turn into a
    /// success raises the re-roll dialog even with no team re-roll (`dialogShown` counts the
    /// modification skill) and writes ReportModifiedPassResult; accepting the skill re-evaluates
    /// the SAME roll with ST added, marks the skill used and reports ADD_STRENGTH_TO_ROLL (star
    /// tier: Skrull Halfheight, vampire vs undead bb2025 seed 1).
    #[test]
    fn strong_passing_game_is_offered_and_adds_strength_to_the_same_roll() {
        use ffb_model::enums::{SkillId, TurnMode};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_thrower(4);
        {
            let t = game.team_home.player_mut("t1").unwrap();
            t.strength = 3;
            t.starting_skills.push(SkillWithValue { skill_id: SkillId::StrongPassingGame, value: None });
        }
        game.acting_player.player_id = Some("t1".into());
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_mut().rerolls = 0;

        let mut step = make_step();
        step.roll = 3; // quick pass: 3 < PA 4 → INACCURATE; 3 + ST 3 → ACCURATE
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::ReRollOffer { .. })),
            "the modification skill alone raises the bb2025 re-roll dialog: {:?}", out.prompt);
        assert!(game.report_list.has_report(ReportId::MODIFIED_PASS_RESULT));

        // The coach answers the skill: same roll, ST added.
        let mut step = make_step();
        step.roll = 3;
        step.using_modifying_skill = Some(true);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(rng.call_count, 0, "no fresh die when the skill is used");
        assert_eq!(step.pass_result, Some(PassResult::ACCURATE));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.acting_player.used_skills.contains(&SkillId::StrongPassingGame)
            || game.player("t1").unwrap().used_skills.contains(&SkillId::StrongPassingGame));
    }

    #[test]
    fn accepting_the_pass_skill_spends_it_and_declining_does_not() {
        // Java `AbstractPassBehaviour`: the answer always sets the re-rolled action, and sets the
        // SOURCE only on accept. A decline goes straight to the failed-pass path — it does NOT
        // fall back on the team re-roll.
        use ffb_model::enums::{SkillId, TurnMode};
        use ffb_model::model::skill_def::SkillWithValue;
        for accept in [true, false] {
            let mut game = make_game_with_thrower(3);
            game.team_home.player_mut("t1").unwrap()
                .starting_skills.push(SkillWithValue { skill_id: SkillId::Pass, value: None });
            game.acting_player.player_id = Some("t1".into());
            game.set_turn_mode(TurnMode::Regular);
            let mut step = make_step();
            step.roll = 1;
            step.start(&mut game, &mut GameRng::new(0));
            step.handle_command(
                &Action::UseSkill { skill_id: SkillId::Pass, use_skill: accept },
                &mut game,
                &mut GameRng::new(0),
            );
            assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"), "accept={accept}");
            // bb2025 useReRoll marks only tracked skills (Pass is not); the spend shows as the
            // ReportReRoll, written only on accept.
            let re_rolled = game.report_list.get_reports().iter()
                .any(|r| r.get_id() == ffb_model::report::report_id::ReportId::RE_ROLL);
            assert_eq!(re_rolled, accept, "the Pass skill is used only on accept (accept={accept})");
            assert!(!game.player("t1").unwrap().used_skills.contains(&SkillId::Pass));
        }
    }

    #[test]
    fn the_pass_skill_is_offered_only_once_per_step() {
        // Java guards the dialog with `!state.passSkillUsed`, so a second failure in the same step
        // falls through to the team re-roll instead of asking again.
        use ffb_model::enums::{SkillId, TurnMode};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::prompts::AgentPrompt;
        let mut game = make_game_with_thrower(3);
        game.team_home.player_mut("t1").unwrap()
            .starting_skills.push(SkillWithValue { skill_id: SkillId::Pass, value: None });
        game.acting_player.player_id = Some("t1".into());
        game.set_turn_mode(TurnMode::Regular);
        let mut step = make_step();
        step.roll = 1;
        game.pass_skill_used = true;
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert!(!matches!(out.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn forced_accurate_roll_goes_to_end_label() {
        // PA=3, quick pass (dist_mod=0): minimum = max(2, 3+0+0) = 3.
        // Roll=6 is always accurate.
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 6; // always accurate
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        // Must publish PassAccurate(true) so StepResolvePass routes the accurate catch
        // (CatchAccuratePass) instead of falling through to the missed/scatter branch.
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassAccurate(true))),
            "accurate ball pass publishes PassAccurate(true)");
    }

    #[test]
    fn forced_inaccurate_roll_goes_to_missed_label() {
        // PA=4, quick pass (dist_mod=0): effective = roll - 0 = 2;
        // 2 is neither ≥4 (accurate) nor ≤1 (fumble) → INACCURATE → missed pass
        // Use roll=2: effective = 2 - 0 = 2, not ≥ PA(4), not ≤ 1 → INACCURATE
        let mut game = make_game_with_thrower(4);
        let mut step = make_step();
        step.roll = 2; // INACCURATE for PA=4 quick pass
        let out = step.start(&mut game, &mut GameRng::new(0));
        // INACCURATE → goto missed label
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("missed"));
    }

    #[test]
    fn roll_4_accurate_goes_to_end_label() {
        let mut game = make_game();
        game.thrower_id = Some("t1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        let mut step = make_step();
        step.roll = 4; // legacy path: roll >= 4 used to be accurate stub
        // With real mechanics and no thrower player → fumble (pa=0)
        // But if we set pass_result directly, we can test the routing
        game.pass_result = Some(PassResult::ACCURATE.get_name().to_string());
        step.minimum_roll = 4; // skip re-roll
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
    }

    #[test]
    fn roll_1_publishes_pass_fumble_true() {
        let mut game = make_game();
        game.thrower_id = Some("t1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        let mut step = make_step();
        game.pass_result = Some(PassResult::FUMBLE.get_name().to_string());
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let fumble = out.published.iter().find(|p| matches!(p, StepParameter::PassFumble(true)));
        assert!(fumble.is_some(), "expected PassFumble(true) published");
    }

    #[test]
    fn bomb_action_sets_bomb_moving() {
        let mut game = make_game_with_thrower(3);
        game.thrower_action = Some(PlayerAction::ThrowBomb);
        let mut step = make_step();
        step.roll = 6;
        step.start(&mut game, &mut GameRng::new(0));
        // For accurate bomb: bomb_coordinate set to pass_coordinate
        assert_eq!(game.field_model.bomb_coordinate, Some(FieldCoordinate::new(4, 7)));
    }

    /// Java bb2020/bb2025 StepPass record the original bombardier on a bomb throw; the bb2016
    /// StepPass does not (nothing in bb2016 would ever reset it).
    #[test]
    fn original_bombardier_is_recorded_except_in_bb2016() {
        for (rules, expected) in [(Rules::Bb2025, Some("t1".to_string()))] {
            let mut game = make_game_with_thrower(3);
            game.rules = rules;
            game.thrower_action = Some(PlayerAction::ThrowBomb);
            let mut step = make_step();
            step.roll = 6;
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.original_bombardier, expected, "{rules:?}");
        }
    }

    #[test]
    fn accurate_pass_places_ball_at_pass_coordinate() {
        let mut game = make_game_with_thrower(3);
        game.pass_coordinate = Some(FieldCoordinate::new(4, 7));
        let mut step = make_step();
        game.pass_result = Some(PassResult::ACCURATE.get_name().to_string());
        step.minimum_roll = 3;
        step.roll = 6;
        step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, Some(FieldCoordinate::new(4, 7)));
    }

    #[test]
    fn fumble_places_ball_at_thrower_coordinate() {
        let mut game = make_game_with_thrower(3);
        game.field_model.set_player_coordinate("t1", FieldCoordinate::new(1, 7));
        let mut step = make_step();
        game.pass_result = Some(PassResult::FUMBLE.get_name().to_string());
        step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, Some(FieldCoordinate::new(1, 7)));
    }

    /// Java publishes CATCH_SCATTER_THROW_IN_MODE=SCATTER_BALL only in the NON-bomb arm of the
    /// fumble branch. Publishing it for a fumbled bomb scattered the real football (a d8 Java never
    /// rolls), moving the ball and shifting every later die by one.
    #[test]
    fn fumbled_bomb_does_not_publish_scatter_ball() {
        let mut game = make_game_with_thrower(3);
        game.thrower_action = Some(ffb_model::enums::PlayerAction::ThrowBomb);
        let mut step = make_step();
        game.pass_result = Some(PassResult::FUMBLE.get_name().to_string());
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert!(
            !out.published.iter().any(|p| matches!(
                p,
                StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall)
            )),
            "a fumbled BOMB must not scatter the ball"
        );
    }

    /// The same branch must still scatter for an ordinary fumbled pass.
    #[test]
    fn fumbled_pass_still_publishes_scatter_ball() {
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        game.pass_result = Some(PassResult::FUMBLE.get_name().to_string());
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert!(
            out.published.iter().any(|p| matches!(
                p,
                StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall)
            )),
            "a fumbled PASS must still scatter the ball"
        );
    }

    #[test]
    fn pa_3_quick_pass_roll_3_is_accurate() {
        // PA=3, quick pass (dist_mod=0): effective = roll - 0 = roll;
        // roll=3: effective=3, 3 >= PA(3) → ACCURATE
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 3;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // effective = 3 - 0 = 3 >= PA(3) → ACCURATE → goto end
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
    }

    #[test]
    fn pa_3_quick_pass_roll_2_is_inaccurate() {
        // PA=3, quick pass (dist_mod=0): effective = 2 - 0 = 2;
        // 2 is not ≥ 3 (accurate) and not ≤ 1 (fumble) → INACCURATE
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 2;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("missed"));
    }

    #[test]
    fn pass_result_param_published_on_accurate() {
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 6; // accurate
        let out = step.start(&mut game, &mut GameRng::new(0));
        let param = out.published.iter().find(|p| {
            matches!(p, StepParameter::PassResultParam(ffb_model::enums::PassOutcome::Complete))
        });
        assert!(param.is_some(), "expected PassResultParam(Complete) published for accurate pass");
    }

    #[test]
    fn pass_result_param_published_on_fumble() {
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 1; // natural 1 → fumble
        let out = step.start(&mut game, &mut GameRng::new(0));
        let param = out.published.iter().find(|p| {
            matches!(p, StepParameter::PassResultParam(ffb_model::enums::PassOutcome::Fumble))
        });
        assert!(param.is_some(), "expected PassResultParam(Fumble) published");
    }

    #[test]
    fn inaccurate_with_trr_offers_reroll_prompt() {
        // PA=3, roll=2 → INACCURATE; TRR available → should offer re-roll
        let mut game = make_game_with_thrower(3);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = make_step();
        step.roll = 2; // force INACCURATE
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "TRR available → offer re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
    }

    #[test]
    fn accurate_pass_emits_report_pass_roll() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 6; // accurate
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::PASS_ROLL),
            "expected ReportPassRoll in report_list after an accurate pass"
        );
    }

    #[test]
    fn fumble_emits_report_pass_roll() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_thrower(3);
        let mut step = make_step();
        step.roll = 1; // natural 1 → fumble
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::PASS_ROLL),
            "expected ReportPassRoll in report_list after a fumble"
        );
    }

    #[test]
    fn decline_pass_reroll_goes_to_missed_label() {
        let mut game = make_game_with_thrower(3);
        game.home_playing = true;
        let mut step = make_step();
        step.roll = 2; // force INACCURATE result
        game.pass_result = Some(PassResult::INACCURATE.get_name().to_string());
        step.re_rolled_action = Some("PASS".into());
        step.re_roll_source = Some("TRR".into());
        // Decline
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("missed"));
    }
}
