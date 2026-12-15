use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::enums::ReRollSource;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::SteadyFootingContext;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::{ReRollState, find_skill_reroll_source};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::modifiers::dodge_modifier_factory::DodgeModifierFactory;
use ffb_mechanics::modifiers::dodge_context::DodgeContext;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.move.StepMoveDodge.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.move.StepMoveDodge` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
///
/// Resolves a dodge roll when leaving a tackle zone.  On failure → GoTo failure label
/// (Java: failDodge → GOTO_LABEL with STEADY_FOOTING_CONTEXT).  On success → NEXT_STEP
/// with RE_ROLL_USED + USING_BREAK_TACKLE published.
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory).
/// Expects: COORDINATE_FROM, COORDINATE_TO, USING_BREAK_TACKLE, USING_DIVING_TACKLE,
///          RE_ROLL_USED, DODGE_ROLL set by preceding steps.
///
/// Re-roll order (mirroring Java AbstractStepWithReRoll):
///   1. Skill re-roll (Dodge — property canRerollDodge) — auto-used
///   2. Team Re-Roll token (TRR) — offered via ReRollOffer prompt
///
/// Break Tackle / canAddStrengthToDodge, the ignore-modifier choice, Arm Bar and the Diving
/// Tackle pre-roll offer (dtRerollAsked) are ported in the body below.
/// STAND_FIRM_NO_DROP_ON_FAILED_DODGE game option → wired in execute_step (final fail path only).
/// isDodging guard, SteadyFootingContext publish on failDodge, re-roll infra, and DodgeModifierFactory are wired.
/// failDodge: SteadyFootingContext(InjuryTypeDropDodge) published — corrected from InjuryTypeFallDown
/// (matches the fix already applied in the BB2020 sibling step).
pub struct StepMoveDodge {
    /// Java: fGotoLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: fCoordinateFrom
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: fCoordinateTo
    pub coordinate_to: Option<FieldCoordinate>,
    /// Java: fDodgeRoll
    pub dodge_roll: i32,
    /// Java: fUsingDivingTackle (Boolean tristate)
    pub using_diving_tackle: Option<bool>,
    /// Java: fUsingBreakTackle
    pub using_break_tackle: bool,
    /// Java: fReRollUsed
    pub re_roll_used: bool,
    /// Java: usingModifyingSkill (Boolean tristate)
    pub using_modifying_skill: Option<bool>,
    /// Java: usingModifierIgnoringSkill (Boolean tristate)
    pub using_modifier_ignoring_skill: Option<bool>,
    /// Java: armBarPlayers (Player<?>[]) — stored as player IDs
    pub arm_bar_players: Vec<String>,
    /// Java: armBarPlayerId
    pub arm_bar_player_id: Option<String>,
    /// Java: armBarChoice
    pub arm_bar_choice: bool,
    /// Java: dtRerollAsked
    pub dt_reroll_asked: bool,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// A die rolled on THIS pass of `execute_step`, waiting to be published as
    /// `StepParameter::DodgeRoll`. Java `dodge(doRoll=true)` publishes `DODGE_ROLL` the moment it
    /// rolls, in every edition; Rust kept the die private, so `StepDivingTackle` (whose body is
    /// gated on `dodgeRoll > 0`) never ran and Diving Tackle was a dead mechanic (BACKLOG §H.60).
    dodge_roll_to_publish: Option<i32>,
    /// The minimum of the last `dodge()` pass — Java keeps `dodgeModifiers` as a field, so a
    /// re-entry's `getModifyingSkillInCaseItHelps` re-tests the STALE roll against it.
    last_minimum_roll: i32,
    /// Java `dodge()`: `publishParameter(USING_MODIFYING_SKILL, true)` once Incorporeal's
    /// strength is applied — published by the `execute_step` wrapper.
    publish_using_modifying_skill: bool,
    /// Java `dodgeModifiers` as its JSON writes it (ROLL_MODIFIERS): the names of the last dodge
    /// pass's modifiers, the list its ReportDodgeRoll carries (JSON only).
    pub roll_modifier_names: Vec<String>,
}

impl StepMoveDodge {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            coordinate_from: None,
            coordinate_to: None,
            dodge_roll: 0,
            using_diving_tackle: None,
            using_break_tackle: false,
            re_roll_used: false,
            using_modifying_skill: None,
            using_modifier_ignoring_skill: None,
            arm_bar_players: Vec::new(),
            arm_bar_player_id: None,
            arm_bar_choice: false,
            dt_reroll_asked: false,
            re_roll_state: ReRollState::new(),
            dodge_roll_to_publish: None,
            last_minimum_roll: 0,
            publish_using_modifying_skill: false,
            roll_modifier_names: Vec::new(),
        }
    }
}

impl Step for StepMoveDodge {
    fn id(&self) -> StepId { StepId::MoveDodge }

    /// Java bb2020.move.StepMoveDodge `toJsonValue` (:450-465) after AbstractStepWithReRoll's
    /// keys. USING_DIVING_TACKLE, USING_MODIFYING_SKILL and USING_MODIFIER_IGNORING_SKILL are
    /// Booleans, absent while null. ROLL_MODIFIERS is Java's `dodgeModifiers` HashSet (the last
    /// dodge pass's modifier names, in Java's HashSet order as the bb2025 step writes them). No
    /// arm bar / DT_REROLL_ASKED keys in bb2020.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
        obj.insert("dodgeRoll".into(), self.dodge_roll.into());
        if let Some(v) = self.using_diving_tackle {
            obj.insert("usingDivingTackle".into(), v.into());
        }
        obj.insert("usingBreakTackle".into(), self.using_break_tackle.into());
        obj.insert("reRollUsed".into(), self.re_roll_used.into());
        if let Some(v) = self.using_modifying_skill {
            obj.insert("usingModifyingSkill".into(), v.into());
        }
        if let Some(v) = self.using_modifier_ignoring_skill {
            obj.insert("usingModifierIgnoringSkill".into(), v.into());
        }
        obj.insert("rollModifiers".into(), serde_json::Value::from(
            ffb_model::util::java_hash_map::java_hash_map_order(self.roll_modifier_names.clone(), |s| s.as_str())));
    }

    /// Java bb2020.move.StepMoveDodge `initFrom` (:468-...): AbstractStepWithReRoll's keys and
    /// every key `json_fields` writes, ROLL_MODIFIERS back into `roll_modifier_names`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.coordinate_to = j.coordinate("coordinateTo");
        self.dodge_roll = j.i32("dodgeRoll");
        self.using_diving_tackle = j.opt_bool("usingDivingTackle");
        self.using_break_tackle = j.bool("usingBreakTackle");
        self.re_roll_used = j.bool("reRollUsed");
        self.using_modifying_skill = j.opt_bool("usingModifyingSkill");
        self.using_modifier_ignoring_skill = j.opt_bool("usingModifierIgnoringSkill");
        self.roll_modifier_names = j.strings("rollModifiers").unwrap_or_default();
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            // Java (bb2020 + bb2025 handleCommand): CLIENT_USE_SKILL with a canAddStrengthToDodge
            // skill (Incorporeal) → `usingModifyingSkill = isSkillUsed()`; a DECLINE spends the
            // Dodge skill re-roll on the spot (`useSkillReRollSource`), then EXECUTE_STEP. Rust
            // auto-declined the dialog without ever raising it (star tier: bb2020 Gretchen
            // Wächter, chaos_pact vs khemri seed 1).
            Action::UseSkill { skill_id, use_skill }
                if skill_id.properties_for(game.rules).contains(
                    &ffb_model::model::property::named_properties::NamedProperties::CAN_ADD_STRENGTH_TO_DODGE) =>
            {
                self.using_modifying_skill = Some(*use_skill);
                if !*use_skill {
                    if let Some(source) = find_skill_reroll_source(game, "DODGE") {
                        self.re_roll_state.re_roll_source = Some(source.clone());
                        let pid = game.acting_player.player_id.clone().unwrap_or_default();
                        use_reroll(game, &source, &pid, rng);
                    }
                    // Java `doRoll = reRolledAction && getReRollSource() != null` → a fresh die.
                    // The source is the step's, so a SECOND decline -- the Dodge skill now spent,
                    // `findSkillReRollSource` null, nothing re-set -- still finds the first
                    // decline's source and rolls again (chaos_pact v necromantic bb2020 seed 2:
                    // Java 2-fail, decline, Dodge 2-fail, decline, fresh 1; Rust re-read the stale
                    // 2 and re-offered Incorporeal in a loop).
                    let rerolled_dodge = self.re_roll_state.re_rolled_action.as_ref()
                        .map(|a| a.name == "DODGE").unwrap_or(false);
                    if rerolled_dodge && self.re_roll_state.re_roll_source.is_some() {
                        self.dodge_roll = 0;
                    }
                }
                self.execute_step(game, rng)
            }
            // Java: CLIENT_USE_SKILL with a canChooseToIgnoreDodgeModifierAfterRoll skill (Swift As
            // The Breeze) → `usingModifierIgnoringSkill = isSkillUsed(); if (!used)
            // setReRollSource(findSkillReRollSource(DODGE))` — the source is only SET; the re-entry
            // gate spends it. EXECUTE_STEP (star tier: Jordell Freshbreeze, slann_fumbbl vs
            // wood_elf bb2020 seed 1).
            Action::UseSkill { skill_id, use_skill }
                if skill_id.properties().contains(
                    &ffb_model::model::property::named_properties::NamedProperties::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL) =>
            {
                self.using_modifier_ignoring_skill = Some(*use_skill);
                if !*use_skill {
                    self.re_roll_state.re_roll_source = find_skill_reroll_source(game, "DODGE");
                }
                self.execute_step(game, rng)
            }
            // Java: CLIENT_USE_SKILL with a canRerollDodge skill (the coach picks the Dodge skill
            // in the re-roll dialog, e.g. the Diving Tackle what-if) → `setReRolledAction(DODGE);
            // setReRollSource(skill.getRerollSource(DODGE))` -- isSkillUsed is not read --,
            // EXECUTE_STEP. Rust fell to `_` and kept the "TRR" the offer had recorded, so a GUI
            // coach choosing Dodge spent a team re-roll.
            Action::UseSkill { skill_id, .. }
                if skill_id.properties_for(game.rules).contains(
                    &ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_DODGE) =>
            {
                use ffb_model::model::re_rolled_action::ReRolledAction;
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("DODGE"));
                self.re_roll_state.re_roll_source = skill_id.reroll_sources_for(game.rules).iter()
                    .find(|(action, _)| *action == "DODGE")
                    .map(|(_, priority)| ReRollSource::with_priority(format!("{:?}", skill_id), *priority));
                self.execute_step(game, rng)
            }
            // Java: CLIENT_PLAYER_CHOICE (ARM_BAR mode) → armBarPlayerId = command.getPlayerId();
            // armBarChoice = true; EXECUTE_STEP. The agent's generic PlayerChoice decline sends
            // SelectPlayer with an empty id (no arm-bar player chosen).
            Action::SelectPlayer { player_id } => {
                self.arm_bar_player_id = Some(player_id.clone());
                self.arm_bar_choice = true;
                self.execute_step(game, rng)
            }
            Action::PlayerChoice { player_id, .. } => {
                self.arm_bar_player_id = Some(player_id.clone().unwrap_or_default());
                self.arm_bar_choice = true;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v) => { self.coordinate_to = Some(*v); true }
            StepParameter::DodgeRoll(v) => { self.dodge_roll = *v; true }
            StepParameter::UsingDivingTackle(v) => { self.using_diving_tackle = Some(*v); true }
            StepParameter::UsingBreakTackle(v) => { self.using_break_tackle = *v; true }
            StepParameter::ReRollUsed(v) => { self.re_roll_used = *v; true }
            StepParameter::UsingModifyingSkill(v) => { self.using_modifying_skill = Some(*v); true }
            _ => false,
        }
    }
}

