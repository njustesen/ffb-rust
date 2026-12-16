use ffb_model::enums::{Direction, SkillId, TurnMode};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::prompts::AgentPrompt;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::rng::GameRng;
use ffb_mechanics::bb2025::throw_in_mechanic::ThrowInMechanic;
use ffb_mechanics::throw_in_mechanic::ThrowInMechanic as ThrowInMechanicTrait;
use ffb_mechanics::modifiers::catch_context::CatchContext;
use ffb_mechanics::modifiers::catch_modifier_factory::CatchModifierFactory;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::framework::{Step, StepAction, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter, SequenceStep};
use crate::step::generator::common::SpikedBallApo;
use ffb_model::option::game_option_id;
use crate::step::util_server_catch_scatter_throw_in::UtilServerCatchScatterThrowIn;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, ask_for_reroll_if_available_for, use_reroll};
use ffb_model::report::report_catch_roll::ReportCatchRoll;
use ffb_model::report::report_scatter_ball::ReportScatterBall;
use ffb_model::report::report_throw_in::ReportThrowIn;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::enums::ReRollSource;
use crate::skill_behaviour::dispatch;

// Model's CatchScatterThrowInMode (SCREAMING_SNAKE_CASE) needed for CatchContext.

// ── Hook state ─────────────────────────────────────────────────────────────────

/// Java: StepCatchScatterThrowIn.StepState (the subset needed by the Catch/MonstrousMouth
/// skill-modifier hooks) — mutable state passed through executeStepHooks.
/// Exported so Catch/MonstrousMouth step-modifiers can downcast to it.
#[derive(Debug)]
pub struct StepCatchHookState {
    /// Java: state.catcher.getId() — carried as a player id for headless
    pub catcher_id: String,
    /// Java: state.rerollCatch — out-param, true when a skill grants an automatic catch reroll
    pub reroll_catch: bool,
    /// Java: step.setReRolledAction(...) — out-param
    pub re_rolled_action: Option<ReRolledAction>,
    /// Java: step.setReRollSource(...) — out-param
    pub re_roll_source: Option<ReRollSource>,
}

impl StepCatchHookState {
    pub fn new(catcher_id: String) -> Self {
        Self { catcher_id, reroll_catch: false, re_rolled_action: None, re_roll_source: None }
    }
}

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepCatchScatterThrowIn.
///
/// Dispatches on CatchScatterThrowInMode to handle:
///   - Catch ball (regular, hand-off, accurate pass, kickoff, scatter, punt)
///   - Bomb catch variants (CATCH_BOMB, DEFLECTED_BOMB, …)
///   - Ball scatter (one bounce or 3-square scatter)
///   - Throw-in
///   - Failed-catch / failed-pick-up (with spiked-ball apo sub-sequence)
///   - Diving catch (3-phase: ASK_HOME → ASK_AWAY → PROCESS)
///
/// Uses StepAction::Repeat to loop: Java pushCurrentStepOnStack+NEXT_STEP
/// and Java REPEAT both map to Rust Repeat (driver re-calls start() on same instance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivingCatchPhase {
    AskHome,
    AskAway,
    Process,
    /// §U1.5 DIVING_CATCH_CHOICE (0909 `StepCatchScatterThrowIn.java:864-870`): the acting team is
    /// asked first, then the other team.
    AskActive,
    AskPassive,
}

impl Default for DivingCatchPhase {
    fn default() -> Self { DivingCatchPhase::AskHome }
}

pub struct StepCatchScatterThrowIn {
    /// Java: fCatcherId
    pub catcher_id: Option<String>,
    /// Java: fScatterBounds — computed at start of execute_step from TurnMode
    pub scatter_bounds: FieldCoordinateBounds,
    /// Java `fScatterBounds != null` (it is null until the first execution); only the step JSON
    /// reads it (`toJsonValue` writes SCATTER_BOUNDS only when set).
    pub scatter_bounds_set: bool,
    /// Java: fCatchScatterThrowInMode
    pub catch_scatter_throw_in_mode: Option<CatchScatterThrowInMode>,
    /// Java: fThrowInCoordinate
    pub throw_in_coordinate: Option<FieldCoordinate>,
    /// Java: fBombMode
    pub bomb_mode: bool,
    /// Java: evaluate (blast-it flag for catch re-evaluation)
    pub evaluate: bool,
    /// Java: phase (DivingCatchPhase) — default ASK_HOME
    pub phase: DivingCatchPhase,
    /// Java: divingCatchControlTeam
    pub diving_catch_control_team: Option<String>,
    /// Java: divingCatchers (List<String> player IDs)
    pub diving_catchers: Vec<String>,
    /// Java: roll (catch roll result)
    pub roll: i32,
    /// Java: usingModifyingSkill (Boolean tristate)
    pub using_modifying_skill: Option<bool>,
    /// Java: state.rerollCatch (from AbstractStepWithReRoll / hooks)
    pub reroll_catch: bool,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// Java: transient boolean repeat
    pub repeat: bool,
    /// Java `getGameState().getPassState().isDeflectionSuccessful()` -- Rust carries the pass
    /// state as published parameters (bb2020 StepIntercept / StepCloudBurster).
    pub deflection_successful: bool,
    /// §U1.5 DIVING_CATCH_CHOICE: the step runs the 0909 catch-choice flow (set at the first
    /// execution with the switch on; Java's `divingCatchers` is then a nullable list).
    pub naf_flow: bool,
    /// 0909 `divingCatchers` (`List<String>`, null until `askForDivingCatch` first runs):
    /// every adjacent player of either team with a usable Diving Catch.
    pub naf_diving_catchers: Option<Vec<String>>,
    /// Pending prompt (mirrors Java's game.dialogParameter). Set by catch_ball/diving_catch.
    pending_prompt: Option<AgentPrompt>,
    /// Events accumulated during this invocation of execute_step.
    pending_events: Vec<GameEvent>,
    /// Parameters to publish accumulated during this invocation.
    pending_published: Vec<StepParameter>,
    /// Set when SPIKED_BALL triggers in handle_failed_catch — push SpikedBallApo before scatter.
    pending_spiked_ball: bool,
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS (n251 e8f51dc98, n252 52830c0f4, n273 ad1e00437; 1121
    /// StepCatchScatterThrowIn.java:126-129): the 1121 catch rescue flow ran (bb2025 from the
    /// switch on); its JSON keys are written only then.
    pub rework: bool,
    /// 1121 `reRollUsed`.
    pub re_roll_used: bool,
    /// 1121 `awaitingRescue`.
    pub awaiting_rescue: bool,
    /// 1121 `modifierChosen`.
    pub modifier_chosen: bool,
    /// 1121 `selectedModifierSkills`.
    pub selected_modifier_skills: Vec<SkillId>,
    /// Rust bridge: the re-roll skill the open rescue dialog offered without a team re-roll.
    offered_re_roll_skill: Option<SkillId>,
    /// Java `getResult().getNextAction() == NEXT_STEP`: the step's StepResult keeps its next
    /// action across executions (`StepResult.reset` :33-37 clears reports only; `AbstractStep.
    /// repeat` :102-105 sets CONTINUE). It is NEXT_STEP when the step re-runs after
    /// `pushCurrentStepOnStack()` + NEXT_STEP (:482-484, :513). JD-013.
    java_next_step: bool,
}

impl StepCatchScatterThrowIn {
    pub fn new() -> Self {
        Self {
            catcher_id: None,
            scatter_bounds: FieldCoordinateBounds::FIELD,
            scatter_bounds_set: false,
            catch_scatter_throw_in_mode: None,
            throw_in_coordinate: None,
            bomb_mode: false,
            evaluate: false,
            phase: DivingCatchPhase::AskHome,
            diving_catch_control_team: None,
            diving_catchers: Vec::new(),
            roll: 0,
            using_modifying_skill: None,
            reroll_catch: false,
            re_roll_state: ReRollState::new(),
            repeat: false,
            deflection_successful: false,
            naf_flow: false,
            naf_diving_catchers: None,
            pending_prompt: None,
            pending_events: Vec::new(),
            pending_published: Vec::new(),
            pending_spiked_ball: false,
            rework: false,
            re_roll_used: false,
            awaiting_rescue: false,
            modifier_chosen: false,
            selected_modifier_skills: Vec::new(),
            offered_re_roll_skill: None,
            java_next_step: false,
        }
    }
}

impl Default for StepCatchScatterThrowIn {
    fn default() -> Self { Self::new() }
}

impl Step for StepCatchScatterThrowIn {
    fn id(&self) -> StepId { StepId::CatchScatterThrowIn }

    /// Java `toJsonValue` (:828-845) after AbstractStepWithReRoll's keys. SCATTER_BOUNDS is only
    /// set inside an execution (never on a waiting step); USING_MODIFYING_SKILL is a Boolean,
    /// absent while null; REPORT_LIST is the step's collected reports (Rust adds reports to the
    /// game directly, so the list is always empty here).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
        // Java :831-833: SCATTER_BOUNDS only once `fScatterBounds` is set (first execution).
        if self.scatter_bounds_set {
            obj.insert("scatterBounds".into(), step_json::bounds(&self.scatter_bounds));
        }
        obj.insert("catchScatterThrowInMode".into(), self.catch_scatter_throw_in_mode.map(|m| m.get_name()).into());
        obj.insert("throwInCoordinate".into(), step_json::coordinate(self.throw_in_coordinate));
        obj.insert("bombMode".into(), self.bomb_mode.into());
        obj.insert("stepPhase".into(), match self.phase {
            DivingCatchPhase::AskHome => "ASK_HOME",
            DivingCatchPhase::AskAway => "ASK_AWAY",
            DivingCatchPhase::Process => "PROCESS",
            DivingCatchPhase::AskActive => "ASK_ACTIVE",
            DivingCatchPhase::AskPassive => "ASK_PASSIVE",
        }.into());
        if self.naf_flow {
            // 0909 `toJsonValue` (:818-821): no TEAM_ID; PLAYER_IDS only once computed.
            if let Some(ref divers) = self.naf_diving_catchers {
                obj.insert("playerIds".into(), step_json::strings(Some(divers)));
            }
        } else {
            obj.insert("teamId".into(), self.diving_catch_control_team.as_deref().into());
            obj.insert("playerIds".into(), step_json::strings(Some(&self.diving_catchers)));
        }
        obj.insert("roll".into(), self.roll.into());
        // 1121 toJsonValue (:973-977): RE_ROLL_USED, AWAITING_RESCUE, SELECTED_AGILITY_MODIFIER_SKILLS.
        if self.rework {
            obj.insert("reRollUsed".into(), self.re_roll_used.into());
            obj.insert("awaitingRescue".into(), self.awaiting_rescue.into());
            obj.insert("selectedAgilityModifierSkills".into(), serde_json::Value::Array(
                self.selected_modifier_skills.iter().map(|s| serde_json::Value::from(s.category_and_name_for(_rules).1)).collect()));
        }
        if let Some(using) = self.using_modifying_skill {
            obj.insert("usingModifyingSkill".into(), using.into());
        }
        obj.insert("evaluate".into(), self.evaluate.into());
        obj.insert("reportList".into(), serde_json::json!({ "reports": [] }));
    }

