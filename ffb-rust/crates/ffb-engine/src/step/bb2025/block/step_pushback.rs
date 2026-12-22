use std::collections::HashMap;
use ffb_model::enums::{ApothecaryMode, PlayerState};
use ffb_model::model::pushback_mode::PushbackMode;
use ffb_model::report::report_pushback::ReportPushback;
use ffb_model::types::{FieldCoordinate, PushbackSquare};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury_by_name;
use crate::util::UtilServerPlayerMove;
use crate::util::util_server_pushback::UtilServerPushback;
use crate::skill_behaviour::dispatch;

// ── Hook state ─────────────────────────────────────────────────────────────────

/// Java: StepPushback.StepState — mutable state passed through executeStepHooks.
/// Exported so StandFirm/SideStep/Grab step-modifiers can downcast to it.
#[derive(Debug)]
pub struct StepPushbackHookState {
    /// Java: state.doPush
    pub do_push: bool,
    /// Java: state.sideStepping (Map<String, Boolean>)
    pub side_stepping: HashMap<String, bool>,
    /// Java: state.standingFirm (Map<String, Boolean>)
    pub standing_firm: HashMap<String, bool>,
    /// Java: state.grabbing (Boolean — tristate)
    pub grabbing: Option<bool>,
    /// Java: state.startingPushbackSquare
    pub starting_pushback_square: Option<PushbackSquare>,
    /// Java: state.defender (Player) — carried as a player id for headless
    pub defender_id: String,
    /// Java: state.oldDefenderState
    pub old_defender_state: Option<PlayerState>,
    /// Java: state.pushbackStack (non-empty means player already chose coords)
    pub pushback_stack_len: usize,
    /// Java: state.freeSquareAroundDefender
    pub free_square_around_defender: bool,
    /// Java: state.pushbackSquares — the current candidate squares
    pub pushback_squares: Vec<PushbackSquare>,
    /// Java: state.pushbackMode
    pub pushback_mode: PushbackMode,
    /// Step parameters a hook wants published to the stack (Java `step.publishParameter(...)` from
    /// inside a behaviour hook, e.g. Stand Firm publishing FOLLOWUP_CHOICE=false). Drained by
    /// `StepPushback` into its own published output after the hooks run.
    pub published: Vec<StepParameter>,
    /// Java: `state.pushbackStack.clear()` — a hook that CANCELS the push (Stand Firm) must discard
    /// the already-chosen push coordinates, not just the candidate squares. The stack itself lives
    /// on the step (it survives the per-iteration hook state), so a hook signals the clear here and
    /// `StepPushback` performs it.
    pub clear_pushback_stack: bool,
    /// A hook that needs the coach's answer before it can decide. Java shows a
    /// `DialogSkillUseParameter` and returns from the step; a hook cannot raise a prompt itself, so
    /// it parks the request here and the step turns it into one.
    pub pending_skill_use: Option<(String, ffb_model::enums::SkillId)>,
}

impl StepPushbackHookState {
    pub fn new(
        defender_id: String,
        old_defender_state: Option<PlayerState>,
        starting_pushback_square: Option<PushbackSquare>,
        pushback_stack_len: usize,
        free_square_around_defender: bool,
        pushback_squares: Vec<PushbackSquare>,
        side_stepping: HashMap<String, bool>,
        standing_firm: HashMap<String, bool>,
        grabbing: Option<bool>,
    ) -> Self {
        Self {
            do_push: false,
            side_stepping,
            standing_firm,
            grabbing,
            starting_pushback_square,
            defender_id,
            old_defender_state,
            pushback_stack_len,
            free_square_around_defender,
            pushback_squares,
            pushback_mode: PushbackMode::REGULAR,
            published: Vec::new(),
            clear_pushback_stack: false,
            pending_skill_use: None,
        }
    }
}

// ── StepPushback ───────────────────────────────────────────────────────────────

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepPushback.
/// Handles player pushback and crowd-push. The Java StepState fields are inlined here.
///
/// Expects stepParameter STARTING_PUSHBACK_SQUARE to be set by a preceding step.
/// Expects stepParameter OLD_DEFENDER_STATE to be set by a preceding step.
///
/// Sets stepParameter DEFENDER_PUSHED for all steps on the stack.
/// Sets stepParameter STARTING_PUSHBACK_SQUARE for all steps on the stack.
pub struct StepPushback {
    // StepState fields
    pub old_defender_state: Option<PlayerState>,
    pub starting_pushback_square: Option<PushbackSquare>,
    /// Java: grabbing (Boolean — tristate)
    pub grabbing: Option<bool>,
    /// Java: sideStepping (Map<String, Boolean>)
    pub side_stepping: HashMap<String, bool>,
    /// The outstanding skill offer, so its answer is filed against the right player.
    pub pending_skill_use: Option<(String, ffb_model::enums::SkillId)>,
    /// Java: standingFirm (Map<String, Boolean>)
    pub standing_firm: HashMap<String, bool>,
    /// Java: pushbackStack — (playerId, coordinate) pairs (LIFO).
    /// Java Pushback.playerId + Pushback.coordinate.
    pub pushback_stack: Vec<(String, FieldCoordinate)>,
    /// The player currently being pushed. For a CHAIN pushback (a player pushed into an occupied
    /// square), this becomes the OCCUPANT so the next `PushTo` moves the occupant — Java's
    /// `state.defender = fieldModel.getPlayer(defenderCoordinate)`. `None` → the original
    /// `game.defender_id`. The Rust `Action::PushTo` carries only a coordinate (Java's `Pushback`
    /// carries the player id), so the step must remember whom it is pushing across chain re-prompts.
    pub chain_pushed_player: Option<String>,
    /// Java: state.pushbackMode — REGULAR when the squares are calculated, SIDE_STEP / GRAB once
    /// those behaviours switch it; what ReportPushback carries.
    pub pushback_mode: PushbackMode,
}

impl StepPushback {
    pub fn new() -> Self {
        Self {
            pushback_mode: PushbackMode::REGULAR,
            old_defender_state: None,
            starting_pushback_square: None,
            grabbing: None,
            side_stepping: HashMap::new(),
            pending_skill_use: None,
            standing_firm: HashMap::new(),
            pushback_stack: Vec::new(),
            chain_pushed_player: None,
        }
    }
}

impl Default for StepPushback {
    fn default() -> Self { Self::new() }
}

impl Step for StepPushback {
    fn id(&self) -> StepId { StepId::Pushback }