impl StepMoveDodge {
    /// Java `dodge(pDoRoll)`: `if (pDoRoll) publishParameter(new StepParameter(DODGE_ROLL,
    /// rollSkill()))`. The body below has many exits (prompts, gotos, a recursive re-entry after
    /// a skill re-roll), so the publish is attached here, once, to whatever outcome the pass
    /// produced. A re-entry that rolls again overwrites the pending die, which is what Java's
    /// second `publishParameter` does to the steps on the stack.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut out = self.execute_step_inner(game, rng);
        if let Some(roll) = self.dodge_roll_to_publish.take() {
            out = out.publish(StepParameter::DodgeRoll(roll));
        }
        if std::mem::take(&mut self.publish_using_modifying_skill) {
            out = out.publish(StepParameter::UsingModifyingSkill(true));
        }
        out
    }

    fn execute_step_inner(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (!actingPlayer.isDodging()) { setNextAction(NEXT_STEP); return; }
        if !game.acting_player.dodging {
            return StepOutcome::next();
        }

        let player_id = game.acting_player.player_id.clone();

        // JD-005 (docs/JAVA_DEFECTS.md): Java re-runs the re-roll below on the ARM_BAR answer (a
        // second team re-roll and a third dodge die). With the fix the answer only names the Arm
        // Bar player and the already-failed dodge falls.
        if self.arm_bar_choice && game.defect_fixes.arm_bar_choice_keeps_failed_dodge {
            return self.fail_dodge(game);
        }

        // Java: if (DODGE == reRolledAction && !usingModifierIgnoringSkill && !(dtRerollAsked && source==null))
        //         if (source == null || !useReRoll(...)) { failDodge(); return; } else fReRollUsed = true;
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "DODGE").unwrap_or(false);
        let using_modifier_ignoring = self.using_modifier_ignoring_skill == Some(true);

        // Java re-entry gate: `if (DODGE == reRolledAction && !usingModifierIgnoringSkill
        // && !(dtRerollAsked && getReRollSource() == null))` — DECLINING the pre-emptive
        // Diving-Tackle re-roll keeps the (successful) original roll and proceeds to the DT
        // decision; it must not consume anything or fail the dodge.
        // Java nests the consume under `if (usingModifyingSkill == null)`: once the Incorporeal
        // dialog is answered, the re-roll (if declined) was already spent in handleCommand.
        if already_rerolled && !using_modifier_ignoring && self.using_modifying_skill.is_none()
            && !(self.dt_reroll_asked && self.re_roll_state.re_roll_source.is_none()) {
            let pid = player_id.as_deref().unwrap_or("").to_owned();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            if std::env::var_os("FFB_TRACE").is_some() {
                // `RMDRR`: the re-entry re-roll attempt -- source, bank, and the roll state.
                eprintln!("RMDRR pid={pid} source={source_opt:?} bank={} dodge_roll={} arm_bar_choice={}",
                    game.turn_data().rerolls, self.dodge_roll, self.arm_bar_choice);
            }
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, &pid, rng))
                .unwrap_or(false);
            if consumed {
                self.re_roll_used = true;
                // Java: `doRoll = reRolledAction && source != null` → `dodge(true)` rolls a FRESH
                // die on EVERY executeStep entry in this state — including the ARM_BAR PlayerChoice
                // re-entry, where the stale reRollSource re-triggers useReRoll (a SECOND team
                // re-roll + Loner) and the dodge is rolled again (chaos bb2025 seed 28 i=60: Java
                // dodge 2-fail → TRR+Loner → 2-fail → ARM_BAR answer → TRR+Loner AGAIN → fresh 5
                // SUCCEEDS and the move continues; Rust reused the stale 2 and fell). Resetting
                // here is Java's dodge(doRoll=true), not just the offer-time reset.
                self.dodge_roll = 0;
            } else {
                // Java: `if (usingModifyingSkill != null || !showUseModifyingSkillDialog(...) ||
                // !TRUE.equals(usingModifierIgnoringSkill)) failDodge();` — the dialog probe calls
                // `getModifyingSkillInCaseItHelps(mechanic, dodgeModifiers, addReport=true)`, which
                // writes ReportModifiedDodgeResultSuccessful(player.getSkillWithProperty(
                // canAddStrengthToDodge)) — null for most players — whenever the stale roll beats
                // the last minimum (slann bb2025 seed 15: accepted DT re-roll, Loner fails).
                // The third disjunct is always true here, so the dodge fails either way.
                if self.using_modifying_skill.is_none() && self.last_minimum_roll > 0
                    && DiceInterpreter::is_skill_roll_successful(self.dodge_roll, self.last_minimum_roll)
                {
                    let skill = game.player(&pid).and_then(|p|
                        p.skill_id_with_property_in(game.rules, ffb_model::model::property::named_properties::NamedProperties::CAN_ADD_STRENGTH_TO_DODGE));
                    game.report_list.add(
                        ffb_model::report::mixed::report_modified_dodge_result_successful::ReportModifiedDodgeResultSuccessful::new(skill));
                    // Java showUseModifyingSkillDialog: if (modifyingSkill != null) UtilServerDialog.showDialog(
                    //   getGameState(), new DialogSkillUseParameter(actingPlayerId, modifyingSkill, 0), false)
                    if let Some(skill) = skill {
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                    player_id: Some(pid.clone()),
                                    skill: Some(skill),
                                    minimum_roll: 0,
                                    ..Default::default()
                                },
                            ),
                            false,
                        );
                    }
                }
                return self.fail_dodge(game);
            }
        }

        // Java: `doRoll = (reRolledAction || (fUsingDivingTackle == null && !dtRerollAsked))
        //   && !usingModifyingSkill && !usingModifierIgnoringSkill` — and `dodge(pDoRoll)` writes
        // its ReportDodgeRoll (and the Break-Tackle WOULD_NOT_HELP report) only when pDoRoll.
        // A re-entry after a DECLINED pre-emptive Diving-Tackle re-roll re-evaluates the same die
        // without reporting it again (dwarf_vs_human bb2025 seed 2: Rust reported it twice).
        let re_rolled_action_with_source = self.re_roll_state.re_rolled_action.as_ref()
            .map(|a| a.name == "DODGE").unwrap_or(false)
            && self.re_roll_state.re_roll_source.is_some();
        let do_roll = (re_rolled_action_with_source
                || (self.using_diving_tackle.is_none() && !self.dt_reroll_asked))
            && self.using_modifying_skill != Some(true)
            && self.using_modifier_ignoring_skill != Some(true);

        // Java: dodge(doRoll) → roll and check; a fresh die is published as DODGE_ROLL.
        if self.dodge_roll == 0 {
            self.dodge_roll = rng.d6();
            self.dodge_roll_to_publish = Some(self.dodge_roll);
        }

        // Java `dodge()`: `minimumRollWithoutModifiers = mechanic.minimumRollDodge(game, player,
        // emptySet()); successWithoutModifiers = isSkillRollSuccessful(fDodgeRoll, …)`. When the
        // bare roll passes, an UNUSED canChooseToIgnoreDodgeModifierAfterRoll skill (Swift As The
        // Breeze) may be chosen; once chosen it passes the dodge outright, once declined (with no
        // re-roll source left) the dodge fails.
        let ignore_modifier_skill: Option<ffb_model::enums::SkillId> = {
            let bare_min = player_id.as_deref().and_then(|pid| game.player(pid))
                .map(|p| DodgeModifierFactory::minimum_roll(p.agility as i32, &[]))
                .unwrap_or(2);
            if DiceInterpreter::is_skill_roll_successful(self.dodge_roll, bare_min) {
                player_id.as_deref().and_then(|pid| game.player(pid)).and_then(|p| {
                    p.all_skill_ids().find(|id| {
                        id.properties().contains(
                            &ffb_model::model::property::named_properties::NamedProperties::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL)
                            && !p.used_skills.contains(id)
                            && !game.acting_player.used_skills.contains(id)
                    })
                })
            } else {
                None
            }
        };
        // `successWithoutModifiers` survives only when the skill is present.
        let success_without_modifiers = ignore_modifier_skill.is_some();
        if let Some(skill) = ignore_modifier_skill {
            if self.using_modifier_ignoring_skill == Some(true) {
                // Java: `actingPlayer.markSkillUsed(skill); addReport(ReportSkillUse(pid, skill,
                // true, PASS_DODGE_WITHOUT_MODIFIERS)); return SUCCESS` — no ReportDodgeRoll.
                if let Some(pid) = player_id.as_deref() {
                    crate::step::util_server_steps::mark_skill_used(game, pid, skill);
                    game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                        Some(pid.to_string()), skill, true,
                        ffb_model::model::skill_use::SkillUse::PASS_DODGE_WITHOUT_MODIFIERS,
                    ));
                }
                let re_rolled = self.re_roll_state.re_rolled_action.as_ref()
                    .map(|a| a.name == "DODGE").unwrap_or(false)
                    && self.re_roll_state.re_roll_source.is_some();
                return StepOutcome::next()
                    .publish(StepParameter::ReRollUsed(self.re_roll_used || re_rolled));
            }
            // Java: `if (FALSE.equals(usingModifierIgnoringSkill) && getReRollSource() == null &&
            // getReRolledAction() != null) return FAILURE;`
            if self.using_modifier_ignoring_skill == Some(false)
                && self.re_roll_state.re_roll_source.is_none()
                && self.re_roll_state.re_rolled_action.is_some()
            {
                if game.options.is_enabled("standFirmNoDropOnFailedDodge") {
                    return StepOutcome::next().publish(StepParameter::EndPlayerAction(true));
                }
                return self.fail_dodge(game);
            }
        }

        // Java `actingPlayer.statBasedModifier(canAddStrengthToDodge)`: the skill's
        // StatBasedRollModifier (Incorporeal → the player's ST) while the skill is UNUSED, else null.
        let unused_strength_skill = |game: &Game| -> Option<(ffb_model::enums::SkillId, i32)> {
            let pid = game.acting_player.player_id.as_deref()?;
            let p = game.player(pid)?;
            let skill = p.skill_id_with_property_in(game.rules,
                ffb_model::model::property::named_properties::NamedProperties::CAN_ADD_STRENGTH_TO_DODGE)?;
            if p.used_skills.contains(&skill) || game.acting_player.used_skills.contains(&skill) {
                return None;
            }
            Some((skill, p.strength_with_modifiers() as i32))
        };
        // Java `dodge()`: `if (TRUE.equals(usingModifyingSkill)) { statBasedRollModifier = …;
        // actingPlayer.markSkillUsed(canAddStrengthToDodge); addReport(ReportSkillUse(pid, skill,
        // true, ADD_STRENGTH_TO_ROLL)); publishParameter(USING_MODIFYING_SKILL, true); }`
        let stat_used: Option<(ffb_model::enums::SkillId, i32)> = if self.using_modifying_skill == Some(true) {
            unused_strength_skill(game)
        } else {
            None
        };
        if let Some((skill, _)) = stat_used {
            if let Some(pid) = player_id.as_deref() {
                crate::step::util_server_steps::mark_skill_used(game, pid, skill);
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    Some(pid.to_string()), skill, true,
                    ffb_model::model::skill_use::SkillUse::ADD_STRENGTH_TO_ROLL,
                ));
            }
            self.publish_using_modifying_skill = true;
        }
        let stat_value = stat_used.map(|(_, st)| st).unwrap_or(0);

        let factory = DodgeModifierFactory::for_rules(game.rules);
        // `agility` and the UNCLAMPED modifier sums travel out of this block alongside the
        // clamped minima: Java re-enters `AgilityMechanic.minimumRollDodge` with the augmented
        // modifier SET whenever it wants a what-if minimum (Diving Tackle, Break Tackle), so the
        // `Math.max(2, ...)` clamp is applied exactly once, to `agility + everything`. Adding a
        // modifier to an already-clamped minimum is a different function whenever the clamp binds.
        let (minimum_roll, mod_names, has_bt, min_no_bt, names_no_bt, dodge_agility, total_all, total_no_bt):
            (i32, Vec<String>, bool, i32, Vec<String>, i32, i32, i32) = if let Some(pid) = player_id.as_deref() {
            let acting = game.acting_player.clone();
            let src = self.coordinate_from.unwrap_or(FieldCoordinate::new(0, 0));
            let tgt = self.coordinate_to.unwrap_or(FieldCoordinate::new(0, 0));
            // Java: `modifierFactory.findModifiers(new DodgeContext(game, actingPlayer,
            //   fCoordinateFrom, fCoordinateTo, fUsingBreakTackle))` — once Break Tackle is
            // committed (fUsingBreakTackle), it applies to EVERY remaining dodge of the move
            // via the context's isUseBreakTackle() disjunct, even though the skill is marked
            // used (dwarf bb2025 @1e6 seed 57 i=118: Java's second dodge keeps BT, min 2;
            // Rust's factory saw only used_skills and dropped it, min 5 → fall → turnover).
            let ctx = DodgeContext::new_with_break_tackle(game, &acting, src, tgt, self.using_break_tackle);
            let mods = factory.find_applicable(&ctx);
            let skill_mods = factory.find_skill_modifiers(&ctx);
            let mut all: Vec<&ffb_mechanics::modifiers::dodge_modifier::DodgeModifier> = mods.iter().copied().chain(skill_mods.iter()).collect();
            // Java: `if ((fUsingDivingTackle != null) && fUsingDivingTackle)
            //   dodgeModifiers.addAll(modifierFactory.forType(ModifierType.DIVING_TACKLE));` —
            // the RETRY_DODGE re-evaluation after an accepted Diving Tackle. Missing, so a tackled
            // dodger kept moving (dwarf bb2025 seed 3 i=3: Java drops home_11, Rust ran on).
            let dt_modifier = ffb_mechanics::modifiers::dodge_modifier::DodgeModifier::new(
                "Diving Tackle", 2, ffb_mechanics::modifiers::modifier_type::ModifierType::DIVING_TACKLE);
            if self.using_diving_tackle == Some(true) {
                all.push(&dt_modifier);
            }
            let agility = game.player(pid).map(|p| p.agility as i32).unwrap_or(3);
            let min = DodgeModifierFactory::minimum_roll(agility, &all);
            let names: Vec<String> = all.iter().map(|m| m.get_name().to_string()).collect();
            // Java: `Optional<DodgeModifier> btModifier = dodgeModifiers.stream()
            //   .filter(DodgeModifier::isUseStrength).findFirst()` — the Break Tackle axis.
            let without_bt: Vec<&ffb_mechanics::modifiers::dodge_modifier::DodgeModifier> =
                all.iter().copied().filter(|m| !m.use_strength).collect();
            let has_bt = without_bt.len() != all.len();
            let min_no_bt = DodgeModifierFactory::minimum_roll(agility, &without_bt);
            let names_no_bt: Vec<String> = without_bt.iter().map(|m| m.get_name().to_string()).collect();
            let total_all: i32 = all.iter().map(|m| m.get_modifier()).sum();
            let total_no_bt: i32 = without_bt.iter().map(|m| m.get_modifier()).sum();
            (min, names, has_bt, min_no_bt, names_no_bt, agility, total_all, total_no_bt)
        } else {
            (2, vec![], false, 2, vec![], 2, 0, 0)
        };
        // Java `mechanic.minimumRollDodge(game, player, mods, statBasedRollModifier)` =
        // max(2, agility + sum(mods) - stat).
        let (minimum_roll, min_no_bt) = if stat_value != 0 {
            ((dodge_agility + total_all - stat_value).max(2), (dodge_agility + total_no_bt - stat_value).max(2))
        } else {
            (minimum_roll, min_no_bt)
        };
        // Java `getModifyingSkillInCaseItHelps(mechanic, dodgeModifiers, false)` (failure branch,
        // BEFORE the Break Tackle removal): the unused canAddStrengthToDodge skill when adding its
        // stat would turn this roll into a success.
        let modifying_skill: Option<ffb_model::enums::SkillId> = unused_strength_skill(game).and_then(|(skill, st)| {
            let with_stat = (dodge_agility + total_all - st).max(2);
            let failed = !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll);
            (failed && DiceInterpreter::is_skill_roll_successful(self.dodge_roll, with_stat)).then_some(skill)
        });
        // Java StepMoveDodge (the btModifier block after `successful` is computed):
        // - SUCCESS + BT present: recompute WITHOUT Break Tackle; if the roll still succeeds, BT
        //   was not needed — the reported minimum drops and BT is NOT consumed. Otherwise BT is
        //   what saved the dodge: `fUsingBreakTackle = true; actingPlayer.markSkillUsed(btSkill)`
        //   (bb2025:516-521) — ONE Break Tackle per activation. Rust never marked it, so the
        //   Deathroller's SECOND dodge of the activation got -3 again where Java rolled bare
        //   (dwarf bb2025 seed 43 k=31: J min=6 mods=1 Tacklezone, R min=3 with BT ST 5+).
        // - FAILURE + BT present: Java removes the modifier before reporting (WOULD_NOT_HELP);
        //   BT is not consumed.
        let bt_saved_it = has_bt
            && DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll)
            && !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, min_no_bt);
        // Java (failure branch, no modifying skill): remove the BT modifier and, when Break
        // Tackle is not already committed this activation, `addReport(new ReportSkillUse(null,
        // btSkill, false, WOULD_NOT_HELP))` — BEFORE the ReportDodgeRoll (dwarf_vs_orc bb2020 s3).
        // With a modifying skill Java takes the other arm (`if (modifyingSkill != null)`): no
        // WOULD_NOT_HELP report and `minimumRoll` keeps the Break Tackle modifier.
        if do_roll && has_bt && !self.using_break_tackle && modifying_skill.is_none()
            && !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll)
        {
            game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                None, ffb_model::enums::SkillId::BreakTackle, false,
                ffb_model::model::skill_use::SkillUse::WOULD_NOT_HELP,
            ));
        }
        // Java's FAILURE arm takes the Break Tackle modifier out only `if (pDoRoll)`: the Diving
        // Tackle re-check of a failed dodge (roll reported as 0) keeps it, name and minimum
        // (slann + Dribl v dwarf + Maple Highgrove bb2020 seed 9: Java "Break Tackle ST 5+" and
        // minimum 6, Rust no modifier and minimum 8).
        let failed_recheck = !do_roll
            && !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll);
        let (minimum_roll, mod_names, dodge_total) = if has_bt && !bt_saved_it && modifying_skill.is_none()
            && !failed_recheck
        {
            (min_no_bt, names_no_bt, total_no_bt)
        } else {
            (minimum_roll, mod_names, total_all)
        };
        if bt_saved_it {
            self.using_break_tackle = true;
            if let Some(pid) = player_id.as_deref() {
                // Java actingPlayer.markSkillUsed(btSkill): the activation set (the dodge-modifier
                // gate reads ActingPlayer.isSkillUsed); Break Tackle is not tracked outside it.
                crate::step::util_server_steps::mark_skill_used(game, pid, ffb_model::enums::SkillId::BreakTackle);
            }
        }
        let successful = DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll);
        self.last_minimum_roll = minimum_roll;
        self.roll_modifier_names = mod_names.clone();
        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RDODGEMIN pid={} roll={} min={} from={:?} to={:?} mods={:?} ok={}",
                player_id.as_deref().unwrap_or("-"), self.dodge_roll, minimum_roll,
                self.coordinate_from, self.coordinate_to, mod_names, successful);
        }

        // Java line 333-335: addReport(new ReportDodgeRoll(...))
        let re_rolled = self.re_roll_state.re_rolled_action.as_ref()
            .map(|a| a.name == "DODGE").unwrap_or(false)
            && self.re_roll_state.re_roll_source.is_some();
        // Java bb2025 reports only `if (pDoRoll)`; Java bb2020 (`StepMoveDodge:334`) reports
        // every evaluation, with `(pDoRoll ? fDodgeRoll : 0)` — the Diving Tackle re-check shows
        // up as roll 0 (slann bb2020 seed 3 i=35).
        use ffb_model::report::mixed::report_dodge_roll::ReportDodgeRoll;
        let mut report = ReportDodgeRoll::new(
            player_id.clone(),
            successful,
            if do_roll { self.dodge_roll } else { 0 },
            minimum_roll,
            re_rolled,
            mod_names,
            None,
        );
        if let Some((skill, st)) = stat_used {
            report = report.with_stat_value(skill.category_and_name_for(game.rules).1.to_string(), st);
        }
        game.report_list.add(report);
        // Emit one GameEvent per resolved roll (monolith parity: initial roll and
        // re-rolled resolution each produce their own DodgeRoll event).
        // The DodgeRoll event is bridged from the ReportDodgeRoll (FINISH_BACKLOG R2.2b).

        if successful {
            // Java bb2025 StepMoveDodge (the success branch, :439-475): when the dodge SUCCEEDS
            // but an eligible Diving Tackler could flip it (the DIVING_TACKLE modifier is a flat
            // +2, so minWithDt = minimumRoll + 2), Java first tries an unused Break Tackle rescue,
            // then PRE-EMPTIVELY OFFERS A RE-ROLL ("Diving Tackle can make this dodge fail.
            // Reroll the dodge now?") — the heuristic answers it through its reroll sampler and
            // an accept spends the TRR and rolls a fresh die (dwarf bb2025 seed 3 i=164: Java
            // dodge 4-success → DT threat → TRR accepted → fresh 6, r 2→1; Rust sailed on with
            // one die and the streams split). dtRerollAsked stops a second ask.
            //
            // BB2025 ONLY. `driver::make_step_for` has no `Rules::Bb2020` arm for `MoveDodge`, so
            // BB2020 games run THIS step — but the BB2020 Java StepMoveDodge's success branch is
            // bare `status = ActionStatus.SUCCESS`: it never calls `findEligibleDivingTacklers`
            // and never pre-emptively offers a re-roll (grep the bb2020 file — `DIVING_TACKLE`
            // appears only in the `fUsingDivingTackle` modifier path, never in a what-if). So for
            // BB2020 this block invented a re-roll offer Java does not make, the heuristic
            // accepted it, and the fresh die replaced a dodge that had already SUCCEEDED
            // (slann bb2020 @0 seed 3 i=18: a Blitzer's 5 beat min 4, Rust re-rolled it to a 1,
            // fell prone and handed over the turn). Edition-gate the ONE differing behaviour
            // inside the shared step rather than routing BB2020 to its staler twin.
            StepOutcome::next()
                .publish(StepParameter::ReRollUsed(self.re_roll_used || re_rolled))
                .publish(StepParameter::UsingBreakTackle(self.using_break_tackle))
        } else {
            // Try re-roll on first failure. Java bb2025: `if (fUsingDivingTackle == null &&
            // !fReRollUsed && (getReRolledAction() != DODGE || …))` — the RETRY_DODGE
            // re-evaluation after an accepted Diving Tackle is final (dwarf bb2025 seed 3 i=3:
            // Rust spent a team re-roll Java never offers). Java bb2020 (`StepMoveDodge:343`) has
            // only `!fReRollUsed && …`, so there the re-evaluation can still be re-rolled.
            let dt_blocks_reroll = false;
            // Java: `(getReRolledAction() != DODGE || (successWithoutModifiers &&
            // !TRUE.equals(usingModifierIgnoringSkill)))`.
            let reroll_branch_open = !already_rerolled
                || (success_without_modifiers && self.using_modifier_ignoring_skill != Some(true));
            if reroll_branch_open && !dt_blocks_reroll && !self.re_roll_used {
                use ffb_model::model::re_rolled_action::ReRolledAction;
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("DODGE"));

                // Skill re-roll (Dodge property canRerollDodge) — auto-used
                let skill_source = find_skill_reroll_source(game, "DODGE");
                // Java StepMoveDodge (bb2020) lines 342-354: the Dodge skill re-roll source is
                // CANCELLED when an adjacent opposing player (with tacklezones) at the FROM square
                // cancels it — `UtilCards.cancelsSkill(opponent, dodgeSkill)`; Tackle registers
                // CancelSkillProperty(canRerollDodge) (→ the cancelsCanRerollDodge property). Without
                // this, a Dodge-skill player (e.g. a Catcher) dodging next to a Tackle Blitzer wrongly
                // re-rolled its failed dodge — one extra die that broke the fall armour Java leaves
                // unbroken (human seed 13 i=255: home_04 Stunned in Rust vs Prone in Java → turnover
                // desync). Nulling the skill source falls through to the TRR offer, exactly as Java.
                let skill_source = skill_source.filter(|_| {
                    use ffb_model::util::util_player::UtilPlayer;
                    use ffb_model::model::property::NamedProperties;
                    let acting = game.acting_player.player_id.clone().unwrap_or_default();
                    let from = self.coordinate_from.unwrap_or_else(|| FieldCoordinate::new(0, 0));
                    UtilPlayer::find_adjacent_opposing_players_with_property(
                        game, &acting, from, NamedProperties::CANCELS_CAN_REROLL_DODGE, false,
                    ).is_empty()
                });
                if let Some(source) = skill_source {
                    // Java: `if (modifyingSkill != null && usingModifyingSkill == null) {
                    //   addReport(ReportModifiedDodgeResultSuccessful(modifyingSkill));
                    //   showDialog(DialogSkillUseParameter(pid, modifyingSkill, 0)); WAITING }` —
                    // Incorporeal is offered BEFORE the Dodge skill re-roll is spent.
                    if let (Some(skill), None) = (modifying_skill, self.using_modifying_skill) {
                        return self.modifying_skill_prompt(game, skill, 0);
                    }
                    // Java: `else if (ignoreModifierSkill.isPresent()) { addReport(
                    // ReportModifiedDodgeResultSuccessful(skill)); showDialog(DialogSkillUse
                    // Parameter(pid, skill, 0)); usingModifierIgnoringSkill = null; }` — Swift As
                    // The Breeze is offered BEFORE the Dodge skill re-roll is spent.
                    if let Some(skill) = ignore_modifier_skill {
                        self.using_modifier_ignoring_skill = None;
                        return self.modifying_skill_prompt(game, skill, 0);
                    }
                    // Java `RollMechanic.askForReRollIfAvailable` only SETS reRolledAction +
                    // reRollSource for a skill source; the single `useReRoll` happens on the
                    // re-entry (`StepMoveDodge.executeStep:229`), which is the `already_rerolled`
                    // branch above. Rust consumed here AND on re-entry — harmless to the dice
                    // (a skill re-roll rolls nothing and marking it used twice is idempotent) but
                    // it wrote TWO `ReportReRoll(Dodge)` where Java writes one (H.50).
                    self.re_roll_state.re_roll_source = Some(source);
                    self.dodge_roll = 0;
                    // Failed initial roll resolved — event goes first, re-roll events follow.
                    let mut out = self.execute_step(game, rng);
                    return out;
                }

                // TRR offer.
                //
                // Java reaches this branch with `skillRerollSource == null` — the Dodge skill
                // re-roll is used or CANCELLED — and calls the PLAYER overload with an explicit
                // `reRollSkill` of null:
                //
                // ```java
                // UtilServerReRoll.askForReRollIfAvailable(getGameState(), actingPlayer.getPlayer(),
                //     ReRolledActions.DODGE, minimumRoll, false, modifyingSkill, null)
                // ```
                //
                // `RollMechanic.askForReRollIfAvailable` then adds exactly ONE skill term of its
                // own — `getUnusedSkillWithProperty(player, canRerollSingleDieOncePerPeriod)` —
                // and never re-derives an action-keyed source. `ask_for_reroll_if_available` is
                // Rust's ACTING-PLAYER overload: it calls `find_skill_reroll_source(game, "DODGE")`
                // again, which resurrects the very Dodge source the Tackle filter above had just
                // nulled. The offer then went out as `ReRollOffer{source: Dodge}`, the agent took
                // it, and `use_reroll` charged an empty team-re-roll bank (human bb2025 @1e6
                // seed 3 i=32: home_10, a Halfling Hopeful with Dodge, dodging out of a Tackle
                // tacklezone with `r0` — Java takes the failure and the turnover, Rust re-rolled
                // and drove the bank to `r-1`).
                // The modifying skill rides on the same dialog (`askForReRollIfAvailable(…,
                // modifyingSkill, null)`): `dialogShown` counts `modificationSkill != null`.
                // bb2025's DialogReRollPropertiesParameter always reaches the coach; bb2020's
                // DialogReRollParameter is answered null (no draw) by the harness when the team
                // re-roll is not an option — the dodge then fails on re-entry.
                // Java: `if (modifyingSkill == null && ignoreModifierSkill.isPresent())
                // modifyingSkill = ignoreModifierSkill.get();` — it rides on the same dialog.
                let ignore_rides = modifying_skill.is_none() && ignore_modifier_skill.is_some();
                let modifying_skill = modifying_skill.or(ignore_modifier_skill);
                // Java :379-388: `if (askForReRollIfAvailable(gameState, player, DODGE, minimumRoll,
                // false, modifyingSkill, null)) { if (modifyingSkill != null) { addReport(
                // ReportModifiedDodgeResultSuccessful(modifyingSkill)); if (WAITING_FOR_SKILL_USE)
                // usingModifierIgnoringSkill = null; } status = statusToSet; }`. The skill rides on
                // DialogReRollParameter, and bb2020 RollMechanic :256-257 shows the dialog for it
                // alone (`|| modificationSkill != null`), so a Swift As The Breeze / Incorporeal
                // player with no team re-roll still waits for the coach -- Rust failed the dodge
                // without asking.
                let prompt = crate::step::util_server_re_roll::ask_for_reroll_if_available_for_with_modification(
                    game, player_id.as_deref(), "DODGE", minimum_roll, false, modifying_skill);
                if let Some(prompt) = prompt {
                    if let Some(skill) = modifying_skill {
                        game.report_list.add(
                            ffb_model::report::mixed::report_modified_dodge_result_successful::ReportModifiedDodgeResultSuccessful::new(Some(skill)));
                    }
                    if ignore_rides {
                        self.using_modifier_ignoring_skill = None;
                    }
                    self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                    self.dodge_roll = 0; // reset so the re-roll gets a fresh d6
                    return StepOutcome::cont().with_prompt(prompt);
                }
            } else if let Some(skill) = modifying_skill {
                // Java: `else if (modifyingSkill != null) { addReport(ReportModifiedDodgeResult
                // Successful); showDialog(DialogSkillUseParameter(pid, modifyingSkill, minimumRoll)) }`
                // — e.g. after Incorporeal was DECLINED, the Dodge re-roll spent and the fresh die
                // failed again.
                return self.modifying_skill_prompt(game, skill, minimum_roll);
            } else if let Some(skill) = ignore_modifier_skill {
                // Java: `else if (ignoreModifierSkill.isPresent()) { …report; showDialog(…);
                // usingModifierIgnoringSkill = null; }`
                self.using_modifier_ignoring_skill = None;
                return self.modifying_skill_prompt(game, skill, 0);
            }

            // Java: if (UtilGameOption.isOptionEnabled(game, GameOptionId.STAND_FIRM_NO_DROP_ON_FAILED_DODGE))
            if game.options.is_enabled("standFirmNoDropOnFailedDodge") {
                return StepOutcome::next()
                    .publish(StepParameter::EndPlayerAction(true));
            }
            self.fail_dodge(game)
        }
    }

    /// Java: `addReport(new ReportModifiedDodgeResultSuccessful(modifyingSkill));
    /// UtilServerDialog.showDialog(DialogSkillUseParameter(pid, modifyingSkill, …))` — WAITING.
    fn modifying_skill_prompt(&mut self, game: &mut Game, skill: ffb_model::enums::SkillId, minimum_roll: i32) -> StepOutcome {
        game.report_list.add(
            ffb_model::report::mixed::report_modified_dodge_result_successful::ReportModifiedDodgeResultSuccessful::new(Some(skill)));
        let pid = game.acting_player.player_id.clone().unwrap_or_default();
        // Java: UtilServerDialog.showDialog(getGameState(),
        //   new DialogSkillUseParameter(actingPlayer.getPlayerId(), skill, minimumRoll), false)
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                    player_id: Some(pid.clone()),
                    skill: Some(skill),
                    minimum_roll,
                    ..Default::default()
                },
            ),
            false,
        );
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: pid,
            skill_id: skill as u16,
            skill_name: format!("{:?}", skill),
        })
    }

    fn fail_dodge(&mut self, game: &mut Game) -> StepOutcome {
        use ffb_model::util::util_player::UtilPlayer;
        use ffb_model::model::property::NamedProperties;
        // BB2020 runs this shared step (its own twin is dead — driver.rs routes MoveDodge here for
        // both editions), and Java's bb2020 `StepMoveDodge.failDodge()` is two lines:
        //   publishParameter(INJURY_TYPE, new InjuryTypeDropDodge(game.getDefender()));
        //   GOTO fGotoLabelOnFailure
        // No Arm Bar dialog exists in bb2020 — `InjuryTypeDropDodge(divingTackler)` is built with
        // useArmBarModifiers=true and finds the adjacent Arm Bar players itself. Showing bb2025's
        // ARM_BAR PlayerChoice here did two wrong things: with two adjacent Arm Bar players it
        // asked, and the answer re-entered `execute_step` with the stale TRR source still set, so
        // the team re-roll was spent AGAIN (Loner + fresh dodge: old_world_alliance_ogre bb2020 @0
        // seed 29 i=24 — Rust dwarf blitzer stands on a second re-roll where Java is prone, two
        // dice ahead, one re-roll short). Reachable only once formations put two Arm Bar dwarfs
        // next to one dodge, which the heuristic setup does and the canonical never did.
        let name = match game.defender_id.as_deref() {
            Some(d) if !d.is_empty() => format!("InjuryTypeDropDodge#dt:{d}"),
            _ => "InjuryTypeDropDodge".to_string(),
        };
        // Java bb2020: publishParameter(INJURY_TYPE, new InjuryTypeDropDodge(game.getDefender()))
        let label = self.goto_label_on_failure.clone();
        StepOutcome::goto(&label).publish(StepParameter::InjuryTypeName(name))
    }
}

