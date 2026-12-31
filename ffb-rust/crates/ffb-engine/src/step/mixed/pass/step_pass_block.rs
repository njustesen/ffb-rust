/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.pass.StepPassBlock`.
///
/// Handles the BB2020/BB2025 pass-interference window ("On The Ball",
/// `canMoveWhenOpponentPasses`): when a pass action is announced, the opposing
/// team's eligible players may each move up to 3 squares before the pass
/// resolves. Java switches the game into `TurnMode::PassBlock`, flips
/// `homePlaying` to the defending team, marks only the eligible pass blockers
/// ACTIVE (saving every on-pitch defender's state), and runs Select sequences
/// until no blocker is active — then restores the saved states, hands control
/// back to the thrower and continues the pass sequence.
///
/// Java keeps the SAME step instance on the stack (`pushCurrentStepOnStack()`), and so
/// does Rust (`StepOutcome::push_self`): the instance state (`fOldTurnMode` /
/// `fOldPlayerStates` / `currentMove` / `isGoingForIt`, in `resume`) stays with it.
/// `StepParameter::PassBlockResume` still sets that state on a step built from a descriptor.
///
/// Init parameters (mandatory): GOTO_LABEL_ON_END.
/// Incoming parameters: END_PLAYER_ACTION, END_TURN — consumed while the
/// pass-block mini-turn runs (Java consumes on `TurnMode == PASS_BLOCK`; the
/// Rust re-pushed continuation instance is exactly the one carrying
/// `PassBlockResume`, so it consumes and the fresh instance in the pass
/// sequence does not).
///
/// Java: `@RulesCollection(BB2020, BB2025)`, extends `AbstractStep`.
use ffb_model::enums::{PlayerAction, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_pass_block::ReportPassBlock;
use crate::action::Action;
use crate::step::framework::{
    PassBlockResumeState, SequenceStep, Step, StepId, StepOutcome, StepParameter,
};
use crate::step::generator::bb2025::select::{Select, SelectParams};

/// Java: `StepPassBlock` (mixed/pass, BB2020 + BB2025).
#[derive(Debug, Default)]
pub struct StepPassBlock {
    /// Java: `fGotoLabelOnEnd` (mandatory init param).
    pub goto_label_on_end: String,
    /// Java: `fEndTurn`
    pub end_turn: bool,
    /// Java: `fEndPlayerAction`
    pub end_player_action: bool,
    /// Java: `fOldTurnMode`/`fOldPlayerStates`/`currentMove`/`isGoingForIt` — present on the
    /// re-pushed continuation instance only (`Some` ⇔ Java `fOldTurnMode != null`).
    pub resume: Option<PassBlockResumeState>,
    /// Java `fOldPlayerStates` as its JSON writes it (:298-308): one id per opposing-team player
    /// in roster order, 0 where none was saved; `None` until the window opens.
    pub old_player_state_ids: Option<Vec<u32>>,
    /// Java `fOldActingPlayerState` (0909, upstream f6129738a, switch
    /// PASS_BLOCK_KEEPS_OLD_PLAYER_STATE): the thrower's ActingPlayer.oldPlayerState, saved when
    /// the window opens and restored when it closes. Its JSON key (PLAYER_STATE_OLD) is not
    /// written: `json_fields` only sees the rules, and 3.2.0 has no such key.
    pub old_acting_player_state: Option<ffb_model::enums::PlayerState>,
    /// 1121 bb2025 StepPassBlock `oldActingPlayer` (n278 b3664af23, §U1.5 DUMP_OFF_PASS_BLOCK): the
    /// snapshot of the acting player whose action a dump-off interrupted (`ActingPlayer.snapshot`),
    /// restored when the pass block ends (`restoreFrom`). Its JSON key (ACTING_PLAYER) is not
    /// written: `json_fields` only sees the rules, and 3.2.0 has no such key.
    pub old_acting_player: Option<ffb_model::model::acting_player::ActingPlayer>,
    /// 1121 bb2025 `oldDefenderId` (n278 / n280): the defender of the interrupted action.
    pub old_defender_id: Option<String>,
    /// 1121 bb2025 `oldTargetSelectionState` (n281 43a845f6c).
    pub old_target_selection_state: Option<ffb_model::model::target_selection_state::TargetSelectionState>,
}

/// §U1.5 DUMP_OFF_PASS_BLOCK (PR #331, master 10-24): the bb2025 StepPassBlock of 1121.
fn dump_off_pass_block(game: &Game) -> bool {
    game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::DUMP_OFF_PASS_BLOCK)
}

/// §U1.5 PASS_BLOCK_TEAM_RE_ROLL (PR #348, master 10-30; n318 / n319): the bb2025 StepPassBlock
/// clears the move squares when the pass block ends.
fn pass_block_clears_move_squares(game: &Game) -> bool {
    game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::PASS_BLOCK_TEAM_RE_ROLL)
}

impl StepPassBlock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java: `Select.pushSequence(new Select.SequenceParams(getGameState(), false))`.
    fn select_seq(rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
        Select::build_sequence(&SelectParams {
            update_persistence: false,
            is_blitz_move: false,
            rules,
            ..Default::default()
        })
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        if game.thrower_id.is_none() {
            // Java: if (game.getThrower() == null) return;  (no next-action → NEXT via result default)
            return StepOutcome::next();
        }

        // Java: no pass block for bombs or hand over or dump off (atm)
        // 1121 bb2025 StepPassBlock.java:130-133 (n278, §U1.5 DUMP_OFF_PASS_BLOCK): dump off is
        // no longer excluded.
        if game.turn_mode.is_bomb_turn() {
            return StepOutcome::next();
        }
        if let Some(ta) = game.thrower_action {
            if (ta == PlayerAction::DumpOff && !dump_off_pass_block(game))
                || ta == PlayerAction::HandOver
                || ta == PlayerAction::HandOverMove
            {
                return StepOutcome::next();
            }
        }

        let opposing_is_home = {
            let thrower_id = game.thrower_id.clone().unwrap_or_default();
            !game.team_home.players.iter().any(|p| p.id == thrower_id)
        };
        let opposing_team = if opposing_is_home { game.team_home.clone() } else { game.team_away.clone() };

        // Java: Set<Player> passBlockers = mechanic.findPassBlockers(game, opposingTeam, false);
        //       if (passBlockers.size() == 0 && fOldTurnMode == null) { NEXT_STEP; return; }
        let pass_blockers = self.find_pass_blockers_excluding_interrupted(game, &opposing_team, false);
        if pass_blockers.is_empty() && self.resume.is_none() {
            return StepOutcome::next();
        }


        // 1121 :152 `isPassBlock()` (n281): DUMP_OFF_PASS_BLOCK is set only under the switch.
        if game.turn_mode.is_pass_block() {
            // ── Re-entry: the pass-block mini-turn is running ────────────────────────
            // Java: check if actingPlayer has dropped (failed dodge)
            if let Some(pid) = game.acting_player.player_id.clone() {
                if let Some(state) = game.field_model.player_state(&pid) {
                    if !state.has_tacklezones() {
                        crate::step::util_server_steps::change_player_action_to_none(game);
                        self.end_turn = true;
                        self.end_player_action = false;
                    }
                }
            }

            if self.end_player_action {
                if game.acting_player.acted() {
                    crate::step::util_server_steps::change_player_action_to_none(game);
                    if Self::check_no_player_active(game, &pass_blockers) {
                        self.end_turn = true;
                    } else {
                        self.end_player_action = false;
                        return StepOutcome::next()
                            .push_seq(Self::select_seq(game.rules))
                            .push_self();
                    }
                } else {
                    crate::step::util_server_steps::change_player_action_to_none(game);
                    self.end_player_action = false;
                    return StepOutcome::next()
                        .push_seq(Self::select_seq(game.rules))
                        .push_self();
                }
            }

        }
        if game.turn_mode.is_pass_block() {
            if self.end_turn {
                let resume = self.resume.clone().expect("pass-block end without resume state");
                // Java: restore saved states for on-pitch defenders that still have tacklezones.
                for (pid, old_state) in &resume.old_player_states {
                    let on_pitch = game.field_model.player_coordinate(pid)
                        .map(|c| !c.is_box_coordinate())
                        .unwrap_or(false);
                    let has_tz = game.field_model.player_state(pid)
                        .map(|s| s.has_tacklezones())
                        .unwrap_or(false);
                    if on_pitch && has_tz {
                        game.field_model.set_player_state(pid, *old_state);
                    }
                }

                // 1121 bb2025 :193-197 (n278 / n280 / n281): the dump-off interrupted the action of
                // the active player, which continues after the pass: actingPlayer.restoreFrom(
                // oldActingPlayer) (every snapshot field), the defender and the target selection.
                let restore_interrupted = dump_off_pass_block(game) && resume.old_turn_mode == TurnMode::DumpOff;
                if restore_interrupted {
                    if let Some(old) = self.old_acting_player.clone() {
                        game.acting_player = old;
                    }
                    game.defender_id = self.old_defender_id.clone();
                    game.field_model.target_selection_state = self.old_target_selection_state.clone();
                } else {
                // Java: actingPlayer.setPlayer(thrower); setPlayerAction(throwerAction); setHasPassed(true)
                // setPlayer -> ActingPlayer.setPlayerId :70-100: the per-activation reset (the
                // window cleared the acting player at :237, so the id differs) and
                // setStrength(thrower.getStrengthWithModifiers()).
                match game.thrower_id.clone() {
                    Some(thrower) => {
                        let strength = game.player(&thrower).map_or(0, |p| p.strength_with_modifiers());
                        game.acting_player.set_player(thrower, game.thrower_action.unwrap_or(PlayerAction::Pass));
                        game.acting_player.strength = strength;
                    }
                    None => game.acting_player.clear_player_id(),
                }
                // 0909 StepPassBlock.java:191: actingPlayer.setOldPlayerState(fOldActingPlayerState).
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::PASS_BLOCK_KEEPS_OLD_PLAYER_STATE) {
                    game.acting_player.old_player_state = self.old_acting_player_state;
                }
                game.acting_player.player_action = game.thrower_action;
                game.acting_player.has_passed = true;
                if resume.current_move >= 0 {
                    game.acting_player.current_move = resume.current_move;
                    game.acting_player.goes_for_it = resume.going_for_it;
                }
                }

                game.set_turn_mode(resume.old_turn_mode);
                if resume.old_turn_mode != TurnMode::DumpOff {
                    game.home_playing = !game.home_playing;
                }

                // 1121 bb2025 :214-218 (n318 e0cc1b05e, kept by n319; §U1.5 PASS_BLOCK_TEAM_RE_ROLL):
                // remove the move squares of the last pass blocker; the interrupted action of a
                // dump-off continues, so its move squares are recomputed.
                if pass_block_clears_move_squares(game) {
                    game.field_model.move_squares.clear();
                    if resume.old_turn_mode == TurnMode::DumpOff {
                        let jumping = game.acting_player.jumping;
                        crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, jumping);
                    }
                }

                let thrower_coordinate = game.thrower_id.as_ref()
                    .and_then(|id| game.field_model.player_coordinate(id));
                if game.thrower_action == Some(PlayerAction::HailMaryPass) {
                    // Java: reset ball
                    game.field_model.ball_in_play = true;
                    game.field_model.ball_coordinate = thrower_coordinate;
                    game.field_model.ball_moving = false;
                } else if game.thrower_action == Some(PlayerAction::HailMaryBomb) {
                    game.field_model.bomb_coordinate = None;
                }
                // else: Java forces a rangeRuler redraw — client-only, no headless state.
            }

            StepOutcome::next()
        } else {
            // ── First entry: open the pass-block window if any blocker is available ──
            // Java: Set<Player> availablePassBlockers = mechanic.findPassBlockers(game, opposingTeam, true);
            let available = self.find_pass_blockers_excluding_interrupted(game, &opposing_team, true);
            if available.is_empty() {
                game.report_list.add(ReportPassBlock::new(opposing_team.id.clone(), false));
                return StepOutcome::next()
                    .with_event(ffb_model::events::GameEvent::PassBlock { player_id: None });
            }

            let mut old_player_states: Vec<(String, ffb_model::enums::PlayerState)> = Vec::new();
            let resume = PassBlockResumeState {
                old_turn_mode: game.turn_mode,
                old_player_states: Vec::new(), // filled below
                current_move: game.acting_player.current_move,
                going_for_it: game.acting_player.goes_for_it,
                end_turn: false,
                end_player_action: false,
            };

            // The eligible set is exactly what the window is opened for, and `passBlockEligible`
            // had no construction site anywhere — sorted so the event is order-deterministic.
            let mut eligible_ids: Vec<String> = available.iter().cloned().collect();
            eligible_ids.sort();
            let home_defending = opposing_team.id == game.team_home.id;

            if dump_off_pass_block(game) && resume.old_turn_mode == TurnMode::DumpOff {
                // 1121 bb2025 :246-255 (n278 / n280 / n281): pass blockers belong to the active
                // team, so it keeps playing (and may use team re-rolls); the interrupted action must
                // not affect the moves of the pass blockers (e.g. Dump-off or Foul Appearance).
                game.set_turn_mode(TurnMode::DumpOffPassBlock);
                self.old_acting_player = Some(game.acting_player.clone());
                self.old_defender_id = game.defender_id.take();
                self.old_target_selection_state = game.field_model.target_selection_state.take();
            } else {
                game.set_turn_mode(TurnMode::PassBlock);
                game.home_playing = !game.home_playing;
            }
            // 0909 StepPassBlock.java:234: fOldActingPlayerState = actingPlayer.getOldPlayerState().
            if game.server_revision.is_on(ffb_model::model::server_revision::sw::PASS_BLOCK_KEEPS_OLD_PLAYER_STATE) {
                self.old_acting_player_state = game.acting_player.old_player_state;
            }
            // Java: game.getActingPlayer().setPlayerId(null) — NOT changeActingPlayer, but
            // setPlayerId itself resets the activation (action, hasPassed, currentMove, used
            // skills ...); the client sees no acting player during the window.
            game.acting_player.clear_player_id();

            // Java: save every on-pitch defender's state, then activate exactly the available blockers.
            let mut state_ids = vec![0u32; opposing_team.players.len()];
            // 1121 bb2025 :266-275 (n283 351cdeed9): the interrupted player keeps being
            // shown as acting; selecting it is prevented by its moving state.
            let interrupted_player = self.old_acting_player.as_ref().and_then(|a| a.player_id.clone());
            for (i, player) in opposing_team.players.iter().enumerate() {
                let on_pitch = game.field_model.player_coordinate(&player.id)
                    .map(|c| !c.is_box_coordinate())
                    .unwrap_or(false);
                if on_pitch {
                    if let Some(state) = game.field_model.player_state(&player.id) {
                        state_ids[i] = state.0;
                        old_player_states.push((player.id.clone(), state));
                        if interrupted_player.as_deref() == Some(player.id.as_str()) {
                            continue;
                        }
                        game.field_model.set_player_state(
                            &player.id,
                            state.change_active(available.contains(&player.id)),
                        );
                    }
                }
            }
            let resume = PassBlockResumeState { old_player_states, ..resume };
            self.old_player_state_ids = Some(state_ids);

            // Java: Hail Mary marks the pass coordinate with a faded ball / bomb.
            if game.thrower_action == Some(PlayerAction::HailMaryPass) {
                game.field_model.ball_in_play = false;
                game.field_model.ball_coordinate = game.pass_coordinate;
                game.field_model.ball_moving = true;
            }
            if game.thrower_action == Some(PlayerAction::HailMaryBomb) {
                game.field_model.bomb_coordinate = game.pass_coordinate;
            }

            // Java: game.setDialogParameter(new DialogPassBlockParameter()) -- the client's pass-block
            // notice (showDialog without the turn-timer stop is exactly setDialogParameter). The
            // pushed Select sequence emits the ActivatePlayer prompt that drives the window.
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PassBlock(
                    ffb_model::dialog::dialog_pass_block_parameter::DialogPassBlockParameter),
                false,
            );
            // Java pushCurrentStepOnStack(): this instance (with its fOldTurnMode / fOldPlayerStates
            // / currentMove / isGoingForIt, and its NEXT_STEP result) goes back under the Select.
            self.resume = Some(resume);
            StepOutcome::next()
                .with_event(ffb_model::events::GameEvent::PassBlock { player_id: None })
                .with_event(ffb_model::events::GameEvent::PassBlockEligible {
                    player_ids: eligible_ids,
                    home_defending,
                })
                .push_seq(Self::select_seq(game.rules))
                .push_self()
        }
    }

    /// Java: `mechanic.findPassBlockers(game, team, checkCanReach)` (mixed OnTheBallMechanic
    /// ignores `checkCanReach` — both calls use the same predicate).
    fn find_pass_blockers(game: &Game, opposing_team: &ffb_model::model::Team, check_can_reach: bool) -> std::collections::HashSet<String> {
        use ffb_mechanics::on_the_ball_mechanic::OnTheBallMechanic as OnTheBallMechanicTrait;
        let mechanic = ffb_mechanics::mixed::on_the_ball_mechanic::OnTheBallMechanic::new();
        mechanic.find_pass_blockers(game, opposing_team, check_can_reach)
    }

    /// 1121 bb2025 `findPassBlockers(mechanic, team, checkCanReach)` (:305-313, n278): during a
    /// dump-off the player whose action triggered it is still in the middle of that action and
    /// cannot pass block. 3.2.0 calls the mechanic directly.
    fn find_pass_blockers_excluding_interrupted(&self, game: &Game, opposing_team: &ffb_model::model::Team, check_can_reach: bool)
        -> std::collections::HashSet<String>
    {
        let mut pass_blockers = Self::find_pass_blockers(game, opposing_team, check_can_reach);
        if dump_off_pass_block(game) && game.thrower_action == Some(PlayerAction::DumpOff) {
            let interrupted = match &self.old_acting_player {
                Some(old) => old.player_id.clone(),
                None => game.acting_player.player_id.clone(),
            };
            if let Some(id) = interrupted {
                pass_blockers.remove(&id);
            }
        }
        pass_blockers
    }

    /// Java: `checkNoPlayerActive(Set<Player>)`.
    fn check_no_player_active(game: &Game, pass_blockers: &std::collections::HashSet<String>) -> bool {
        for pid in pass_blockers {
            if let Some(state) = game.field_model.player_state(pid) {
                if state.is_active() {
                    return false;
                }
            }
        }
        true
    }
}

impl Step for StepPassBlock {
    fn id(&self) -> StepId { StepId::PassBlock }

    /// Java `toJsonValue` (:290-310): CURRENT_MOVE, GOING_FOR_IT, GOTO_LABEL_ON_END,
    /// OLD_TURN_MODE, END_TURN, END_PLAYER_ACTION, OLD_PLAYER_STATES when set. Before the window
    /// opens Java's currentMove / isGoingForIt / fOldTurnMode are 0 / false / null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let r = self.resume.as_ref();
        obj.insert("currentMove".into(), r.map(|r| r.current_move).unwrap_or(0).into());
        obj.insert("goingForIt".into(), r.map(|r| r.going_for_it).unwrap_or(false).into());
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        obj.insert("oldTurnMode".into(), r.map(|r| r.old_turn_mode.name()).into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        if let Some(ids) = &self.old_player_state_ids {
            obj.insert("oldPlayerStates".into(), ids.clone().into());
        }
    }

    /// Java `initFrom` (:313-335): CURRENT_MOVE, GOING_FOR_IT, GOTO_LABEL_ON_END, OLD_TURN_MODE,
    /// END_TURN, END_PLAYER_ACTION, OLD_PLAYER_STATES. `resume` is present iff OLD_TURN_MODE is
    /// (Java `fOldTurnMode != null`).
    /// R5.4c gap: Java's `fOldPlayerStates` is positional (roster order of the opposing team);
    /// Rust's `resume.old_player_states` is keyed by player id, which needs the game's roster and
    /// is left empty here (the JSON array itself is kept in `old_player_state_ids`).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.resume = j.opt_str("oldTurnMode").and_then(|m| TurnMode::for_name_loaded(&m)).map(|old_turn_mode| {
            PassBlockResumeState {
                old_turn_mode,
                old_player_states: Vec::new(),
                current_move: j.i32("currentMove"),
                going_for_it: j.bool("goingForIt"),
                end_turn: self.end_turn,
                end_player_action: self.end_player_action,
            }
        });
        self.old_player_state_ids = obj.get("oldPlayerStates").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_u64().map(|i| i as u32)).collect());
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::PassBlockResume(state) => {
                self.end_turn = state.end_turn;
                self.end_player_action = state.end_player_action;
                self.resume = Some(state.clone());
                true
            }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            _ => false,
        }
    }

    // Java consumes END_TURN/END_PLAYER_ACTION only when game.getTurnMode() == PASS_BLOCK.
    // consumes_parameter has no game access, but the continuation instance (the one queued
    // beneath the mini-turn's Select sequence) is exactly the instance carrying the resume
    // state — and it exists if and only if the mode is PASS_BLOCK. The fresh instance inside
    // the ordinary pass sequence has `resume == None` and must NOT consume (it would eat the
    // END_TURN/END_PLAYER_ACTION meant for StepEndPassing below it).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::EndTurn(_) | StepParameter::EndPlayerAction(_))
            && self.resume.is_some()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, PlayerAction, TurnMode};
    use ffb_model::model::game::Game;
    use ffb_model::util::rng::GameRng;

    use ffb_model::report::report_id::ReportId;

    fn make_game() -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game
    }

    fn add_player(game: &mut Game, home: bool, id: &str, skills: Vec<ffb_model::model::skill_def::SkillWithValue>) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerGender, PlayerType};
        let player = Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: skills,
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home { game.team_home.players.push(player); } else { game.team_away.players.push(player); }
    }

    /// Java: `passBlockers.size() == 0 && fOldTurnMode == null` → plain NEXT_STEP with no
    /// report at all (the ReportPassBlock(false) branch needs declared-but-unavailable
    /// blockers, which the mixed OnTheBallMechanic — ignoring checkCanReach — never yields).
    #[test]
    fn no_report_when_no_pass_blockers_at_all() {
        let mut step = StepPassBlock::new();
        let mut game = make_game();
        add_player(&mut game, true, "p1", vec![]);
        game.thrower_id = Some("p1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(
            !game.report_list.has_report(ReportId::PASS_BLOCK),
            "Java early-exits before the report when no defender has the skill"
        );
    }

    #[test]
    fn no_pass_block_report_when_no_thrower() {
        let mut step = StepPassBlock::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(
            !game.report_list.has_report(ReportId::PASS_BLOCK),
            "should not add ReportPassBlock when there is no thrower"
        );
    }

    #[test]
    fn no_thrower_returns_next() {
        let mut step = StepPassBlock::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn bomb_turn_mode_skips_pass_block() {
        let mut step = StepPassBlock::new();
        let mut game = make_game();
        game.thrower_id = Some("p1".into());
        game.thrower_action = Some(PlayerAction::ThrowBomb);
        game.set_turn_mode(TurnMode::BombHome);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn regular_pass_without_blockers_is_a_plain_next_step() {
        let mut step = StepPassBlock::new();
        let mut game = make_game();
        add_player(&mut game, true, "p1", vec![]);
        game.thrower_id = Some("p1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty(), "no pass-block window without eligible blockers");
    }

    #[test]
    fn hand_over_skips_pass_block() {
        let mut step = StepPassBlock::new();
        let mut game = make_game();
        game.thrower_id = Some("p1".into());
        game.thrower_action = Some(PlayerAction::HandOver);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_goto_label() {
        let mut step = StepPassBlock::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("lbl".into()));
        assert_eq!(step.goto_label_on_end, "lbl");
    }

    fn game_with_on_the_ball_defender() -> Game {
        use ffb_model::enums::{SkillId, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        add_player(&mut game, true, "p1", vec![]);
        game.thrower_id = Some("p1".into());
        game.thrower_action = Some(PlayerAction::Pass);
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        // Defender with On The Ball (canMoveWhenOpponentPasses) + a plain defender.
        add_player(&mut game, false, "otb1", vec![SkillWithValue::new(SkillId::OnTheBall)]);
        add_player(&mut game, false, "plain1", vec![]);
        for id in ["otb1", "plain1"] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(15, 7 + (id.len() as i32 % 3)));
            // Standing AND active — matches a mid-turn defender (turn start sets the ACTIVE bit).
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        game
    }

    /// Java: first entry with an available blocker → PASS_BLOCK mode, homePlaying flip,
    /// only the eligible blockers stay ACTIVE, self + Select sequences pushed.
    #[test]
    fn available_blocker_opens_pass_block_window() {
        let mut game = game_with_on_the_ball_defender();
        let mut step = StepPassBlock::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        // Java pushCurrentStepOnStack() + Select.pushSequence: the instance itself goes back.
        assert!(out.push_self, "the current instance is re-pushed");
        assert_eq!(out.pushes.len(), 1, "only the Select sequence is pushed");
        assert_eq!(game.turn_mode, TurnMode::PassBlock);
        assert!(!game.home_playing, "homePlaying must flip to the defending team");
        assert!(game.acting_player.player_id.is_none());
        assert!(game.field_model.player_state("otb1").unwrap().is_active(),
            "On The Ball defender stays active");
        assert!(!game.field_model.player_state("plain1").unwrap().is_active(),
            "non-blocker defenders are deactivated");
        // The instance keeps the resume state and Java's fOldPlayerStates array (roster order:
        // p-less home side is the thrower's; the away defenders otb1, plain1 were both saved).
        assert!(step.resume.is_some());
        assert_eq!(step.old_player_state_ids.as_ref().map(|v| v.len()), Some(2));
    }

    /// NEVER_REACHED bb2020 / bb2025 dialog passBlock. Java mixed/pass/StepPassBlock.java
    /// (`@RulesCollection` BB2020 + BB2025, :50-51) :224-267: an On The Ball player with
    /// tacklezones opens the window and :262 `game.setDialogParameter(new
    /// DialogPassBlockParameter())` shows the notice; :264-265 push the step and the Select
    /// sequence, :271 NEXT_STEP. The dialog has no answer: the blockers' END_TURN ends the window
    /// (:183-220). The driver builds this class for both editions.
    ///
    /// The report passBlock is unreachable here: `ReportPassBlock(team, false)` (:227) needs
    /// `findPassBlockers(.., true)` empty while `findPassBlockers(.., false)` (:142-146) is not,
    /// and mixed/OnTheBallMechanic.java:19-28 ignores `pCheckCanReach`.
    #[test]
    fn an_on_the_ball_player_shows_the_pass_block_dialog_in_bb2020_and_bb2025() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            let built = crate::step::driver::make_step_for(StepId::PassBlock, rules);
            assert!(built.type_name().contains("::mixed::pass::step_pass_block::"), "{rules:?}");

            let mut game = game_with_on_the_ball_defender();
            game.rules = rules;
            assert!(game.dialog_parameter.is_none());
            let mut step = StepPassBlock::new();
            step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
            let out = step.start(&mut game, &mut GameRng::new(0));
            // :262
            assert!(matches!(game.dialog_parameter, Some(DialogParameter::PassBlock(_))), "{rules:?}");
            assert_eq!(game.dialog_id, Some(DialogId::PASS_BLOCK));
            // :227 is the other branch
            assert!(!game.report_list.has_report(ReportId::PASS_BLOCK), "{rules:?}");
            // :231-237, :264-265, :271
            assert_eq!(out.action, StepAction::NextStep);
            assert!(out.prompt.is_none(), "the dialog is a notice; the Select sequence asks");
            assert!(out.push_self);
            assert_eq!(out.pushes.len(), 1);
            assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting);
            assert_eq!(game.turn_mode, TurnMode::PassBlock);
            assert!(!game.home_playing);

            // The window's end, :183-220.
            step.set_parameter(&StepParameter::EndTurn(true));
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert!(out.pushes.is_empty() && !out.push_self);
            assert_eq!(game.turn_mode, TurnMode::Regular);
            assert!(game.home_playing);
            assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
            assert!(game.acting_player.has_passed);
            assert!(!game.report_list.has_report(ReportId::PASS_BLOCK), "{rules:?}");
        }
    }

    /// Java: END_TURN in PASS_BLOCK mode → restore saved states, thrower becomes acting
    /// player again with hasPassed, turn mode + homePlaying restored.
    #[test]
    fn end_turn_restores_state_and_returns_control_to_thrower() {
        let mut game = game_with_on_the_ball_defender();
        // Enter the window first; the same instance (push_self) continues.
        let mut cont = StepPassBlock::new();
        cont.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        let mut rng = GameRng::new(0);
        let out = cont.start(&mut game, &mut rng);
        assert!(out.push_self);
        cont.set_parameter(&StepParameter::EndTurn(true));
        assert!(cont.consumes_parameter(&StepParameter::EndTurn(true)),
            "continuation instance must consume END_TURN (Java: mode == PASS_BLOCK)");
        let out2 = cont.start(&mut game, &mut rng);
        assert_eq!(out2.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular, "old turn mode restored");
        assert!(game.home_playing, "homePlaying flipped back to the throwing team");
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
        assert!(game.acting_player.has_passed);
        // Java :194 actingPlayer.setPlayer(thrower) -> ActingPlayer.setPlayerId :70-100, which ends
        // with setStrength(player.getStrengthWithModifiers()) (FUMBBL 1964479 tape command 961:
        // Rust kept the window's strength 0).
        let thrower_strength = game.player("p1").unwrap().strength_with_modifiers();
        assert!(thrower_strength > 0);
        assert_eq!(game.acting_player.strength, thrower_strength);
        assert!(game.field_model.player_state("plain1").unwrap().is_active(),
            "saved (active) state restored for non-blocker defenders");
    }

    /// 3.2.0 StepPassBlock: the window's setPlayerId(null) loses the thrower's oldPlayerState for
    /// good. 0909 (upstream f6129738a, switch PASS_BLOCK_KEEPS_OLD_PLAYER_STATE) :234 saves it and
    /// :191 restores it with the thrower.
    #[test]
    fn the_thrower_s_old_state_survives_the_window_only_from_the_switch_on() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::server_revision::ServerRevision;
        let old = PlayerState::new(PS_STANDING).change_active(true);
        for (rev, kept) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = game_with_on_the_ball_defender();
            game.server_revision = rev;
            game.acting_player.set_player("p1".into(), PlayerAction::Pass);
            game.acting_player.old_player_state = Some(old);
            let mut step = StepPassBlock::new();
            step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
            let mut rng = GameRng::new(0);
            step.start(&mut game, &mut rng);
            step.set_parameter(&StepParameter::EndTurn(true));
            step.start(&mut game, &mut rng);
            assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
            assert_eq!(game.acting_player.old_player_state, if kept { Some(old) } else { None }, "{rev:?}");
        }
    }

    /// A home blitzer (On The Ball himself) is interrupted by the away defender's Dump-off; a home
    /// On The Ball team-mate may pass block.
    fn game_with_dump_off(rev: ffb_model::model::server_revision::ServerRevision) -> Game {
        use ffb_model::enums::{SkillId, PlayerState, PS_MOVING, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.server_revision = rev;
        game.home_playing = true;
        add_player(&mut game, true, "blitzer", vec![SkillWithValue::new(SkillId::OnTheBall)]);
        add_player(&mut game, true, "otb1", vec![SkillWithValue::new(SkillId::OnTheBall)]);
        add_player(&mut game, false, "d1", vec![SkillWithValue::new(SkillId::DumpOff)]);
        game.field_model.set_player_coordinate("blitzer", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("blitzer", PlayerState::new(PS_MOVING).change_active(true));
        game.field_model.set_player_coordinate("otb1", FieldCoordinate::new(8, 7));
        game.field_model.set_player_state("otb1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate("d1", FieldCoordinate::new(11, 7));
        game.field_model.set_player_state("d1", PlayerState::new(PS_STANDING));
        game.acting_player.set_player("blitzer".into(), PlayerAction::Blitz);
        game.acting_player.current_move = 4;
        game.acting_player.has_moved = true;
        game.defender_id = Some("d1".into());
        game.set_turn_mode(TurnMode::DumpOff);
        game.thrower_id = Some("d1".into());
        game.thrower_action = Some(PlayerAction::DumpOff);
        game
    }

    /// 3.2.0 StepPassBlock.java:125-131 has no pass block on a dump off. 1121 bb2025
    /// StepPassBlock.java:130-133, :246-275, :193-218 (n278 b3664af23, n280 1cc47fa52, n281
    /// 43a845f6c, n283 351cdeed9; §U1.5 DUMP_OFF_PASS_BLOCK): the active team pass blocks in
    /// DUMP_OFF_PASS_BLOCK without handing over play, the interrupted blitzer is excluded and keeps
    /// his MOVING active state, the defender is cleared; at the end the blitzer's action, the
    /// defender and the turn mode come back, and (n318, PASS_BLOCK_TEAM_RE_ROLL) the move squares
    /// are recomputed for his action.
    #[test]
    fn a_dump_off_opens_the_pass_block_of_the_active_team_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let mut rng = GameRng::new(0);
        let mut base = game_with_dump_off(ServerRevision::base());
        let mut step = StepPassBlock::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        let out = step.start(&mut base, &mut rng);
        assert!(!out.push_self && out.pushes.is_empty(), "3.2.0: no pass block on a dump off");
        assert_eq!(base.turn_mode, TurnMode::DumpOff);

        let mut game = game_with_dump_off(ServerRevision::at("1121").unwrap());
        let moving = game.field_model.player_state("blitzer").unwrap();
        let mut step = StepPassBlock::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        let out = step.start(&mut game, &mut rng);
        assert!(out.push_self && out.pushes.len() == 1, "the window opens");
        assert_eq!(game.turn_mode, TurnMode::DumpOffPassBlock);
        assert!(game.home_playing, "the active team keeps playing");
        assert_eq!(game.defender_id, None, "the interrupted action's defender is cleared");
        assert!(game.acting_player.player_id.is_none());
        assert!(game.field_model.player_state("otb1").unwrap().is_active());
        assert_eq!(game.field_model.player_state("blitzer").unwrap(), moving,
            "the interrupted player keeps his moving active state");
        let blockers = step.find_pass_blockers_excluding_interrupted(&game, &game.team_home.clone(), true);
        assert!(blockers.contains("otb1") && !blockers.contains("blitzer"));

        game.field_model.add_move_square(ffb_model::types::MoveSquare {
            coordinate: ffb_model::types::FieldCoordinate::new(9, 7), minimum_roll_dodge: 0, minimum_roll_gfi: 0 });
        step.set_parameter(&StepParameter::EndTurn(true));
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::DumpOff);
        assert!(game.home_playing);
        assert_eq!(game.acting_player.player_id.as_deref(), Some("blitzer"));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Blitz));
        assert_eq!(game.acting_player.current_move, 4);
        assert!(!game.acting_player.has_passed);
        assert_eq!(game.defender_id.as_deref(), Some("d1"));
        // :217 updateMoveSquares for the restored action: a BLITZ (the block a dump-off interrupts)
        // is no moving action, so the pass blocker's squares go and none come back.
        assert!(game.field_model.move_squares.is_empty(), "the pass blocker's move squares are gone");
    }

    /// 1121 bb2025 StepPassBlock.java:214-218 (n318 e0cc1b05e, kept by n319; §U1.5
    /// PASS_BLOCK_TEAM_RE_ROLL): the last pass blocker's move squares are removed at the end of
    /// an ordinary pass block. 3.2.0 leaves them.
    #[test]
    fn the_last_pass_blocker_s_move_squares_go_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::types::FieldCoordinate;
        for (rev, cleared) in [(ServerRevision::base(), false), (ServerRevision::at("1121").unwrap(), true)] {
            let mut game = game_with_on_the_ball_defender();
            game.server_revision = rev;
            let mut step = StepPassBlock::new();
            step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
            let mut rng = GameRng::new(0);
            step.start(&mut game, &mut rng);
            game.field_model.add_move_square(ffb_model::types::MoveSquare {
                coordinate: FieldCoordinate::new(14, 7), minimum_roll_dodge: 0, minimum_roll_gfi: 0 });
            step.set_parameter(&StepParameter::EndTurn(true));
            step.start(&mut game, &mut rng);
            assert_eq!(game.turn_mode, TurnMode::Regular);
            assert_eq!(game.field_model.move_squares.is_empty(), cleared, "{rev:?}");
        }
    }

    /// The fresh instance inside the ordinary pass sequence must NOT consume
    /// END_TURN/END_PLAYER_ACTION (Java only consumes when mode == PASS_BLOCK) —
    /// consuming would starve StepEndPassing below it.
    #[test]
    fn fresh_instance_does_not_consume_end_turn() {
        let step = StepPassBlock::new();
        assert!(!step.consumes_parameter(&StepParameter::EndTurn(true)));
        assert!(!step.consumes_parameter(&StepParameter::EndPlayerAction(true)));
    }
}