    /// Java `bb2025.shared.StepCatchScatterThrowIn.initFrom` (:848-876): AbstractStepWithReRoll's
    /// keys, CATCHER_ID, SCATTER_BOUNDS (null when absent), CATCH_SCATTER_THROW_IN_MODE,
    /// THROW_IN_COORDINATE, BOMB_MODE, STEP_PHASE, TEAM_ID, PLAYER_IDS, ROLL (only when defined),
    /// USING_MODIFYING_SKILL, EVALUATE. R5.4c gap: REPORT_LIST has no Rust field (Rust adds
    /// reports to the game directly), so a non-empty list is not read back.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.catcher_id = j.opt_str("catcherId");
        let bounds = obj.get("scatterBounds").and_then(|b| {
            let corner = |key: &str| b.get(key).and_then(serde_json::Value::as_array).and_then(|a| {
                Some(FieldCoordinate::new(a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))
            });
            Some(FieldCoordinateBounds { top_left: corner("topLeft")?, bottom_right: corner("bottomRight")? })
        });
        self.scatter_bounds_set = bounds.is_some();
        self.scatter_bounds = bounds.unwrap_or(FieldCoordinateBounds::FIELD);
        self.catch_scatter_throw_in_mode = j.opt_str("catchScatterThrowInMode")
            .and_then(|m| CatchScatterThrowInMode::for_name_loaded(&m));
        self.throw_in_coordinate = j.coordinate("throwInCoordinate");
        self.bomb_mode = j.bool("bombMode");
        self.phase = match j.opt_str("stepPhase").as_deref() {
            Some("ASK_AWAY") => DivingCatchPhase::AskAway,
            Some("PROCESS") => DivingCatchPhase::Process,
            Some("ASK_ACTIVE") => DivingCatchPhase::AskActive,
            Some("ASK_PASSIVE") => DivingCatchPhase::AskPassive,
            _ => DivingCatchPhase::AskHome,
        };
        if matches!(self.phase, DivingCatchPhase::AskActive | DivingCatchPhase::AskPassive) {
            // 0909 `initFrom` (:844-849): PLAYER_IDS only when defined.
            self.naf_flow = true;
            self.naf_diving_catchers = j.strings("playerIds");
        }
        self.diving_catch_control_team = j.opt_str("teamId");
        self.diving_catchers.extend(j.strings("playerIds").unwrap_or_default());
        if let Some(roll) = j.opt_i32("roll") {
            self.roll = roll;
        }
        self.using_modifying_skill = j.opt_bool("usingModifyingSkill");
        self.evaluate = j.bool("evaluate");
        // 1121 initFrom (:1010-1021).
        if obj.contains_key("awaitingRescue") {
            self.rework = true;
            self.re_roll_used = j.bool("reRollUsed");
            self.awaiting_rescue = j.bool("awaitingRescue");
            self.selected_modifier_skills = obj.get("selectedAgilityModifierSkills").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str())
                    .filter_map(|n| ffb_model::factory::skill_factory::SkillFactory::for_name_in(_rules, n)).collect())
                .unwrap_or_default();
        }
    }

    /// R5.4e: what Java's `toJsonValue` (:823-845) does not write: state.rerollCatch, the
    /// transient repeat flag, PassState.deflectionSuccessful (R5.4d2), and the Rust bridges for
    /// the open dialog and a pending Spiked Ball. Carried across a reload.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_put;
        unsaved_put(obj, "pendingPrompt", &self.pending_prompt);
        unsaved_put(obj, "rerollCatch", &self.reroll_catch);
        unsaved_put(obj, "repeat", &self.repeat);
        unsaved_put(obj, "deflectionSuccessful", &self.deflection_successful);
        unsaved_put(obj, "pendingSpikedBall", &self.pending_spiked_ball);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_get;
        self.pending_prompt = unsaved_get(obj, "pendingPrompt").unwrap_or(None);
        self.reroll_catch = unsaved_get(obj, "rerollCatch").unwrap_or(false);
        self.repeat = unsaved_get(obj, "repeat").unwrap_or(false);
        self.deflection_successful = unsaved_get(obj, "deflectionSuccessful").unwrap_or(false);
        self.pending_spiked_ball = unsaved_get(obj, "pendingSpikedBall").unwrap_or(false);
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if Self::rework_on(game) && self.handle_command_1121(action, game) {
            return self.execute_step(game, rng);
        }
        match action {
            // Java handleCommand CLIENT_PLAYER_CHOICE (`bb2025/shared/StepCatchScatterThrowIn:143-164`):
            // the agents answer with one id (empty = none), the GUI with the whole selection.
            Action::SelectPlayer { player_id } => {
                let selected: Vec<String> =
                    if player_id.is_empty() { Vec::new() } else { vec![player_id.clone()] };
                self.handle_player_choice(selected, game);
            }
            Action::PlayerChoice { player_ids, .. } => {
                self.handle_player_choice(player_ids.clone(), game);
            }
            Action::UseSkill { skill_id: _, use_skill } => {
                // Java: if skill hasProperty grantsCatchBonusToReceiver → evaluate=true
                // Java: else if rerollSource != null → use re-roll
                self.evaluate = *use_skill;
            }
            Action::UseReRoll { use_reroll: true } => {
                // Player accepted the re-roll offer. Record it and let `catch_ball` do the
                // CONSUMING -- Java has exactly ONE `useReRoll` in this step
                // (`bb2025/shared/StepCatchScatterThrowIn:517`, inside the catch path); its
                // `handleCommand` only records the source via AbstractStepWithReRoll.
                //
                // Rust consumed here AS WELL, so one accepted catch re-roll spent TWO from the
                // bank: `RRCMD step=CatchScatterThrowIn home 2->0` in a single command
                // (lineman bb2025 seed 45). Invisible while the parity contract declined every
                // offer, and invisible to `FFB_RR_STEPS` until that trace was taught to bracket
                // `handle_command` as well as step execution.
                if self.re_roll_state.re_roll_source.is_some() {
                    self.roll = 0; // fresh roll
                }
            }
            Action::UseReRoll { use_reroll: false } => {
                // Player declined the re-roll
                self.re_roll_state.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // NO CatcherId arm: Java's setParameter accepts only CATCH_SCATTER_THROW_IN_MODE and
            // THROW_IN_COORDINATE — fCatcherId comes from its own dialogs or playerUnderBall
            // (:299). Accepting the published CATCHER_ID (bug shape #5, extra clause) kept the
            // PASS's intended receiver as a stale catcher: an inaccurate Hail Mary scattered to
            // (11,7) was then "caught" by the original target standing at (10,7) — the ball
            // teleported into a square it never visited (elf bb2025 seed 34 i=26).
            StepParameter::KickoffBounds(v) => { self.scatter_bounds = *v; true }
            // Java: CATCH_SCATTER_THROW_IN_MODE published as null.
            StepParameter::CatchScatterThrowInModeCleared => {
                self.catch_scatter_throw_in_mode = None;
                true
            }
            StepParameter::CatchScatterThrowInMode(v) => {
                self.catch_scatter_throw_in_mode = Some(*v);
                true
            }
            StepParameter::ThrowInCoordinate(v) => { self.throw_in_coordinate = Some(*v); true }
            StepParameter::UsingModifyingSkill(v) => { self.using_modifying_skill = Some(*v); true }
            // The PassState flag (not a Java step parameter): observed, never consumed.
            _ => false,
        }
    }

    // Java: setParameter consume()s CATCH_SCATTER_THROW_IN_MODE and THROW_IN_COORDINATE.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::CatchScatterThrowInMode(_) | StepParameter::ThrowInCoordinate(_))
    }
}

impl StepCatchScatterThrowIn {
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS: the 1121 bb2025 catch (n251 e8f51dc98, n252 52830c0f4,
    /// n273 ad1e00437; PR #323, master 10-23).
    fn rework_on(game: &Game) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
    }

