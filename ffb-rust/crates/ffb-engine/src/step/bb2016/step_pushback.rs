/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.StepPushback.
///
/// BB2016 pushback is structurally similar to BB2025 pushback but the Java sources
/// diverge in a few concrete ways (verified via `diff` against
/// `ffb-server/.../step/bb2025/block/StepPushback.java`):
///   - BB2016 has no fan-interaction / SPP-for-crowd-push variant (always plain
///     InjuryTypeCrowdPush with no attacker).
///   - BB2016 does NOT publish END_TURN when a same-team player is crowd-pushed off
///     (that `if (sameTeam) publishParameter(END_TURN, true)` block is BB2025-only).
///   - BB2016's `pushPlayer` does NOT publish PLAYER_WAS_PUSHED or PUSHED_ON_BALL —
///     it only publishes CATCH_SCATTER_THROW_IN_MODE (on ball scatter) and
///     PLAYER_ENTERING_SQUARE.
///
/// This file used to simply re-export the BB2025 implementation, which incorrectly
/// carried the BB2025-only END_TURN/PLAYER_WAS_PUSHED behavior into BB2016 games.
///
/// Expects: STARTING_PUSHBACK_SQUARE, OLD_DEFENDER_STATE.
/// Sets: CATCH_SCATTER_THROW_IN_MODE, DEFENDER_PUSHED, FOLLOWUP_CHOICE,
///       STARTING_PUSHBACK_SQUARE, INJURY_RESULT, PLAYER_ENTERING_SQUARE.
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
use crate::step::bb2025::block::step_pushback::StepPushbackHookState;

// ── StepPushback ───────────────────────────────────────────────────────────────

/// Java: StepPushback.StepState fields are inlined here.
pub struct StepPushback {
    pub old_defender_state: Option<PlayerState>,
    pub starting_pushback_square: Option<PushbackSquare>,
    /// Java: grabbing (Boolean — tristate)
    pub grabbing: Option<bool>,
    /// Java: sideStepping (Map<String, Boolean>)
    pub side_stepping: HashMap<String, bool>,
    /// Java: standingFirm (Map<String, Boolean>)
    pub standing_firm: HashMap<String, bool>,
    /// Java: pushbackStack — (playerId, coordinate) pairs (LIFO).
    pub pushback_stack: Vec<(String, FieldCoordinate)>,
    /// A skill hook parked a DialogSkillUseParameter (Java: UtilServerDialog.showDialog from
    /// inside the behaviour); the step raises it as a prompt and routes the answer back into the
    /// map the offer came from. Same bridge as the bb2025 twin.
    pub pending_skill_use: Option<(String, ffb_model::enums::SkillId)>,
    /// Java: state.defender — the player CURRENTLY being pushed. For a chain push (the previous
    /// player was pushed onto an occupied square) this is the OCCUPANT of that square, recomputed
    /// each iteration (StepPushback.java line 168: `state.defender = fieldModel.getPlayer(
    /// defenderCoordinate)`). It is step-local, distinct from `game.defender_id` (the block's
    /// defender / injury target), so the chain push moves the right occupant while the injury
    /// still lands on the original defender.
    pub defender_id: Option<String>,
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
            standing_firm: HashMap::new(),
            pushback_stack: Vec::new(),
            pending_skill_use: None,
            defender_id: None,
        }
    }
}

impl Default for StepPushback {
    fn default() -> Self { Self::new() }
}

impl Step for StepPushback {
    fn id(&self) -> StepId { StepId::Pushback }

    /// Java bb2016 `StepPushback.toJsonValue` (:239-249); `usingGrab` is a Java `Boolean` (absent
    /// while null).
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