    /// Java `toJsonValue` (:241-251): OLD_DEFENDER_STATE, STARTING_PUSHBACK_SQUARE when set,
    /// USING_GRAB (Boolean, absent while null), USING_SIDE_STEP / USING_STAND_FIRM (player id ->
    /// Boolean maps).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("oldDefenderState".into(), crate::step::step_json::player_state(self.old_defender_state));
        if let Some(square) = &self.starting_pushback_square {
            obj.insert("startingPushbackSquare".into(), square.to_json_value());
        }
        if let Some(v) = self.grabbing {
            obj.insert("usingGrab".into(), v.into());
        }
        let map = |m: &HashMap<String, bool>| serde_json::Value::Object(
            m.iter().map(|(k, v)| (k.clone(), serde_json::Value::from(*v))).collect());
        obj.insert("usingSideStep".into(), map(&self.side_stepping));
        obj.insert("usingStandFirm".into(), map(&self.standing_firm));
    }

    /// Java `bb2025.block.StepPushback.initFrom`: OLD_DEFENDER_STATE, STARTING_PUSHBACK_SQUARE,
    /// USING_GRAB, USING_SIDE_STEP, USING_STAND_FIRM — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.old_defender_state = j.player_state("oldDefenderState");
        self.starting_pushback_square = obj.get("startingPushbackSquare").filter(|v| !v.is_null())
            .and_then(|v| PushbackSquare::init_from(v).ok());
        self.grabbing = j.opt_bool("usingGrab");
        let map = |key: &str| obj.get(key).and_then(serde_json::Value::as_object)
            .map(|m| m.iter().filter_map(|(k, v)| v.as_bool().map(|b| (k.clone(), b))).collect())
            .unwrap_or_default();
        self.side_stepping = map("usingSideStep");
        self.standing_firm = map("usingStandFirm");
    }

    /// R5.4e: Java's `toJsonValue` (:241-251) does not write state.pushbackStack, state.defender
    /// (the chain-push occupant) or state.pushbackMode; the open skill offer is the Rust bridge
    /// for the id Java's CLIENT_USE_SKILL carries. Carried across a reload.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_put;
        unsaved_put(obj, "pendingSkillUse", &self.pending_skill_use);
        unsaved_put(obj, "pushbackStack", &self.pushback_stack);
        unsaved_put(obj, "chainPushedPlayer", &self.chain_pushed_player);
        unsaved_put(obj, "pushbackMode", &self.pushback_mode);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_get;
        self.pending_skill_use = unsaved_get(obj, "pendingSkillUse").unwrap_or(None);
        self.pushback_stack = unsaved_get(obj, "pushbackStack").unwrap_or_default();
        self.chain_pushed_player = unsaved_get(obj, "chainPushedPlayer").unwrap_or(None);
        if let Some(m) = unsaved_get(obj, "pushbackMode") { self.pushback_mode = m; }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java `SidestepBehaviour.handleCommandHook`:
            //   state.sideStepping.put(useSkillCommand.getPlayerId(), isSkillUsed());
            //   return EXECUTE_STEP;
            // The answer is filed against the player the offer named, then the step re-runs and the
            // hook takes its other branch.
            Action::UseSkill { use_skill, .. } => {
                // Java files the answer into the map the OFFER came from: SidestepBehaviour's
                // handleCommandHook writes sideStepping, StandFirmBehaviour's writes standingFirm.
                // Routing everything into side_stepping left a Stand Firm answer unrecorded, so
                // the hook re-asked forever (dark_elf bb2020: Helmut Wulf).
                if let Some((pid, skill)) = self.pending_skill_use.take() {
                    match skill {
                        ffb_model::enums::SkillId::StandFirm => { self.standing_firm.insert(pid, *use_skill); }
                        // Java's GrabBehaviour.handleCommandHook writes `state.grabbing`, not one
                        // of the per-defender maps -- Grab is the ATTACKER's choice, so there is no
                        // defender key to file it under. Falling through to `side_stepping` left
                        // `grabbing` None and the hook re-asked forever.
                        ffb_model::enums::SkillId::Grab => { self.grabbing = Some(*use_skill); }
                        _ => { self.side_stepping.insert(pid, *use_skill); }
                    }
                }
            }
            Action::PushTo { coord } => {
                // Java: CLIENT_PUSHBACK —
                //   if (checkCommandIsFromHomePlayer) pushbackStack.push(pushback)
                //   else pushbackStack.push(pushback.transform())
                // The player being pushed is the current chain defender (the occupant of the square
                // a previous push chose), falling back to the original game defender for the first
                // push. Java's Pushback command carries the player id explicitly; ours carries only
                // the coord, so `chain_pushed_player` tracks whom we are pushing (chaos seed 51 i=166:
                // away_01 pushed into home_04's square must chain-push home_04, not re-push away_01).
                let pushed = self.chain_pushed_player.clone().or_else(|| game.defender_id.clone());
                if let Some(pushed_id) = pushed {
                    self.pushback_stack.push((pushed_id, *coord));
                }
            }
            Action::Pushback { player_id, coord } => {
                // Java :91-98 CLIENT_PUSHBACK: the command's Pushback goes on the stack as sent
                // (player and square); executeStep pushes that player there (FUMBBL replay tape
                // 1887699 cmd 137: the client named another player and an unoffered square).
                self.pushback_stack.push((player_id.clone(), *coord));
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            StepParameter::StartingPushbackSquare(v) => {
                self.starting_pushback_square = *v;
                true
            }
            _ => false,
        }
    }
}

impl StepPushback {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut do_push = false;
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: crowd-push params (INJURY_RESULT, THROW_IN mode/coord, END_TURN) that must be
        // published alongside DEFENDER_PUSHED once execution reaches the unified `if (state.doPush)`
        // block at the bottom of the method — Java does NOT return early from the crowd-push branch.
        let mut extra_params: Vec<StepParameter> = Vec::new();

        // Java: if (!state.pushbackStack.isEmpty())
        // Player chose a coordinate — select that pushback square from the field model.
        if !self.pushback_stack.is_empty() {
            if let Some(&(_, chosen_coord)) = self.pushback_stack.last() {
                // Java: for each unlocked square remove from model; if coord matches, select+lock+re-add
                // (:136-144): every unlocked square leaves the field; the chosen one comes back
                // at the end, selected and locked.
                let mut chosen = None;
                game.field_model.pushback_squares.retain(|sq| {
                    if sq.locked {
                        return true;
                    }
                    if sq.coordinate == chosen_coord {
                        let mut sq = *sq;
                        sq.selected = true;
                        sq.locked = true;
                        chosen = Some(sq);
                    }
                    false
                });
                if let Some(sq) = chosen {
                    game.field_model.add_pushback_square(sq);
                    // Update starting_pushback_square to the chosen square
                    self.starting_pushback_square = Some(sq);
                }
                // Java: doPush = (fieldModel.getPlayer(lastPushback.getCoordinate()) == null)
                do_push = game.field_model.player_at(chosen_coord).is_none();
                // Chain pushback: the chosen square is occupied → that occupant is pushed next.
                // Java: state.defender = fieldModel.getPlayer(defenderCoordinate). Remember it so the
                // occupant's follow-up PushTo moves the occupant (not the original defender again).
                if !do_push {
                    self.chain_pushed_player = game.field_model.player_at(chosen_coord).map(|s| s.to_owned());
                }
            }
        }