    /// 1121 `handleCommand` (:150-240) for the commands the rework changes; true = EXECUTE_STEP.
    /// CLIENT_RE_ROLL_MODIFIER_CHOICE (`handleModifierChoice` :242-266; its accepted-answer
    /// checks :246-252 are command validation, n271) marks the skills used, reports
    /// ADD_AGILITY_MODIFIER and re-evaluates the kept die; CLIENT_USE_RE_ROLL
    /// (AbstractStepWithReRoll) takes the named source, a bare accept the offered team re-roll,
    /// else the offered re-roll skill; CLIENT_USE_SKILL for the catch re-roll skill (:209-222,
    /// 3.2.0 :182-192) sets or clears its source. Blast It (:197-208) and the player choice keep
    /// the 3.2.0 arms.
    fn handle_command_1121(&mut self, action: &Action, game: &mut Game) -> bool {
        match action {
            Action::ReRollModifierChoice { skills, .. } => {
                let Some(cid) = self.catcher_id.clone() else { return false };
                for skill in skills {
                    if !self.selected_modifier_skills.contains(skill) {
                        self.selected_modifier_skills.push(*skill);
                    }
                    crate::step::util_server_steps::mark_skill_used(game, &cid, *skill);
                    game.report_list.add(ReportSkillUse::new(Some(cid.clone()), *skill, true, SkillUse::ADD_AGILITY_MODIFIER));
                }
                self.awaiting_rescue = false;
                self.modifier_chosen = true;
                true
            }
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
                true
            }
            Action::UseSkill { skill_id, use_skill }
                if !skill_id.properties_for(game.rules).contains(&NamedProperties::GRANTS_CATCH_BONUS_TO_RECEIVER)
                    && crate::step::abstract_step_with_re_roll::skill_reroll_source(*skill_id, game.rules, "CATCH").is_some() =>
            {
                if *use_skill {
                    self.re_roll_state.re_roll_source = skill_id.reroll_sources_for(game.rules).iter()
                        .find(|(action, _)| *action == "CATCH")
                        .map(|(_, priority)| ReRollSource::with_priority(format!("{:?}", skill_id), *priority));
                } else {
                    self.re_roll_state.re_roll_source = None;
                    game.using_blast_it = Some(false);
                    game.report_list.add(ReportSkillUse::new(self.catcher_id.clone(), *skill_id, false, SkillUse::RE_ROLL_CATCH));
                }
                true
            }
            _ => false,
        }
    }

    /// 1121 `resetCatchAttempt` (:797-804), from `scatterBall` / `bounceBall` at the switch.
    fn reset_catch_attempt(&mut self) {
        self.reroll_catch = false;
        self.roll = 0;
        self.re_roll_used = false;
        self.awaiting_rescue = false;
        self.modifier_chosen = false;
        self.selected_modifier_skills.clear();
    }

    /// 1121 `mayUseSkillReRollAutomatically` (:771-778) with the head lines (n349 / n350, head :774-783):
    /// never on a loose ball or a bomb (n251 CATCH_SCATTER, n252 CATCH_BOMB), from
    /// CATCH_MISSED_PASS_KEEPS_MODE not on a missed pass, from CATCH_MISSED_BOMB not on a missed
    /// bomb; otherwise only when failing would not trigger a stalling roll.
    fn may_use_skill_re_roll_automatically(&self, game: &Game) -> bool {
        use ffb_model::model::server_revision::sw;
        match self.catch_scatter_throw_in_mode {
            Some(CatchScatterThrowInMode::CatchScatter) | Some(CatchScatterThrowInMode::CatchBomb) => return false,
            Some(CatchScatterThrowInMode::CatchMissedPass) if game.server_revision.is_on(sw::CATCH_MISSED_PASS_KEEPS_MODE) => return false,
            Some(CatchScatterThrowInMode::CatchMissedBomb) if game.server_revision.is_on(sw::CATCH_MISSED_BOMB) => return false,
            _ => {}
        }
        !crate::step::bb2025::shared::stalling_extension::StallingExtension::new()
            .would_end_of_turn_trigger_stalling_roll(game, game.acting_player.player_id.as_deref())
    }

    /// 1121 `catchBall` (:605-763). The Blast It prompts (:676-727) stay as the 3.2.0 port has
    /// them (not raised headless).
    fn catch_ball_1121(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<CatchScatterThrowInMode> {
        use crate::util::catch_modifier_selection_service as cms;
        self.rework = true;
        let mode = self.catch_scatter_throw_in_mode?;
        let cid = match self.catcher_id.clone() {
            Some(id) => id,
            None => return Some(CatchScatterThrowInMode::ScatterBall),
        };
        if game.player(&cid).map(|p| p.has_skill_property(NamedProperties::PREVENT_CATCH)).unwrap_or(false) {
            return Some(CatchScatterThrowInMode::ScatterBall);
        }
        let catcher_coord = game.field_model.player_coordinate(&cid);
        let modifier_selected = self.modifier_chosen;
        self.modifier_chosen = false;
        let mut do_roll = true;
        let rerolled_catch = self.re_roll_state.re_rolled_action.as_ref().map(|a| a.name == "CATCH").unwrap_or(false);
        if modifier_selected {
            do_roll = false;
        } else if rerolled_catch {
            let used = !self.re_roll_used && self.re_roll_state.re_roll_source.clone()
                .map(|s| use_reroll(game, &s, &cid, rng)).unwrap_or(false);
            if used {
                self.re_roll_used = true;
            } else {
                do_roll = false;
            }
        }
        if do_roll || self.evaluate || modifier_selected {
            self.awaiting_rescue = false;
            let using_blast_it = game.using_blast_it;
            let (min_roll, mod_names) = cms::find_modifiers(game, &cid, to_model_mode(mode), using_blast_it,
                &self.selected_modifier_skills);
            if do_roll {
                self.roll = rng.d6();
            }
            let successful = DiceInterpreter::is_skill_roll_successful(self.roll, min_roll);
            // n273 (ad1e00437): a die rescued by optional modifiers is not reported again.
            if !modifier_selected {
                self.pending_events.push(GameEvent::CatchRoll {
                    player_id: cid.clone(), target: min_roll, roll: self.roll, success: successful,
                    rerolled: self.re_roll_used || self.evaluate,
                });
                game.report_list.add(ReportCatchRoll::new(Some(cid.clone()), successful, self.roll, min_roll,
                    self.re_roll_used || self.evaluate, mod_names, mode.is_bomb()));
            }
            self.evaluate = false;
            if successful {
                if mode.is_bomb() {
                    game.field_model.bomb_coordinate = catcher_coord;
                    game.field_model.bomb_moving = false;
                } else {
                    game.field_model.ball_coordinate = catcher_coord;
                    game.field_model.ball_moving = false;
                }
                game.step_sound = Some(ffb_model::model::SoundId::CATCH);
                self.re_roll_state.re_rolled_action = None;
                let wrong_team = matches!(mode, CatchScatterThrowInMode::CatchHandOff
                    | CatchScatterThrowInMode::CatchAccuratePass | CatchScatterThrowInMode::CatchPunt)
                    && game.turn_mode != TurnMode::DumpOff
                    && ((game.home_playing && game.team_away.has_player(&cid))
                        || (!game.home_playing && game.team_home.has_player(&cid)));
                if wrong_team {
                    self.pending_published.push(StepParameter::EndTurn(true));
                }
                return None;
            }
            // :691-692 the catcher's first skill with a CATCH re-roll source.
            let catch_skill = game.player(&cid).and_then(|p| p.all_skill_ids()
                .find(|s| crate::step::abstract_step_with_re_roll::skill_reroll_source(*s, game.rules, "CATCH").is_some()));
            let first_attempt = !rerolled_catch;
            let mut catch_re_roll_available = false;
            let mut skill_re_roll_handled = false;
            if first_attempt {
                let mut hook_state = StepCatchHookState::new(cid.clone());
                skill_re_roll_handled = dispatch::execute_step_hooks(game, rng, StepId::CatchScatterThrowIn, &mut hook_state);
                self.re_roll_state.re_rolled_action = hook_state.re_rolled_action.or(self.re_roll_state.re_rolled_action.clone());
                self.re_roll_state.re_roll_source = hook_state.re_roll_source.or(self.re_roll_state.re_roll_source.clone());
                self.reroll_catch = hook_state.reroll_catch;
                let catch_works_for_bombs = game.options
                    .get_option_with_default(game_option_id::GameOptionId::CATCH_WORKS_FOR_BOMBS)
                    .get_value_as_string() == "true";
                catch_re_roll_available = hook_state.reroll_catch && (!mode.is_bomb() || catch_works_for_bombs);
            }
            let options = cms::find_options(game, &cid, to_model_mode(mode), using_blast_it, self.roll);
            if catch_re_roll_available && options.is_empty() && self.may_use_skill_re_roll_automatically(game) {
                return self.catch_ball_1121(game, rng);
            }
            let re_roll_allowed = first_attempt && !self.re_roll_used && (!skill_re_roll_handled || catch_re_roll_available);
            if !options.is_empty() || re_roll_allowed {
                let combinations = cms::find_combinations(game, &cid, to_model_mode(mode), using_blast_it);
                let skill = if catch_re_roll_available { catch_skill } else { None };
                // :780-792 offerRescue: ReRollService for the CATCHER (any player).
                let prompt = crate::step::util_server_re_roll::ask_for_re_roll_modifier_choice_for(
                    game, &cid, "CATCH", min_roll, skill, &[], None, self.roll, options, combinations, re_roll_allowed);
                self.awaiting_rescue = prompt.is_some();
                if let Some(prompt) = prompt {
                    self.offered_re_roll_skill = match &prompt {
                        AgentPrompt::ReRollOffer { re_roll_skill: Some(s), team_re_roll_option: false, .. } => Some(*s),
                        _ => None,
                    };
                    self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("CATCH"));
                    self.pending_prompt = Some(prompt);
                    return self.catch_scatter_throw_in_mode;
                }
            }
        }
        // :747-761 final failure.
        self.awaiting_rescue = false;
        self.re_roll_state.re_rolled_action = None;
        if let Some(coord) = catcher_coord {
            if self.phase != DivingCatchPhase::Process {
                if mode.is_bomb() {
                    game.field_model.bomb_coordinate = Some(coord);
                    game.field_model.bomb_moving = true;
                } else {
                    game.field_model.ball_coordinate = Some(coord);
                    game.field_model.ball_moving = true;
                    game.using_blast_it = Some(false);
                }
            }
        }
        Some(CatchScatterThrowInMode::FailedCatch)
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: getResult().reset(); replay pending reports
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        self.pending_events.clear();
        self.pending_published.clear();
        self.pending_prompt = None;

        if self.catch_scatter_throw_in_mode.is_none() {
            self.java_next_step = true;
            return StepOutcome::next();
        }

        // Java: fScatterBounds = TurnMode.KICKOFF → receiving half bounds, else FIELD.
        self.scatter_bounds = if game.turn_mode == TurnMode::Kickoff {
            if game.home_playing { FieldCoordinateBounds::HALF_AWAY } else { FieldCoordinateBounds::HALF_HOME }
        } else {
            FieldCoordinateBounds::FIELD
        };
        self.scatter_bounds_set = true;

        // §U1.5 DIVING_CATCH_CHOICE (upstream c9f8dc6b4 + 722b34784 + 6e57db67b, as shipped at
        // 0909): the bomb catches, CATCH_KICKOFF / CATCH_ACCURATE_PASS and the empty-square modes
        // first ask the teams which ONE player catches (0909 `StepCatchScatterThrowIn.java:268-
        // 337`); 3.2.0 (:254-330) declared Diving Catch players per team and tried them in turn
        // only when nobody stood under the ball. bb2025 only (the edition's own step).
        if game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::DIVING_CATCH_CHOICE)
        {
            self.naf_flow = true;
        }
        if self.naf_flow && matches!(self.catch_scatter_throw_in_mode,
            Some(CatchScatterThrowInMode::CatchBomb
                | CatchScatterThrowInMode::CatchMissedBomb
                | CatchScatterThrowInMode::CatchAccurateBombEmptySquare
                | CatchScatterThrowInMode::CatchAccurateBomb
                | CatchScatterThrowInMode::CatchKickoff
                | CatchScatterThrowInMode::CatchAccuratePass
                | CatchScatterThrowInMode::CatchThrowIn
                | CatchScatterThrowInMode::CatchAccuratePassEmptySquare
                | CatchScatterThrowInMode::CatchMissedPass))
            && self.ask_for_diving_catch(game)
        {
            // Java `return;` with the dialog open sets no next action (head
            // StepCatchScatterThrowIn.java:414-416 / :353-355 / :383-385, askForDivingCatch
            // :558-562). JD-013: on a re-run after pushCurrentStepOnStack() + NEXT_STEP (a
            // throw-in's CATCH_THROW_IN always is one) the StepResult still says NEXT_STEP, so
            // StepExecutor (:115-121, :146-148) moves on: the step is dropped with its dialog on
            // the game, unanswered, and the next step's hideDialog clears it. The ball stays
            // where it landed, still moving (cert33h skill slann_sk bb2025 seed 1312930 i=32).
            if self.java_next_step && !game.defect_fixes.diving_catch_dialog_keeps_step {
                self.pending_prompt = None;
                return StepOutcome::next().with_events(std::mem::take(&mut self.pending_events));
            }
            // Otherwise the step waits for the answer.
            let prompt = self.pending_prompt.take();
            let mut out = StepOutcome::cont().with_events(std::mem::take(&mut self.pending_events));
            if let Some(p) = prompt { out = out.with_prompt(p); }
            return out;
        }

        // Player under the regular ball (not bomb)
        let player_under_ball = game.field_model.ball_coordinate
            .and_then(|c| game.field_model.player_at(c))
            .map(|id| id.clone());

        let mut deflected_bomb = false;
        let mut deflected_pass = false;

        match self.catch_scatter_throw_in_mode {
            Some(CatchScatterThrowInMode::DeflectedBomb) => {
                deflected_bomb = true;
                // fall through to bomb handling
                self.handle_bomb(game, rng, deflected_bomb);
            }
            // §U1.5 CATCH_MISSED_BOMB: head :349-352 lists CATCH_MISSED_BOMB with CATCH_BOMB (the
            // mode only exists from the switch on, bb2025 StepResolvePass).
            Some(CatchScatterThrowInMode::CatchBomb)
            | Some(CatchScatterThrowInMode::CatchMissedBomb)
            | Some(CatchScatterThrowInMode::CatchAccurateBombEmptySquare)
            | Some(CatchScatterThrowInMode::CatchAccurateBomb) => {
                self.handle_bomb(game, rng, deflected_bomb);
            }
            Some(CatchScatterThrowInMode::Deflected) => {
                deflected_pass = true;
                // fall through to regular catch
                self.handle_regular_catch(game, rng, deflected_pass, &player_under_ball);
            }
            Some(CatchScatterThrowInMode::CatchAccuratePass)
            | Some(CatchScatterThrowInMode::CatchHandOff)
            | Some(CatchScatterThrowInMode::CatchKickoff)
            | Some(CatchScatterThrowInMode::CatchScatter)
            | Some(CatchScatterThrowInMode::CatchPunt) => {
                self.handle_regular_catch(game, rng, deflected_pass, &player_under_ball);
            }
            // §U1.5 CATCH_MISSED_PASS_KEEPS_MODE (n349 b3d067bf7, master 11-22) and
            // CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE (n418 1545f53ae, master 12-12): head
            // StepCatchScatterThrowIn.java:377-386 lists CATCH_MISSED_PASS and
            // CATCH_ACCURATE_PASS_EMPTY_SQUARE with CATCH_ACCURATE_PASS, so the catch rolls in
            // that mode (no "Inaccurate Pass or Scatter" -1, no Diving Catch bonus); 0909 :323-330
            // turned them into CATCH_SCATTER first. Both only on the 0909 catch-choice flow.
            Some(CatchScatterThrowInMode::CatchMissedPass)
                if self.naf_flow && game.server_revision.is_on(
                    ffb_model::model::server_revision::sw::CATCH_MISSED_PASS_KEEPS_MODE) =>
            {
                self.handle_regular_catch(game, rng, deflected_pass, &player_under_ball);
            }
            Some(CatchScatterThrowInMode::CatchAccuratePassEmptySquare)
                if self.naf_flow && game.server_revision.is_on(
                    ffb_model::model::server_revision::sw::CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE) =>
            {
                self.handle_regular_catch(game, rng, deflected_pass, &player_under_ball);
            }
            Some(CatchScatterThrowInMode::CatchThrowIn)
            | Some(CatchScatterThrowInMode::CatchAccuratePassEmptySquare)
            | Some(CatchScatterThrowInMode::CatchMissedPass) => {
                self.bomb_mode = false;
                if player_under_ball.is_some() {
                    self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchScatter);
                } else if self.naf_flow {
                    // 0909 :323-325: nobody to catch -> SCATTER_BALL (no divingCatch).
                    self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
                } else if let Some(coord) = game.field_model.ball_coordinate {
                    let new_mode = self.diving_catch(game, rng, coord);
                    self.catch_scatter_throw_in_mode = new_mode;
                }
            }
            Some(CatchScatterThrowInMode::ThrowIn) => {
                self.bomb_mode = false;
                // JD-001 (docs/JAVA_DEFECTS.md): a throw-in whose coordinate is not on the pitch
                // EDGE has no direction. Java reaches this with an interior square after a
                // re-rolled punt distance, and `interpretThrowInDirectionRoll` throws
                // `IllegalStateException: Unable to determine throwInDirection`. The exception is
                // swallowed upstream, so the step sets no next action, publishes nothing and adds
                // no report; the game then makes no progress and the harness gives up.
                //
                // Mirror that OBSERVABLE behaviour rather than the exception: return without
                // touching anything, so the driver's no-progress guard ends the game exactly as
                // Java's `STUCK_STEP` does. Rust's `interpret_throw_in_direction_roll` panics on
                // this input, and a panic would abort the whole run rather than the one game.
                //
                // This guard is unreachable once `defect_fixes.punt_distance_clears_out_of_bounds`
                // is on, which is the point of that flag.
                if let Some(c) = self.throw_in_coordinate {
                    if !is_throw_in_edge(c) {
                        // Java `throwInBall` rolls the direction (`rollThrowInDirection`, or the
                        // corner d3) BEFORE `interpretThrowInDirectionRoll` throws, so the die is
                        // spent (underworld_37844 v dark_elf bb2025 @1.0 s3: Java rng 105, Rust
                        // stopped at 104).
                        let mechanic = crate::mechanic::throw_in_mechanic_for(game.rules);
                        let _ = if mechanic.is_corner_throw_in(c) { rng.d3() } else { rng.d6() };
                        return StepOutcome::cont();
                    }
                }
                if self.throw_in_coordinate.is_some() {
                    let new_mode = self.throw_in_ball(game, rng);
                    self.catch_scatter_throw_in_mode = new_mode;
                } else {
                    self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
                }
            }
            Some(CatchScatterThrowInMode::FailedDeflectionConversion) => {
                deflected_pass = true;
                // fall through to failed catch
                self.handle_failed_catch(game, rng, deflected_pass, &player_under_ball);
            }
            Some(CatchScatterThrowInMode::FailedCatch)
            | Some(CatchScatterThrowInMode::FailedPickUp) => {
                self.handle_failed_catch(game, rng, deflected_pass, &player_under_ball);
            }
            Some(CatchScatterThrowInMode::ScatterBall) => {
                self.bomb_mode = false;
                if game.field_model.ball_in_play {
                    let new_mode = self.bounce_ball(game, rng);
                    self.catch_scatter_throw_in_mode = new_mode;
                } else {
                    self.catch_scatter_throw_in_mode = None;
                }
            }
            Some(CatchScatterThrowInMode::ThreeSquareScatter) => {
                self.bomb_mode = false;
                if game.field_model.ball_in_play {
                    let new_mode = self.scatter_ball(game, rng);
                    self.catch_scatter_throw_in_mode = new_mode;
                } else {
                    self.catch_scatter_throw_in_mode = None;
                }
            }
            None => {}
        }

        // Build the base outcome from accumulated events
        let events = std::mem::take(&mut self.pending_events);
        let published = std::mem::take(&mut self.pending_published);

        // Java: if (getReRolledAction() != null || game.getDialogParameter() != null) CONTINUE
        if self.re_roll_state.re_rolled_action.is_some() || self.pending_prompt.is_some() {
            self.java_next_step = false;
            let prompt = self.pending_prompt.take();
            let mut out = StepOutcome::cont().with_events(events);
            for p in published { out = out.publish(p); }
            if let Some(p) = prompt { out = out.with_prompt(p); }
            return out;
        }

        // Java: if (repeat) { repeat = false; REPEAT; return; }
        if self.repeat {
            self.repeat = false;
            // Java REPEAT, then AbstractStep.repeat() (:102-105) sets CONTINUE before the re-run.
            self.java_next_step = false;
            return StepOutcome {
                action: StepAction::Repeat,
                goto_label: None,
                events,
                pushes: vec![],
                published,
                prompt: None,
                clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new()
            };
        }

        // Java: spiked-ball path → push SpikedBallApo then re-push CatchScatterThrowIn with next mode
        if self.pending_spiked_ball {
            self.pending_spiked_ball = false;
            self.java_next_step = true;
            let mut next_mode = self.catch_scatter_throw_in_mode.take()
                .unwrap_or(CatchScatterThrowInMode::ScatterBall);
            // Java :353-360: the step is already back on the stack when it publishes dropPlayer's
            // parameters, so it receives (and consumes, setParameter) the CATCH_SCATTER_THROW_IN_MODE
            // a dropped ball carrier publishes -- SCATTER_BALL replaces THREE_SQUARE_SCATTER.
            let mut published = published;
            if let Some(pos) = published.iter().position(|p| matches!(p, StepParameter::CatchScatterThrowInMode(_))) {
                if let StepParameter::CatchScatterThrowInMode(mode) = published.remove(pos) {
                    next_mode = mode;
                }
            }
            let scatter_seq = vec![SequenceStep { push_log: None,
                step_id: StepId::CatchScatterThrowIn,
                params: vec![StepParameter::CatchScatterThrowInMode(next_mode)],
                label: None,
            }];
            let mut out = StepOutcome::next().with_events(events);
            for p in published { out = out.publish(p); }
            out = out.push_seq(scatter_seq).push_seq(SpikedBallApo::build_sequence());
            return out;
        }

        // Java: if (fCatchScatterThrowInMode != null) pushCurrentStepOnStack → NEXT_STEP
        // Rust: StepAction::Repeat re-calls start() on the same instance (equivalent)
        if self.catch_scatter_throw_in_mode.is_some() {
            game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "pushCurrentStepOnStack()");
            self.java_next_step = true;
            return StepOutcome {
                action: StepAction::Repeat,
                goto_label: None,
                events,
                pushes: vec![],
                published,
                prompt: None,
                clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new()
            };
        }

        // Terminal: mode is null
        let scatter_bounds = self.scatter_bounds;
        let catcher_id: Option<String>;
        if self.bomb_mode {
            catcher_id = if !game.field_model.bomb_moving {
                game.field_model.bomb_coordinate
                    .and_then(|c| game.field_model.player_at(c))
                    .map(|id| id.clone())
            } else {
                None
            };
        } else {
            let ball_coord = game.field_model.ball_coordinate;
            let catcher_at_ball = ball_coord
                .and_then(|c| game.field_model.player_at(c))
                .map(|id| id.clone());
            // Java: check QuickBite adjacents -- findAdjacentOpposingPlayersWithProperty(game,
            // catcher, ballCoordinate, canAttackOpponentForBallAfterCatch, false, true): the last
            // argument is requireUnusedSkill, so a Guffle who already bit this game (Quick Bite is
            // ONCE_PER_GAME) pushes no QuickBite sequence. Rust used the 5-arg overload (any
            // skill, used or not) and pushed a sequence that then found no one (§M 2b(y)).
            if let (Some(ref catcher), Some(ball)) = (&catcher_at_ball, ball_coord) {
                use ffb_model::util::util_player::UtilPlayer;
                let qb_opponents = UtilPlayer::find_adjacent_opposing_players_with_property_ext(
                    game, catcher, ball,
                    NamedProperties::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH,
                    false,
                    true,
                );
                if !qb_opponents.is_empty() {
                    use crate::step::generator::mixed::quick_bite::QuickBite;
                    let seq = QuickBite::build_sequence();
                    let mut out2 = StepOutcome::next().with_events(events.clone());
                    for p in published.clone() { out2 = out2.publish(p); }
                    out2 = out2.publish(StepParameter::CatcherId(catcher_at_ball.clone()));
                    self.deactivate_cards(game);
                    return out2.push_seq(seq);
                }
            }
            catcher_id = catcher_at_ball;
        }

        let mut out = StepOutcome::next().with_events(events);
        for p in published { out = out.publish(p); }
        out = out.publish(StepParameter::CatcherId(catcher_id));

        // Java: deactivateCards()
        self.deactivate_cards(game);

        // Java: if kickoff && !fScatterBounds.isInBounds(ballCoord) → TOUCHBACK
        if game.turn_mode == TurnMode::Kickoff {
            let ball_oob = game.field_model.ball_coordinate
                .map(|c| !scatter_bounds.is_in_bounds(c))
                .unwrap_or(false);
            if ball_oob {
                out = out.publish(StepParameter::Touchback(true));
            }
        }

        out
    }

    /// Java: handle CATCH_BOMB / CATCH_ACCURATE_BOMB / CATCH_ACCURATE_BOMB_EMPTY_SQUARE / DEFLECTED_BOMB
    fn handle_bomb(&mut self, game: &mut Game, rng: &mut GameRng, deflected_bomb: bool) {
        self.bomb_mode = true;
        if self.catcher_id.is_none() {
            self.catcher_id = game.field_model.bomb_coordinate
                .and_then(|c| game.field_model.player_at(c))
                .map(|id| id.clone());
        }
        if let Some(ref cid) = self.catcher_id.clone() {
            let catcher_state = game.field_model.player_state(cid);
            let has_tz = catcher_state.map(|s| s.has_tacklezones()).unwrap_or(false);
            if has_tz && game.field_model.bomb_moving {
                let new_mode = self.catch_ball(game, rng);
                self.catch_scatter_throw_in_mode = new_mode;
            } else {
                self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
            }
        } else if self.naf_flow {
            // 0909 :287-289: no catcher -> SCATTER_BALL (no divingCatch, no CATCH_BOMB rename).
            self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        } else {
            if self.catch_scatter_throw_in_mode == Some(CatchScatterThrowInMode::CatchAccurateBomb) {
                self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchBomb);
            }
            let bomb_coord = game.field_model.bomb_coordinate.unwrap_or(FieldCoordinate::new(0, 0));
            let new_mode = self.diving_catch(game, rng, bomb_coord);
            self.catch_scatter_throw_in_mode = new_mode;
        }
        let mode = self.catch_scatter_throw_in_mode;
        if mode == Some(CatchScatterThrowInMode::FailedCatch)
            || mode == Some(CatchScatterThrowInMode::ScatterBall)
        {
            if deflected_bomb {
                let new_mode = self.scatter_bomb(game, rng);
                self.catch_scatter_throw_in_mode = new_mode;
            } else {
                game.field_model.bomb_moving = true;
                self.catch_scatter_throw_in_mode = None;
            }
        }
    }

    /// Java: handle CATCH_ACCURATE_PASS / CATCH_HAND_OFF / CATCH_KICKOFF / CATCH_SCATTER / CATCH_PUNT / DEFLECTED
    fn handle_regular_catch(&mut self, game: &mut Game, rng: &mut GameRng, deflected_pass: bool, player_under_ball: &Option<String>) {
        self.bomb_mode = false;
        if self.catcher_id.is_none() {
            self.catcher_id = player_under_ball.clone();
        }
        if let Some(ref cid) = self.catcher_id.clone() {
            let catcher_state = game.field_model.player_state(cid);
            let has_tz = catcher_state.map(|s| s.has_tacklezones()).unwrap_or(false);
            if game.field_model.ball_in_play && game.field_model.ball_moving {
                if has_tz {
                    let new_mode = self.catch_ball(game, rng);
                    // Java has two branches:
                    //   1. result==null && deflectedPass && passState.isDeflectionSuccessful() → setInterceptionSuccessful(true)
                    //      bb2025's StepIntercept never sets the deflection flag (dead there); in bb2020 a
                    //      deflector who then CATCHES the ball has intercepted it -- StepEndPassing counts
                    //      the interception (PlayerResult.interceptions) and settles the ball on him.
                    //   2. result==FAILED_CATCH && deflectedPass → FAILED_DEFLECTION_CONVERSION  [implemented below]
                    if new_mode.is_none() && self.pending_prompt.is_none() && deflected_pass && self.deflection_successful {
                        self.pending_published.push(StepParameter::InterceptionSuccessful(true));
                        self.catch_scatter_throw_in_mode = new_mode;
                    } else if new_mode == Some(CatchScatterThrowInMode::FailedCatch) && deflected_pass {
                        self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::FailedDeflectionConversion);
                    } else {
                        self.catch_scatter_throw_in_mode = new_mode;
                    }
                } else {
                    self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::FailedCatch);
                }
            } else {
                self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
            }
        } else if self.catch_scatter_throw_in_mode == Some(CatchScatterThrowInMode::CatchKickoff) && !self.naf_flow {
            if let Some(coord) = game.field_model.ball_coordinate {
                let new_mode = self.diving_catch(game, rng, coord);
                self.catch_scatter_throw_in_mode = new_mode;
            }
        } else {
            self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        }
    }

    /// Java: handle FAILED_CATCH / FAILED_PICK_UP / FAILED_DEFLECTION_CONVERSION
    fn handle_failed_catch(&mut self, game: &mut Game, rng: &mut GameRng, deflected_pass: bool, player_under_ball: &Option<String>) {
        self.bomb_mode = false;
        let ball_in_play = game.field_model.ball_in_play;

        // Java: spiked-ball check (UtilGameOption.isOptionEnabled(SPIKED_BALL)
        //        || game.isActive(NamedProperties.droppedBallCausesArmourRoll))
        if player_under_ball.is_some() && ball_in_play
            && (game.options.is_enabled(game_option_id::SPIKED_BALL)
                || game.is_active(NamedProperties::DROPPED_BALL_CAUSES_ARMOUR_ROLL))
        {
            // Java: `handleInjury(this, new InjuryTypeStab(true), null, playerUnderBall,
            // ballCoordinate, null, null, ApothecaryMode.CATCHER)`; push the SpikedBallApo
            // sequence; `if (armorBroken) publishParameters(dropPlayer(this, playerUnderBall,
            // CATCHER))`; `publishParameter(INJURY_RESULT, injuryResultCatcher)`.
            let cid = player_under_ball.clone().expect("checked above");
            let ball_coord = game.field_model.ball_coordinate.unwrap_or(FieldCoordinate::new(0, 0));
            let mut injury_type = crate::injury::injuryType::injury_type_stab::InjuryTypeStab::new(true);
            let injury_result = crate::step::util_server_injury::handle_injury(
                game, rng, &mut injury_type, None, &cid,
                ball_coord, None, None, ffb_model::enums::ApothecaryMode::Catcher,
            );
            let armor_broken = injury_result.injury_context().is_armor_broken();
            self.pending_spiked_ball = true;
            self.catch_scatter_throw_in_mode = if deflected_pass {
                Some(CatchScatterThrowInMode::ThreeSquareScatter)
            } else {
                Some(CatchScatterThrowInMode::ScatterBall)
            };
            if armor_broken {
                for param in crate::step::util_server_injury::drop_player_rng(
                    game, rng, &cid, false, ffb_model::enums::ApothecaryMode::Catcher)
                {
                    self.pending_published.push(param);
                }
            }
            self.pending_published.push(StepParameter::InjuryResult(Box::new(injury_result)));
            return;
        }

        if deflected_pass {
            self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ThreeSquareScatter);
            return;
        }

        // Fall through to SCATTER_BALL
        self.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
    }

    /// Java: bounceBall() — roll 1×d8, advance ball 1 square, check player/bounds.
    fn bounce_ball(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<CatchScatterThrowInMode> {
        // Java: getDebugLog().log(DEBUG, gameId, "bounceBall()")
        game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "bounceBall()");
        self.re_roll_state = ReRollState::new();
        self.catcher_id = None;
        if Self::rework_on(game) {
            self.reset_catch_attempt();
        }

        let roll = rng.roll_scatter_direction();
        let direction = Direction::for_roll(roll).unwrap_or(Direction::North);
        let ball_coord_start = game.field_model.ball_coordinate.unwrap_or(FieldCoordinate::new(0, 0));
        let ball_coord_end = UtilServerCatchScatterThrowIn::find_scatter_coordinate(ball_coord_start, direction, 1);

        let last_valid = if self.scatter_bounds.is_in_bounds(ball_coord_end) { ball_coord_end } else { ball_coord_start };

        self.pending_events.push(GameEvent::ScatterBall {
            from: ball_coord_start,
            directions: vec![roll],
        });
        game.report_list.add(ReportScatterBall::new(vec![direction], vec![roll], false));
        game.step_sound = Some(ffb_model::model::SoundId::BOUNCE);

        game.field_model.ball_coordinate = Some(ball_coord_end);
        game.field_model.ball_moving = true;
        // Java bounceBall: getGameState().getPassState().setUsingBlastIt(false) -- a bounce,
        // not the three-square scatter, ends the Blast It! catch bonus (ogre + Barik v
        // chaos_pact bb2025 seed 8).
        game.using_blast_it = Some(false);

        if self.scatter_bounds.is_in_bounds(ball_coord_end) {
            if let Some(pid) = game.field_model.player_at(ball_coord_end).map(|id| id.clone()) {
                let has_tz = game.field_model.player_state(&pid)
                    .map(|s| s.has_tacklezones()).unwrap_or(false);
                if has_tz {
                    self.catcher_id = Some(pid);
                    return Some(CatchScatterThrowInMode::CatchScatter);
                } else {
                    return Some(CatchScatterThrowInMode::FailedCatch);
                }
            }
            // No player at landing square — ball rests
            None
        } else {
            game.field_model.out_of_bounds = true;
            if self.scatter_bounds == FieldCoordinateBounds::FIELD {
                self.throw_in_coordinate = Some(last_valid);
                // PUNT_OUT_OF_BOUNDS_TURNOVER (n169 5e31bd67d, 07-25): publish BALL_OUT_OF_BOUNDS
                // true (bounceBall, StepCatchScatterThrowIn.java:753 at 0909); bb2025 StepEndPunt ends the turn.
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::PUNT_OUT_OF_BOUNDS_TURNOVER) {
                    self.pending_published.push(StepParameter::BallOutOfBounds(true));
                }
                Some(CatchScatterThrowInMode::ThrowIn)
            } else {
                // Kickoff bounds — touchback
                self.pending_published.push(StepParameter::Touchback(true));
                None
            }
        }
    }

    /// Java: scatterBall() — up to 3×d8 scatters, check OOB/player.
    fn scatter_ball(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<CatchScatterThrowInMode> {
        // Java: getDebugLog().log(DEBUG, gameId, "scatterBall()")
        game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "scatterBall()");
        self.re_roll_state = ReRollState::new();
        self.catcher_id = None;
        if Self::rework_on(game) {
            self.reset_catch_attempt();
        }

        let mut last_valid = game.field_model.ball_coordinate.unwrap_or(FieldCoordinate::new(0, 0));
        let mut rolls = Vec::new();
        let mut directions: Vec<Direction> = Vec::new();
        let mut in_bounds = true;

        while in_bounds && rolls.len() < 3 {
            let roll = rng.roll_scatter_direction();
            let direction = Direction::for_roll(roll).unwrap_or(Direction::North);
            let next = UtilServerCatchScatterThrowIn::find_scatter_coordinate(last_valid, direction, 1);
            if self.scatter_bounds.is_in_bounds(next) {
                last_valid = next;
                rolls.push(roll);
                directions.push(direction);
            } else {
                in_bounds = false;
            }
        }

        self.pending_events.push(GameEvent::ScatterBall {
            from: game.field_model.ball_coordinate.unwrap_or(FieldCoordinate::new(0, 0)),
            directions: rolls.clone(),
        });
        game.report_list.add(ReportScatterBall::new(directions, rolls.clone(), false));

        game.field_model.ball_coordinate = Some(last_valid);
        game.field_model.ball_moving = true;

        if in_bounds {
            if let Some(pid) = game.field_model.player_at(last_valid).map(|id| id.clone()) {
                let has_tz = game.field_model.player_state(&pid)
                    .map(|s| s.has_tacklezones()).unwrap_or(false);
                if has_tz {
                    self.catcher_id = Some(pid);
                    return Some(CatchScatterThrowInMode::CatchScatter);
                } else {
                    return Some(CatchScatterThrowInMode::FailedCatch);
                }
            }
            Some(CatchScatterThrowInMode::ScatterBall)
        } else {
            self.throw_in_coordinate = Some(last_valid);
            Some(CatchScatterThrowInMode::ThrowIn)
        }
    }

    /// Java: scatterBomb() — up to 3×d8 scatters using bomb_coordinate.
    fn scatter_bomb(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<CatchScatterThrowInMode> {
        // Java: getDebugLog().log(DEBUG, gameId, "scatterBomb()")
        game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "scatterBomb()");
        self.re_roll_state = ReRollState::new();
        self.catcher_id = None;

        let mut last_valid = game.field_model.bomb_coordinate.unwrap_or(FieldCoordinate::new(0, 0));
        let mut rolls = Vec::new();
        let mut directions: Vec<Direction> = Vec::new();
        let mut in_bounds = true;

        while in_bounds && rolls.len() < 3 {
            let roll = rng.roll_scatter_direction();
            let direction = Direction::for_roll(roll).unwrap_or(Direction::North);
            let next = UtilServerCatchScatterThrowIn::find_scatter_coordinate(last_valid, direction, 1);
            if self.scatter_bounds.is_in_bounds(next) {
                last_valid = next;
                rolls.push(roll);
                directions.push(direction);
            } else {
                in_bounds = false;
            }
        }

        self.pending_events.push(GameEvent::ScatterBall {
            from: game.field_model.bomb_coordinate.unwrap_or(FieldCoordinate::new(0, 0)),
            directions: rolls.clone(),
        });
        game.report_list.add(ReportScatterBall::new(directions, rolls.clone(), false));

        game.field_model.bomb_coordinate = Some(last_valid);
        game.field_model.bomb_moving = true;

        if in_bounds {
            if let Some(pid) = game.field_model.player_at(last_valid).map(|id| id.clone()) {
                let has_tz = game.field_model.player_state(&pid)
                    .map(|s| s.has_tacklezones()).unwrap_or(false);
                if has_tz {
                    self.catcher_id = Some(pid);
                    return Some(CatchScatterThrowInMode::CatchBomb);
                }
            }
            None
        } else {
            game.field_model.bomb_coordinate = None;
            game.field_model.bomb_moving = false;
            None
        }
    }

    /// Java: throwInBall() — corner/sideline roll, 2d6 distance, advance step-by-step.
    fn throw_in_ball(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<CatchScatterThrowInMode> {
        // Java: getDebugLog().log(DEBUG, gameId, "throwInBall()")
        game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "throwInBall()");
        // Java: `game.getMechanic(Mechanic.Type.THROW_IN)` — per-edition. BB2020 adds +1 to the
        // distance and has no corner throw-in; hard-coding the BB2025 mechanic put every BB2020
        // throw-in one square short.
        let mechanic = crate::mechanic::throw_in_mechanic_for(game.rules);
        let start = self.throw_in_coordinate.unwrap_or(FieldCoordinate::new(0, 0));
        self.catcher_id = None;

        let is_corner = mechanic.is_corner_throw_in(start);
        let direction_roll = if is_corner { rng.d3() } else { rng.d6() };
        let direction = mechanic.interpret_throw_in_direction_roll(start, direction_roll);
        let d1 = rng.d6();
        let d2 = rng.d6();
        let distance = mechanic.distance(&[d1, d2]);

        let mut ball_coord_end = start;
        let mut last_valid = start;
        for i in 0..distance {
            ball_coord_end = UtilServerCatchScatterThrowIn::find_scatter_coordinate(start, direction, i);
            if FieldCoordinateBounds::FIELD.is_in_bounds(ball_coord_end) {
                last_valid = ball_coord_end;
            }
        }

        self.pending_events.push(GameEvent::ThrowIn {
            coord: start,
            direction: direction_roll,
            distance,
        });
        game.report_list.add(ReportThrowIn::new(direction, direction_roll, vec![d1, d2]));
        // Java :808: setAnimation(new Animation(PASS, ballCoordinateStart, lastValidCoordinate)).
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::PASS, self.throw_in_coordinate, Some(last_valid)));

        game.field_model.ball_moving = true;

        if ball_coord_end == last_valid {
            game.field_model.out_of_bounds = false;
            game.field_model.ball_coordinate = Some(last_valid);
            self.throw_in_coordinate = None;
            Some(CatchScatterThrowInMode::CatchThrowIn)
        } else {
            game.field_model.ball_coordinate = None;
            self.throw_in_coordinate = Some(last_valid);
            Some(CatchScatterThrowInMode::ThrowIn)
        }
    }

    /// Java: deactivateCards() — deactivate WHILE_HOLDING_THE_BALL cards for non-carriers.
    fn deactivate_cards(&self, game: &mut Game) {
        crate::util::util_server_cards::UtilServerCards::deactivate_while_holding_ball(game);
    }

    /// Java handleCommand, case CLIENT_PLAYER_CHOICE (`bb2025/shared/StepCatchScatterThrowIn:143-164`).
    /// Both teams declaring leaves control with the ACTING team (`:158`), not the home team.
    fn handle_player_choice(&mut self, selected: Vec<String>, game: &mut Game) {
        if self.naf_flow {
            // §U1.5 DIVING_CATCH_CHOICE: 0909 `StepCatchScatterThrowIn.java:147-174` (3.2.0 :146-164). The chosen
            // player becomes the catcher and the ball (bomb) moves to his square.
            match self.phase {
                DivingCatchPhase::AskActive => {
                    if selected.is_empty() {
                        self.phase = DivingCatchPhase::AskPassive;
                    } else {
                        self.catcher_id = selected.into_iter().next();
                        self.phase = DivingCatchPhase::Process;
                    }
                }
                DivingCatchPhase::AskPassive => {
                    if !selected.is_empty() {
                        self.catcher_id = selected.into_iter().next();
                    }
                    self.phase = DivingCatchPhase::Process;
                }
                _ => {}
            }
            if let Some(cid) = self.catcher_id.clone().filter(|c| !c.is_empty()) {
                let coordinate = game.field_model.player_coordinate(&cid);
                if self.catch_scatter_throw_in_mode.map(|m| m.is_bomb()).unwrap_or(false) {
                    game.field_model.bomb_coordinate = coordinate;
                } else {
                    game.field_model.ball_coordinate = coordinate;
                }
            }
            return;
        }
        match self.phase {
            DivingCatchPhase::AskHome => {
                let any = !selected.is_empty();
                self.diving_catchers.extend(selected);
                self.phase = DivingCatchPhase::AskAway;
                if any {
                    self.diving_catch_control_team = Some(game.team_home.id.clone());
                }
            }
            DivingCatchPhase::AskAway => {
                let any = !selected.is_empty();
                self.diving_catchers.extend(selected);
                self.phase = DivingCatchPhase::Process;
                if any {
                    self.diving_catch_control_team = Some(if self.diving_catch_control_team.is_none() {
                        game.team_away.id.clone()
                    } else if game.home_playing {
                        game.team_home.id.clone()
                    } else {
                        game.team_away.id.clone()
                    });
                }
            }
            DivingCatchPhase::Process => {
                self.catcher_id = selected.into_iter().next();
            }
            DivingCatchPhase::AskActive | DivingCatchPhase::AskPassive => {}
        }
    }

    /// §U1.5 DIVING_CATCH_CHOICE: 0909 `StepCatchScatterThrowIn.askForDivingCatch` (:433-495).
    /// Returns true when a CATCH player-choice dialog is open (the step waits).
    fn ask_for_diving_catch(&mut self, game: &mut Game) -> bool {
        // 0909 :505-511 `divingCatchers(fieldModel, catchCoordinate)`: adjacent squares in
        // fScatterBounds (y outer, x inner -- FieldModel.findAdjacentCoordinates :546-562), any
        // player with a usable canAttemptCatchInAdjacentSquares (Player.hasUsableSkillProperty:
        // standing and not distracted).
        if self.naf_diving_catchers.is_none() {
            let mut divers = Vec::new();
            if let Some(center) = self.catch_coordinate(game) {
                for y in -1..=1 {
                    for x in -1..=1 {
                        if x == 0 && y == 0 { continue; }
                        let c = FieldCoordinate::new(center.x + x, center.y + y);
                        if !self.scatter_bounds.is_in_bounds(c) { continue; }
                        let Some(pid) = game.field_model.player_at(c).cloned() else { continue };
                        let usable = game.player(&pid).map(|p| {
                            p.has_skill_property(NamedProperties::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES)
                        }).unwrap_or(false)
                            && game.field_model.player_state(&pid)
                                .map(|s| s.is_standing() && !s.is_distracted()).unwrap_or(false);
                        if usable { divers.push(pid); }
                    }
                }
            }
            self.naf_diving_catchers = Some(divers);
        }
        let direct_catcher = self.direct_catcher(game);
        let divers = self.naf_diving_catchers.clone().unwrap_or_default();
        if divers.is_empty() {
            if direct_catcher.is_some() {
                self.catcher_id = direct_catcher;
            }
            return false;
        }
        if self.phase == DivingCatchPhase::AskHome {
            // 0909 :115 the field starts at ASK_ACTIVE (ASK_HOME is the legacy name).
            self.phase = DivingCatchPhase::AskActive;
        }
        let mut potential: Vec<String> = Vec::new();
        while self.phase != DivingCatchPhase::Process {
            let mut descriptions: Vec<String> = Vec::new();
            let acting_home = game.home_playing;
            let (team, stop_timer) = match self.phase {
                DivingCatchPhase::AskActive => (if acting_home { &game.team_home } else { &game.team_away }, false),
                DivingCatchPhase::AskPassive => (if acting_home { &game.team_away } else { &game.team_home }, true),
                _ => return false,
            };
            let team_id = team.id.clone();
            potential.extend(divers.iter().filter(|id| team.has_player(id)).cloned());
            for _ in &potential {
                descriptions.push(" ".to_string());
            }
            if let Some(ref direct) = direct_catcher {
                if team.has_player(direct) {
                    potential.insert(0, direct.clone());
                    descriptions.insert(0, "Will be forced to catch if neither team uses Diving Catch".to_string());
                }
            }
            if !potential.is_empty() {
                // 0909 :474-477: DialogPlayerChoiceParameter(teamId, CATCH, players, descriptions, 1)
                // -- maxSelects 1, minSelects 0.
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(team_id),
                            player_choice_mode: Some(
                                ffb_model::model::player_choice_mode::PlayerChoiceMode::CATCH.get_name().to_string()),
                            player_ids: potential.clone(),
                            descriptions: descriptions.clone(),
                            max_selects: 1,
                            min_selects: 0,
                        },
                    ),
                    stop_timer,
                );
                self.pending_prompt = Some(AgentPrompt::PlayerChoice {
                    eligible_players: potential,
                    reason: "catch".to_string(),
                    descriptions,
                });
                return true;
            }
            self.phase = match self.phase {
                DivingCatchPhase::AskActive => DivingCatchPhase::AskPassive,
                _ => DivingCatchPhase::Process,
            };
        }
        false
    }

    /// 0909 `catchCoordinate` (:497-499).
    fn catch_coordinate(&self, game: &Game) -> Option<FieldCoordinate> {
        if self.catch_scatter_throw_in_mode.map(|m| m.is_bomb()).unwrap_or(false) {
            game.field_model.bomb_coordinate
        } else {
            game.field_model.ball_coordinate
        }
    }

    /// 0909 `directCatcher` (:501-503).
    fn direct_catcher(&self, game: &Game) -> Option<String> {
        self.catch_coordinate(game).and_then(|c| game.field_model.player_at(c).cloned())
    }

    /// Java: divingCatch(pCoordinate) — 3-phase ASK_HOME → ASK_AWAY → PROCESS.
    ///
    /// Shows dialogs for each team with DivingCatch-skilled adjacent players.
    /// In PROCESS phase, attempts catch_ball() for each declared catcher.
    /// Returns the updated catch_scatter_throw_in_mode.
    fn diving_catch(&mut self, game: &mut Game, rng: &mut GameRng, coord: FieldCoordinate) -> Option<CatchScatterThrowInMode> {
        if self.phase == DivingCatchPhase::AskHome {
            let home_team = game.team_home.clone();
            let home_catchers = UtilServerCatchScatterThrowIn::find_diving_catchers(game, &home_team, coord);
            if !home_catchers.is_empty() {
                // Java: DialogParameterDivingCatch (declare home-team diving catchers)
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
                //   game.getTeamHome().getId(), DECLARE_DIVING_CATCH, divingCatchers, null,
                //   divingCatchers.length), !game.isHomePlaying())
                let stop_timer = !game.home_playing;
                let home_catcher_ids: Vec<String> = home_catchers.iter().map(|p| p.id.clone()).collect();
                let max_selects = home_catcher_ids.len() as i32;
                show_player_choice_dialog(game, &home_team.id,
                    ffb_model::model::player_choice_mode::PlayerChoiceMode::DECLARE_DIVING_CATCH,
                    home_catcher_ids.clone(), max_selects, 0, stop_timer);
                self.pending_prompt = Some(AgentPrompt::SwarmingPlayers {
                    team_id: home_team.id.clone(),
                    eligible_players: home_catcher_ids,
                });
                return self.catch_scatter_throw_in_mode;
            } else {
                self.phase = DivingCatchPhase::AskAway;
            }
        }
        if self.phase == DivingCatchPhase::AskAway {
            let away_team = game.team_away.clone();
            let away_catchers = UtilServerCatchScatterThrowIn::find_diving_catchers(game, &away_team, coord);
            if !away_catchers.is_empty() {
                // Java: DialogParameterDivingCatch (declare away-team diving catchers)
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
                //   game.getTeamAway().getId(), DECLARE_DIVING_CATCH, divingCatchers, null,
                //   divingCatchers.length), game.isHomePlaying())
                let stop_timer = game.home_playing;
                let away_catcher_ids: Vec<String> = away_catchers.iter().map(|p| p.id.clone()).collect();
                let max_selects = away_catcher_ids.len() as i32;
                show_player_choice_dialog(game, &away_team.id,
                    ffb_model::model::player_choice_mode::PlayerChoiceMode::DECLARE_DIVING_CATCH,
                    away_catcher_ids.clone(), max_selects, 0, stop_timer);
                self.pending_prompt = Some(AgentPrompt::SwarmingPlayers {
                    team_id: away_team.id.clone(),
                    eligible_players: away_catcher_ids,
                });
                return self.catch_scatter_throw_in_mode;
            } else {
                self.phase = DivingCatchPhase::Process;
            }
        }
        if self.phase == DivingCatchPhase::Process {
            let catcher_id_set = self.catcher_id.is_some();
            let in_divers = self.catcher_id.as_ref()
                .map(|id| self.diving_catchers.contains(id))
                .unwrap_or(false);
            let has_reroll_source = self.re_roll_state.re_roll_source.is_some();

            if (catcher_id_set && (has_reroll_source || in_divers)) || self.evaluate {
                let cid = self.catcher_id.clone().unwrap_or_default();
                self.diving_catchers.retain(|id| id != &cid);
                if self.re_roll_state.re_roll_source.is_none() && !self.evaluate {
                    self.re_roll_state.re_rolled_action = None;
                    game.report_list.add(ReportSkillUse::new(
                        Some(cid.clone()),
                        SkillId::DivingCatch,
                        true,
                        ffb_model::model::skill_use::SkillUse::CATCH_BALL,
                    ));
                }
                let mode = self.catch_ball(game, rng);
                let current_mode = self.catch_scatter_throw_in_mode;
                if mode.is_none() || mode == current_mode {
                    return mode;
                }
                self.re_roll_state.re_rolled_action = None;
                self.re_roll_state.re_roll_source = None;
            }
            self.re_roll_state.re_rolled_action = None;
            if self.diving_catchers.is_empty() {
                return Some(CatchScatterThrowInMode::ScatterBall);
            }
            if self.diving_catchers.len() == 1 {
                self.repeat = true;
                self.catcher_id = self.diving_catchers.first().cloned();
            } else {
                // Multiple diving catchers — ask coach to pick one
                let ctrl_team = self.diving_catch_control_team.clone()
                    .unwrap_or_else(|| game.team_home.id.clone());
                // Java: DialogParameterDivingCatch (coach picks which declared diver attempts)
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
                //   divingCatchControlTeam, DIVING_CATCH, divingCatchers, null, 1, 1),
                //   !game.getActingTeam().getId().equals(divingCatchControlTeam))
                // DEVIATION: Java passes divingCatchControlTeam as is (may be null); Rust uses the
                // same fallback (home team id) as the prompt below.
                let acting_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
                let stop_timer = acting_team_id != ctrl_team;
                show_player_choice_dialog(game, &ctrl_team,
                    ffb_model::model::player_choice_mode::PlayerChoiceMode::DIVING_CATCH,
                    self.diving_catchers.clone(), 1, 1, stop_timer);
                self.pending_prompt = Some(AgentPrompt::PlayerChoice {
                    eligible_players: self.diving_catchers.clone(),
                    reason: ctrl_team,
                    descriptions: vec![],
                });
            }
        }
        self.catch_scatter_throw_in_mode
    }

    /// Java: catchBall() — AG roll, modifier lookup, success/fail/reroll paths.
    ///
    /// Returns None on success (ball placed), SCATTER_BALL on preventCatch,
    /// current mode (loop) when re-roll offered, or FAILED_CATCH on final failure.
    fn catch_ball(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<CatchScatterThrowInMode> {
        // Java: getDebugLog().log(DEBUG, gameId, "catchBall()")
        game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "catchBall()");
        if Self::rework_on(game) {
            return self.catch_ball_1121(game, rng);
        }
        let mode = self.catch_scatter_throw_in_mode?;
        let cid = match self.catcher_id.clone() {
            Some(id) => id,
            None => return Some(CatchScatterThrowInMode::ScatterBall),
        };
        let prevent_catch = game.player(&cid)
            .map(|p| p.has_skill_property(NamedProperties::PREVENT_CATCH))
            .unwrap_or(false);
        if prevent_catch {
            return Some(CatchScatterThrowInMode::ScatterBall);
        }

        let catcher_coord = game.field_model.player_coordinate(&cid);

        // Java: if (ReRolledActions.CATCH == getReRolledAction()) { try useReRoll or doRoll=false }
        let mut do_roll = true;
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "CATCH").unwrap_or(false);
        if already_rerolled {
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt.as_ref()
                .map(|s| use_reroll(game, s, &cid, rng))
                .unwrap_or(false);
            if !consumed {
                do_roll = false;
            } else {
                // Java re-rolls the catch with a FRESH die whenever the re-roll is consumed
                // (doRoll → rollSkill()). A skill auto-re-roll (Catch, via the CatchBehaviour hook
                // recursion) reaches here with self.roll still holding the FAILED first roll; the
                // team-re-roll path resets self.roll=0 before re-entry, so mirror that here — clear
                // it so the guarded `self.roll == 0` roll below actually draws a new catch die.
                // Without this the "re-roll" reused the failed roll, so a Catcher's failed catch was
                // never really re-rolled and the ball scattered/turned over (human seed 7 i=81).
                self.roll = 0;
            }
        }

        if do_roll || self.evaluate {
            let factory = CatchModifierFactory::for_rules(game.rules);
            let model_mode = to_model_mode(mode);
            let catcher = game.player(&cid).map(|p| p as *const _);
            // Java: `getResult().addReport(new ReportCatchRoll(..., catchModifiers, ...))` — the
            // report carries the modifier NAMES ("1 Tacklezone", "Inaccurate Pass or Scatter"),
            // which is where a passive skill becomes visible at all. Rust passed an empty list
            // (H.50), so the census could not see them.
            let (min_roll, mod_names) = if let Some(ptr) = catcher {
                let player = unsafe { &*ptr };
                let ctx = CatchContext::new(game, Some(player), model_mode, game.using_blast_it);
                let mods = factory.find_applicable(&ctx);
                let skill_mods = factory.find_skill_modifiers(&ctx);
                let all: Vec<&ffb_mechanics::modifiers::catch_modifier::CatchModifier> = mods.iter().copied().chain(skill_mods.iter()).collect();
                let names: Vec<String> = all.iter().map(|m| m.get_name().to_string()).collect();
                (CatchModifierFactory::minimum_roll_catch(player, &all), names)
            } else {
                (2, Vec::new())
            };

            if do_roll && self.roll == 0 {
                self.roll = rng.d6();
            }
            let rerolled = already_rerolled && self.re_roll_state.re_roll_source.is_some();
            let successful = DiceInterpreter::is_skill_roll_successful(self.roll, min_roll);

            self.pending_events.push(GameEvent::CatchRoll {
                player_id: cid.clone(),
                target: min_roll,
                roll: self.roll,
                success: successful,
                rerolled: rerolled || self.evaluate,
            });
            game.report_list.add(ReportCatchRoll::new(
                Some(cid.clone()),
                successful,
                self.roll,
                min_roll,
                rerolled || self.evaluate,
                mod_names,
                mode.is_bomb(),
            ));
            self.evaluate = false;

            if successful {
                if mode.is_bomb() {
                    game.field_model.bomb_coordinate = catcher_coord;
                    game.field_model.bomb_moving = false;
                } else {
                    game.field_model.ball_coordinate = catcher_coord;
                    game.field_model.ball_moving = false;
                }
                game.step_sound = Some(ffb_model::model::SoundId::CATCH);
                self.re_roll_state.re_rolled_action = None;
                // Java: if hand-off/accurate-pass/punt and wrong team → publish EndTurn(true)
                let wrong_team = match mode {
                    CatchScatterThrowInMode::CatchHandOff
                    | CatchScatterThrowInMode::CatchAccuratePass
                    | CatchScatterThrowInMode::CatchPunt => {
                        game.turn_mode != TurnMode::DumpOff && {
                            let home_has = game.team_home.has_player(&cid);
                            let away_has = game.team_away.has_player(&cid);
                            (game.home_playing && away_has) || (!game.home_playing && home_has)
                        }
                    }
                    _ => false,
                };
                if wrong_team {
                    self.pending_published.push(StepParameter::EndTurn(true));
                }
                return None;
            }

            // Failure path
            if !already_rerolled {
                // Java: boolean stopProcessing = getGameState().executeStepHooks(this, state);
                //       if (state.rerollCatch && (!mode.isBomb() || catchForBombs.isEnabled())) {
                //         ...successfulWithBlastIt branch is client-only, skipped here...
                //         return catchBall();
                //       }
                let mut hook_state = StepCatchHookState::new(cid.clone());
                // Java: `boolean stopProcessing = getGameState().executeStepHooks(this, state);`
                // and the team-re-roll offer below is wrapped in `if (!stopProcessing) { ... }`.
                // bb2025's CatchBehaviour hook returns TRUE whenever the catcher has Catch, so a
                // Catch-carrying player who fails a BOMB catch is handled entirely by the hook —
                // and because `catchWorksForBombs` is off the skill re-roll does NOT apply either.
                // Java therefore offers NO re-roll at all; dropping the returned flag let Rust fall
                // through to the team-re-roll offer (halfling bb2025 seed 92 step 24: the Halfling
                // Catcher home_04 fluffed the bomb catch, Rust spent a TRR, caught it and re-threw
                // while Java exploded the bomb on his square). The bb2020 twin already gates on it.
                let stop_processing = dispatch::execute_step_hooks(game, rng, StepId::CatchScatterThrowIn, &mut hook_state);
                self.re_roll_state.re_rolled_action = hook_state.re_rolled_action.or(self.re_roll_state.re_rolled_action.clone());
                self.re_roll_state.re_roll_source = hook_state.re_roll_source.or(self.re_roll_state.re_roll_source.clone());

                let catch_works_for_bombs = game.options
                    .get_option_with_default(game_option_id::GameOptionId::CATCH_WORKS_FOR_BOMBS)
                    .get_value_as_string() == "true";
                if hook_state.reroll_catch && (!mode.is_bomb() || catch_works_for_bombs) {
                    // client-only: blast-it dialog (grantsCatchBonusToReceiver + Hail Mary pass) skipped in headless mode
                    return self.catch_ball(game, rng);
                }

                // Java passes the CATCHER (`bb2025/shared/StepCatchScatterThrowIn:590-592`), so a
                // catch by a player on the non-acting team gets no team re-roll.
                if !stop_processing {
                    if let Some(prompt) = ask_for_reroll_if_available_for(
                        game, Some(cid.as_str()), "CATCH", min_roll, false)
                    {
                        self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("CATCH"));
                        self.re_roll_state.re_roll_source = Some(ffb_model::enums::ReRollSource::new("TRR"));
                        self.roll = 0;
                        self.pending_prompt = Some(prompt);
                        return self.catch_scatter_throw_in_mode;
                    }
                }
            }
        }

        // Final failure
        self.re_roll_state.re_rolled_action = None;
        if let Some(coord) = catcher_coord {
            if self.phase != DivingCatchPhase::Process {
                if mode.is_bomb() {
                    game.field_model.bomb_coordinate = Some(coord);
                    game.field_model.bomb_moving = true;
                } else {
                    game.field_model.ball_coordinate = Some(coord);
                    game.field_model.ball_moving = true;
                    // Java: getGameState().getPassState().setUsingBlastIt(false)
                    game.using_blast_it = Some(false);
                }
            }
        }
        self.roll = 0;
        Some(CatchScatterThrowInMode::FailedCatch)
    }
}