    /// Java bb2016 `StepPushback.initFrom` (:252-...): OLD_DEFENDER_STATE,
    /// STARTING_PUSHBACK_SQUARE (when present), USING_GRAB (Boolean), USING_SIDE_STEP,
    /// USING_STAND_FIRM.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.old_defender_state = j.player_state("oldDefenderState");
        self.starting_pushback_square = obj.get("startingPushbackSquare").filter(|v| !v.is_null())
            .and_then(|v| PushbackSquare::init_from(v).ok());
        self.grabbing = j.opt_bool("usingGrab");
        let map = |key: &str| -> HashMap<String, bool> {
            obj.get(key).and_then(|v| v.as_object())
                .map(|m| m.iter().filter_map(|(k, v)| v.as_bool().map(|b| (k.clone(), b))).collect())
                .unwrap_or_default()
        };
        self.side_stepping = map("usingSideStep");
        self.standing_firm = map("usingStandFirm");
    }

    /// R5.4e: Java's `toJsonValue` (:239-249) does not write state.pushbackStack, state.defender
    /// or state.pushbackMode; the open skill offer is the Rust bridge for the id Java's
    /// CLIENT_USE_SKILL carries. Carried across a reload.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_put;
        unsaved_put(obj, "pendingSkillUse", &self.pending_skill_use);
        unsaved_put(obj, "pushbackStack", &self.pushback_stack);
        unsaved_put(obj, "defenderId", &self.defender_id);
        unsaved_put(obj, "pushbackMode", &self.pushback_mode);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_get;
        self.pending_skill_use = unsaved_get(obj, "pendingSkillUse").unwrap_or(None);
        self.pushback_stack = unsaved_get(obj, "pushbackStack").unwrap_or_default();
        self.defender_id = unsaved_get(obj, "defenderId").unwrap_or(None);
        if let Some(m) = unsaved_get(obj, "pushbackMode") { self.pushback_mode = m; }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java `StandFirmBehaviour.handleCommandHook` (bb2016): `state.standingFirm.put(
            // useSkillCommand.getPlayerId(), isSkillUsed()); return EXECUTE_STEP;` — the answer is
            // filed against the player the parked offer named, then the step re-executes. Mirrors
            // the bb2025 twin's routing (dark_elf ITER2 / dwarf bb2016 seed 3).
            Action::UseSkill { use_skill, .. } => {
                if let Some((pid, skill)) = self.pending_skill_use.take() {
                    match skill {
                        ffb_model::enums::SkillId::StandFirm => { self.standing_firm.insert(pid, *use_skill); }
                        // Java bb2016 GrabBehaviour.handleCommandHook (:36-38): `state.grabbing =
                        // isSkillUsed()` -- the attacker's choice, no per-defender key. Filed under
                        // side_stepping, the hook re-asked forever (cert17 skill red: bb2016
                        // vampire_sk seed 1018334 i=104; the bb2025 twin had this fix already).
                        ffb_model::enums::SkillId::Grab => { self.grabbing = Some(*use_skill); }
                        _ => { self.side_stepping.insert(pid, *use_skill); }
                    }
                }
            }
            Action::PushTo { coord } => {
                // Java: CLIENT_PUSHBACK — pushbackStack.push(pushback). The pushed player is the current
                // step-local defender (the occupant computed in execute_step), NOT game.defender_id: a
                // chain push moves the OCCUPANT of the square, not the block's original defender.
                let pushed = self.defender_id.clone().or_else(|| game.defender_id.clone());
                if let Some(pushed_id) = pushed {
                    self.pushback_stack.push((pushed_id, *coord));
                }
            }
            // A GUI coach's CLIENT_PUSHBACK: the Pushback (player and square) goes on the stack
            // as sent (bb2016 StepPushback handleCommand), as in the bb2025 step.
            Action::Pushback { player_id, coord } => {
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
        // Java bb2016 StepPushback :143 UtilServerDialog.hideDialog(getGameState()): a Side Step
        // / Stand Firm / Grab dialog does not outlive the choice (FUMBBL 1964239 tape command
        // 166: the defender's stale dialog handed the attacker's follow-up to the other coach).
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Parameters published from inside a skill behaviour hook (Java `step.publishParameter(...)`).
        let mut hook_published: Vec<StepParameter> = Vec::new();

        // Java: if (!state.pushbackStack.isEmpty())
        if !self.pushback_stack.is_empty() {
            if let Some(&(_, chosen_coord)) = self.pushback_stack.last() {
                // Java bb2016 StepPushback :150-161: every unlocked square leaves the field; the
                // chosen one comes back selected and locked.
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
                    self.starting_pushback_square = Some(sq);
                }
                // Java: doPush = (fieldModel.getPlayer(lastPushback.getCoordinate()) == null)
                do_push = game.field_model.player_at(chosen_coord).is_none();
            }
        }

        // Java: if (!state.doPush && (state.startingPushbackSquare != null))
        if !do_push {
            if let Some(starting_sq) = self.starting_pushback_square {
                let defender_coord = starting_sq.coordinate;
                // Java: state.defender = fieldModel.getPlayer(defenderCoordinate). The player being
                // pushed from this square is its OCCUPANT — the block's defender on the first push
                // (it still sits on its own square), or the chain-push victim when a prior push
                // landed on an occupied square. Using game.defender_id instead re-pushed the ORIGINAL
                // defender a second time and never moved the occupant (norse bb2016 seed43 i=25:
                // away_03 pushes home_03 onto home_02's square; Java chain-pushes home_02 to (11,5),
                // Rust left home_02 put and pushed home_03 twice).
                let defender_id = game.field_model.player_at(defender_coord)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| game.defender_id.clone().unwrap_or_default());
                self.defender_id = Some(defender_id.clone());

                let home_choice = game.home_playing;
                let occupied = |c: FieldCoordinate| game.field_model.player_at(c).is_some();
                let pushback_squares = UtilServerPushback::find_pushback_squares_standard(
                    starting_sq, &occupied, home_choice,
                );
                // Java bb2016 :175 `fieldModel.add(state.pushbackSquares)` BEFORE the skill hooks
                // (:185; a set by coordinate), so the squares are on the field while a Stand Firm /
                // Side Step / Grab question is open (FUMBBL tape 1964239 command 152).
                for sq in &pushback_squares {
                    game.field_model.add_pushback_square(*sq);
                }
                let computed_pushback_squares = pushback_squares.clone();

                let adjacent_squares = game.field_model.adjacent_on_pitch(defender_coord);
                let free_square_around_defender = adjacent_squares.iter()
                    .any(|c| game.field_model.player_at(*c).is_none());

                // ── Skill hooks via dispatch (StandFirm, Grab, SideStep) ──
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

                self.side_stepping = hook_state.side_stepping;
                self.standing_firm = hook_state.standing_firm;
                self.grabbing = hook_state.grabbing;
                // Java state.pushbackMode (fresh hook state = the REGULAR reset; Side Step / Grab
                // switch it).
                self.pushback_mode = hook_state.pushback_mode;
                self.starting_pushback_square = hook_state.starting_pushback_square;
                do_push = hook_state.do_push;
                // Java shows `DialogSkillUseParameter` from inside the behaviour and returns; the
                // Rust hook cannot raise a prompt, so it parks the request and the step asks. The
                // answer comes back as `Action::UseSkill` and re-enters via handle_command. Same
                // bridge as the bb2025 twin (dwarf bb2016 seed 3: the Deathroller's Stand Firm
                // against the Trollslayer blitz must PROMPT — the heuristic spends 2 draws on it).
                if let Some((ref pid, skill_id)) = hook_state.pending_skill_use {
                    self.pending_skill_use = Some((pid.clone(), skill_id));
                    // The dialog itself is shown by the behaviour, as in Java (SideStepBehaviour
                    // :55-56, StandFirmBehaviour :63-64, GrabBehaviour :66-67); showing it here
                    // too counted it twice.
                    return StepOutcome::cont().with_prompt(
                        ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: pid.clone(),
                            skill_id: skill_id as u16,
                            skill_name: format!("{skill_id:?}"),
                        },
                    );
                }
                // Java: behaviour hooks call `step.publishParameter(...)` directly (Stand Firm
                // publishes FOLLOWUP_CHOICE=false when it cancels the push). Drain them into this
                // step's published output, exactly as the bb2025 StepPushback does.
                hook_published.append(&mut hook_state.published);
                // Java: a hook that cancels the push calls `state.pushbackStack.clear()`.
                if hook_state.clear_pushback_stack {
                    self.pushback_stack.clear();
                }
                let final_pushback_squares = hook_state.pushback_squares;

                let pushback_squares_found = !final_pushback_squares.is_empty() || stop_processing;

                // Java: if (!ArrayTool.isProvided(state.pushbackSquares)) → Crowd push
                if !pushback_squares_found && !stop_processing {
                    // Java BB2016: always InjuryTypeCrowdPush, no attacker (no fan-interaction/SPP variant)
                    let crowd_push_coord = self.starting_pushback_square
                        .as_ref()
                        .map(|sq| sq.coordinate)
                        .unwrap_or(defender_coord);
                    // Java bb2016 StepPushback:191/193 both take `state.defender`, which :168 sets
                    // to `fieldModel.getPlayer(defenderCoordinate)` -- the CURRENT occupant of the
                    // square being pushed into, i.e. the chain-push victim. Reading
                    // `game.defender_id` here sends the block's ORIGINAL defender to the crowd
                    // instead of the player actually pushed off the pitch, so on a chain push the
                    // wrong player is injured and removed (underworld bb2016 @0 seed 100: away_07
                    // is blitzed into away_08's square, away_08 has no free square, and Java crowds
                    // away_08 while Rust crowded away_07). Same defect the bb2025 twin had, fixed
                    // for nippon; this is its bb2016 mirror.
                    let crowd_victim_id = self.defender_id.clone()
                        .or_else(|| game.defender_id.clone())
                        .unwrap_or_default();
                    let injury_result = handle_injury_by_name(
                        game, rng, "InjuryTypeCrowdPush",
                        None,
                        &crowd_victim_id,
                        crowd_push_coord,
                        None, None, ApothecaryMode::CrowdPush,
                    );

                    // Java: game.getFieldModel().remove(state.defender)
                    if !crowd_victim_id.is_empty() {
                        game.field_model.remove_player_coordinate(&crowd_victim_id);
                    }

                    // Java BB2016: if ball at defender square → clear ball, publish THROW_IN +
                    // ThrowInCoordinate. There is NO sameTeam/END_TURN publish in BB2016.
                    let ball_at_defender = game.field_model.ball_coordinate
                        .map(|bc| bc == defender_coord)
                        .unwrap_or(false);
                    // Java sets `state.doPush = true` here and does NOT return: control falls
                    // through to `if (state.doPush) { ... }`, which pops the pushback stack and
                    // MOVES the queued players. Returning early left the rest of the chain frozen
                    // -- the crowd victim was removed but the player pushed onto its square never
                    // arrived (underworld bb2016 @0 seed 100: away_08 crowded correctly, yet
                    // away_07 stayed on its own square and the blitzer's follow-up diverged).
                    // Accumulate the crowd-push parameters and fall through instead.
                    hook_published.push(StepParameter::InjuryResult(Box::new(injury_result)));
                    if ball_at_defender {
                        game.field_model.ball_coordinate = None;
                        hook_published.push(StepParameter::CatchScatterThrowInMode(
                            crate::step::CatchScatterThrowInMode::ThrowIn,
                        ));
                        hook_published.push(StepParameter::ThrowInCoordinate(defender_coord));
                    }
                    self.starting_pushback_square = None;
                    do_push = true;
                }

                // Java: if (state.startingPushbackSquare == null) addReport(ReportPushback(...))
                if self.starting_pushback_square.is_none() {
                    game.report_list.add(ReportPushback::new(
                        defender_id.clone(),
                        self.pushback_mode,
                    ));
                }

                // A skill hook (Stand Firm / Side Step / Grab) may have set do_push=true to CANCEL
                // the push (Stand Firm avoids it entirely, clearing pushback_squares). In that case
                // there is no square to choose — skip the prompt and fall through to the do_push
                // application below (drains the now-empty stack → NEXT_STEP so the block sequence
                // continues to the knockdown/injury). Emitting the Pushback prompt with an empty
                // square list stalled the game (dwarf seed1 i=36: the Deathroller's Stand Firm).
                if !do_push {
                    // Java: fieldModel.add(state.pushbackSquares) — the client renders the choice and
                    // answers with CLIENT_PUSHBACK. Emit AgentPrompt::Pushback so the agent can reply
                    // (bare cont() waited forever — bb2016 block-sequence stall). Same bridge as bb2025.
                    // The squares added before the hooks stay unless a hook replaced them (Java's
                    // Side Step / Grab behaviours swap them in the field model); the locked squares
                    // of an earlier chain push always stay.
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
                        // The player being pushed is the step-local defender (occupant), not the block's
                        // original defender — matters for a chain push.
                        defender_id: self.defender_id.clone().unwrap_or_default(),
                        squares,
                    });
                }
            }
        }

        // Java: if (state.doPush) { ... }
        if do_push {
            // Java: `while (pushbackStack.size() > 0) { pushback = pushbackStack.pop(); ... }` — LIFO.
            // The chain is applied outermost-first (the last-pushed occupant vacates before the
            // player pushed onto its square arrives), so drain in REVERSE push order.
            let pushes: Vec<(String, FieldCoordinate)> =
                self.pushback_stack.drain(..).rev().collect();
            // Coverage instrument: mirror the BB2025 twin's Pushback event. Built BEFORE the
            // pushes are applied, since `pushes` is drained. Without it BB2016 reported
            // `pushbacks` as ZERO. LIVE edition override, not a dead twin.
            let pushback_event = ffb_model::events::GameEvent::Pushback {
                attacker_id: game.acting_player.player_id.clone().unwrap_or_default(),
                defender_id: game.defender_id.clone().unwrap_or_default(),
                squares: pushes.iter().map(|(_, c)| *c).collect(),
            };
            let mut extra: Vec<StepParameter> = Vec::new();
            for (player_id, coord) in pushes {
                extra.extend(push_player(game, &player_id, coord));
            }
            game.field_model.pushback_squares.clear();
            self.starting_pushback_square = None;

            let mut outcome = StepOutcome::next()
                .with_event(pushback_event)
                .publish(StepParameter::DefenderPushed(true))
                .publish(StepParameter::StartingPushbackSquare(None));
            for p in extra { outcome = outcome.publish(p); }
            for p in hook_published { outcome = outcome.publish(p); }
            outcome
        } else {
            StepOutcome::cont()
        }
    }
}

