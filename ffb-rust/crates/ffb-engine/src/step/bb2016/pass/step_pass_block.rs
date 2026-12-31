/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.pass.StepPassBlock`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.mixed.pass.StepPassBlock` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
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
/// Java keeps the SAME step instance on the stack (`pushCurrentStepOnStack()`);
/// the Rust stack re-creates steps from `SequenceStep` descriptors, so the
/// instance state (`fOldTurnMode`/`fOldPlayerStates`/`currentMove`/
/// `isGoingForIt`) travels via `StepParameter::PassBlockResume` on the
/// re-pushed descriptor instead.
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
    /// Java `fOldPlayerStates` as its JSON writes it (:304-314): one id per opposing-team player
    /// in roster order, 0 where none was saved; `None` until the window opens (as in the mixed
    /// step). Kept only for the step JSON.
    pub old_player_state_ids: Option<Vec<u32>>,
}

impl StepPassBlock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java `pushCurrentStepOnStack()` equivalent: descriptor re-pushing this step with
    /// its label + resume state, so the continuation instance is reconstructed intact.
    fn self_seq(&self, resume: &PassBlockResumeState) -> Vec<SequenceStep> {
        let mut resume = resume.clone();
        resume.end_turn = self.end_turn;
        resume.end_player_action = self.end_player_action;
        vec![SequenceStep::with_params(StepId::PassBlock, vec![
            StepParameter::GotoLabelOnEnd(self.goto_label_on_end.clone()),
            StepParameter::PassBlockResume(resume),
        ])]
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

    /// Java (bb2016 only): `Move.pushSequence(new Move.SequenceParams(getGameState()))`.
    /// Java: Type.Move in a BB2016 game is `generator.bb2016.Move` (no FOUL_APPEARANCE, no
    /// STEADY_FOOTING, no PLACE_BALL: the bb2025 generator only branches for BB2020).
    fn move_seq(_rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
        crate::step::generator::bb2016::move_::Move::build_sequence(
            &crate::step::generator::bb2016::move_::MoveParams::default())
    }

    /// Java bb2016 `StepPassBlock`'s PASS_BLOCK branch (before the shared end-turn restore). It
    /// differs from the mixed step in three places: a blocker that has ACTED ends the whole
    /// window; a blocker not standing on a valid end square is sent back into a Move sequence;
    /// the "not acted yet" re-select keeps `fEndPlayerAction`. Returns Some(outcome) when it
    /// pushed a continuation.
    fn bb2016_pass_block_turn(&mut self, game: &mut Game,
                              pass_blockers: &std::collections::HashSet<String>) -> Option<StepOutcome> {
        let valid_end = ffb_model::util::passing::find_valid_pass_block_end_coordinates(game);
        let rules = game.rules;
        if let Some(pid) = game.acting_player.player_id.clone() {
            let has_tz = game.field_model.player_state(&pid).map(|s| s.has_tacklezones()).unwrap_or(false);
            if !has_tz || (self.end_player_action && game.acting_player.acted()) {
                crate::step::util_server_steps::change_player_action_to_none(game);
                self.end_turn = true;
                self.end_player_action = false;
            }
        }
        if self.end_player_action {
            if game.acting_player.acted() {
                let coord = game.acting_player.player_id.as_ref()
                    .and_then(|id| game.field_model.player_coordinate(id));
                let resume = self.resume.clone().expect("pass-block re-entry without resume state");
                if coord.map(|c| valid_end.contains(&c)).unwrap_or(false) {
                    crate::step::util_server_steps::change_player_action_to_none(game);
                    if Self::check_no_player_active(game, pass_blockers) {
                        self.end_turn = true;
                    } else {
                        self.end_player_action = false;
                        return Some(StepOutcome::next()
                            .push_seq(self.self_seq(&resume))
                            .push_seq(Self::select_seq(rules)));
                    }
                } else {
                    self.end_player_action = false;
                    return Some(StepOutcome::next()
                        .push_seq(self.self_seq(&resume))
                        .push_seq(Self::move_seq(rules)));
                }
            } else if !self.end_turn {
                crate::step::util_server_steps::change_player_action_to_none(game);
                let resume = self.resume.clone().expect("pass-block re-entry without resume state");
                return Some(StepOutcome::next()
                    .push_seq(self.self_seq(&resume))
                    .push_seq(Self::select_seq(rules)));
            }
        }
        if self.end_turn {
            if let Some(pid) = game.acting_player.player_id.clone() {
                let coord = game.field_model.player_coordinate(&pid);
                if !coord.map(|c| valid_end.contains(&c)).unwrap_or(false) {
                    self.end_turn = false;
                    let resume = self.resume.clone().expect("pass-block re-entry without resume state");
                    return Some(StepOutcome::next()
                        .push_seq(self.self_seq(&resume))
                        .push_seq(Self::move_seq(rules)));
                }
            }
        }
        None
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        if game.thrower_id.is_none() {
            // Java: if (game.getThrower() == null) return;  (no next-action → NEXT via result default)
            return StepOutcome::next();
        }

        // Java: no pass block for bombs or hand over or dump off (atm)
        if game.turn_mode.is_bomb_turn() {
            return StepOutcome::next();
        }
        if let Some(ta) = game.thrower_action {
            if ta == PlayerAction::DumpOff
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

        // Java bb2016: Set<Player> passBlockers = mechanic.findPassBlockers(game, opposingTeam, false);
        //       if (passBlockers.size() == 0) { NEXT_STEP; return; }
        // (the mixed class adds `&& fOldTurnMode == null`)
        let pass_blockers = Self::find_pass_blockers(game, &opposing_team, false);
        if pass_blockers.is_empty() {
            return StepOutcome::next();
        }

        if game.turn_mode == TurnMode::PassBlock {
            if let Some(out) = self.bb2016_pass_block_turn(game, &pass_blockers) {
                return out;
            }
        }

        if game.turn_mode == TurnMode::PassBlock {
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

                // Java: actingPlayer.setPlayer(thrower); setPlayerAction(throwerAction); setHasPassed(true)
                // setPlayer -> ActingPlayer.setPlayerId :70-100: the per-activation reset and
                // setStrength(thrower.getStrengthWithModifiers()).
                match game.thrower_id.clone() {
                    Some(thrower) => {
                        let strength = game.player(&thrower).map_or(0, |p| p.strength_with_modifiers());
                        game.acting_player.set_player(thrower, game.thrower_action.unwrap_or(PlayerAction::Pass));
                        game.acting_player.strength = strength;
                    }
                    None => game.acting_player.clear_player_id(),
                }
                game.acting_player.player_action = game.thrower_action;
                game.acting_player.has_passed = true;

                game.set_turn_mode(resume.old_turn_mode);
                if resume.old_turn_mode != TurnMode::DumpOff {
                    game.home_playing = !game.home_playing;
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
            let available = Self::find_pass_blockers(game, &opposing_team, true);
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

            game.set_turn_mode(TurnMode::PassBlock);
            game.home_playing = !game.home_playing;
            // Java: game.getActingPlayer().setPlayerId(null) — NOT changeActingPlayer, but
            // setPlayerId itself resets the activation (action, hasPassed, currentMove, used
            // skills ...); the client sees no acting player during the window.
            game.acting_player.clear_player_id();

            // Java: save every on-pitch defender's state, then activate exactly the available blockers.
            let mut state_ids = vec![0u32; opposing_team.players.len()];
            for (i, player) in opposing_team.players.iter().enumerate() {
                let on_pitch = game.field_model.player_coordinate(&player.id)
                    .map(|c| !c.is_box_coordinate())
                    .unwrap_or(false);
                if on_pitch {
                    if let Some(state) = game.field_model.player_state(&player.id) {
                        state_ids[i] = state.0;
                        old_player_states.push((player.id.clone(), state));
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
            StepOutcome::next()
                .with_event(ffb_model::events::GameEvent::PassBlock { player_id: None })
                .with_event(ffb_model::events::GameEvent::PassBlockEligible {
                    player_ids: eligible_ids,
                    home_defending,
                })
                .push_seq(self.self_seq(&resume))
                .push_seq(Self::select_seq(game.rules))
        }
    }

    /// Java: `mechanic.findPassBlockers(game, team, checkCanReach)` (mixed OnTheBallMechanic
    /// ignores `checkCanReach` — both calls use the same predicate).
    fn find_pass_blockers(game: &Game, opposing_team: &ffb_model::model::Team, check_can_reach: bool) -> std::collections::HashSet<String> {
        use ffb_mechanics::on_the_ball_mechanic::OnTheBallMechanic as OnTheBallMechanicTrait;
        // Java bb2016 OnTheBallMechanic: the reach check (pathfinder, 3 squares) is real.
        ffb_mechanics::bb2016::on_the_ball_mechanic::OnTheBallMechanic::new()
            .find_pass_blockers(game, opposing_team, check_can_reach)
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

    /// Java `bb2016.pass.StepPassBlock.toJsonValue` (:298-316): GOTO_LABEL_ON_END,
    /// OLD_TURN_MODE (null before the window opens), END_TURN, END_PLAYER_ACTION, and
    /// OLD_PLAYER_STATES only when `fOldPlayerStates != null`. Unlike the mixed step, bb2016
    /// writes no CURRENT_MOVE / GOING_FOR_IT.
    /// Gap (shared with the mixed step): Rust re-pushes a fresh continuation instance that gets
    /// the resume state by parameter, so only the instance that opened the window holds the
    /// positional `old_player_state_ids`.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        obj.insert("oldTurnMode".into(), self.resume.as_ref().map(|r| r.old_turn_mode.name()).into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        if let Some(ids) = &self.old_player_state_ids {
            obj.insert("oldPlayerStates".into(), ids.clone().into());
        }
    }

    /// Java `initFrom` (:319-339): GOTO_LABEL_ON_END, OLD_TURN_MODE, END_TURN, END_PLAYER_ACTION,
    /// OLD_PLAYER_STATES. `resume` is present iff OLD_TURN_MODE is (Java `fOldTurnMode != null`);
    /// bb2016 keeps no currentMove / isGoingForIt (0 / false). Rust's id-keyed
    /// `resume.old_player_states` needs the roster and is left empty; the positional array is kept
    /// in `old_player_state_ids`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        let (end_turn, end_player_action) = (self.end_turn, self.end_player_action);
        self.resume = j.opt_str("oldTurnMode").and_then(|m| TurnMode::for_name_loaded(&m)).map(|old_turn_mode| {
            PassBlockResumeState {
                old_turn_mode,
                old_player_states: Vec::new(),
                current_move: 0,
                going_for_it: false,
                end_turn,
                end_player_action,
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

    /// Java bb2016 StepPassBlock.toJsonValue :298-316 (OLD_PLAYER_STATES only when set),
    /// initFrom :319-339.
    #[test]
    fn json_round_trip() {
        let mut obj = serde_json::Map::new();
        StepPassBlock::new().json_fields(Rules::Bb2016, &mut obj);
        assert!(obj["oldTurnMode"].is_null());
        assert!(!obj.contains_key("oldPlayerStates"));
        assert!(!obj.contains_key("currentMove"));

        let mut step = StepPassBlock::new();
        step.goto_label_on_end = "END_PASSING".into();
        step.end_turn = true;
        step.end_player_action = true;
        step.resume = Some(PassBlockResumeState {
            old_turn_mode: TurnMode::Regular, old_player_states: Vec::new(),
            current_move: 0, going_for_it: false, end_turn: true, end_player_action: true,
        });
        step.old_player_state_ids = Some(vec![1, 0, 2]);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endPassing"));
        assert_eq!(obj["oldTurnMode"], serde_json::json!(TurnMode::Regular.name()));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["oldPlayerStates"], serde_json::json!([1, 0, 2]));
        let mut back = StepPassBlock::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.goto_label_on_end, "END_PASSING");
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.resume.as_ref().map(|r| r.old_turn_mode), Some(TurnMode::Regular));
        assert_eq!(back.old_player_state_ids, Some(vec![1, 0, 2]));
    }

    use ffb_model::report::report_id::ReportId;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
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

    /// Java StepFactory: a BB2016 game builds `bb2016.pass.StepPassBlock`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::PassBlock, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::pass::step_pass_block::"));
    }

    /// Java bb2016 `mechanic.findPassBlockers(game, opposingTeam, true)` checks the reach: a
    /// Pass Block player more than three squares from every valid end square opens no window
    /// (the mixed mechanic ignores `checkCanReach`).
    #[test]
    fn a_blocker_out_of_reach_opens_no_window() {
        use ffb_model::types::FieldCoordinate;
        let mut game = game_with_on_the_ball_defender();
        game.field_model.set_player_coordinate("otb1", FieldCoordinate::new(22, 13));
        let mut step = StepPassBlock::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
        assert_eq!(game.turn_mode, TurnMode::Regular);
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
        // Java bb2016 OnTheBallMechanic: an available blocker must REACH a valid end square (one
        // putting a tacklezone on the thrower or catcher, or an interception square) within 3
        // squares, so the blocker stands two squares from the thrower.
        game.pass_coordinate = Some(FieldCoordinate::new(4, 7));
        for (id, x) in [("otb1", 12), ("plain1", 15)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 7 + (id.len() as i32 % 3)));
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
        assert_eq!(out.pushes.len(), 2, "must push self-descriptor + Select sequence");
        assert_eq!(out.pushes[0][0].step_id, StepId::PassBlock);
        assert_eq!(game.turn_mode, TurnMode::PassBlock);
        assert!(!game.home_playing, "homePlaying must flip to the defending team");
        assert!(game.acting_player.player_id.is_none());
        assert!(game.field_model.player_state("otb1").unwrap().is_active(),
            "On The Ball defender stays active");
        assert!(!game.field_model.player_state("plain1").unwrap().is_active(),
            "non-blocker defenders are deactivated");
        // The re-pushed descriptor carries the resume state.
        assert!(out.pushes[0][0].params.iter().any(|p| matches!(p, StepParameter::PassBlockResume(_))));
    }

    /// NEVER_REACHED bb2016 dialog passBlock. Java bb2016/pass/StepPassBlock.java:234-275: with an
    /// available Pass Block player the window opens and :270 `game.setDialogParameter(new
    /// DialogPassBlockParameter())` shows the pass-block notice (no report: :237 is the other
    /// branch); :272-273 push the step again and the Select sequence, :279 NEXT_STEP. The dialog
    /// has no answer of its own: the window ends with the blockers' END_TURN (:197-230), which
    /// hands the turn back to the thrower.
    #[test]
    fn an_available_blocker_shows_the_pass_block_dialog() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let mut game = game_with_on_the_ball_defender();
        assert!(game.dialog_parameter.is_none());
        let mut step = StepPassBlock::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        let out = step.start(&mut game, &mut GameRng::new(0));
        // :270 the dialog
        assert!(matches!(game.dialog_parameter, Some(DialogParameter::PassBlock(_))), "{:?}", game.dialog_parameter);
        assert_eq!(game.dialog_id, Some(DialogId::PASS_BLOCK));
        // :237 only when no blocker is available
        assert!(!game.report_list.has_report(ReportId::PASS_BLOCK));
        // :241-245, :272-273, :279
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.prompt.is_none(), "the dialog is a notice; the Select sequence asks");
        assert_eq!(game.turn_mode, TurnMode::PassBlock);
        assert!(!game.home_playing);
        assert_eq!(out.pushes.len(), 2);
        assert_eq!(out.pushes[0][0].step_id, StepId::PassBlock);
        assert_eq!(out.pushes[1][0].step_id, StepId::InitSelecting);

        // The window's end (:188-230; no acting player, so the end-square check :188 is skipped).
        let resume = out.pushes[0][0].params.iter().find_map(|p| match p {
            StepParameter::PassBlockResume(s) => Some(s.clone()),
            _ => None,
        }).expect("resume state");
        let mut cont = StepPassBlock::new();
        cont.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        cont.set_parameter(&StepParameter::PassBlockResume(resume));
        cont.set_parameter(&StepParameter::EndTurn(true));
        let out = cont.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
        assert_eq!(game.turn_mode, TurnMode::Regular);
        assert!(game.home_playing);
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
        assert!(game.acting_player.has_passed);
    }

    /// Java bb2016/pass/StepPassBlock.java:234-237: a Pass Block player with tacklezones who
    /// cannot reach a valid end square (bb2016 OnTheBallMechanic checks the reach) gets
    /// `ReportPassBlock(opposingTeam, false)` and no dialog; :279 NEXT_STEP.
    #[test]
    fn a_blocker_out_of_reach_reports_no_pass_block_and_shows_no_dialog() {
        use ffb_model::types::FieldCoordinate;
        let mut game = game_with_on_the_ball_defender();
        game.field_model.set_player_coordinate("otb1", FieldCoordinate::new(22, 13));
        let mut step = StepPassBlock::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::PASS_BLOCK));
        assert!(game.dialog_parameter.is_none());
        assert!(out.events.contains(&ffb_model::events::GameEvent::PassBlock { player_id: None }));
    }

    /// Java: END_TURN in PASS_BLOCK mode → restore saved states, thrower becomes acting
    /// player again with hasPassed, turn mode + homePlaying restored.
    #[test]
    fn end_turn_restores_state_and_returns_control_to_thrower() {
        let mut game = game_with_on_the_ball_defender();
        // Enter the window first.
        let mut entry_step = StepPassBlock::new();
        entry_step.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        let mut rng = GameRng::new(0);
        let out = entry_step.start(&mut game, &mut rng);
        let resume = out.pushes[0][0].params.iter().find_map(|p| match p {
            StepParameter::PassBlockResume(s) => Some(s.clone()),
            _ => None,
        }).expect("resume state on the re-pushed descriptor");

        // Continuation instance (as reconstructed from the descriptor) receives END_TURN.
        let mut cont = StepPassBlock::new();
        cont.set_parameter(&StepParameter::GotoLabelOnEnd("endPassing".into()));
        cont.set_parameter(&StepParameter::PassBlockResume(resume));
        cont.set_parameter(&StepParameter::EndTurn(true));
        assert!(cont.consumes_parameter(&StepParameter::EndTurn(true)),
            "continuation instance must consume END_TURN (Java: mode == PASS_BLOCK)");
        let out2 = cont.start(&mut game, &mut rng);
        assert_eq!(out2.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular, "old turn mode restored");
        assert!(game.home_playing, "homePlaying flipped back to the throwing team");
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
        assert!(game.acting_player.has_passed);
        // Java bb2016 :208 actingPlayer.setPlayer(thrower) -> ActingPlayer.setPlayerId :70-100,
        // which ends with setStrength(player.getStrengthWithModifiers()).
        let thrower_strength = game.player("p1").unwrap().strength_with_modifiers();
        assert!(thrower_strength > 0);
        assert_eq!(game.acting_player.strength, thrower_strength);
        assert!(game.field_model.player_state("plain1").unwrap().is_active(),
            "saved (active) state restored for non-blocker defenders");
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