/// Convert framework's CatchScatterThrowInMode (PascalCase) to model's (SCREAMING_SNAKE_CASE).
/// Java: `UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(teamId, mode,
/// playerIds, null, maxSelects, minSelects), stopTurnTimer)`.
fn show_player_choice_dialog(
    game: &mut Game,
    team_id: &str,
    mode: ffb_model::model::player_choice_mode::PlayerChoiceMode,
    player_ids: Vec<String>,
    max_selects: i32,
    min_selects: i32,
    stop_turn_timer: bool,
) {
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
            ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                team_id: Some(team_id.to_string()),
                player_choice_mode: Some(mode.get_name().to_string()),
                player_ids,
                descriptions: vec![],
                max_selects,
                min_selects,
            },
        ),
        stop_turn_timer,
    );
}

fn to_model_mode(m: CatchScatterThrowInMode) -> CatchScatterThrowInMode {
    match m {
        CatchScatterThrowInMode::CatchAccurateBomb => CatchScatterThrowInMode::CatchAccurateBomb,
        CatchScatterThrowInMode::CatchAccurateBombEmptySquare => CatchScatterThrowInMode::CatchAccurateBombEmptySquare,
        CatchScatterThrowInMode::CatchAccuratePass => CatchScatterThrowInMode::CatchAccuratePass,
        CatchScatterThrowInMode::CatchAccuratePassEmptySquare => CatchScatterThrowInMode::CatchAccuratePassEmptySquare,
        CatchScatterThrowInMode::CatchBomb => CatchScatterThrowInMode::CatchBomb,
        CatchScatterThrowInMode::CatchMissedBomb => CatchScatterThrowInMode::CatchMissedBomb,
        CatchScatterThrowInMode::CatchHandOff => CatchScatterThrowInMode::CatchHandOff,
        CatchScatterThrowInMode::CatchKickoff => CatchScatterThrowInMode::CatchKickoff,
        CatchScatterThrowInMode::CatchMissedPass => CatchScatterThrowInMode::CatchMissedPass,
        CatchScatterThrowInMode::CatchPunt => CatchScatterThrowInMode::CatchPunt,
        CatchScatterThrowInMode::CatchScatter => CatchScatterThrowInMode::CatchScatter,
        CatchScatterThrowInMode::CatchThrowIn => CatchScatterThrowInMode::CatchThrowIn,
        CatchScatterThrowInMode::Deflected => CatchScatterThrowInMode::Deflected,
        CatchScatterThrowInMode::DeflectedBomb => CatchScatterThrowInMode::DeflectedBomb,
        CatchScatterThrowInMode::FailedCatch => CatchScatterThrowInMode::FailedCatch,
        CatchScatterThrowInMode::FailedPickUp => CatchScatterThrowInMode::FailedPickUp,
        CatchScatterThrowInMode::FailedDeflectionConversion => CatchScatterThrowInMode::FailedDeflectionConversion,
        CatchScatterThrowInMode::ScatterBall => CatchScatterThrowInMode::ScatterBall,
        CatchScatterThrowInMode::ThreeSquareScatter => CatchScatterThrowInMode::ThreeSquareScatter,
        CatchScatterThrowInMode::ThrowIn => CatchScatterThrowInMode::ThrowIn,
    }
}