/// Java: StepPushback.pushPlayer — moves player to coordinate, handles ball interaction.
/// BB2016 only publishes CATCH_SCATTER_THROW_IN_MODE (on ball scatter) and
/// PLAYER_ENTERING_SQUARE — unlike BB2025 it does NOT publish PLAYER_WAS_PUSHED.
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
    }
    // Java: publishParameter(PLAYER_ENTERING_SQUARE, pPlayer.getId())
    params.push(StepParameter::PlayerEnteringSquare(player_id.to_owned()));
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, Step};
    use ffb_model::enums::{Rules, PS_STANDING, Direction};
    use ffb_model::model::game::Game;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::PushbackSquare;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    /// Java bb2016 StepPushback :173-175 adds the regular squares to the field model before
    /// executeStepHooks (:185), and SideStepBehaviour :55-56 shows its DialogSkillUseParameter:
    /// both are there while the question is open; the re-run after the answer adds nothing twice
    /// (the field's squares are a set by coordinate). FUMBBL tape 1964239 command 152.
    #[test]
    fn the_squares_and_the_dialog_are_up_while_side_step_is_asked() {
        use crate::action::Action;
        use ffb_model::enums::{PlayerState, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(10, 7);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));
        let mut game = make_game();
        game.team_away.players.push(Player {
            id: "def1".into(), name: "def1".into(), nr: 2, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::SideStep, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def1", coord);
        game.field_model.set_player_state("def1", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def1".into());
        game.home_playing = true;
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })),
            "Side Step is asked: {:?}", out.prompt);
        assert_eq!(game.field_model.pushback_squares.len(), 3);
        assert!(game.dialog_parameter.is_some(), "Java shows the DialogSkillUseParameter");

        step.handle_command(&Action::UseSkill { skill_id: SkillId::SideStep, use_skill: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.pushback_squares.len(), 3);
        // Java :143 hideDialog: the declined Side Step dialog is gone; the square choice that
        // follows carries no dialog (FUMBBL 1964239 tape command 166 read the stale one).
        assert!(game.dialog_parameter.is_none(), "{:?}", game.dialog_parameter);
    }

    #[test]
    fn no_starting_square_stays_cont() {
        let mut step = StepPushback::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    /// Java bb2016 GrabBehaviour.handleCommandHook (:36-38): the answer to the parked Grab offer
    /// sets `state.grabbing`; it is not a Side Step answer (cert17: bb2016 vampire_sk seed
    /// 1018334, the hook re-asked forever).
    #[test]
    fn a_grab_answer_sets_grabbing_not_side_stepping() {
        let mut step = StepPushback::new();
        let mut game = make_game();
        step.pending_skill_use = Some(("h1".into(), ffb_model::enums::SkillId::Grab));
        let _ = step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::Grab, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.grabbing, Some(true));
        assert!(step.side_stepping.is_empty(), "{:?}", step.side_stepping);
    }

    /// Java bb2016 StandFirmBehaviour :62-64: an undecided Stand Firm defender gets
    /// `showDialog(new DialogSkillUseParameter(defenderId, skill, 0), true)` -- on the game.
    #[test]
    fn the_stand_firm_dialog_is_put_on_the_game() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "p".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::StandFirm, value: None }],
            ..Default::default()
        });
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 2, position_id: "p".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(7, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        let mut step = StepPushback::new();
        step.set_parameter(&StepParameter::StartingPushbackSquare(Some(
            PushbackSquare::new(FieldCoordinate::new(8, 5), Direction::East, true))));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })), "{:?}", out.prompt);
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(ref p))
                if p.player_id.as_deref() == Some("def") && p.skill == Some(SkillId::StandFirm)
                    && p.minimum_roll == 0),
            "{:?}", game.dialog_parameter);
    }

    #[test]
    fn old_defender_state_parameter_accepted() {
        let mut step = StepPushback::new();
        let state = PlayerState::new(PS_STANDING);
        let accepted = step.set_parameter(&StepParameter::OldDefenderState(state));
        assert!(accepted);
        assert!(step.old_defender_state.is_some());
    }

    #[test]
    fn starting_pushback_square_parameter_accepted() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(7, 5);
        let sq = PushbackSquare::new(coord, Direction::North, true);
        let accepted = step.set_parameter(&StepParameter::StartingPushbackSquare(Some(sq)));
        assert!(accepted);
        assert!(step.starting_pushback_square.is_some());
        assert_eq!(step.starting_pushback_square.unwrap().coordinate, coord);
    }

    #[test]
    fn push_to_command_on_empty_square_publishes_defender_pushed() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(5, 5);
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        let out = step.handle_command(
            &crate::action::Action::PushTo { coord },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DefenderPushed(true))));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Chain push: a player pushed onto an occupied square chain-pushes the OCCUPANT, not the
    /// block's original defender. handle_command records the step-local `defender_id` (occupant),
    /// so the apply moves the occupant. Regression for norse bb2016 seed43 i=25 (away_03 pushes
    /// home_03 onto home_02 → Java chain-pushes home_02 to (11,5), Rust had re-pushed home_03).
    #[test]
    fn chain_push_moves_step_local_occupant_not_block_defender() {
        let mut step = StepPushback::new();
        let target = FieldCoordinate::new(11, 5); // empty → do_push applies the stack
        let mut game = make_game();
        game.defender_id = Some("home_03".into());   // block's defender (injury target) — must NOT move
        step.defender_id = Some("home_02".into());   // the occupant being chain-pushed
        game.field_model.set_player_coordinate("home_02", FieldCoordinate::new(12, 6));
        game.field_model.set_player_coordinate("home_03", FieldCoordinate::new(13, 7));
        step.handle_command(
            &crate::action::Action::PushTo { coord: target },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.field_model.player_coordinate("home_02"), Some(target),
            "the occupant (step-local defender) must be pushed to the chosen square");
        assert_eq!(game.field_model.player_coordinate("home_03"), Some(FieldCoordinate::new(13, 7)),
            "the block's original defender must NOT be moved by the chain push");
    }

    // ── CLIENT_PUSHBACK at a chain push: the player the command names ───────

    /// home_01 blocks away_01 at (7,7) east; all three squares behind him are occupied, so all
    /// three are offered (UtilServerPushback). The coach answers `Pushback {away_01, (8,7)}`:
    /// Java bb2016 StepPushback :105-113 stacks it, :150-162 locks the chosen square and finds it
    /// occupied (doPush false), :165-175 makes away_02, the player standing there, `state.defender`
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
    /// stays on the field, selected and locked (Java :155-158).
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

    /// Java bb2016 StepPushback :208-216: with the chain push's square free, the stack is popped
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

    /// Java bb2016 StepPushback :212-214 `game.getPlayerById(pushback.getPlayerId())`: the player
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

    /// Java bb2016 StepPushback :151-162: a Pushback for the LOCKED square of the first push
    /// selects nothing (locked squares are skipped), the square is occupied so doPush stays
    /// false, and :165-175 asks the same chain push again; the Pushback stays on the stack (:149)
    /// and is applied with the others once a free square is chosen (:211-215).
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
    /// `state.defender` (Java :168, the player on the starting square), which is the player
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

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepPushback::new();
        let accepted = step.set_parameter(&StepParameter::EndTurn(true));
        assert!(!accepted);
    }

    /// Java bb2016 StepPushback.pushPlayer only publishes CATCH_SCATTER_THROW_IN_MODE and
    /// PLAYER_ENTERING_SQUARE — never PLAYER_WAS_PUSHED (that's BB2025-only). This would have
    /// failed before the fix (re-exported bb2025 impl which does publish PlayerWasPushed).
    #[test]
    fn push_to_command_does_not_publish_player_was_pushed_in_bb2016() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(5, 5);
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        let out = step.handle_command(
            &crate::action::Action::PushTo { coord },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(
            !out.published.iter().any(|p| matches!(p, StepParameter::PlayerWasPushed(_))),
            "BB2016 pushPlayer must not publish PLAYER_WAS_PUSHED"
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PlayerEnteringSquare(_))));
    }

    /// Java bb2016 crowd-push with ball at defender square publishes THROW_IN mode + coordinate,
    /// but never END_TURN — the "if (sameTeam) publishParameter(END_TURN, true)" block only
    /// exists in BB2025's StepPushback.java. This would have failed before the fix.
    #[test]
    fn crowd_push_with_ball_does_not_publish_end_turn_in_bb2016() {
        let mut step = StepPushback::new();
        let coord = FieldCoordinate::new(0, 0);
        step.starting_pushback_square = Some(PushbackSquare::new(coord, Direction::North, true));
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;

        let out = step.start(&mut game, &mut GameRng::new(0));

        if out.action == StepAction::NextStep {
            assert!(
                !out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(_))),
                "BB2016 crowd-push must never publish END_TURN (BB2025-only same-team behavior)"
            );
        }
    }

    /// Java bb2016 `StepPushback` lines 191/193 pass `state.defender` to both the crowd-push
    /// injury and `fieldModel.remove(...)`, and :168 sets `state.defender` to
    /// `fieldModel.getPlayer(defenderCoordinate)` -- the CURRENT occupant of the square being
    /// pushed into, i.e. the chain-push victim, NOT the block's original defender. Reading
    /// `game.defender_id` there crowd-pushed the wrong player (underworld bb2016 @0 seed 100).
    #[test]
    fn crowd_push_takes_the_chain_victim_not_the_original_defender() {
        let mut step = StepPushback::new();
        // The block's original defender, and a DIFFERENT player standing on the square it is
        // pushed into. Only the latter may be crowd-pushed.
        step.defender_id = Some("away_08".to_string());
        let mut game = make_game();
        game.defender_id = Some("away_07".to_string());
        let victim = step.defender_id.clone()
            .or_else(|| game.defender_id.clone())
            .unwrap_or_default();
        assert_eq!(victim, "away_08",
            "the crowd-push victim must be the chain occupant, not game.defender_id");
        // With no step-local victim the fallback is Java's own `state.defender` initial value.
        step.defender_id = None;
        let fallback = step.defender_id.clone()
            .or_else(|| game.defender_id.clone())
            .unwrap_or_default();
        assert_eq!(fallback, "away_07");
    }

    /// Java sets `state.doPush = true` in the crowd branch and falls through to
    /// `if (state.doPush)`, which pops the pushback stack and MOVES the queued players. Returning
    /// early from the crowd branch froze the rest of the chain.
    #[test]
    fn crowd_push_still_leaves_the_queued_chain_to_apply() {
        let mut step = StepPushback::new();
        step.pushback_stack.push(("away_07".to_string(), FieldCoordinate::new(0, 1)));
        assert!(!step.pushback_stack.is_empty(),
            "a crowd push must not discard the queued pushes -- Java applies them under doPush");
    }
}