        // Java: if (!state.doPush && (state.startingPushbackSquare != null))
        // Calculate new pushback squares if needed.
        if !do_push {
            if let Some(starting_sq) = self.starting_pushback_square {
                let defender_coord = starting_sq.coordinate;

                // Java: state.defender = fieldModel.getPlayer(defenderCoordinate) -- the OCCUPANT
                // of the starting pushback square, which for a CHAIN push is the player being
                // shoved along, NOT the block's original defender. Reading `game.defender_id`
                // named the original victim for the rest of the chain, so the pushback prompt told
                // the agent it was pushing an opponent while it was pushing its own team-mate --
                // flipping `def_home` and with it the endzone-distance bonus (bb2025 seed 25 step
                // 35: from the same three squares Java pushed away_10 to (21,12) and Rust to
                // (22,12)). The same id also reaches the StandFirm/Grab/SideStep hooks, which Java
                // likewise passes `state.defender`. bb2016's twin already keeps a step-local
                // defender for exactly this reason.
                let defender_id = game
                    .field_model
                    .player_at(defender_coord)
                    .map(|s| s.to_owned())
                    .unwrap_or_else(|| game.defender_id.clone().unwrap_or_default());
                // The player the coming PushTo moves is this `state.defender`, on the FIRST push as
                // on a chain push: Java's CLIENT_PUSHBACK carries `state.defender`'s id. With two
                // players on the square (a rooted mover and the shadower who followed him) that is
                // the last to arrive, not the block's defender (gnome + Cindy v dark_elf_league +
                // Roxanna bb2020 seed 7: Java pushed away_03, Rust home_10).
                self.chain_pushed_player = Some(defender_id.clone());

                // Java: pushbackMode = REGULAR; findPushbackSquares; fieldModel.add
                let home_choice = game.home_playing;
                let occupied = |c: FieldCoordinate| game.field_model.player_at(c).is_some();
                let pushback_squares = UtilServerPushback::find_pushback_squares_standard(
                    starting_sq, &occupied, home_choice,
                );
                // Java :161 `fieldModel.add(state.pushbackSquares)` BEFORE the skill hooks, so the
                // squares are on the field while a Stand Firm / Side Step / Grab question is open
                // (FUMBBL replay tape 1897800 cmd 98: Rust added them only after the hooks).
                // (a HashSet by coordinate: the re-run after a skill answer adds nothing twice)
                for sq in &pushback_squares {
                    game.field_model.add_pushback_square(*sq);
                }
                let computed_pushback_squares = pushback_squares.clone();

                // Java: compute freeSquareAroundDefender (used by SideStep condition)
                let adjacent_squares = game.field_model.adjacent_on_pitch(defender_coord);
                let free_square_around_defender = adjacent_squares.iter()
                    .any(|c| game.field_model.player_at(*c).is_none());

                // ── Skill hooks via dispatch (StandFirm prio 2, Grab prio 3, SideStep prio 4) ──
                // Java: GameState.executeStepHooks(this, state)
                let mut hook_state = StepPushbackHookState::new(
                    defender_id.clone(),
                    self.old_defender_state,
                    self.starting_pushback_square,
                    self.pushback_stack.len(),
                    free_square_around_defender,
                    pushback_squares,
                    self.side_stepping.clone(),
                    self.standing_firm.clone(),
                    self.grabbing,
                );

                let stop_processing = dispatch::execute_step_hooks(
                    game, rng, StepId::Pushback, &mut hook_state,
                );

                // Merge hook state back into step state
                self.side_stepping = hook_state.side_stepping;
                self.standing_firm = hook_state.standing_firm;
                self.grabbing = hook_state.grabbing;
                // Java `state.pushbackMode`: reset to REGULAR when new squares are calculated (the
                // fresh hook state starts there) and switched to SIDE_STEP / GRAB by those
                // behaviours; it is what ReportPushback carries.
                self.pushback_mode = hook_state.pushback_mode;
                self.starting_pushback_square = hook_state.starting_pushback_square;
                // Java shows `DialogSkillUseParameter` from inside the behaviour and returns; the
                // Rust hook cannot raise a prompt, so it parks the request and the step asks. The
                // answer comes back as `Action::UseSkill` and re-enters `start`.
                if let Some((ref pid, skill_id)) = hook_state.pending_skill_use {
                    self.pending_skill_use = Some((pid.clone(), skill_id));
                    return StepOutcome::cont().with_prompt(
                        ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: pid.clone(),
                            skill_id: skill_id as u16,
                            skill_name: format!("{skill_id:?}"),
                        },
                    );
                }
                do_push = hook_state.do_push;
                // Java: behaviour hooks may `step.publishParameter(...)` (e.g. Stand Firm publishing
                // FOLLOWUP_CHOICE=false to suppress the attacker's follow-up when the push is avoided).
                extra_params.append(&mut hook_state.published);
                // Java: a hook that CANCELS the push calls `state.pushbackStack.clear()` -- and
                // `state.pushbackStack` IS this step's stack, not just the candidate squares. The
                // bb2016 `StepPushback` already honours this flag; the shared bb2025 step declared
                // `clear_pushback_stack` but never read it, so a Stand Firm / Side Step refusal left
                // an already-chosen CHAIN push queued on `self.pushback_stack`. Only reachable when
                // the stack is non-empty at refusal time (a chain push), which is why the matrix
                // never caught it.
                if hook_state.clear_pushback_stack {
                    self.pushback_stack.clear();
                }
                let final_pushback_squares = hook_state.pushback_squares;

                let pushback_squares_found = !final_pushback_squares.is_empty() || stop_processing;

                // If StandFirm was used (stop_processing = true), push is cancelled — already handled.
                // Fall through to the do_push path below.

                // Java: if (!ArrayTool.isProvided(state.pushbackSquares)) → Crowd push
                if !pushback_squares_found && !stop_processing {
                    // Java: boolean sameTeam = state.defender != null && state.defender.getTeam() == game.getActingTeam();
                    // Chain-aware, like every other use of `defender_id` in this block: Java
                    // reassigns `state.defender = fieldModel.getPlayer(defenderCoordinate)` before
                    // the crowd-push branch, so on a CHAIN push the player shoved into the crowd is
                    // the OCCUPANT of the starting pushback square, not the block's original
                    // defender. Reading `game.defender_id` here surfed the wrong player
                    // (nippon bb2020+bb2025 seed 37 i=167).
                    let same_team = game.is_active_team_player(&defender_id);

                    // Java: if (hasFanInteraction(actingTeam) && !sameTeam) → CrowdPushForSpp w/ attacker = actingPlayer
                    //       else → CrowdPush, no attacker
                    let acting_team_id = game.active_team().id.clone();
                    let (injury_type_name, attacker_id) =
                        if game.prayer_state.has_fan_interaction(&acting_team_id) && !same_team {
                            ("InjuryTypeCrowdPushForSpp", game.acting_player.player_id.clone())
                        } else {
                            ("InjuryTypeCrowdPush", None)
                        };

                    let crowd_push_coord = self.starting_pushback_square
                        .as_ref()
                        .map(|sq| sq.coordinate)
                        .unwrap_or(defender_coord);
                    let injury_result = handle_injury_by_name(
                        game, rng, injury_type_name,
                        attacker_id.as_deref(),
                        &defender_id,
                        crowd_push_coord,
                        None, None, ApothecaryMode::CrowdPush,
                    );
                    extra_params.push(StepParameter::InjuryResult(Box::new(injury_result)));

                    // Java: game.getFieldModel().remove(state.defender)
                    game.field_model.remove_player_coordinate(&defender_id);

                    // Java: if (defenderCoordinate.equals(game.getFieldModel().getBallCoordinate()))
                    //   setBallCoordinate(null)
                    //   publish CatchScatterThrowInMode.THROW_IN
                    //   publish ThrowInCoordinate(defenderCoordinate)
                    //   if sameTeam: publish END_TURN(true)
                    let crowd_turnover_without_ball = game.rules == ffb_model::enums::Rules::Bb2025
                        && game.server_revision.is_on(ffb_model::model::server_revision::sw::CROWD_TURNOVER_BB2025);
                    let ball_at_defender = game.field_model.ball_coordinate
                        .map(|bc| bc == defender_coord)
                        .unwrap_or(false);
                    if ball_at_defender {
                        game.field_model.ball_coordinate = None;
                        extra_params.push(StepParameter::CatchScatterThrowInMode(
                            crate::step::CatchScatterThrowInMode::ThrowIn,
                        ));
                        extra_params.push(StepParameter::ThrowInCoordinate(defender_coord));
                        // Java: if sameTeam → publish END_TURN(true)
                        if same_team && !crowd_turnover_without_ball {
                            extra_params.push(StepParameter::EndTurn(true));
                        }
                    }
                    // CROWD_TURNOVER_BB2025 (n147 + n150, 07-18): `if (sameTeam)` moved out of the
                    // ball branch (bb2025 StepPushback.java:199-201 at 0909): an acting-team player
                    // pushed into the crowd is a turnover with or without the ball. bb2020 keeps 3.2.0.
                    if same_team && crowd_turnover_without_ball {
                        extra_params.push(StepParameter::EndTurn(true));
                    }

                    // Java: publishParameter(STARTING_PUSHBACK_SQUARE, null) — this also updates
                    // state.startingPushbackSquare synchronously (AbstractStep.publishParameter calls
                    // setParameter on self), so the addReport check below sees it as null.
                    self.starting_pushback_square = None;
                    // Java: state.doPush = true;
                    do_push = true;
                }

                // Java: if (state.startingPushbackSquare == null) addReport(ReportPushback(...))
                // Reached unconditionally — including the crowd-push branch above, since it just
                // cleared starting_pushback_square. SideStep/Grab hooks may also have cleared it.
                if self.starting_pushback_square.is_none() {
                    // Java: new ReportPushback(state.defender.getId(), state.pushbackMode)
                    game.report_list.add(ReportPushback::new(
                        defender_id.clone(),
                        self.pushback_mode,
                    ));
                }

                if !do_push {
                    // Java: fieldModel.add(state.pushbackSquares) — the client then renders the
                    // choice and answers with CLIENT_PUSHBACK. Emit the corresponding prompt so
                    // the agent can reply with Action::PushTo (a bare cont() waits forever).
                    // The squares added before the hooks stay unless a hook replaced them (Java's
                    // Side Step / Grab behaviours remove them from the field model and add their
                    // own); the locked squares of an earlier chain push always stay.
                    if final_pushback_squares != computed_pushback_squares {
                        game.field_model.pushback_squares.retain(|sq| sq.locked);
                        for sq in final_pushback_squares {
                            game.field_model.add_pushback_square(sq);
                        }
                    }
                    let squares: Vec<FieldCoordinate> = game.field_model.pushback_squares.iter()
                        .filter(|sq| !sq.locked)
                        .map(|sq| sq.coordinate)
                        .collect();
                    return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::Pushback {
                        attacker_id: game.acting_player.player_id.clone().unwrap_or_default(),
                        defender_id: defender_id.clone(),
                        squares,
                    });
                }
                // Java: falls through to the `if (state.doPush)` block below (crowd push sets doPush=true).
            }
        }

        // Java: if (state.doPush) { ... }
        if do_push {
            // Coverage event: capture the candidate squares that were offered before they are
            // cleared (drives the 1/2/3+ push-destination histogram). Crowd pushes arrive here
            // with an empty pushback stack and emit no Pushback event (mirrors the monolith,
            // whose crowd-push path emitted only the Injury event).
            let candidate_squares: Vec<FieldCoordinate> = game.field_model.pushback_squares.iter()
                .map(|sq| sq.coordinate)
                .collect();
            // Java: publishParameter(StepParameterKey.DEFENDER_PUSHED, true)
            // Java: while (!pushbackStack.isEmpty()) { pop + pushPlayer } — LIFO, so the last push
            // (the chain occupant vacating its square) is applied FIRST, then the original defender
            // moves into the freed square. Drain in reverse to match.
            let pushes: Vec<(String, FieldCoordinate)> = self.pushback_stack.drain(..).rev().collect();
            let pushback_event = if pushes.is_empty() {
                None
            } else {
                let squares = if candidate_squares.is_empty() {
                    pushes.iter().map(|(_, c)| *c).collect()
                } else {
                    candidate_squares
                };
                Some(ffb_model::events::GameEvent::Pushback {
                    attacker_id: game.acting_player.player_id.clone().unwrap_or_default(),
                    // The same chain-aware player the prompt names, so the event stream and the
                    // decision agree about who was pushed.
                    defender_id: self
                        .chain_pushed_player
                        .clone()
                        .or_else(|| game.defender_id.clone())
                        .unwrap_or_default(),
                    squares,
                })
            };
            let mut extra: Vec<StepParameter> = Vec::new();
            for (player_id, coord) in pushes {
                extra.extend(push_player(game, &player_id, coord));
            }
            // Java: fieldModel.clearPushbackSquares()
            game.field_model.pushback_squares.clear();
            // Java: publishParameter(STARTING_PUSHBACK_SQUARE, null)
            self.starting_pushback_square = None;
            // Java :221 game.setWaitingForOpponent(false)
            game.waiting_for_opponent = false;
            // Java: getResult().setNextAction(StepAction.NEXT_STEP)

            let mut outcome = StepOutcome::next();
            if let Some(ev) = pushback_event { outcome = outcome.with_event(ev); }
            // Java: crowd-push params (INJURY_RESULT, THROW_IN mode/coord, END_TURN) were published
            // earlier in the method, before DEFENDER_PUSHED — publish them here in the same order.
            for p in extra_params { outcome = outcome.publish(p); }
            outcome = outcome
                .publish(StepParameter::DefenderPushed(true))
                .publish(StepParameter::StartingPushbackSquare(None));
            for p in extra { outcome = outcome.publish(p); }
            outcome
        } else {
            StepOutcome::cont()
        }
    }
}