/// Does `c` sit on the pitch edge, i.e. can a throw-in direction be determined from it?
///
/// Mirrors the branch coverage of Java's `ThrowInMechanic.interpretThrowInDirectionRoll`, which
/// tests exactly `x < 1`, `x > 24`, `y < 1` and `y > 13` and throws when none match. Used only to
/// detect JD-001's impossible throw-in; see `docs/JAVA_DEFECTS.md`.
fn is_throw_in_edge(c: FieldCoordinate) -> bool {
    c.x < 1 || c.x > 24 || c.y < 1 || c.y > 13
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{CatchScatterThrowInMode, StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState};
    use ffb_model::model::{Game, Player};
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java has exactly ONE `useReRoll` in this step (`:517`, inside the catch path); its
    /// `handleCommand` for the re-roll answer only records the source. Rust consumed the re-roll in
    /// `handle_command` TOO, so one accepted catch re-roll spent TWO from the bank
    /// (`RRCMD step=CatchScatterThrowIn home 2->0`, lineman bb2025 seed 45).
    ///
    /// Accepting must therefore leave the bank untouched — `catch_ball` does the spending.
    #[test]
    fn accepting_a_catch_reroll_does_not_itself_spend_from_the_bank() {
        let mut game = make_game();
        // The 3.2.0 catch (§U1.5 OPTIONAL_DODGE_MODIFIERS keeps the die, `optional_catch_modifiers`).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        game.turn_data_home.rerolls = 2;

        let mut step = StepCatchScatterThrowIn::new();
        step.catcher_id = Some("home_01".into());
        step.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("CATCH"));
        step.roll = 1;

        step.set_parameter(&StepParameter::CatcherId(Some("home_01".into())));
        let _ = step.handle_command(
            &Action::UseReRoll { use_reroll: true },
            &mut game,
            &mut GameRng::new(0),
        );

        assert_eq!(
            game.turn_data_home.rerolls, 2,
            "handle_command must NOT spend the re-roll; catch_ball is the single consumer"
        );
        assert_eq!(step.roll, 0, "accepting still forces a fresh die");
    }

    fn make_player(id: &str, agility: i32) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    /// bb2020 `StepCatchScatterThrowIn`: a deflector who CATCHES the deflected pass
    /// (`passState.isDeflectionSuccessful()`) has intercepted it -- `setInterceptionSuccessful(true)`,
    /// and the step is done (mode null, NEXT_STEP). Rust first published the flag but left the
    /// DEFLECTED mode set, so the step repeated and scattered the caught ball (dark_elf bb2020 seed 4).
    // ── basic parameter/mode tests ────────────────────────────────────────────────

    #[test]
    fn start_without_mode_returns_next() {
        let mut game = make_game();
        let mut step = StepCatchScatterThrowIn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn mode_parameter_accepted() {
        let mut step = StepCatchScatterThrowIn::default();
        let accepted = step.set_parameter(&StepParameter::CatchScatterThrowInMode(
            CatchScatterThrowInMode::CatchScatter,
        ));
        assert!(accepted);
        assert_eq!(step.catch_scatter_throw_in_mode, Some(CatchScatterThrowInMode::CatchScatter));
    }

    #[test]
    fn throw_in_coordinate_parameter_accepted() {
        let mut step = StepCatchScatterThrowIn::default();
        let coord = FieldCoordinate::new(5, 3);
        let accepted = step.set_parameter(&StepParameter::ThrowInCoordinate(coord));
        assert!(accepted);
        assert_eq!(step.throw_in_coordinate, Some(coord));
    }

    #[test]
    fn diving_catch_phase_progression_via_select_player() {
        let mut game = make_game();
        // The 3.2.0 DECLARE_DIVING_CATCH flow (§U1.5 DIVING_CATCH_CHOICE off).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchKickoff);
        assert_eq!(step.phase, DivingCatchPhase::AskHome);

        step.handle_command(&Action::SelectPlayer {player_id: "p1".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.phase, DivingCatchPhase::AskAway);
        assert!(step.diving_catchers.contains(&"p1".to_string()));

        step.handle_command(&Action::SelectPlayer {player_id: "".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.phase, DivingCatchPhase::Process);
    }

    /// Java `bb2025/shared/StepCatchScatterThrowIn:147-163`: every selected diver is added, and
    /// when BOTH teams declare, control passes to the acting team (`:158`) -- Rust kept home.
    #[test]
    fn diving_catch_both_teams_declare_acting_team_controls() {
        let mut game = make_game();
        game.home_playing = false;
        let mut step = StepCatchScatterThrowIn::new();
        step.handle_player_choice(vec!["h1".into(), "h2".into()], &mut game);
        assert_eq!(step.diving_catchers, vec!["h1".to_string(), "h2".to_string()]);
        assert_eq!(step.diving_catch_control_team.as_deref(), Some(game.team_home.id.as_str()));
        step.handle_player_choice(vec!["a1".into()], &mut game);
        assert_eq!(step.phase, DivingCatchPhase::Process);
        assert_eq!(step.diving_catch_control_team.as_deref(), Some(game.team_away.id.as_str()),
            "both declared, away acting: the acting team controls");
        step.handle_player_choice(vec!["a1".into()], &mut game);
        assert_eq!(step.catcher_id.as_deref(), Some("a1"));
    }

    // ── scatter_ball / bounce_ball tests ─────────────────────────────────────────

    #[test]
    fn scatter_ball_no_ball_returns_next() {
        let mut game = make_game();
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        game.field_model.ball_in_play = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.catch_scatter_throw_in_mode.is_none());
    }

    #[test]
    fn scatter_ball_in_play_loops_until_terminal() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        // One step: bounce ball → some mode (THROW_IN, FAILED_CATCH, or None)
        let out = step.start(&mut game, &mut GameRng::new(42));
        // Mode should have advanced (no longer ScatterBall — it ran once)
        assert_ne!(step.catch_scatter_throw_in_mode, Some(CatchScatterThrowInMode::ScatterBall),
            "ScatterBall should have been processed (not remain as-is)");
        // Outcome should be Repeat (if mode still set) or NextStep
        assert!(matches!(out.action, StepAction::Repeat | StepAction::NextStep));
    }

    #[test]
    fn scatter_ball_emits_scatter_ball_event() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::ScatterBall { .. })));
    }

    /// n169 (5e31bd67d): a bounce leaving the FIELD publishes BALL_OUT_OF_BOUNDS true from
    /// PUNT_OUT_OF_BOUNDS_TURNOVER on (bounceBall, StepCatchScatterThrowIn.java:753 at 0909).
    #[test]
    fn a_bounce_out_of_the_field_publishes_ball_out_of_bounds_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, want) in [("base", false), ("0909", true)] {
            let mut done = false;
            for seed in 0..100u64 {
                let mut game = make_game();
                game.server_revision = ServerRevision::at(rev).unwrap();
                game.field_model.ball_coordinate = Some(FieldCoordinate::new(0, 7));
                game.field_model.ball_in_play = true;
                let mut step = StepCatchScatterThrowIn::new();
                if step.bounce_ball(&mut game, &mut GameRng::new(seed)) != Some(CatchScatterThrowInMode::ThrowIn) {
                    continue;
                }
                assert_eq!(step.pending_published.iter().any(|p| matches!(p, StepParameter::BallOutOfBounds(true))), want, "{rev}");
                done = true;
                break;
            }
            assert!(done);
        }
    }

    // ── throw_in tests ────────────────────────────────────────────────────────────

    #[test]
    fn throw_in_no_coordinate_becomes_scatter_ball() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ThrowIn);
        step.throw_in_coordinate = None;
        // Should transition to ScatterBall (then Repeat since still set)
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_ne!(step.catch_scatter_throw_in_mode, Some(CatchScatterThrowInMode::ThrowIn));
        assert!(matches!(out.action, StepAction::Repeat | StepAction::NextStep));
    }

    #[test]
    fn throw_in_with_coordinate_emits_throw_in_event() {
        let mut game = make_game();
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ThrowIn);
        step.throw_in_coordinate = Some(FieldCoordinate::new(0, 7)); // sideline
        let out = step.start(&mut game, &mut GameRng::new(10));
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::ThrowIn { .. })));
    }

    // ── catch_ball tests ─────────────────────────────────────────────────────────

    #[test]
    fn catch_ball_no_catcher_returns_next() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchScatter);
        // No catcher_id and no player under ball → SCATTER_BALL → Repeat
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::Repeat | StepAction::NextStep));
    }

    /// §U1.5 DIVING_CATCH_CHOICE (upstream c9f8dc6b4, master 08-28; tape 1966067). A kick-off
    /// lands in an empty square next to a receiving Diving Catch player. 3.2.0
    /// `bb2025/shared/StepCatchScatterThrowIn.java:318-319` + `divingCatch` (:443-464) asks each
    /// team to DECLARE its divers and, the catch failing, scatters from the landing square
    /// (`catchBall` :608 keeps the ball where it is in PROCESS). 0909 :295-298 +
    /// `askForDivingCatch` (:433-495) asks for ONE catcher (PlayerChoiceMode CATCH, the kicking
    /// team first) and `handleCommand` (:166-174) moves the ball to him before the catch.
    #[test]
    fn a_diving_catch_on_the_kick_off_is_one_catcher_choice_from_the_switch_on() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::model::server_revision::ServerRevision;
        let land = FieldCoordinate::new(18, 8);
        let diver_at = FieldCoordinate::new(19, 7);
        let setup = |revision: ServerRevision| {
            let mut game = make_game();
            game.server_revision = revision;
            game.home_playing = true;
            game.turn_mode = TurnMode::Kickoff;
            game.field_model.ball_coordinate = Some(land);
            game.field_model.ball_in_play = true;
            game.field_model.ball_moving = true;
            let mut diver = make_player("a1", 3);
            diver.starting_skills = vec![ffb_model::model::skill_def::SkillWithValue::new(SkillId::DivingCatch)];
            game.team_away.players.push(diver);
            game.field_model.set_player_coordinate("a1", diver_at);
            game.field_model.set_player_state("a1", PlayerState::new(PS_STANDING));
            let mut step = StepCatchScatterThrowIn::new();
            step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchKickoff);
            (game, step)
        };
        let mode_of = |game: &Game| match &game.dialog_parameter {
            Some(DialogParameter::PlayerChoice(p)) => (p.player_choice_mode.clone(), p.team_id.clone(), p.descriptions.clone()),
            other => panic!("expected a player choice, got {other:?}"),
        };

        // 3.2.0: the away team declares its divers; nothing has moved, no die.
        let (mut game, mut step) = setup(ServerRevision::base());
        let mut rng = GameRng::new(5);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(mode_of(&game), (Some("declareDivingCatch".to_string()), Some("away".to_string()), vec![]));
        assert_eq!(step.phase, DivingCatchPhase::AskAway);
        assert_eq!(rng.call_count, 0);

        // 0909: the kicking (home) team has no candidate, the away team picks its one catcher.
        let (mut game, mut step) = setup(ServerRevision::at("0909").unwrap());
        let mut rng = GameRng::new(5);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(mode_of(&game), (Some("catch".to_string()), Some("away".to_string()), vec![" ".to_string()]));
        assert_eq!(step.phase, DivingCatchPhase::AskPassive);
        assert_eq!(rng.call_count, 0);
        step.handle_command(&Action::SelectPlayer { player_id: "a1".into() }, &mut game, &mut rng);
        assert_eq!(step.phase, DivingCatchPhase::Process);
        assert_eq!(step.catcher_id.as_deref(), Some("a1"));
        assert_eq!(game.field_model.ball_coordinate, Some(diver_at), "the ball moves to the chosen catcher");
        assert!(rng.call_count >= 1, "the catch is rolled");
    }

    #[test]
    fn catch_ball_with_standing_player_emits_catch_roll() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(12, 7);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        // Add a player at the ball location
        let player = make_player("h1", 4);
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("h1", coord);
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));

        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchScatter);
        step.catcher_id = Some("h1".into());

        let out = step.start(&mut game, &mut GameRng::new(99));
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::CatchRoll { .. })),
            "expected CatchRoll event, got {:?}", out.events);
    }

    #[test]
    fn consumed_catch_reroll_rolls_a_fresh_die_not_the_stale_failed_roll() {
        // Regression (human seed 7 i=81): a Catcher's failed catch auto-re-rolled by the Catch skill
        // (CatchBehaviour hook → reroll_catch → catch_ball recursion) must draw a FRESH catch die.
        // The already_rerolled path reached catch_ball with self.roll still holding the FAILED first
        // roll and a `self.roll == 0` guard that skipped the re-roll, so the "re-roll" reused the
        // failed value → the catch failed again and the ball scattered / turned over.
        use ffb_model::enums::{SkillId, PS_STANDING, ReRollSource};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::re_rolled_action::ReRolledAction;
        let mut game = make_game();
        // The 3.2.0 catch (§U1.5 OPTIONAL_DODGE_MODIFIERS keeps the die, `optional_catch_modifiers`).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let coord = FieldCoordinate::new(12, 7);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut catcher = make_player("c1", 3);
        catcher.starting_skills.push(SkillWithValue { skill_id: SkillId::Catch, value: None });
        game.team_home.players.push(catcher);
        game.field_model.set_player_coordinate("c1", coord);
        game.field_model.set_player_state("c1", PlayerState::new(PS_STANDING));

        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchScatter);
        step.catcher_id = Some("c1".into());
        // Simulate re-entry after the Catch skill granted an auto re-roll, carrying the FAILED roll.
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("CATCH"));
        step.re_roll_state.re_roll_source = Some(ReRollSource::new("Catch"));
        step.roll = 1; // the stale, failed first catch roll

        step.start(&mut game, &mut GameRng::new(7));

        // Java useReRoll: an untracked skill of a non-acting catcher is not marked anywhere.
        assert!(!game.player("c1").unwrap().used_skills.contains(&SkillId::Catch),
            "an untracked skill is not marked on the player");
        assert_ne!(step.roll, 1, "the re-roll must draw a FRESH catch die, not reuse the failed roll");
    }

    #[test]
    fn failed_bomb_catch_by_a_catch_skill_player_offers_no_team_reroll() {
        // Java bb2025 StepCatchScatterThrowIn.catchBall(), failure path:
        //   boolean stopProcessing = getGameState().executeStepHooks(this, state);
        //   if (state.rerollCatch && (!mode.isBomb() || catchForBombs.isEnabled())) { return catchBall(); }
        //   if (!stopProcessing) { if (askForReRollIfAvailable(...)) { ... } }
        // bb2025 CatchBehaviour's hook returns TRUE for any catcher holding Catch, and
        // CATCH_WORKS_FOR_BOMBS is off by default — so a Catch player who fluffs a BOMB catch is
        // offered NOTHING: the skill re-roll is excluded for bombs and stopProcessing suppresses
        // the team re-roll. Rust dropped the returned flag and offered the TRR.
        use ffb_model::enums::{SkillId, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 4;
        let coord = FieldCoordinate::new(7, 1);
        game.field_model.bomb_coordinate = Some(coord);
        let mut catcher = make_player("c1", 3);
        catcher.starting_skills.push(SkillWithValue { skill_id: SkillId::Catch, value: None });
        game.team_home.players.push(catcher);
        game.field_model.set_player_coordinate("c1", coord);
        game.field_model.set_player_state("c1", PlayerState::new(PS_STANDING));

        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchAccurateBomb);
        step.catcher_id = Some("c1".into());
        step.roll = 1; // a certain failure against any minimum
        let _ = step.catch_ball(&mut game, &mut GameRng::new(3));

        assert!(step.pending_prompt.is_none(),
            "a Catch player's failed BOMB catch must not be offered a team re-roll, got {:?}",
            step.pending_prompt);
    }

    // ── failed_catch tests ────────────────────────────────────────────────────────

    #[test]
    fn failed_catch_transitions_to_scatter_ball() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::FailedCatch);
        let _out = step.start(&mut game, &mut GameRng::new(0));
        // FailedCatch → ScatterBall (then Repeat)
        assert_ne!(step.catch_scatter_throw_in_mode, Some(CatchScatterThrowInMode::FailedCatch));
    }

    #[test]
    fn failed_deflection_conversion_transitions_to_three_square_scatter() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::FailedDeflectionConversion);
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert_ne!(step.catch_scatter_throw_in_mode,
            Some(CatchScatterThrowInMode::FailedDeflectionConversion));
    }

    // ── spiked ball tests ─────────────────────────────────────────────────────────

    #[test]
    fn spiked_ball_option_enabled_with_player_pushes_sequences() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(12, 7);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.options.set(ffb_model::option::game_option_id::SPIKED_BALL, "true");
        // Add a player at the ball coordinate
        let p = make_player("p1", 3);
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::FailedCatch);
        let out = step.start(&mut game, &mut GameRng::new(0));

        // Should push sequences (SpikedBallApo + CatchScatterThrowIn) and return NextStep
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 2, "expected 2 pushed sequences (scatter + spiked_ball_apo)"); assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))), "Java rolls InjuryTypeStab for the player under the ball and publishes INJURY_RESULT");
    }

    #[test]
    fn spiked_ball_option_disabled_no_push() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(12, 7);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        // SPIKED_BALL not set
        let p = make_player("p1", 3);
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::FailedCatch);
        let out = step.start(&mut game, &mut GameRng::new(0));

        // No spiked ball → normal Repeat
        assert_eq!(out.pushes.len(), 0);
    }

    #[test]
    fn catch_ball_adds_catch_roll_report() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(12, 7);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let player = make_player("h1", 4);
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("h1", coord);
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchScatter);
        step.catcher_id = Some("h1".into());
        step.start(&mut game, &mut GameRng::new(99));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::CATCH_ROLL));
    }

    /// Java: `new CatchContext(game, catcher, mode, passState.getUsingBlastIt())` -- with the
    /// flag up a scatter catch by the acting team is one easier ("Blast It!", -1); a failed catch
    /// or a bounce puts the flag down.
    #[test]
    fn blast_it_makes_the_scatter_catch_one_easier() {
        let target = |blast: Option<bool>| {
            let mut game = make_game();
            game.home_playing = true;
            let coord = FieldCoordinate::new(12, 7);
            game.field_model.ball_coordinate = Some(coord);
            game.field_model.ball_in_play = true;
            game.field_model.ball_moving = true;
            game.team_home.players.push(make_player("h1", 4));
            game.field_model.set_player_coordinate("h1", coord);
            game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
            game.using_blast_it = blast;
            let mut step = StepCatchScatterThrowIn::new();
            step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchScatter);
            step.catcher_id = Some("h1".into());
            let out = step.start(&mut game, &mut GameRng::new(99));
            let t = out.events.iter().chain(step.pending_events.iter()).find_map(|e| match e {
                GameEvent::CatchRoll { target, .. } => Some(*target),
                _ => None,
            }).expect("a catch roll");
            (t, game.using_blast_it, game.field_model.ball_moving)
        };
        let (plain, _, _) = target(None);
        let (blast, after, still_moving) = target(Some(true));
        assert_eq!(blast, plain - 1);
        if still_moving {
            assert_eq!(after, Some(false), "a failed catch puts the flag down");
        }
    }

    /// §U1.5 CATCH_MISSED_BOMB (n350): head :349-352 catches CATCH_MISSED_BOMB like CATCH_BOMB,
    /// but the "Inaccurate Pass or Scatter" -1 (bb2025 CatchModifierCollection) is CATCH_BOMB's only.
    #[test]
    fn a_missed_bomb_is_caught_without_the_scatter_modifier() {
        use ffb_model::model::server_revision::ServerRevision;
        for (mode, want) in [(CatchScatterThrowInMode::CatchBomb, 5), (CatchScatterThrowInMode::CatchMissedBomb, 4)] {
            let mut game = make_game();
            game.server_revision = ServerRevision::newest();
            game.home_playing = true;
            let coord = FieldCoordinate::new(12, 7);
            game.field_model.bomb_coordinate = Some(coord);
            game.field_model.bomb_moving = true;
            game.team_home.players.push(make_player("h1", 4));
            game.field_model.set_player_coordinate("h1", coord);
            game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
            let mut step = StepCatchScatterThrowIn::new();
            step.catch_scatter_throw_in_mode = Some(mode);
            let out = step.start(&mut game, &mut GameRng::new(99));
            let t = out.events.iter().find_map(|e| match e {
                GameEvent::CatchRoll { target, .. } => Some(*target),
                _ => None,
            }).expect("a bomb catch roll");
            assert_eq!(t, want, "{mode:?}");
        }
    }

    /// §U1.5 CATCH_MISSED_PASS_KEEPS_MODE (n349) / CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE (n418):
    /// head StepCatchScatterThrowIn.java:377-386 catches an inaccurate pass (and a diving catch
    /// of an accurate pass into an empty square) in its own mode -- no scatter -1; 0909 :323-330
    /// first turned the mode into CATCH_SCATTER (one more pass of the step, then the -1).
    #[test]
    fn a_missed_pass_is_caught_in_its_own_mode_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for mode in [CatchScatterThrowInMode::CatchMissedPass, CatchScatterThrowInMode::CatchAccuratePassEmptySquare] {
            for (rev, keeps) in [
                (ServerRevision::at("1121").unwrap(), false),
                (ServerRevision::newest(), true),
            ] {
                let mut game = make_game();
                game.server_revision = rev;
                game.home_playing = true;
                let coord = FieldCoordinate::new(12, 7);
                game.field_model.ball_coordinate = Some(coord);
                game.field_model.ball_in_play = true;
                game.field_model.ball_moving = true;
                game.team_home.players.push(make_player("h1", 4));
                game.field_model.set_player_coordinate("h1", coord);
                game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
                let mut step = StepCatchScatterThrowIn::new();
                step.catch_scatter_throw_in_mode = Some(mode);
                let mut rng = GameRng::new(99);
                let out = step.start(&mut game, &mut rng);
                if keeps {
                    let t = out.events.iter().find_map(|e| match e {
                        GameEvent::CatchRoll { target, .. } => Some(*target),
                        _ => None,
                    }).expect("caught in this pass");
                    // AG4: 4+ with no "Inaccurate Pass or Scatter" modifier
                    assert_eq!(t, 4, "{mode:?}");
                } else {
                    assert_eq!(rng.call_count, 0, "{mode:?}");
                    assert_eq!(step.catch_scatter_throw_in_mode, Some(CatchScatterThrowInMode::CatchScatter));
                    let out = step.start(&mut game, &mut rng);
                    let t = out.events.iter().find_map(|e| match e {
                        GameEvent::CatchRoll { target, .. } => Some(*target),
                        _ => None,
                    }).expect("caught as a scattered ball");
                    assert_eq!(t, 5, "{mode:?}: the scatter -1");
                }
            }
        }
    }


    #[test]
    fn bounce_ball_adds_scatter_ball_report() {
        let mut game = make_game();
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        step.start(&mut game, &mut GameRng::new(1));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SCATTER_BALL));
    }

    // ── terminal path ────────────────────────────────────────────────────────────

    #[test]
    fn terminal_publishes_catcher_id() {
        let mut game = make_game();
        // Ball resting (ball_in_play = true, ball_moving = false, no player)
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(12, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ScatterBall);
        // Force scatter to bounce OOB via seeded RNG that goes north off the top boundary
        // But for this test, set ball_in_play = false so ScatterBall clears mode immediately
        game.field_model.ball_in_play = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let has_catcher_id = out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(_)));
        assert!(has_catcher_id, "expected CatcherId to be published in terminal path");
    }

    /// Java's StepResult keeps its next action across runs (StepResult.java:33-37 `reset` clears
    /// reports only): a fresh step starts at CONTINUE (:27-31), a run that pushes the step back
    /// leaves NEXT_STEP (u14head StepCatchScatterThrowIn.java:482-484, :513), a run that waits
    /// leaves CONTINUE (:473-474). A throw-in's CATCH_THROW_IN therefore always runs with
    /// NEXT_STEP set (JD-013).
    #[test]
    fn the_step_carries_javas_next_action_across_runs() {
        let mut game = make_game();
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(11, 14));
        let mut step = StepCatchScatterThrowIn::new();
        assert!(!step.java_next_step, "a new StepResult says CONTINUE");
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ThrowIn);
        step.throw_in_coordinate = Some(FieldCoordinate::new(11, 14));
        let out = step.start(&mut game, &mut GameRng::new(3));
        assert_eq!(out.action, StepAction::Repeat, "pushCurrentStepOnStack + NEXT_STEP");
        assert!(step.java_next_step);
        // A run that waits (the re-rolled action set) leaves CONTINUE.
        let mut step = StepCatchScatterThrowIn::new();
        step.java_next_step = true;
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::ThrowIn);
        step.throw_in_coordinate = Some(FieldCoordinate::new(11, 14));
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("CATCH"));
        let out = step.start(&mut game, &mut GameRng::new(3));
        assert_eq!(out.action, StepAction::Continue);
        assert!(!step.java_next_step);
    }

    mod java_defect {
        use super::*;
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/java_defects/jd013_throw_in_diving_catch.rs"));
    }
}