#[cfg(test)]
mod tests {
    // ── The Diving-Tackle what-if minimum is clamped ONCE (Java StepMoveDodge bb2025:415-441) ──

    /// AG1 dodger, bare destination square, an adjacent opposing Diving Tackler that is not
    /// adjacent to the destination, and a full re-roll bank.
    fn dt_threat_fixture(agility: i32) -> (Game, StepMoveDodge) {
        dt_threat_fixture_for(agility, ffb_model::enums::Rules::Bb2020)
    }

    fn dt_threat_fixture_for(agility: i32, rules: ffb_model::enums::Rules) -> (Game, StepMoveDodge) {
        use ffb_model::enums::{PlayerAction, PS_STANDING, PlayerState as PSt, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            rules,
        );
        let dodger = ffb_model::model::player::Player {
            id: "dodger".into(), name: "d".into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 5, agility, passing: 0, armour: 9,
            ..Default::default()
        };
        game.team_home.players.push(dodger);
        let mut tackler = ffb_model::model::player::Player {
            id: "tackler".into(), name: "t".into(), nr: 2, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 7, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        };
        tackler.starting_skills.push(SkillWithValue { skill_id: SkillId::DivingTackle, value: None });
        game.team_away.players.push(tackler);
        game.field_model.set_player_coordinate("dodger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("dodger", PSt::new(PS_STANDING));
        // Adjacent to the SOURCE only: an eligible Diving Tackler that adds no tacklezone to the
        // destination, so the bare dodge minimum is `max(2, agility)`.
        game.field_model.set_player_coordinate("tackler", FieldCoordinate::new(4, 4));
        game.field_model.set_player_state("tackler", PSt::new(PS_STANDING));
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 2;
        game.turn_data_away.rerolls = 2;
        game.acting_player.set_player("dodger".into(), PlayerAction::Move);
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new(String::new());
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        (game, step)
    }

    /// Java `dodge()`: a roll that fails with modifiers but passes bare offers an unused Swift As
    /// The Breeze BEFORE the Dodge skill re-roll is spent; using it passes the dodge on the same die
    /// and marks the skill used.
    #[test]
    fn swift_as_the_breeze_is_offered_before_the_dodge_reroll_and_passes_the_dodge() {
        use ffb_model::enums::{PS_STANDING, PlayerState as PSt, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let (mut game, mut step) = dt_threat_fixture_for(2, ffb_model::enums::Rules::Bb2020);
        {
            let p = game.team_home.player_mut("dodger").unwrap();
            p.starting_skills.push(SkillWithValue { skill_id: SkillId::Dodge, value: None });
            p.starting_skills.push(SkillWithValue { skill_id: SkillId::SwiftAsTheBreeze, value: None });
        }
        // A marker on the destination: min = max(2, 2 + 1) = 3, while the bare minimum is 2.
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "marker".into(), name: "m".into(), nr: 3, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        });
        game.field_model.set_player_coordinate("marker", FieldCoordinate::new(7, 5));
        game.field_model.set_player_state("marker", PSt::new(PS_STANDING));
        step.dodge_roll = 2;
        let mut rng = GameRng::new(1);
        let out = step.start(&mut game, &mut rng);
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::SkillUse { skill_id, .. }) =>
                assert_eq!(skill_id, SkillId::SwiftAsTheBreeze as u16),
            other => panic!("expected the Swift As The Breeze dialog, got {other:?}"),
        }
        // R7.3: Java writes ReportModifiedDodgeResultSuccessful(skill) with the offer (:463-468).
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::MODIFIED_DODGE_RESULT_SUCCESSFUL));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::SwiftAsTheBreeze, use_skill: true }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.acting_player.used_skills.contains(&SkillId::SwiftAsTheBreeze));
        assert!(!game.team_home.player("dodger").unwrap().used_skills.contains(&SkillId::Dodge));
    }

    /// Java computes the Diving-Tackle what-if as `mechanic.minimumRollDodge(game, player, withDt,
    /// stat)` where the mechanic is `Math.max(2, agility + sum(modifiers))` and the DIVING_TACKLE
    /// DodgeModifier is +2 — so the clamp is applied ONCE, after the +2. For an AG1 Kroxigor with
    /// no other modifiers that is `max(2, 1 + 2) = 3`, and a dodge roll of 3 still succeeds, so
    /// Java asks for nothing. Rust used to add +2 to the ALREADY-clamped minimum (`max(2,1) + 2 =
    /// 4`), read the 3 as flippable, and pre-emptively offered a team re-roll the heuristic then
    /// spent (slann bb2025 @0 seed 43 i=85: two extra dice, home re-rolls 2 → 1).
    #[test]
    fn diving_tackle_what_if_minimum_is_clamped_once_for_ag1() {
        let (mut game, mut step) = dt_threat_fixture(1);
        step.dodge_roll = 3;
        let mut rng = GameRng::new(0);
        let out = step.execute_step(&mut game, &mut rng);
        assert!(out.prompt.is_none(),
            "max(2, 1+2) = 3 <= roll 3: Diving Tackle cannot flip this dodge, so Java offers no \
             re-roll — got {:?}", out.prompt);
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
    }

    /// The whole pre-emptive Diving-Tackle re-roll is a BB2025 addition. `make_step_for` has no
    /// `Rules::Bb2020` arm for `MoveDodge`, so BB2020 runs this same file — but the BB2020 Java
    /// StepMoveDodge's success branch is bare `status = ActionStatus.SUCCESS` and never calls
    /// `findEligibleDivingTacklers`. Offering here re-rolled dodges that had already succeeded
    /// (slann bb2020 @0 seed 3 i=18: Blitzer's 5 beat min 4, the fresh die was a 1 → prone →
    /// turnover).
    #[test]
    fn bb2020_never_pre_emptively_offers_the_diving_tackle_reroll() {
        let (mut game, mut step) = dt_threat_fixture_for(3, ffb_model::enums::Rules::Bb2020);
        step.dodge_roll = 3;
        let mut rng = GameRng::new(0);
        let out = step.execute_step(&mut game, &mut rng);
        assert!(out.prompt.is_none(),
            "BB2020 Java's success branch is bare SUCCESS — no Diving-Tackle what-if, no re-roll \
             offer — got {:?}", out.prompt);
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
    }

    // ── Break Tackle consumption (Java StepMoveDodge bb2025:363-380 + 516-521) ────────────

    /// Java: when the dodge succeeds ONLY thanks to Break Tackle, `fUsingBreakTackle = true;
    /// actingPlayer.markSkillUsed(btSkill)` — ONE BT per activation. Rust never marked it, so the
    /// Deathroller's second dodge of the activation got the -3 again (dwarf bb2025 seed 43 k=31:
    /// Java min=6 mods="1 Tacklezone", Rust min=3 with "Break Tackle ST 5+").
    #[test]
    fn break_tackle_that_saved_the_dodge_is_consumed() {
        use ffb_model::enums::SkillId;
        let (mut game, mut step) = bt_dodge_fixture();
        // roll 3: base AG4 + 1 TZ = min 5 fails bare; with BT ST5+ (-3) min 2 succeeds.
        step.dodge_roll = 3;
        let mut rng = GameRng::new(0);
        let out = step.execute_step(&mut game, &mut rng);
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert!(step.using_break_tackle, "BT saved the dodge -> fUsingBreakTackle");
        // Java actingPlayer.markSkillUsed: one per activation, the activation's set only.
        assert!(game.acting_player.used_skills.contains(&SkillId::BreakTackle),
            "BT must be marked used (one per activation)");
        assert!(!game.player("dodger").unwrap().used_skills.contains(&SkillId::BreakTackle));
    }

    /// Java: when the roll succeeds even WITHOUT Break Tackle, the modifier is dropped and BT is
    /// NOT consumed (the reported minimum is the bare one).
    #[test]
    fn break_tackle_not_needed_is_not_consumed() {
        use ffb_model::enums::SkillId;
        let (mut game, mut step) = bt_dodge_fixture();
        step.dodge_roll = 6; // succeeds bare
        let mut rng = GameRng::new(0);
        step.execute_step(&mut game, &mut rng);
        assert!(!step.using_break_tackle);
        assert!(!game.player("dodger").unwrap().used_skills.contains(&SkillId::BreakTackle),
            "BT unused when the bare roll already succeeds");
    }

    /// Java FAILURE branch: BT could not save the dodge → `ReportSkillUse(null, btSkill, false,
    /// WOULD_NOT_HELP)` before the dodge roll report (dwarf_vs_orc bb2020 seed 3).
    #[test]
    fn break_tackle_that_cannot_save_the_dodge_reports_would_not_help() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = bt_dodge_fixture();
        step.dodge_roll = 1; // fails even with BT
        let mut rng = GameRng::new(0);
        step.execute_step(&mut game, &mut rng);
        let ids: Vec<ReportId> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        let su = ids.iter().position(|i| *i == ReportId::SKILL_USE).expect("BT wouldNotHelp report");
        let dr = ids.iter().position(|i| *i == ReportId::DODGE_ROLL).expect("dodge roll report");
        assert!(su < dr, "skillUse precedes the dodge roll: {ids:?}");
        assert!(!step.using_break_tackle);
    }

    /// Java `StepMoveDodge.dodge` FAILURE branch: `uncanceledDodgeRerollSource` returns null when
    /// an adjacent opponent cancels the Dodge re-roll (Tackle registers
    /// `CancelSkillProperty(canRerollDodge)`), and the fall-back ask is the PLAYER overload with an
    /// explicit `reRollSkill` of null:
    ///
    /// ```java
    /// UtilServerReRoll.askForReRollIfAvailable(getGameState(), actingPlayer.getPlayer(),
    ///     ReRolledActions.DODGE, minimumRoll, false, modifyingSkill, null)
    /// ```
    ///
    /// With an empty team-re-roll bank `RollMechanic.askForReRollIfAvailable` shows NO dialog, so
    /// the failed dodge stands and the step goes to its failure label. Rust used the ACTING-PLAYER
    /// overload, which re-derived the Dodge source the Tackle filter had just nulled and offered it
    /// (human bb2025 @1e6 seed 3 i=32).
    #[test]
    fn tackle_cancelled_dodge_reroll_is_not_re_offered_with_an_empty_bank() {
        use ffb_model::enums::{PlayerAction, PS_STANDING, PlayerState as PSt, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        // 3.2.0: from RE_ROLL_SKILL_ALWAYS_RESOLVED on (0909 ReRollService.java:37-44) the null
        // re-roll skill is resolved again with an empty ignore set and Dodge is offered.
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let mut dodger = Player {
            id: "dodger".into(), name: "d".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 2, agility: 3, passing: 4, armour: 7,
            ..Default::default()
        };
        dodger.starting_skills.push(SkillWithValue { skill_id: SkillId::Dodge, value: None });
        game.team_home.players.push(dodger);
        let mut tackler = Player {
            id: "tackler".into(), name: "t".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        };
        tackler.starting_skills.push(SkillWithValue { skill_id: SkillId::Tackle, value: None });
        game.team_away.players.push(tackler);
        game.field_model.set_player_coordinate("dodger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("dodger", PSt::new(PS_STANDING));
        game.field_model.set_player_coordinate("tackler", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("tackler", PSt::new(PS_STANDING));
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        // Java `isTeamReRollAvailable`: an empty bank offers nothing.
        game.turn_data_home.rerolls = 0;
        game.acting_player.set_player("dodger".into(), PlayerAction::Move);
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 4));
        step.dodge_roll = 1; // a natural 1 always fails
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert!(out.prompt.is_none(),
            "Tackle cancels the Dodge re-roll and the bank is empty: Java shows no dialog, got {:?}",
            out.prompt);
        assert_eq!(out.action, StepAction::GotoLabel, "the failed dodge goes to the failure label");
    }

    /// Java bb2020 StepMoveDodge, failure arm: the Break Tackle modifier is taken out of the
    /// dodge modifiers only `if (pDoRoll)`. The Diving Tackle re-check of a failed dodge runs
    /// with pDoRoll false (`using_diving_tackle` answered), reports roll 0 and KEEPS the Break
    /// Tackle modifier in its report, name and minimum (slann + Dribl v dwarf + Maple Highgrove
    /// bb2020 seed 9). A first evaluation (pDoRoll true) that fails drops it.
    #[test]
    fn a_diving_tackle_recheck_keeps_the_break_tackle_modifier_in_its_report() {
        use ffb_model::report::report_id::ReportId;
        let dodge_report = |game: &Game| {
            game.report_list.get_reports().iter()
                .filter(|r| r.get_id() == ReportId::DODGE_ROLL)
                .last()
                .and_then(|r| r.to_json())
                .expect("a dodge roll report")
        };
        let mentions_bt = |json: &serde_json::Value| json["rollModifiers"].as_array()
            .map(|a| a.iter().any(|m| m.as_str().is_some_and(|s| s.starts_with("Break Tackle"))))
            .unwrap_or(false);

        // The re-check: pDoRoll false.
        let (mut game, mut step) = bt_dodge_fixture();
        step.dodge_roll = 1;
        step.using_diving_tackle = Some(false);
        step.execute_step(&mut game, &mut GameRng::new(0));
        let json = dodge_report(&game);
        assert_eq!(json["roll"], 0, "the re-check reports roll 0");
        assert!(mentions_bt(&json), "the re-check keeps Break Tackle: {json}");

        // The first evaluation of the same failed roll: pDoRoll true, Break Tackle dropped.
        let (mut game, mut step) = bt_dodge_fixture();
        step.dodge_roll = 1;
        step.execute_step(&mut game, &mut GameRng::new(0));
        let json = dodge_report(&game);
        assert!(!mentions_bt(&json), "a rolled failure drops Break Tackle: {json}");
    }

    fn bt_dodge_fixture() -> (Game, StepMoveDodge) {
        use ffb_model::enums::{PlayerAction, PS_STANDING, PlayerState as PSt, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2020,
        );
        let mut dodger = ffb_model::model::player::Player {
            id: "dodger".into(), name: "d".into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 4, strength: 7, agility: 4, passing: 6, armour: 11,
            ..Default::default()
        };
        dodger.starting_skills.push(SkillWithValue { skill_id: SkillId::BreakTackle, value: None });
        game.team_home.players.push(dodger);
        let mut marker = ffb_model::model::player::Player {
            id: "marker".into(), name: "m".into(), nr: 2, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        };
        let _ = &mut marker;
        game.team_away.players.push(marker);
        game.field_model.set_player_coordinate("dodger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("dodger", PSt::new(PS_STANDING));
        // marker adjacent to the DESTINATION so the dodge has 1 TZ
        game.field_model.set_player_coordinate("marker", FieldCoordinate::new(7, 5));
        game.field_model.set_player_state("marker", PSt::new(PS_STANDING));
        game.acting_player.set_player("dodger".into(), PlayerAction::Move);
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new(String::new());
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        (game, step)
    }

    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, TurnMode};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    /// Java StepFactory: a BB2020 game builds `bb2020.move.StepMoveDodge` (one unit with the
    /// bb2020 Move sequence, GO_FOR_IT and JUMP: see step_go_for_it.rs).
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::MoveDodge, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::move_::step_move_dodge::"));
    }

    /// Java bb2020 failDodge is two lines: publish INJURY_TYPE InjuryTypeDropDodge(defender) and
    /// GOTO the failure label. No Arm Bar dialog, no STEADY_FOOTING_CONTEXT, and the diving
    /// tackler (game.getDefender()) travels with the injury type.
    #[test]
    fn a_failed_dodge_publishes_the_injury_type_without_a_dialog() {
        for defender in [None, Some("dt".to_string())] {
            let mut game = make_game();
            game.defender_id = defender.clone();
            let mut step = StepMoveDodge::new("fall".into());
            let out = step.fail_dodge(&mut game);
            assert_eq!(out.action, StepAction::GotoLabel);
            assert_eq!(out.goto_label.as_deref(), Some("fall"));
            assert!(out.prompt.is_none());
            let name = out.published.iter().find_map(|p| match p {
                StepParameter::InjuryTypeName(n) => Some(n.clone()),
                _ => None,
            }).expect("INJURY_TYPE");
            match defender {
                Some(d) => assert_eq!(name, format!("InjuryTypeDropDodge#dt:{d}")),
                None => assert_eq!(name, "InjuryTypeDropDodge"),
            }
            assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
        }
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    fn add_player(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some(id.into());
        game.acting_player.dodging = true;
    }

    /// Java bb2020 StepMoveDodge :373-388 with no Dodge skill re-roll: a roll that fails with
    /// modifiers but passes bare makes Swift As The Breeze the `modifyingSkill` of
    /// `askForReRollIfAvailable(..., modifyingSkill, null)`. bb2020 RollMechanic :256-264 shows
    /// DialogReRollParameter for it even with an empty bank (`|| modificationSkill != null`) and
    /// names it; the step writes ReportModifiedDodgeResultSuccessful and waits. Declining
    /// (re-roll source null) fails the dodge on re-entry (:192-196). Rust failed the dodge at once.
    #[test]
    fn swift_as_the_breeze_rides_on_the_re_roll_dialog_with_an_empty_bank() {
        use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "p1");
        game.team_home.player_mut("p1").unwrap().starting_skills.push(SkillWithValue::new(SkillId::SwiftAsTheBreeze));
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        // A marker next to the destination only: min 3 + 1 = 4, bare min 3.
        game.team_away.players.push(Player {
            id: "m".into(), name: "m".into(), nr: 2, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        });
        game.field_model.set_player_coordinate("m", FieldCoordinate::new(7, 5));
        game.field_model.set_player_state("m", PlayerState::new(PS_STANDING));
        let mut step = StepMoveDodge::new("fail".into());
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        step.dodge_roll = 3;
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollOffer { team_re_roll_option: false, .. })),
            "{:?}", out.prompt);
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRoll(d)) =>
                assert_eq!(d.modifying_skill, Some(SkillId::SwiftAsTheBreeze)),
            other => panic!("expected DialogReRollParameter, got {other:?}"),
        }
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::MODIFIED_DODGE_RESULT_SUCCESSFUL));
        assert_eq!(rng.call_count, 0);
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
        assert_eq!(rng.call_count, 0, "a declined dialog rolls nothing");
    }

    #[test]
    fn success_on_roll_two_or_above_returns_next_step() {
        let mut game = make_game();
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 4;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn failure_on_roll_one_goes_to_failure_label() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "p1");
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    /// Java `StepMoveDodge.executeStep` (bb2025): with reRolledAction=DODGE and a live
    /// reRollSource, EVERY entry re-runs useReRoll and rolls a FRESH dodge die — including the
    /// ARM_BAR PlayerChoice re-entry (chaos bb2025 seed 28 i=60: the answer burns a SECOND team
    /// re-roll and the fresh die succeeds; Rust reused the stale failed die and fell).
    #[test]
    fn arm_bar_answer_rerolls_the_dodge_with_a_fresh_die() {
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.dodging = true;
        game.turn_data_mut().rerolls = 2;
        let mut step = StepMoveDodge::new("fail".into());
        step.re_roll_state.re_rolled_action =
            Some(ffb_model::model::re_rolled_action::ReRolledAction::new("DODGE"));
        step.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
        step.dodge_roll = 2; // the stale failed die from before the ARM_BAR prompt
        // Seed whose first d6 is a 6 — the fresh roll must succeed where the stale 2 fails.
        let mut seed = 0u64;
        loop {
            if ffb_model::util::rng::GameRng::new(seed).d6() == 6 { break; }
            seed += 1;
        }
        let mut rng = ffb_model::util::rng::GameRng::new(seed);
        let before = rng.call_count;
        let out = step.handle_command(
            &Action::SelectPlayer { player_id: String::new() }, &mut game, &mut rng);
        assert!(rng.call_count > before, "the ARM_BAR re-entry must roll a fresh dodge die");
        assert_eq!(out.action, StepAction::NextStep,
            "a fresh 6 succeeds; the stale 2 must not be reused");
    }

    /// The Java-defect test of this step lives in `src/java_defects/` (docs/JAVA_DEFECTS.md).
    mod java_defect {
        use super::*;
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/java_defects/jd005_move_dodge.rs"));
    }

    /// Regression (human seed 13): a Dodge-skill player's failed-dodge re-roll is CANCELLED by an
    /// adjacent opposing Tackle player at the FROM square (Java StepMoveDodge lines 342-354 —
    /// UtilCards.cancelsSkill via Tackle's CancelSkillProperty(canRerollDodge)). With the Tackle
    /// opponent the skill re-roll must NOT fire (no fresh die rolled → the preset failing roll
    /// stands → fall); without it, the Dodge skill re-roll fires (resets + rolls a fresh die).
    #[test]
    fn tackle_opponent_cancels_dodge_skill_reroll() {
        use ffb_model::enums::{SkillId, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let dodger_with_tackle_neighbour = |tackle: bool| -> u64 {
            let mut game = make_game();
            game.home_playing = true;
            game.set_turn_mode(ffb_model::enums::TurnMode::Regular); // skill re-roll requires Regular
            game.turn_data_home.rerolls = 0; // no TRR — isolate the skill re-roll
            // Home dodger with the Dodge skill at (5,5).
            game.team_home.players.push(Player {
                id: "p1".into(), name: "p1".into(), nr: 1, position_id: "catcher".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                starting_skills: vec![SkillWithValue::new(SkillId::Dodge)],
                extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
                niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0,
                race: None, is_big_guy: false, ..Default::default()
            });
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.dodging = true;
            // Opposing player adjacent to the FROM square (5,5), with/without Tackle.
            game.team_away.players.push(Player {
                id: "opp".into(), name: "opp".into(), nr: 2, position_id: "blitzer".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                starting_skills: if tackle { vec![SkillWithValue::new(SkillId::Tackle)] } else { vec![] },
                extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
                niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0,
                race: None, is_big_guy: false, ..Default::default()
            });
            game.field_model.set_player_coordinate("opp", FieldCoordinate::new(5, 6));
            game.field_model.set_player_state("opp", PlayerState::new(PS_STANDING));

            let mut step = StepMoveDodge::new("fail".into());
            step.coordinate_from = Some(FieldCoordinate::new(5, 5));
            step.coordinate_to = Some(FieldCoordinate::new(6, 6));
            step.dodge_roll = 1; // preset failing roll — start() rolls no initial die
            let mut rng = GameRng::new(0);
            step.start(&mut game, &mut rng);
            rng.call_count
        };
        // Tackle adjacent → skill re-roll cancelled → no fresh die rolled.
        assert_eq!(dodger_with_tackle_neighbour(true), 0,
            "an adjacent Tackle opponent must cancel the Dodge skill re-roll (no re-roll die)");
        // No Tackle → Dodge skill re-roll fires → one fresh die rolled.
        assert_eq!(dodger_with_tackle_neighbour(false), 1,
            "without Tackle the Dodge skill re-roll must fire (one fresh die)");
    }

    /// Java bb2020/bb2025 `StepMoveDodge.dodge`: a failed dodge that adding the player's ST would
    /// save, with the Dodge skill re-roll available, first shows the Incorporeal SkillUse dialog;
    /// accepting it passes the dodge with NO further die and consumes the skill (star tier:
    /// bb2020 Gretchen Wächter, chaos_pact vs khemri seed 1).
    #[test]
    fn incorporeal_is_offered_before_the_dodge_reroll_and_passes_the_dodge() {
        use ffb_model::enums::{SkillId, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        game.team_home.players.push(Player {
            id: "g".into(), name: "g".into(), nr: 1, position_id: "star".into(),
            movement: 7, strength: 3, agility: 2, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Dodge), SkillWithValue::new(SkillId::Incorporeal)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("g", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("g", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("g".into());
        game.acting_player.dodging = true;
        game.team_away.players.push(Player {
            id: "opp".into(), name: "opp".into(), nr: 2, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("opp", FieldCoordinate::new(7, 7));
        game.field_model.set_player_state("opp", PlayerState::new(PS_STANDING));

        let mut step = StepMoveDodge::new("fail".into());
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6)); // 1 tacklezone → min 3
        step.dodge_roll = 2;
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })),
            "Incorporeal must be offered, not the Dodge re-roll: {:?}", out.prompt);
        // R7.3: Java writes ReportModifiedDodgeResultSuccessful(skill) with the offer (:463-468).
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::MODIFIED_DODGE_RESULT_SUCCESSFUL));
        assert_eq!(rng.call_count, 0);

        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Incorporeal, use_skill: true }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep, "2 + ST 3 beats min 3");
        assert_eq!(rng.call_count, 0, "no fresh die when the skill is used");
        assert!(game.player("g").unwrap().used_skills.contains(&SkillId::Incorporeal));
        assert!(!game.player("g").unwrap().used_skills.contains(&SkillId::Dodge));
    }

    #[test]
    fn fresh_dodge_die_is_published_as_dodge_roll() {
        // Java `dodge(pDoRoll=true)`: `publishParameter(new StepParameter(DODGE_ROLL,
        // rollSkill()))` — the die must reach `StepDivingTackle`, whose whole body is gated on
        // `dodgeRoll > 0`. Before the fix nothing in the engine published it (BACKLOG §H.60).
        let mut game = make_game();
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        let mut rng = GameRng::new(7);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(rng.call_count, 1, "one fresh d6");
        let published: Vec<i32> = out.published.iter().filter_map(|p| match p {
            StepParameter::DodgeRoll(v) => Some(*v),
            _ => None,
        }).collect();
        assert_eq!(published, vec![step.dodge_roll], "the rolled die is published exactly once");
        assert!((1..=6).contains(&step.dodge_roll));
    }

    #[test]
    fn preset_dodge_roll_is_not_republished() {
        // Java `dodge(pDoRoll=false)` (a RETRY_DODGE re-entry with usingDivingTackle set)
        // publishes nothing — the step reuses the die the stack already carries.
        let mut game = make_game();
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 6;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DodgeRoll(_))));
    }

    #[test]
    fn success_publishes_re_roll_used_false() {
        let mut game = make_game();
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 3;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ReRollUsed(false))));
    }

    #[test]
    fn success_publishes_using_break_tackle_state() {
        let mut game = make_game();
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 5;
        step.using_break_tackle = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingBreakTackle(true))));
    }

    #[test]
    fn not_dodging_returns_next_step_immediately() {
        let mut game = make_game();
        game.acting_player.dodging = false;
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.is_empty());
    }

    #[test]
    fn set_parameter_dodge_roll_accepted() {
        let mut step = StepMoveDodge::new("fail".into());
        assert!(step.set_parameter(&StepParameter::DodgeRoll(4)));
        assert_eq!(step.dodge_roll, 4);
    }

    #[test]
    fn failure_with_trr_offers_reroll_prompt() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    #[test]
    fn accept_reroll_then_success_returns_next_step() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        step.dodge_roll = 5; // success on re-roll
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn decline_reroll_goes_to_failure_label() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn stand_firm_no_drop_option_returns_next_step_on_failure() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        game.options.set("standFirmNoDropOnFailedDodge", "true");
        add_player(&mut game, "p1");
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn stand_firm_no_drop_option_disabled_still_goes_to_failure_label() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "p1");
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn success_emits_dodge_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 6;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::DODGE_ROLL));
    }

    #[test]
    fn failure_emits_dodge_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.dodging = true;
        let mut step = StepMoveDodge::new("fail".into());
        step.dodge_roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::DODGE_ROLL));
    }

}