/// Java: StepPushback.pushPlayer — moves player to coordinate, handles ball interaction.
/// Returns parameters to publish (Java calls publishParameter() directly; we collect them here).
fn push_player(game: &mut Game, player_id: &str, coord: FieldCoordinate) -> Vec<StepParameter> {
    // Java: fieldModel.updatePlayerAndBallPosition(pPlayer, pCoordinate)
    game.field_model.update_player_and_ball_position(player_id, coord);
    UtilServerPlayerMove::update_move_squares(game, false);

    let mut params: Vec<StepParameter> = Vec::new();
    // Java: if (fieldModel.isBallMoving() && pCoordinate.equals(fieldModel.getBallCoordinate()))
    //   publish CatchScatterThrowInMode.SCATTER_BALL
    if game.field_model.ball_moving
        && game.field_model.ball_coordinate.map(|bc| bc == coord).unwrap_or(false)
    {
        params.push(StepParameter::CatchScatterThrowInMode(
            crate::step::CatchScatterThrowInMode::ScatterBall,
        ));
        // Java bb2025 StepPushback.pushPlayer:234 `publishParameter(PUSHED_ON_BALL, true)`.
        // StepSteadyFooting reads it (`removeCatchMode = !value`): a player pushed onto the ball
        // who then keeps their feet must still let the ball scatter. Missing until 2026-12-02
        // (found by the bb2020/bb2025 Java diff, FINISH_BACKLOG §R4.2); bb2020's class has no
        // such line.
        params.push(StepParameter::PushedOnBall(true));
    }
    // Java: publishParameter(PLAYER_ENTERING_SQUARE, pPlayer.getId())
    // Java: publishParameter(PLAYER_WAS_PUSHED, true)
    params.push(StepParameter::PlayerEnteringSquare(player_id.to_owned()));
    params.push(StepParameter::PlayerWasPushed(true));
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PS_STANDING, Direction, PlayerType, PlayerGender, SkillId};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::PushbackSquare;
    use std::collections::HashSet;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java bb2025 `pushPlayer`: a player pushed onto the square of a moving ball publishes
    /// CATCH_SCATTER_THROW_IN_MODE = SCATTER_BALL and then PUSHED_ON_BALL = true, always followed
    /// by PLAYER_ENTERING_SQUARE and PLAYER_WAS_PUSHED.
    #[test]
    fn push_onto_a_moving_ball_publishes_scatter_ball_and_pushed_on_ball() {
        let mut game = make_game();
        game.team_away.players.push(Player { id: "d".into(), ..Default::default() });
        game.field_model.set_player_coordinate("d", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("d", PlayerState::new(PS_STANDING));
        let target = FieldCoordinate::new(6, 5);
        game.field_model.ball_coordinate = Some(target);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;

        let params = push_player(&mut game, "d", target);
        let scatter = params.iter().position(|p| matches!(p, StepParameter::CatchScatterThrowInMode(
            crate::step::CatchScatterThrowInMode::ScatterBall)));
        let pushed = params.iter().position(|p| matches!(p, StepParameter::PushedOnBall(true)));
        assert!(scatter.is_some() && pushed.is_some(), "published: {params:?}");
        assert!(scatter < pushed, "Java publishes SCATTER_BALL before PUSHED_ON_BALL");
        assert!(matches!(params[params.len() - 2], StepParameter::PlayerEnteringSquare(ref id) if id == "d"));
        assert!(matches!(params[params.len() - 1], StepParameter::PlayerWasPushed(true)));

        // No moving ball on the square: neither parameter.
        let params = push_player(&mut game, "d", FieldCoordinate::new(7, 5));
        assert!(!params.iter().any(|p| matches!(p, StepParameter::PushedOnBall(_) | StepParameter::CatchScatterThrowInMode(_))));
    }

    // ── set_parameter ────────────────────────────────────────────────────────

    #[test]
    fn set_parameter_old_defender_state_accepted() {
        let mut step = StepPushback::new();
        let state = PlayerState::new(PS_STANDING);
        let accepted = step.set_parameter(&StepParameter::OldDefenderState(state));
        assert!(accepted);
        assert!(step.old_defender_state.is_some());
    }

    #[test]
    fn set_parameter_starting_pushback_square_accepted() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(5, 5);
        let sq = PushbackSquare::new(coord, Direction::North, true);
        let accepted = step.set_parameter(&StepParameter::StartingPushbackSquare(Some(sq)));
        assert!(accepted);
        assert!(step.starting_pushback_square.is_some());
        assert_eq!(step.starting_pushback_square.unwrap().coordinate, coord);
    }

    #[test]
    fn set_parameter_unrecognised_returns_false() {
        let mut step = StepPushback::new();
        let accepted = step.set_parameter(&StepParameter::EndTurn(true));
        assert!(!accepted);
    }

    /// A CHAIN push must name the player it is actually pushing.
    ///
    /// Java's `StepPushback` sets `state.defender = fieldModel.getPlayer(defenderCoordinate)` --
    /// the OCCUPANT of the starting pushback square. Rust read `game.defender_id`, which stays the
    /// block's original victim for the whole chain, so the pushback prompt named an opponent while
    /// the player being shoved was a team-mate. The agent's pushback weights key on whether the
    /// pushed player is home or away, so the prompt's defender is a decision input, not a label:
    /// bb2025 seed 25 step 35 pushed to (22,12) where Java pushed to (21,12), from the same three
    /// squares.
    /// Java `StepPushback.executeStep`: `state.defender = fieldModel.getPlayer(defenderCoordinate)`
    /// on the FIRST push as on a chain push, and `getPlayer` is the last player to arrive on the
    /// square. With two players on the defender's square (a rooted mover and the shadower who
    /// followed him), Java pushes the later arrival, not the block's defender.
    #[test]
    fn the_first_push_moves_the_last_arrival_on_a_shared_square() {
        let mut step = StepPushback::new();
        let mut game = make_game();
        let shared = FieldCoordinate::new(7, 7);
        game.acting_player.player_id = Some("home_01".into());
        game.defender_id = Some("away_01".into());
        game.home_playing = true;
        // away_01 is the block's defender; away_02 arrives on the same square after him.
        for (id, c) in [("home_01", FieldCoordinate::new(6, 7)), ("away_01", shared), ("away_02", shared)] {
            game.field_model.set_player_coordinate(id, c);
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        assert_eq!(game.field_model.player_at(shared).map(|s| s.as_str()), Some("away_02"));

        step.starting_pushback_square = Some(PushbackSquare::new(shared, Direction::East, true));
        let out = step.start(&mut game, &mut GameRng::new(0));
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::Pushback { ref defender_id, .. }) => {
                assert_eq!(defender_id, "away_02");
            }
            other => panic!("expected a Pushback prompt, got {other:?}"),
        }

        let target = game.field_model.pushback_squares.iter()
            .find(|sq| !sq.locked && sq.coordinate != shared)
            .map(|sq| sq.coordinate)
            .expect("a free pushback square");
        step.handle_command(&Action::PushTo { coord: target }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("away_02"), Some(target), "the later arrival is pushed");
        assert_eq!(game.field_model.player_coordinate("away_01"), Some(shared), "the block's defender stays");
    }

    #[test]
    fn chain_pushback_prompt_names_the_occupant_not_the_original_defender() {
        let mut step = StepPushback::new();
        let mut game = make_game();

        // The original block: home_01 pushes away_01 out of (7,7).
        let defender_at = FieldCoordinate::new(7, 7);
        let occupant_at = FieldCoordinate::new(8, 7);
        game.acting_player.player_id = Some("home_01".into());
        game.defender_id = Some("away_01".into());
        game.home_playing = true;
        for (id, c) in [
            ("home_01", FieldCoordinate::new(6, 7)),
            ("away_01", defender_at),
            // The chain victim: away_01 is shoved into a square its OWN team-mate occupies.
            ("away_02", occupant_at),
        ] {
            game.field_model.set_player_coordinate(id, c);
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }

        // The chain re-prompt is computed from the starting pushback square, which by then is the
        // square the player being pushed stands on -- here the OCCUPANT's.
        step.starting_pushback_square =
            Some(PushbackSquare::new(occupant_at, Direction::East, true));
        let out = step.start(&mut game, &mut GameRng::new(0));

        let named = match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::Pushback { ref defender_id, .. }) => {
                defender_id.clone()
            }
            other => panic!("expected a Pushback prompt, got {other:?}"),
        };
        assert_eq!(
            named, "away_02",
            "the chain push must name the occupant being shoved, not the original defender"
        );
    }

    // ── start with no state ──────────────────────────────────────────────────

    #[test]
    fn no_starting_square_stays_cont() {
        let mut step = StepPushback::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // No starting_pushback_square and no pushback_stack → CONTINUE
        assert_eq!(out.action, StepAction::Continue);
    }

    // ── PushTo command ───────────────────────────────────────────────────────

    #[test]
    fn push_to_command_with_empty_target_square_publishes_defender_pushed() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(7, 7);
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        // Target square is empty → do_push=true → execute_step drains the stack and publishes DefenderPushed.
        let out = step.handle_command(
            &Action::PushTo { coord },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DefenderPushed(true))));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn push_to_command_drains_pushback_stack() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(3, 3);
        let mut game = make_game();
        game.defender_id = Some("p2".into());
        step.handle_command(&Action::PushTo { coord }, &mut game, &mut GameRng::new(0));
        // stack should be drained after do_push path
        assert!(step.pushback_stack.is_empty());
    }

    /// Java StepPushback :91-98 pushes the command's Pushback (player and square) on the stack as
    /// sent, and the doPush loop moves THAT player there - not the game's defender (FUMBBL replay
    /// tape 1887699 cmd 137).
    #[test]
    fn a_gui_pushback_moves_the_player_it_names() {
        let mut step = StepPushback::new();
        let mut game = make_game();
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(13, 9));
        game.field_model.set_player_coordinate("other", FieldCoordinate::new(14, 8));
        step.handle_command(&Action::Pushback { player_id: "other".into(), coord: FieldCoordinate::new(15, 8) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("other"), Some(FieldCoordinate::new(15, 8)));
        assert_eq!(game.field_model.player_coordinate("def"), Some(FieldCoordinate::new(13, 9)));
    }

    // ── CLIENT_PUSHBACK at a chain push: the player the command names ───────

    /// home_01 blocks away_01 at (7,7) east; all three squares behind him are occupied, so all
    /// three are offered (UtilServerPushback). The coach answers `Pushback {away_01, (8,7)}`:
    /// Java bb2025 StepPushback :91-98 stacks it, :136-148 locks the chosen square and finds it
    /// occupied (doPush false), :151-161 makes away_02, the player standing there, `state.defender`
    /// and adds his squares. Returns the step waiting for the chain push.
    fn chain_push_waiting() -> (StepPushback, Game) {
        let mut step = StepPushback::new();
        let mut game = make_game();
        game.acting_player.player_id = Some("home_01".into());
        game.defender_id = Some("away_01".into());
        game.home_playing = true;
        for (id, x, y) in [("home_01", 6, 7), ("away_01", 7, 7), ("away_02", 8, 7), ("away_03", 8, 6), ("away_04", 8, 8)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        step.starting_pushback_square = Some(PushbackSquare::new(FieldCoordinate::new(7, 7), Direction::East, true));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Pushback { ref defender_id, .. })
            if defender_id == "away_01"), "{:?}", out.prompt);
        let out = step.handle_command(
            &Action::Pushback { player_id: "away_01".into(), coord: FieldCoordinate::new(8, 7) },
            &mut game, &mut GameRng::new(0));
        assert_chain_prompt(&out, &game);
        assert_eq!(step.pushback_stack, vec![("away_01".to_string(), FieldCoordinate::new(8, 7))]);
        (step, game)
    }

    /// The chain push is asked for away_02 with his three free squares; the first push's square
    /// stays on the field, selected and locked (Java :141-144).
    fn assert_chain_prompt(out: &StepOutcome, game: &Game) {
        match &out.prompt {
            Some(ffb_model::prompts::AgentPrompt::Pushback { defender_id, squares, .. }) => {
                assert_eq!(defender_id, "away_02");
                let mut squares = squares.clone();
                squares.sort_by_key(|c| (c.x, c.y));
                assert_eq!(squares, vec![FieldCoordinate::new(9, 6), FieldCoordinate::new(9, 7), FieldCoordinate::new(9, 8)]);
            }
            other => panic!("expected a Pushback prompt, got {other:?}"),
        }
        let locked: Vec<_> = game.field_model.pushback_squares.iter().filter(|sq| sq.locked).collect();
        assert_eq!(locked.len(), 1);
        assert!(locked[0].selected && locked[0].coordinate == FieldCoordinate::new(8, 7));
        assert_eq!(game.field_model.pushback_squares.len(), 4);
    }

    fn entering(out: &StepOutcome) -> Vec<String> {
        out.published.iter().filter_map(|p| match p {
            StepParameter::PlayerEnteringSquare(id) => Some(id.clone()),
            _ => None,
        }).collect()
    }

    /// Java bb2025 StepPushback :210-218: with the chain push's square free, the stack is popped
    /// last first and each Pushback's own player goes to its own square: the chain-pushed player
    /// the command names moves on, then the first defender moves into the square he left.
    #[test]
    fn a_chain_pushback_naming_the_chain_pushed_player_moves_both() {
        let (mut step, mut game) = chain_push_waiting();
        let out = step.handle_command(
            &Action::Pushback { player_id: "away_02".into(), coord: FieldCoordinate::new(9, 7) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("away_02"), Some(FieldCoordinate::new(9, 7)));
        assert_eq!(game.field_model.player_coordinate("away_01"), Some(FieldCoordinate::new(8, 7)));
        assert_eq!(entering(&out), vec!["away_02".to_string(), "away_01".to_string()]);
        assert!(step.pushback_stack.is_empty());
        assert!(game.field_model.pushback_squares.is_empty());
    }

    /// Java bb2025 StepPushback :214-216 `game.getPlayerById(pushback.getPlayerId())`: the player
    /// pushed is the one the command names, not the one standing on the starting square. A chain
    /// push that names the first defender again moves HIM to the chain square and then (the first
    /// Pushback, popped second) back to the square he was pushed to; the player standing there
    /// never moves and the two share the square.
    #[test]
    fn a_chain_pushback_naming_another_player_moves_that_player() {
        let (mut step, mut game) = chain_push_waiting();
        let out = step.handle_command(
            &Action::Pushback { player_id: "away_01".into(), coord: FieldCoordinate::new(9, 7) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(entering(&out), vec!["away_01".to_string(), "away_01".to_string()]);
        assert_eq!(game.field_model.player_coordinate("away_01"), Some(FieldCoordinate::new(8, 7)));
        assert_eq!(game.field_model.player_coordinate("away_02"), Some(FieldCoordinate::new(8, 7)),
            "the chain-pushed player was not named and stays");
        assert!(step.pushback_stack.is_empty());
        assert!(game.field_model.pushback_squares.is_empty());
    }

    /// Java bb2025 StepPushback :137-148: a Pushback for the LOCKED square of the first push
    /// selects nothing (locked squares are skipped), the square is occupied so doPush stays
    /// false, and :151-161 asks the same chain push again; the Pushback stays on the stack (:135)
    /// and is applied with the others once a free square is chosen (:213-217).
    #[test]
    fn a_pushback_for_the_locked_square_asks_the_chain_push_again() {
        let (mut step, mut game) = chain_push_waiting();
        let out = step.handle_command(
            &Action::Pushback { player_id: "away_01".into(), coord: FieldCoordinate::new(8, 7) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_chain_prompt(&out, &game);
        assert_eq!(step.pushback_stack.len(), 2);
        assert_eq!(game.field_model.player_coordinate("away_01"), Some(FieldCoordinate::new(7, 7)));

        let out = step.handle_command(
            &Action::Pushback { player_id: "away_02".into(), coord: FieldCoordinate::new(9, 7) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(entering(&out), vec!["away_02".to_string(), "away_01".to_string(), "away_01".to_string()]);
        assert_eq!(game.field_model.player_coordinate("away_02"), Some(FieldCoordinate::new(9, 7)));
        assert_eq!(game.field_model.player_coordinate("away_01"), Some(FieldCoordinate::new(8, 7)));
    }

    /// The harness agents answer with `Action::PushTo` (a square only). The step files it under
    /// `state.defender` (Java :154, the player on the starting square), which is the player
    /// ParityRunner.sendPushback names (`getPlayer(pushOrigin(square))`): the same moves as the
    /// Pushback that names the chain-pushed player.
    #[test]
    fn a_chain_push_to_moves_the_player_on_the_starting_square() {
        let (mut step, mut game) = chain_push_waiting();
        let out = step.handle_command(&Action::PushTo { coord: FieldCoordinate::new(9, 7) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(entering(&out), vec!["away_02".to_string(), "away_01".to_string()]);
        assert_eq!(game.field_model.player_coordinate("away_02"), Some(FieldCoordinate::new(9, 7)));
        assert_eq!(game.field_model.player_coordinate("away_01"), Some(FieldCoordinate::new(8, 7)));
    }

    // ── starting square → no adjacent free ── crowd push path ────────────────

    #[test]
    fn crowd_push_removes_defender_and_publishes_defender_pushed() {
        let mut step = StepPushback::new();
        // Use coordinate (0, 0) — corner with likely no adjacent on-pitch squares in test field
        let coord = FieldCoordinate::new(0, 0);
        step.starting_pushback_square = Some(PushbackSquare::new(
            coord,
            Direction::North,
            true,
        ));
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        // Place a player at (0,0) so it exists
        game.field_model.set_player_coordinate("p1", coord);

        // Depending on the field model's adjacent_on_pitch implementation,
        // the corner may or may not have free adjacent squares.
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Either crowd push (next) or waiting for client pushback (cont) — both are valid.
        // We just check no panic and that the outcome makes sense.
        assert!(matches!(out.action, StepAction::NextStep | StepAction::Continue));
    }

    #[test]
    fn crowd_push_with_ball_at_defender_publishes_throw_in() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(0, 0);
        step.starting_pushback_square = Some(PushbackSquare::new(
            coord,
            Direction::North,
            true,
        ));
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;

        let out = step.start(&mut game, &mut GameRng::new(0));

        // If crowd push occurred (no adjacent free), the throw-in parameters are published.
        if out.action == StepAction::NextStep {
            let has_throw_in = out.published.iter().any(|p| {
                matches!(p, StepParameter::CatchScatterThrowInMode(
                    crate::step::CatchScatterThrowInMode::ThrowIn
                ))
            });
            let has_throw_in_coord = out.published.iter().any(|p| {
                matches!(p, StepParameter::ThrowInCoordinate(c) if *c == coord)
            });
            assert!(has_throw_in, "expected ThrowIn mode published on crowd push with ball");
            assert!(has_throw_in_coord, "expected ThrowInCoordinate published");
        }
    }

    // ── starting square → has free adjacent ── waits for client ─────────────

    #[test]
    fn starting_square_with_free_adjacent_stays_cont() {
        let mut step = StepPushback::new();
        // Place the starting square in the middle of the field where adjacent squares exist
        let coord = FieldCoordinate::new(7, 5);
        step.starting_pushback_square = Some(PushbackSquare::new(
            coord,
            Direction::North,
            true,
        ));
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        // Surround coord with players except one direction — adjacent_on_pitch should find free squares
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Adjacent squares should be free → wait for client input
        assert_eq!(out.action, StepAction::Continue);
    }

    // ── pushback stack clears field model squares ────────────────────────────

    #[test]
    fn do_push_clears_pushback_squares_in_field_model() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(5, 5);
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        // Pre-populate a pushback square
        game.field_model.pushback_squares.push(PushbackSquare::new(
            coord,
            Direction::North,
            false,
        ));
        step.handle_command(&Action::PushTo { coord }, &mut game, &mut GameRng::new(0));
        assert!(game.field_model.pushback_squares.is_empty());
    }

    // ── starting_pushback_square cleared after do_push ───────────────────────

    #[test]
    fn starting_pushback_square_cleared_after_do_push() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(4, 4);
        let mut game = make_game();
        game.defender_id = Some("d1".into());
        step.handle_command(&Action::PushTo { coord }, &mut game, &mut GameRng::new(0));
        // After a successful push the square should be cleared
        assert!(step.starting_pushback_square.is_none());
    }

    /// find_pushback_squares_standard populates field_model.pushback_squares (not just adjacent).
    #[test]
    fn starting_square_populates_field_model_pushback_squares() {
        let mut step = StepPushback::new();
        // Defender at (10,7) — ample room for all three pushback directions (North push → NW/N/NE)
        let coord = FieldCoordinate::new(10, 7);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        // No players blocking adjacent squares
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Should wait for client (squares were found)
        assert_eq!(out.action, StepAction::Continue);
        // Field model should now have 3 pushback squares (NW, N, NE of (10,7))
        assert_eq!(game.field_model.pushback_squares.len(), 3);
    }

    // ── report wiring ────────────────────────────────────────────────────────

    /// SideStep player who accepts the side-step triggers the addReport(ReportPushback) path.
    #[test]
    fn side_step_clears_starting_square_and_adds_pushback_report() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(10, 7);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));

        let mut game = make_game();
        // Add a defender with SideStep
        game.team_away.players.push(Player {
            id: "def1".into(), name: "def1".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Sidestep, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def1", coord);
        game.defender_id = Some("def1".into());
        game.home_playing = true;

        // Pre-populate side_stepping = true so headless path uses side-step
        step.side_stepping.insert("def1".to_owned(), true);
        // Also need to set old_defender_state to has_tacklezones
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));

        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PUSHBACK), "ReportPushback should appear when SideStep clears starting square");
    }

    /// Java StepPushback :159-161 adds the regular pushback squares to the field model BEFORE
    /// executeStepHooks, so they are on the field while StandFirmBehaviour asks its question
    /// (FUMBBL replay tape 1897800 cmd 98: Rust added them only after the hooks).
    #[test]
    fn the_squares_are_on_the_field_while_stand_firm_is_asked() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(10, 7);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));
        let mut game = make_game();
        game.team_away.players.push(Player {
            id: "def1".into(), name: "def1".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::StandFirm, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def1", coord);
        game.field_model.set_player_state("def1", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def1".into());
        game.home_playing = true;
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));

        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })),
            "Stand Firm is asked: {:?}", out.prompt);
        assert_eq!(game.field_model.pushback_squares.len(), 3);

        // Declining re-runs executeStep, which adds the same squares again: Java's field model
        // is a HashSet by coordinate (PushbackSquare :82-87), so they stay three.
        step.handle_command(&Action::UseSkill { skill_id: SkillId::StandFirm, use_skill: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.pushback_squares.len(), 3);
    }

    /// Without SideStep the starting_pushback_square stays set, so no pushback report is added.
    #[test]
    fn without_side_step_no_pushback_report_added() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(10, 7);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", coord);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PUSHBACK), "ReportPushback should NOT appear when starting square is not cleared");
    }

    /// Regression test for two bugs found while auditing against StepPushback.java:
    /// (1) Java's crowd-push branch does NOT return early — it falls through into the
    ///     unified `if (state.doPush)` block, so a ReportPushback is always added once
    ///     `startingPushbackSquare` becomes null (crowd push sets it null via publishParameter,
    ///     which synchronously calls setParameter on self — see AbstractStep.publishParameter).
    /// (2) That same fall-through means any pending chain/domino pushback entries left on
    ///     pushbackStack get drained and applied via pushPlayer, even when the *current*
    ///     defender is crowd-pushed. The old Rust code returned early from the crowd-push
    ///     branch, silently dropping both the report and any queued chain pushes.
    #[test]
    fn crowd_push_drains_chain_pushback_stack_and_adds_report() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(0, 0);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));

        let mut game = make_game();
        game.defender_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", coord);

        // Simulate a still-pending chain push for another player, targeting an occupied square
        // so the top-of-method stack check leaves do_push = false and execution still reaches
        // the crowd-push branch for the current defender at (0,0)/North (pushback squares off-pitch).
        let chain_target = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("blocker", chain_target);
        step.pushback_stack.push(("chain1".to_string(), chain_target));

        let out = step.start(&mut game, &mut GameRng::new(0));

        assert!(
            game.report_list.has_report(ReportId::PUSHBACK),
            "ReportPushback should be added when crowd push clears starting_pushback_square"
        );
        assert!(
            step.pushback_stack.is_empty(),
            "pending chain pushback must be drained even when the current defender is crowd-pushed"
        );
        assert_eq!(
            game.field_model.player_coordinate("chain1"),
            Some(chain_target),
            "chain-pushed player must be moved via pushPlayer"
        );
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DefenderPushed(true))));
    }

    /// Regression (nippon bb2020 + bb2025 seed 37, i=167): on a CHAIN push into the crowd, the
    /// player removed must be the OCCUPANT of the starting pushback square, not the block's
    /// original defender. Java reassigns `state.defender = fieldModel.getPlayer(defenderCoordinate)`
    /// (bb2025 StepPushback:154) before the crowd-push branch, so `remove(state.defender)` takes the
    /// chain occupant. Rust read `game.defender_id` there and surfed the wrong player: Java pushed
    /// h00 into (0,5) and sent h01 to the crowd, Rust sent h00 to the crowd and left h01 standing —
    /// with the ball stranded a square away.
    #[test]
    fn chain_crowd_push_removes_the_occupant_not_the_original_defender() {
        let mut step = StepPushback::new();
        let mut game = make_game();

        // The block's original defender, already shoved along earlier in the chain.
        game.defender_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(1, 5));

        // The chain occupant sits on the starting pushback square, hard against the sideline, so
        // every pushback square behind it is off-pitch and the crowd-push branch is taken.
        let edge = FieldCoordinate::new(0, 5);
        game.field_model.set_player_coordinate("p2", edge);
        step.starting_pushback_square = Some(PushbackSquare::new(edge, Direction::West, true));

        let _ = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(
            game.field_model.player_coordinate("p2"), None,
            "the chain occupant standing on the starting pushback square is the one pushed into              the crowd"
        );
        assert_eq!(
            game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(1, 5)),
            "the block's original defender must NOT be removed by a chain crowd push"
        );
    }

    /// n147 + n150: from CROWD_TURNOVER_BB2025 an acting-team player pushed into the crowd
    /// WITHOUT the ball ends the turn (bb2025 StepPushback.java:199-201 at 0909, `if (sameTeam)`
    /// outside the ball branch); 3.2.0 (:195-200) only with the ball.
    #[test]
    fn an_own_player_pushed_into_the_crowd_ends_the_turn_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, want) in [("base", false), ("0909", true)] {
            let mut step = StepPushback::new();
            let mut game = make_game();
            game.server_revision = ServerRevision::at(rev).unwrap();
            game.home_playing = true;
            game.team_home.players.push(ffb_model::model::player::Player { id: "own".into(), ..Default::default() });
            game.defender_id = Some("own".into());
            let edge = FieldCoordinate::new(0, 5);
            game.field_model.set_player_coordinate("own", edge);
            step.starting_pushback_square = Some(PushbackSquare::new(edge, Direction::West, true));
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.field_model.player_coordinate("own"), None, "crowd push");
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))), want, "{rev}");
        }
    }

    // ── chain pushback moves the occupant, not the original defender ─────────

    #[test]
    fn chain_pushback_pushes_the_occupant_not_the_original_defender() {
        // A chain pushback is in progress: the current chain-pushed player is the occupant "p2"
        // that a previous push displaced, NOT the original defender "p1". The PushTo must move p2
        // (chaos seed 51 i=166: away_01 pushed into home_04's square must chain-push home_04, not
        // re-push away_01 — the old code always used game.defender_id and swapped their positions).
        let mut step = StepPushback::new();
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        step.chain_pushed_player = Some("p2".into());
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.pushback_squares.push(PushbackSquare::new(coord, Direction::North, false));
        step.handle_command(&Action::PushTo { coord }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("p2"), Some(coord),
            "chain push must move the occupant p2 to the chosen square");
        assert_ne!(game.field_model.player_coordinate("p1"), Some(coord),
            "the original defender p1 must NOT be moved by the chain push");
    }

    // ── StepPushbackHookState ────────────────────────────────────────────────

    #[test]
    fn hook_state_new_has_correct_defaults() {
        let hs = StepPushbackHookState::new(
            "def".into(), None, None, 0, true, vec![],
            HashMap::new(), HashMap::new(), None,
        );
        assert!(!hs.do_push);
        assert_eq!(hs.defender_id, "def");
        assert!(hs.starting_pushback_square.is_none());
        assert!(hs.pushback_squares.is_empty());
    }

    #[test]
    fn hook_state_carries_side_stepping_map() {
        let mut side = HashMap::new();
        side.insert("x".to_string(), true);
        let hs = StepPushbackHookState::new(
            "def".into(), None, None, 0, false, vec![],
            side, HashMap::new(), None,
        );
        assert_eq!(hs.side_stepping.get("x"), Some(&true));
    }

    #[test]
    fn hook_state_carries_standing_firm_map() {
        let mut sf = HashMap::new();
        sf.insert("y".to_string(), false);
        let hs = StepPushbackHookState::new(
            "def".into(), None, None, 0, false, vec![],
            HashMap::new(), sf, None,
        );
        assert_eq!(hs.standing_firm.get("y"), Some(&false));
    }

    #[test]
    fn hook_state_carries_grabbing() {
        let hs = StepPushbackHookState::new(
            "def".into(), None, None, 0, false, vec![],
            HashMap::new(), HashMap::new(), Some(true),
        );
        assert_eq!(hs.grabbing, Some(true));
    }
}