/// §U1.5 OPTIONAL_DODGE_MODIFIERS (n251 e8f51dc98, n252 52830c0f4, n273 ad1e00437; 1121 bb2025
/// StepCatchScatterThrowIn.catchBall :605-763, mayUseSkillReRollAutomatically :771-778,
/// offerRescue :780-792, handleModifierChoice :242-266).
#[cfg(test)]
mod optional_catch_modifiers {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState};
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    /// A home catcher "c1" (AG 3) at (12, 7) with the ball moving onto him; away is acting, so
    /// the catcher is not the acting player.
    fn game_at(rev: ServerRevision, skills: &[SkillId]) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = rev;
        game.home_playing = false;
        let coord = FieldCoordinate::new(12, 7);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "c1".into(), agility: 3,
            starting_skills: skills.iter().map(|s| SkillWithValue { skill_id: *s, value: None }).collect(),
            ..Default::default()
        });
        game.field_model.set_player_coordinate("c1", coord);
        game.field_model.set_player_state("c1", PlayerState::new(PS_STANDING));
        game
    }

    fn catch_rolls(game: &Game) -> usize {
        game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::CATCH_ROLL).count()
    }

    fn step_for(mode: CatchScatterThrowInMode) -> StepCatchScatterThrowIn {
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(mode);
        step.catcher_id = Some("c1".into());
        step
    }

    /// 1121 :732-734 + :771-775: a hand-off Catch re-roll is used by itself (no option, no
    /// stalling); on a loose ball (CATCH_SCATTER, n251) it is asked in the modifier-choice dialog
    /// with Catch as the re-roll skill; 3.2.0 used it by itself on both.
    #[test]
    fn a_loose_ball_catch_re_roll_is_asked_from_the_switch_on() {
        for (rev, mode, asked) in [
            (ServerRevision::base(), CatchScatterThrowInMode::CatchScatter, false),
            (ServerRevision::at("1121").unwrap(), CatchScatterThrowInMode::CatchHandOff, false),
            (ServerRevision::at("1121").unwrap(), CatchScatterThrowInMode::CatchScatter, true),
        ] {
            // find a seed whose first catch die fails (a 1 or 2 against 3+ / 4+)
            let mut checked = false;
            for seed in 0..200u64 {
                let mut game = game_at(rev, &[SkillId::Catch]);
                let mut step = step_for(mode);
                let out = step.start(&mut game, &mut GameRng::new(seed));
                let first_failed = out.events.iter().find_map(|e| match e {
                    GameEvent::CatchRoll { success, .. } => Some(!*success),
                    _ => None,
                });
                if first_failed != Some(true) {
                    continue;
                }
                if asked {
                    assert!(out.prompt.is_some(), "{rev:?} {mode:?}");
                    assert!(matches!(game.dialog_parameter, Some(DialogParameter::ReRollModifierChoice(_))), "{rev:?} {mode:?}");
                    assert_eq!(catch_rolls(&game), 1);
                } else {
                    assert!(out.prompt.is_none(), "{rev:?} {mode:?}");
                    assert_eq!(catch_rolls(&game), 2, "{rev:?} {mode:?}: the Catch re-roll was used");
                }
                checked = true;
                break;
            }
            assert!(checked);
        }
    }

    /// n252 (52830c0f4): CATCH_BOMB never uses the Catch re-roll by itself (with CATCH_WORKS_FOR_BOMBS).
    #[test]
    fn may_use_the_catch_re_roll_automatically_by_mode() {
        let game = game_at(ServerRevision::at("1121").unwrap(), &[]);
        for (mode, may) in [(CatchScatterThrowInMode::CatchHandOff, true), (CatchScatterThrowInMode::CatchScatter, false),
                            (CatchScatterThrowInMode::CatchBomb, false), (CatchScatterThrowInMode::CatchAccuratePass, true)] {
            assert_eq!(step_for(mode).may_use_skill_re_roll_automatically(&game), may, "{mode:?}");
        }
        // head (n349): a missed pass is a choice too.
        let game = game_at(ServerRevision::newest(), &[]);
        assert!(!step_for(CatchScatterThrowInMode::CatchMissedPass).may_use_skill_re_roll_automatically(&game));
        let game = game_at(ServerRevision::at("1121").unwrap(), &[]);
        assert!(step_for(CatchScatterThrowInMode::CatchMissedPass).may_use_skill_re_roll_automatically(&game));
    }

    /// 1121 ConsummateProfessional.java:68-73 + CatchModifierSelectionService: a catch failed by
    /// one is rescued by the optional -1 for a catcher who is not the acting player; the choice
    /// re-evaluates the kept die without a new die or a new catch report (n273).
    #[test]
    fn consummate_professional_rescues_the_kept_catch_die() {
        // A hand-off (minimum 3): find a seed whose catch die is a 2.
        let mut found = None;
        for seed in 0..200u64 {
            let mut g = game_at(ServerRevision::at("1121").unwrap(), &[SkillId::ConsummateProfessional]);
            let mut s = step_for(CatchScatterThrowInMode::CatchHandOff);
            let out = s.start(&mut g, &mut GameRng::new(seed));
            if s.roll == 2 {
                assert!(out.prompt.is_some(), "the modifier option is offered");
                match &g.dialog_parameter {
                    Some(DialogParameter::ReRollModifierChoice(p)) =>
                        assert_eq!(p.modifier_options[0].get_skills(), &[SkillId::ConsummateProfessional]),
                    other => panic!("expected the modifier choice dialog, got {other:?}"),
                }
                found = Some((g, s));
                break;
            }
        }
        let (mut game, mut step) = found.expect("a seed with a 2");
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::ReRollModifierChoice {
            player_id: Some("c1".into()), skills: vec![SkillId::ConsummateProfessional], re_rolled_action: None,
        }, &mut game, &mut rng);
        assert_eq!(rng.call_count, 0, "the kept die is evaluated again, not re-rolled");
        assert!(!game.field_model.ball_moving, "caught");
        assert_eq!(catch_rolls(&game), 1, "no second catch report for the rescued die");
        assert!(game.player("c1").unwrap().used_skills.contains(&SkillId::ConsummateProfessional));
        assert!(out.prompt.is_none());
    }

    /// 1121 toJsonValue / initFrom (:973-977, :1010-1021); 3.2.0 writes none of the keys.
    #[test]
    fn the_rescue_state_round_trips_in_json() {
        let mut step = StepCatchScatterThrowIn::new();
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("awaitingRescue"));
        step.rework = true;
        step.re_roll_used = true;
        step.awaiting_rescue = true;
        step.selected_modifier_skills = vec![SkillId::Catch];
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepCatchScatterThrowIn::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.rework && back.re_roll_used && back.awaiting_rescue);
        assert_eq!(back.selected_modifier_skills, vec![SkillId::Catch]);
    }
}
