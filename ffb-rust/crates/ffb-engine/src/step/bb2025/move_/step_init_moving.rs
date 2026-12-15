use ffb_model::enums::{PlayerAction, SkillId};
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::mixed::report_fumblerooskie::ReportFumblerooskie;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.move.StepInitMoving.
///
/// Initialises a move action: decodes the move command, publishes
/// COORDINATE_FROM / COORDINATE_TO / MOVE_STACK, dispatches block/foul/pass/gaze
/// sub-sequences via GOTO_LABEL_ON_END + DISPATCH_PLAYER_ACTION.
///
/// Init params: GOTO_LABEL_ON_END (mandatory), GAZE_VICTIM_ID (optional),
///              MOVE_STACK (optional), BALL_AND_CHAIN_RE_ROLL_SETTING (optional).
///
/// Command dispatch (Move/Block/Foul/Pass/HandOff/ThrowTeamMate/KickTeamMate/Gaze/EndTurn) ported.
/// CLIENT_USE_FUMBLEROOSKIE and CLIENT_USE_SKILL (canAddBlockDie) are handled in handle_command.
/// UtilServerPlayerMove.isValidMove (the move's from-square must be the acting player's square)
/// runs in ffb-server where the wire command still carries `coordinateFrom`
/// (`server_command_handler_factory::is_valid_move`); `Action::Move` holds only the path.
/// setDodging/setGoingForIt, setTurnStarted, concessionPossible, per-action TurnData flags are wired.
pub struct StepInitMoving {
    /// Java: fGotoLabelOnEnd
    pub goto_label_on_end: String,
    /// Java: fMoveStack
    pub move_stack: Vec<FieldCoordinate>,
    /// Java: fGazeVictimId
    pub gaze_victim_id: Option<String>,
    /// Java: ballAndChainRrSetting
    pub ball_and_chain_rr_setting: Option<String>,
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Upstream 0909 (§U1.5 TRIM_UNSAFE_MOVE_STACK, e9cb1348a): Java's `fMoveStack` set to an
    /// EMPTY array by the trim (non-null, nothing provided), which executeStep :404-407 answers
    /// with GOTO_LABEL fGotoLabelOnEnd. Rust's `move_stack` cannot tell empty from null.
    pub move_stack_emptied: bool,
}

impl StepInitMoving {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            move_stack: Vec::new(),
            gaze_victim_id: None,
            ball_and_chain_rr_setting: None,
            end_turn: false,
            end_player_action: false,
            move_stack_emptied: false,
        }
    }

    /// Upstream 0909 (2986325bc) StepInitMoving CLIENT_MOVE / CLIENT_BLITZ_MOVE :157-176: the
    /// path the command delivers while no move stack is held is
    /// `trimUnsafeMoveStack(gameState, moveStart, path, actingPlayer.isJumping())`. 3.2.0 takes it
    /// whole.
    fn take_path(&mut self, game: &Game, move_start: Option<FieldCoordinate>, path: &[FieldCoordinate]) {
        if !self.move_stack.is_empty() {
            return;
        }
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::TRIM_UNSAFE_MOVE_STACK) {
            self.move_stack = crate::util::util_server_player_move::UtilServerPlayerMove::trim_unsafe_move_stack(
                game, move_start, path, game.acting_player.jumping);
            self.move_stack_emptied = self.move_stack.is_empty();
        } else {
            self.move_stack = path.to_vec();
        }
    }
}

impl Step for StepInitMoving {
    fn id(&self) -> StepId { StepId::InitMoving }

    /// Java `toJsonValue` (bb2025/move/StepInitMoving.java:406-415). MOVE_STACK is a
    /// FieldCoordinate[] that is null until the parameter arrives (Rust keeps an empty vector,
    /// written as null); GAZE_VICTIM_ID / BALL_AND_CHAIN_RE_ROLL_SETTING are Strings (null when
    /// unset); END_TURN / END_PLAYER_ACTION are primitive booleans.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("moveStack".into(), if self.move_stack.is_empty() { serde_json::Value::Null }
            else { step_json::coordinates(&self.move_stack) });
        obj.insert("gazeVictimId".into(), self.gaze_victim_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("ballAndChainReRollSetting".into(), self.ball_and_chain_rr_setting.as_deref().into());
    }

    /// Java `initFrom` (bb2025/move/StepInitMoving.java:418-428).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.move_stack = j.coordinates("moveStack");
        self.gaze_victim_id = j.opt_str("gazeVictimId");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.ball_and_chain_rr_setting = j.opt_str("ballAndChainReRollSetting");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Upstream dbf7c0891 (§U1.5 BLOCK_COMMAND_VALIDATOR) :187: CLIENT_BLOCK naming the acting
        // player is unhandled.
        if crate::step::block_command_validator::BlockCommandValidator::refuses(game, action) {
            return StepOutcome::cont();
        }
        // Java CLIENT_MOVE :172 `ballAndChainRrSetting = moveCommand.getBallAndChainRrSetting()`,
        // then the ordinary move (the server bridge checked isValidMove, so the path is non-empty).
        if let Action::MoveWithBallAndChainRr { path, setting } = action {
            if !path.is_empty() {
                self.ball_and_chain_rr_setting = Some(setting.clone());
            }
            return self.handle_command(&Action::Move { path: path.clone() }, game, rng);
        }
        let player_action = game.acting_player.player_action;
        let has_blocked = game.acting_player.has_blocked;
        let has_fouled = game.acting_player.has_fouled;
        // A failed Blood Lust roll owes ONE move-stack discard, and it is owed against the
        // activation's FIRST command — the one Java's client sends at `StepInitSelecting` phase 2,
        // BEFORE its `StepBloodLust` runs (see `ActingPlayer::blood_lust_discards_move_stack`).
        // Whatever that first command is, it settles the debt: Java's
        // `publishParameter(new StepParameter(MOVE_STACK, null))` throws away a move stack if one
        // is there and is a no-op otherwise. A blitzer whose first command is a BLOCK therefore
        // keeps its post-block movement (bb2025 seed 17 i=3: Rust discarded that walk and ended the
        // activation while Java walked it).
        let blood_lust_discards_stack =
            std::mem::take(&mut game.acting_player.blood_lust_discards_move_stack);

        match action {
            // Java: CLIENT_MOVE / CLIENT_BLITZ_MOVE — agent provides the path to move through
            // isValidMove is checked by ffb-server before this action exists (see the struct doc)
            Action::Move { path } if !path.is_empty() => {
                // The deferred blood-lust discard. Java's
                // `BloodLustBehaviour.handleExecuteStepHook` FAILURE branch is
                //     step.publishParameter(new StepParameter(StepParameterKey.MOVE_STACK, null));
                //     getResult().setNextAction(StepAction.GOTO_LABEL, state.goToLabelOnFailure);
                // and the stack it discards is the one the client delivered at `StepInitSelecting`
                // phase 2. Rust asks for that path HERE instead, one step after the roll, so the
                // discard lands on this first delivery: the vampire takes no square, the sequence
                // jumps to END_MOVING, and `StepEndMoving` pushes a fresh Move sequence whose
                // empty-stack prompt is Java's second look — where the agent's plan is already
                // spent and `MoveReplay` answers END_PLAYER_ACTION (or, for a PICKUP plan,
                // re-plans and walks, which is what bb2020 seed 8 does).
                if blood_lust_discards_stack {
                    let label = self.goto_label_on_end.clone();
                    return StepOutcome::goto(&label)
                        .publish(StepParameter::MoveStack(Vec::new()));
                }
                // A PINNED (rooted / chomped) player cannot take the first step of a MOVE.
                //
                // Java routes the FIRST move command of a `*_MOVE` activation through
                // `StepInitSelecting`, whose CLIENT_MOVE arm sets
                // `fDispatchPlayerAction = PlayerAction.MOVE` — it does NOT re-use the declared
                // HAND_OVER_MOVE / PASS_MOVE / THROW_TEAM_MATE_MOVE. `StepEndSelecting`
                // (bb2025/shared, `dispatchPlayerAction`) then runs
                // `case MOVE: if (playerState.isPinned()) { endGenerator.pushSequence(endParams); break; }`
                // BEFORE the fall-through that pushes the Move sequence. So a rooted Treeman that
                // declares a give and is told to walk simply ENDS ITS ACTIVATION: it never moves,
                // `StepInitMoving.executeStep` never runs and therefore never sets
                // `turnData.setHandOverUsed(true)`, and because `actingPlayer.hasActed()` stays
                // false `UtilActingPlayer.changeActingPlayer` puts the player back to STANDING with
                // its ACTIVE bit intact.
                //
                // Rust pushes the Move sequence at declaration time and raises the move prompt from
                // here, so this arm is where that first command lands; `!has_moved` is what makes it
                // the command Java hands to StepInitSelecting rather than to StepInitMoving (which
                // has no pinned guard). Without it the rooted Treeman consumed the team hand-over,
                // lost its ACTIVE bit and went on to fire the give terminal — halfling bb2020 seed 4
                // idx 19, where Java's whole activation is a no-op (`post_hash == pre_hash`).
                if !game.acting_player.has_moved
                    && game.acting_player.player_id.as_deref()
                        .and_then(|id| game.field_model.player_state(id))
                        .map(|ps| ps.is_pinned())
                        .unwrap_or(false)
                {
                    self.end_player_action = true;
                    return self.execute_step(game, rng);
                }
                // Java (all three `StepInitMoving`s, CLIENT_MOVE / CLIENT_BLITZ_MOVE):
                //   publishParameter(new StepParameter(MOVE_START, fetchFromSquare(moveCommand, ...)));
                // Rust published MOVE_START only from `StepInitSelecting`, and the heuristic's
                // move answers land HERE, not there - so `StepJump` and `StepGoForIt` both read a
                // MISSING move start. That made `JumpContext.from` collapse onto the LANDING
                // square, so the jump's tackle-zone modifier was counted at the destination alone
                // and a leap out of two tackle zones rolled its bare agility (slann bb2020 seed 17:
                // Rust target 4, Java 5). Unreachable before the agent could declare a jump -
                // `StepGoForIt`'s only other reader gates on `jumping` too.
                let move_start = game.acting_player.player_id.clone()
                    .and_then(|pid| game.field_model.player_coordinate(&pid));
                self.take_path(game, move_start, path);
                let out = self.execute_step(game, rng);
                return match move_start {
                    Some(c) => out.publish(StepParameter::MoveStart(c)),
                    None => out,
                };
            }

            // Java bb2025 StepInitMoving.java:147-157: CLIENT_BLITZ_MOVE publishes MOVE_START
            // (the acting player's square) and, only while no move stack is held, MOVE_STACK; then
            // the step executes. All of it only for a valid move: `isValidMove` is false for an
            // empty path (UtilServerPlayerMove.java:55-58).
            Action::BlitzMove { path } if !path.is_empty() => {
                let move_start = game.acting_player.player_id.clone()
                    .and_then(|pid| game.field_model.player_coordinate(&pid));
                self.take_path(game, move_start, path);
                let out = self.execute_step(game, rng);
                return match move_start {
                    Some(c) => out.publish(StepParameter::MoveStart(c)),
                    None => out,
                };
            }

            // Java: CLIENT_BLOCK → dispatchPlayerAction(BLITZ/KICK_EM_BLITZ)
            // Guard: (BLITZ_MOVE || KICK_EM_BLITZ) && !hasBlocked || PUTRID_REGURGITATION_BLITZ
            Action::Block { defender_id } => {
                let is_blitz_dispatch = matches!(player_action,
                    Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz)
                    | Some(PlayerAction::PutridRegurgitationBlitz))
                    && (!has_blocked || matches!(player_action, Some(PlayerAction::PutridRegurgitationBlitz)));
                if is_blitz_dispatch {
                    let dispatch = if player_action == Some(PlayerAction::KickEmBlitz) {
                        PlayerAction::KickEmBlitz
                    } else {
                        PlayerAction::Blitz
                    };
                    // Java's StepEndMoving reads the defender from this same CLIENT_BLOCK command
                    // (fBlockDefenderId = blockCommand.getDefenderId()); Rust's EndMoving is entered
                    // through `start` and never sees the command, so the id travels as a parameter.
                    return self.dispatch_player_action(dispatch)
                        .publish(StepParameter::UsingChainsaw(false))
                        .publish(StepParameter::BlockDefenderId(defender_id.clone()));
                }
            }

            // The same CLIENT_BLOCK arm with a block-kind flag set. Java publishes USING_CHAINSAW
            // and USING_VOMIT and replays the command into the block sequence, whose
            // StepInitBlocking reads all five flags; here they travel as parameters with the
            // defender id (see the arm above).
            Action::BlockKind { defender_id, using_stab, using_chainsaw, using_vomit, using_breathe_fire, using_chomp } => {
                let is_blitz_dispatch = matches!(player_action,
                    Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz)
                    | Some(PlayerAction::PutridRegurgitationBlitz))
                    && (!has_blocked || matches!(player_action, Some(PlayerAction::PutridRegurgitationBlitz)));
                if is_blitz_dispatch {
                    let dispatch = if player_action == Some(PlayerAction::KickEmBlitz) {
                        PlayerAction::KickEmBlitz
                    } else {
                        PlayerAction::Blitz
                    };
                    return self.dispatch_player_action(dispatch)
                        .publish(StepParameter::UsingChainsaw(*using_chainsaw))
                        .publish(StepParameter::UsingVomit(*using_vomit))
                        .publish(StepParameter::UsingStab(*using_stab))
                        .publish(StepParameter::UsingBreatheFire(*using_breathe_fire))
                        .publish(StepParameter::UsingChomp(*using_chomp))
                        .publish(StepParameter::BlockDefenderId(defender_id.clone()));
                }
            }

            // Java: CLIENT_FOUL → dispatchPlayerAction(FOUL)
            // Guard: FOUL_MOVE && !hasFouled
            Action::Foul { target_id } => {
                if player_action == Some(PlayerAction::FoulMove) && !has_fouled {
                    // the target travels as the block's does (StepEndMoving hands it to the Foul
                    // sequence; Java reads it from the CLIENT_FOUL command)
                    return self.dispatch_player_action(PlayerAction::Foul)
                        .publish(StepParameter::BlockDefenderId(target_id.clone()));
                }
            }
            // The GUI's chainsaw foul: the same dispatch, and the command's usingChainsaw reaches
            // StepInitFouling as USING_CHAINSAW (Java: StepInitFouling reads it from the
            // CLIENT_FOUL, :97, and publishes it, :150).
            Action::FoulWithChainsaw { target_id } => {
                if player_action == Some(PlayerAction::FoulMove) && !has_fouled {
                    return self.dispatch_player_action(PlayerAction::Foul)
                        .publish(StepParameter::BlockDefenderId(target_id.clone()))
                        .publish(StepParameter::UsingChainsaw(true));
                }
            }

            // Java: CLIENT_HAND_OVER → dispatchPlayerAction(HAND_OVER)
            // Guard: HAND_OVER_MOVE || HAND_OVER
            Action::HandOff { receiver_id } => {
                if matches!(player_action, Some(PlayerAction::HandOverMove) | Some(PlayerAction::HandOver)) {
                    // Java records this from CLIENT_HAND_OVER inside StepInitPassing; Rust sees the
                    // command here instead, and without it InitPassing has no thrower and parks with
                    // no prompt (StepOutcome::cont()), stopping the game outright.
                    if let Some(c) = game.field_model.player_coordinate(receiver_id) {
                        game.pass_coordinate = Some(c);
                    }
                    game.thrower_id = game.acting_player.player_id.clone();
                    game.thrower_action = Some(PlayerAction::HandOver);
                    return self
                        .dispatch_player_action(PlayerAction::HandOver)
                        .publish(StepParameter::CatcherId(Some(receiver_id.clone())));
                }
            }

            // Java: CLIENT_PASS → dispatchPlayerAction(PASS or HAIL_MARY_PASS)
            // Guard: PASS_MOVE || PASS → PASS; HAIL_MARY_PASS → HAIL_MARY_PASS
            Action::Pass { coord } => {
                // Same as the hand-over: Java's CLIENT_PASS sets the pass coordinate, derives the
                // catcher from that square and takes the thrower from the acting player.
                let set_thrower = |game: &mut Game| {
                    game.pass_coordinate = Some(*coord);
                    game.thrower_id = game.acting_player.player_id.clone();
                    game.thrower_action = game.acting_player.player_action;
                };
                let catcher = game.field_model.player_at(*coord).cloned();
                // From PASS_RANGE_GUARD the CLIENT_PASS this dispatch repeats into mixed
                // StepInitPassing changes nothing when the target is out of range (u14head
                // StepInitPassing.java:140-149): the PASS is still dispatched and StepInitPassing
                // parks with the thrower unset.
                if matches!(player_action, Some(PlayerAction::PassMove) | Some(PlayerAction::Pass))
                    && crate::mechanic::pass_range_service::PassRangeService::ignores_client_pass(game, *coord)
                {
                    return self.dispatch_player_action(PlayerAction::Pass);
                }
                match player_action {
                    Some(PlayerAction::PassMove) | Some(PlayerAction::Pass) => {
                        set_thrower(game);
                        game.thrower_action = Some(PlayerAction::Pass);
                        return self
                            .dispatch_player_action(PlayerAction::Pass)
                            .publish(StepParameter::CatcherId(catcher));
                    }
                    // Java mixed StepInitPassing :125-139 takes the Hail Mary's CLIENT_PASS as any
                    // other: coordinate, catcher, thrower, thrower action (HAIL_MARY_PASS).
                    Some(PlayerAction::HailMaryPass) => {
                        set_thrower(game);
                        return self
                            .dispatch_player_action(PlayerAction::HailMaryPass)
                            .publish(StepParameter::CatcherId(catcher));
                    }
                    _ => {}
                }
            }

            // Java: CLIENT_THROW_TEAM_MATE → dispatchPlayerAction(THROW_TEAM_MATE or KICK_TEAM_MATE)
            // Guard: THROW_TEAM_MATE_MOVE || KICK_TEAM_MATE_MOVE
            Action::ThrowTeamMate { player_id, .. } => {
                if matches!(player_action, Some(PlayerAction::ThrowTeamMateMove)) {
                    let pid = player_id.clone();
                    return self.dispatch_player_action(PlayerAction::ThrowTeamMate)
                        .publish(StepParameter::ThrownPlayerId(Some(pid)));
                }
            }
            Action::KickTeamMate { player_id, .. } => {
                if matches!(player_action, Some(PlayerAction::KickTeamMateMove)) {
                    let pid = player_id.clone();
                    return self.dispatch_player_action(PlayerAction::KickTeamMate)
                        .publish(StepParameter::ThrownPlayerId(Some(pid)));
                }
            }

            // The same Java arm :219-231 for the GUI's command: guard THROW_TEAM_MATE_MOVE ||
            // KICK_TEAM_MATE_MOVE, publish THROWN_PLAYER_ID, dispatch by `isKicked()`.
            Action::ThrowTeamMateCommand { thrown_player_id, kicked, .. } => {
                let ttm_action = if *kicked { PlayerAction::KickTeamMate } else { PlayerAction::ThrowTeamMate };
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :229-234: also the action must be
                // available this turn.
                if matches!(player_action,
                    Some(PlayerAction::ThrowTeamMateMove) | Some(PlayerAction::KickTeamMateMove))
                    && crate::util::turn_action_limit_service::TurnActionLimitService::allows(
                        game, game.acting_player.player_id.as_deref(), Some(ttm_action))
                {
                    return self.dispatch_player_action(ttm_action)
                        .publish(StepParameter::ThrownPlayerId(thrown_player_id.clone()));
                }
            }

            // Java: CLIENT_ACTING_PLAYER re-sent with PlayerAction.PUNT while the PUNT_MOVE player
            // is moving (`case PUNT: commandStatus = dispatchPlayerAction(PUNT)` after
            // `changePlayerAction`). The square is asked for afterwards, by StepInitPunt.
            Action::Punt { .. } => {
                if player_action == Some(PlayerAction::PuntMove) {
                    if let Some(pid) = game.acting_player.player_id.clone() {
                        let jumping = game.acting_player.jumping;
                        crate::step::util_server_steps::change_player_action(game, &pid, PlayerAction::Punt, jumping);
                    }
                    return self.dispatch_player_action(PlayerAction::Punt);
                }
            }

            // Java: CLIENT_GAZE → fGazeVictimId = victimId, EXECUTE_STEP
            Action::HypnoticGaze { target_id } => {
                self.gaze_victim_id = Some(target_id.clone());
                return self.execute_step(game, rng);
            }

            // Java: CLIENT_ACTING_PLAYER with no playerId (deselect) → fEndPlayerAction = true, EXECUTE_STEP
            Action::EndPlayerAction => {
                // Java: the ParityRunner deselects an empty-plan MOVE at PHASE 2, while
                // INIT_SELECTING is still waiting for the concrete command — StepStandUp has NOT
                // run, hasActed() is false, and changeActingPlayer reverts the charged stand-up
                // to PRONE (still active). Rust's folded flow has already run StandUp
                // (has_moved = true) by the time this prompt exists, so undo its mark when no
                // square was ever taken: the deselect must land in to_none's standing_up→PRONE
                // branch, not the acted()→STANDING+inactive one (chaos bb2025 seed 46 @0 i=75:
                // Java's A9 ends PRONE and still active; Rust ended it Standing).
                // "No square was ever taken" must be an ACTIVATION-level fact (an instance flag
                // misfired: every move round pushes a FRESH InitMoving), and it must NOT be
                // inferred from current_move (a Jump Up stand costs 0, so `current_move <= 3`
                // wrongly unmarked a jumped-up player who then moved 1-3 squares — amazon bb2020
                // 100→59). `acting_player.took_square` is set at the square pop and cleared on
                // player change; the prone gate is Java's own `standingUp || wasProne`.
                let was_prone = game.acting_player.old_player_state
                    .map(|st| st.base() == ffb_model::enums::PS_PRONE)
                    .unwrap_or(false);
                if !game.acting_player.took_square
                    && (game.acting_player.standing_up || was_prone)
                {
                    game.acting_player.has_moved = false;
                }
                // The same phase-2 deselect lands, in Java, in StepInitSelecting's
                // CLIENT_ACTING_PLAYER(null) branch, which calls `getGameState().resetStalling()`
                // on every path but the committed-target-selection confirm dialog. Without it a
                // pass-block mover that never took a square reached STALLING_PLAYER with the
                // thrower's staller flag still up and wrote "did not stall after all" (amazon
                // bb2025 seed 100 @1e6, lizardman bb2025 seeds 6/91 @1e6).
                if !game.acting_player.took_square {
                    let committed = game.field_model.target_selection_state.as_ref()
                        .map(|t| t.is_committed()).unwrap_or(false);
                    if !committed {
                        game.stalling = false;
                    }
                }
                self.end_player_action = true;
                return self.execute_step(game, rng);
            }

            // Java: CLIENT_ACTING_PLAYER with a playerId and `isJumping() == true`, re-sent while
            // the player is already acting. `UtilServerSteps.changePlayerAction` forwards it to
            // `UtilActingPlayer.changeActingPlayer`, which (same player, so `changed == false`)
            // only runs `actingPlayer.setJumping(jumping)`, and then refreshes the move squares
            // through `updateMoveSquares(gameState, isJumping())` — the distance-2 jump squares.
            // The PlayerAction is re-asserted unchanged, exactly as the client re-sends the one
            // already declared; sending MOVE here would downgrade a BLITZ_MOVE.
            Action::DeclareJump => {
                if let Some(pid) = game.acting_player.player_id.clone() {
                    if let Some(pa) = game.acting_player.player_action {
                        crate::step::util_server_steps::change_player_action(game, &pid, pa, true);
                    }
                }
                return self.execute_step(game, rng);
            }

            // Java :239-258: CLIENT_ACTING_PLAYER with a playerId.
            //     commandStatus = EXECUTE_STEP;
            //     UtilServerSteps.changePlayerAction(this, id, action, isJumping());
            //     switch (actingPlayer.getPlayerAction()) {
            //         case PUTRID_REGURGITATION_BLITZ: setTargetSelectionState(null); break;
            //         case PUNT: commandStatus = dispatchPlayerAction(PUNT);
            //     }
            Action::ChangePlayerAction { player_id, player_action: new_action, jumping } => {
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :251-255: SKIP_STEP when the action
                // is not available this turn.
                if !crate::util::turn_action_limit_service::TurnActionLimitService::allows(game, Some(player_id), Some(*new_action)) {
                    return StepOutcome::cont();
                }
                crate::step::util_server_steps::change_player_action(game, player_id, *new_action, *jumping);
                match game.acting_player.player_action {
                    Some(PlayerAction::PutridRegurgitationBlitz) => {
                        game.field_model.target_selection_state = None;
                    }
                    Some(PlayerAction::Punt) => {
                        return self.dispatch_player_action(PlayerAction::Punt);
                    }
                    _ => {}
                }
                return self.execute_step(game, rng);
            }

            // Java: CLIENT_END_TURN → fEndTurn = true, EXECUTE_STEP
            Action::EndTurn => {
                self.end_turn = true;
                return self.execute_step(game, rng);
            }

            // Java: CLIENT_USE_FUMBLEROOSKIE — if (playerAction != null && playerAction.allowsFumblerooskie()
            //       && UtilPlayer.hasBall(game, player)) { setBallMoving(true); addReport(...); setFumblerooskiePending(true); }
            Action::UseSkill { skill_id: SkillId::Fumblerooskie, use_skill: true } => {
                let player_id = game.acting_player.player_id.clone();
                let allows = game.acting_player.player_action
                    .map(|a| a.allows_fumblerooskie())
                    .unwrap_or(false);
                let has_ball = player_id.as_deref()
                    .map(|id| UtilPlayer::has_ball(game, id))
                    .unwrap_or(false);
                if allows && has_ball {
                    game.field_model.ball_moving = true;
                    game.step_sound = Some(ffb_model::model::SoundId::BOUNCE);
                    game.report_list.add(ReportFumblerooskie::new(player_id, true));
                    game.acting_player.fumblerooskie_pending = true;
                }
                // Java: commandStatus stays UNHANDLED_COMMAND (no explicit assignment in this
                // case), so executeStep() is NOT re-invoked. Mirrored as cont() (no re-run).
                // The step stays parked on its empty move stack, so re-run it: that only re-emits
                // the move prompt (the agent's next answer delivers the path, BACKLOG §K item 6).
                return self.execute_step(game, rng);
            }

            // Java: CLIENT_USE_SKILL → canAddBlockDie → ReportSkillUse(skill, true, ADD_BLOCK_DIE)
            Action::UseSkill { skill_id, use_skill: true } => {
                if skill_id.properties_for(game.rules).contains(&NamedProperties::CAN_ADD_BLOCK_DIE) {
                    // Java bb2025 :285-307 (BACKLOG §M 2b(e), Gored by the Bull): only with a
                    // target selection state and the skill unused; the die is recorded when the
                    // decoration shows 1|2 dice (3 if the defender can move first) on an adjacent
                    // target -- ReportSkillUse WITHOUT a player id -- and a BLITZ_MOVE that has not
                    // blocked yet dispatches the BLITZ (USING_CHAINSAW / USING_VOMIT false).
                    use crate::util::server_util_block::ServerUtilBlock;
                    let (applies, adds_die) = ServerUtilBlock::add_block_die_check(game, *skill_id);
                    if applies {
                        if adds_die {
                            if let Some(t) = game.field_model.target_selection_state.as_mut() {
                                t.add_used_skill(*skill_id);
                            }
                            game.report_list.add(ReportSkillUse::new(
                                None,
                                *skill_id,
                                true,
                                SkillUse::ADD_BLOCK_DIE,
                            ));
                            ServerUtilBlock::update_dice_decorations(game);
                        }
                        if player_action == Some(PlayerAction::BlitzMove) && !has_blocked {
                            return self.dispatch_player_action(PlayerAction::Blitz)
                                .publish(StepParameter::UsingChainsaw(false))
                                .publish(StepParameter::UsingVomit(false));
                        }
                    }
                } else if skill_id.properties_for(game.rules)
                    .contains(&NamedProperties::CAN_IGNORE_JUMP_MODIFIERS)
                {
                    // Java (bb2020 :289, bb2025 :309): Bounding Leap declared instead of a plain
                    // jump -- `actingPlayer.setJumpsWithoutModifiers(true)` (which also sets
                    // jumping) + `updateMoveSquares(gameState, true)`. SKIP_STEP: the step waits
                    // for the path; Rust re-runs execute_step only to re-emit the move prompt
                    // with the jump squares (the DeclareJump arm does the same).
                    game.acting_player.set_jumps_without_modifiers(true);
                    crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, true);
                } else if game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU)
                    && skill_id.properties_for(game.rules).contains(&NamedProperties::CAN_CARRY_PARTNER)
                {
                    // §U1.5 ILL_CARRY_YOU (0909 bb2025/move/StepInitMoving.java:318-325): push a
                    // fresh Move sequence and the IllCarryYou sequence on top, NEXT_STEP.
                    use crate::step::generator::bb2025::move_::{Move, MoveParams};
                    let mv = Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() });
                    let icy = crate::step::generator::bb2025::ill_carry_you::IllCarryYou::build_sequence();
                    return StepOutcome::next().push_seq(mv).push_seq(icy);
                }
            }

            // Java: CLIENT_ACTING_PLAYER with no player_id → fEndPlayerAction = true, EXECUTE_STEP
            // In Rust this could arrive as some kind of "end action" signal — leave as fallthrough
            _ => {}
        }

        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::MoveStack(v) => { self.move_stack = v.clone(); true }
            StepParameter::GazeVictimId(v) => { self.gaze_victim_id = v.clone(); true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::BallAndChainRrSetting(v) => { self.ball_and_chain_rr_setting = v.clone(); true }
            _ => false,
        }
    }
}

impl StepInitMoving {
    /// Java: dispatchPlayerAction(pPlayerAction) — publish DISPATCH_PLAYER_ACTION + GOTO_LABEL_ON_END.
    fn dispatch_player_action(&self, action: PlayerAction) -> StepOutcome {
        StepOutcome::goto(&self.goto_label_on_end)
            .publish(StepParameter::DispatchPlayerAction(Some(action)))
    }

    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: if (fEndTurn) → publish END_TURN + CHECK_FORGO, GOTO fGotoLabelOnEnd
        if self.end_turn {
            let label = self.goto_label_on_end.clone();
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CheckForgo(true));
        }
        // Java: else if (fEndPlayerAction) → publish END_PLAYER_ACTION, GOTO fGotoLabelOnEnd
        if self.end_player_action {
            let label = self.goto_label_on_end.clone();
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndPlayerAction(true));
        }
        // Java: else if (StringTool.isProvided(fGazeVictimId)) → setDefenderId, setPlayerAction(GAZE), NEXT_STEP
        if self.gaze_victim_id.is_some() {
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Gaze);
            game.defender_id = self.gaze_victim_id.clone();
            return StepOutcome::next();
        }
        // Java: publish BALL_AND_CHAIN_RE_ROLL_SETTING
        // Java: if (ArrayTool.isProvided(fMoveStack)) → pop first coord, publish COORDINATE_FROM/TO/MOVE_STACK
        if !self.move_stack.is_empty() {
            let coordinate_to = self.move_stack[0];
            let new_stack: Vec<FieldCoordinate> = self.move_stack[1..].to_vec();
            self.move_stack = new_stack.clone();

            let coordinate_from = game.acting_player.player_id.as_deref()
                .and_then(|id| game.field_model.player_coordinate(id))
                .unwrap_or(FieldCoordinate::new(0, 0));

            if !FieldCoordinateBounds::FIELD.is_in_bounds(coordinate_to) {
                return StepOutcome::cont();
            }
            // MOVE_NEEDS_SERVER_MOVE_SQUARE (n341 e5bfba150, master 11-12; StepInitMoving.java
            // :364-375 at 1121): recompute the move squares for the actual position; a target
            // without one (no movement or rushes left) ends the move with an empty MOVE_STACK.
            if game.server_revision.is_on(ffb_model::model::server_revision::sw::MOVE_NEEDS_SERVER_MOVE_SQUARE) {
                let jumping = game.acting_player.jumping;
                crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, jumping);
                if game.field_model.get_move_square(coordinate_to).is_none() {
                    let label = self.goto_label_on_end.clone();
                    return StepOutcome::goto(&label).publish(StepParameter::MoveStack(Vec::new()));
                }
            }
            // Java: MoveSquare moveSquare = game.getFieldModel().getMoveSquare(coordinateTo);
            // Java: actingPlayer.setDodging((moveSquare != null) && moveSquare.isDodging() && !actingPlayer.isJumping());
            // Java: actingPlayer.setGoingForIt((moveSquare != null) && moveSquare.isGoingForIt());
            let move_square = game.field_model.get_move_square(coordinate_to);
            game.acting_player.dodging = move_square
                .map(|ms| ms.is_dodging() && !game.acting_player.jumping)
                .unwrap_or(false);
            game.acting_player.goes_for_it = move_square
                .map(|ms| ms.is_going_for_it())
                .unwrap_or(false);
            game.field_model.target_selection_state.as_mut().map(|t| t.commit());
            game.acting_player.has_moved = true;
            game.acting_player.took_square = true;
            game.turn_data_mut().turn_started = true;
            // Java: per-PlayerAction TurnData flags
            let player_action = game.acting_player.player_action;
            use ffb_model::enums::PlayerAction;
            use ffb_model::model::property::named_properties::NamedProperties;
            match player_action {
                Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz) => {
                    game.turn_data_mut().blitz_used = true;
                }
                Some(PlayerAction::FoulMove) => {
                    let allows_extra = game.acting_player.player_id.as_deref()
                        .and_then(|id| game.player(id))
                        .map(|p| p.has_skill_property(NamedProperties::ALLOWS_ADDITIONAL_FOUL))
                        .unwrap_or(false);
                    if !allows_extra {
                        game.turn_data_mut().foul_used = true;
                    }
                }
                Some(PlayerAction::HandOverMove) => {
                    game.turn_data_mut().hand_over_used = true;
                }
                Some(PlayerAction::PassMove) => {
                    game.turn_data_mut().pass_used = true;
                }
                Some(PlayerAction::ThrowTeamMateMove) => {
                    game.turn_data_mut().ttm_used = true;
                }
                Some(PlayerAction::KickTeamMateMove) => {
                    game.turn_data_mut().ktm_used = true;
                }
                Some(PlayerAction::SecureTheBall) => {
                    game.turn_data_mut().secure_the_ball_used = true;
                }
                Some(PlayerAction::PuntMove) | Some(PlayerAction::Punt) => {
                    game.turn_data_mut().punt_used = true;
                }
                _ => {}
            }
            game.concession_possible = false;

            return StepOutcome {
                action: StepAction::NextStep,
                goto_label: None,
                events: Vec::new(),
                pushes: Vec::new(),
                prompt: None,
                published: vec![
                    StepParameter::BallAndChainRrSetting(self.ball_and_chain_rr_setting.clone()),
                    StepParameter::MoveStack(new_stack),
                    StepParameter::CoordinateFrom(Some(coordinate_from)),
                    StepParameter::CoordinateTo(coordinate_to),
                ],
                clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new()
            };
        }
        // Upstream 0909 (e9cb1348a) executeStep :404-407: `else if (fMoveStack != null)` -- the
        // trim emptied the path, so go to the end of the move sequence (the player acts on).
        if self.move_stack_emptied {
            self.move_stack_emptied = false;
            return StepOutcome::goto(&self.goto_label_on_end.clone());
        }
        // Java's `StepInitMoving.executeStep` has NO blood-lust branch at all: with an empty
        // MOVE_STACK it sets no next action, so the step PARKS and the client is asked
        // (`ParityRunner case INIT_MOVING` -> `sendMoveAction` -> `MoveReplay`). The discard a
        // failed roll owes is applied to the first delivered path in `handle_command`, which is
        // where Rust receives what Java received at `StepInitSelecting` phase 2.
        // Empty move stack — compute legal move targets and prompt the agent for a destination.
        // The live driver.rs/step architecture never carried this over from the pre-driver.rs
        // engine.rs (`Step::InitMoving` there did exactly this via the same `legal_move_targets`/
        // `legal_blitz_move_targets` helpers) — without it, `AgentPrompt::Move` was never emitted
        // at all and the driver hung waiting for a client command nothing ever asked for.
        let Some(player_id) = game.acting_player.player_id.clone() else {
            return StepOutcome::next();
        };
        let squares = match game.acting_player.player_action {
            Some(PlayerAction::Blitz) => match game.defender_id.clone() {
                Some(def_id) => crate::legal_actions::legal_blitz_move_targets(game, &player_id, &def_id),
                None => crate::legal_actions::legal_move_targets(game, &player_id),
            },
            _ => crate::legal_actions::legal_move_targets(game, &player_id),
        };
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::Move { player_id, squares })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepParameter;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        // Pinned to base: these tests hand-place move squares (or none); from
        // MOVE_NEEDS_SERVER_MOVE_SQUARE on the step recomputes them (n341).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game
    }

    /// A game with one on-pitch home player, rooted, activated with the given action.
    fn rooted_mover(action: PlayerAction, has_moved: bool) -> (Game, String) {
        use ffb_model::enums::{PlayerState, PS_MOVING};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let pid = "home_01".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            movement: 2, strength: 6, agility: 5, passing: 11, armour: 11,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&pid,
            PlayerState::new(PS_MOVING).change_active(true).change_rooted(true));
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(action);
        game.acting_player.has_moved = has_moved;
        (game, pid)
    }

    /// Java `bb2025/shared/StepEndSelecting.dispatchPlayerAction`:
    /// ```java
    /// case MOVE:
    ///   if (game.getFieldModel().getPlayerState(actingPlayer.getPlayer()).isPinned()) {
    ///     endGenerator.pushSequence(endParams);
    ///     break;
    ///   }
    ///   // fall through … HAND_OVER_MOVE … → moveGenerator.pushSequence(...)
    /// ```
    /// The FIRST move command of a `*_MOVE` activation is dispatched as `PlayerAction.MOVE` by
    /// `StepInitSelecting`'s CLIENT_MOVE arm, so a ROOTED player told to walk ends its activation:
    /// no square, no `setHandOverUsed(true)` (that lives in `StepInitMoving.executeStep`, which
    /// never runs), and `hasActed()` stays false so `changeActingPlayer` keeps the ACTIVE bit.
    #[test]
    fn a_pinned_players_first_move_ends_the_activation() {
        let (mut game, _pid) = rooted_mover(PlayerAction::HandOverMove, false);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![ffb_model::types::FieldCoordinate::new(11, 8)] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "Java ends the player action instead of pushing the Move sequence");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "a rooted player never takes the square");
        assert!(!game.turn_data_home.hand_over_used,
            "the declared team hand-over is NOT consumed — StepInitMoving.executeStep never runs");
        assert!(!game.acting_player.has_moved,
            "hasActed() must stay false so the player keeps its ACTIVE bit");
    }

    /// The guard is only for the command Java routes through `StepInitSelecting`. A move command
    /// that arrives mid-activation lands in `StepInitMoving`, whose CLIENT_MOVE arm has NO pinned
    /// check — `StepMove` is what then skips the actual step.
    #[test]
    fn a_pinned_player_that_has_already_moved_is_not_guarded() {
        let (mut game, _pid) = rooted_mover(PlayerAction::HandOverMove, true);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![ffb_model::types::FieldCoordinate::new(11, 8)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "the continuation move is processed exactly as before");
    }

    /// Java's `bb2025/move/StepInitMoving` has NO blood-lust branch: with an empty MOVE_STACK
    /// `executeStep` sets no next action, so the step PARKS and the client is asked
    /// (`ParityRunner case INIT_MOVING` -> `sendMoveAction` -> `MoveReplay`). A blood-lust blitzer
    /// must therefore be OFFERED its move, not auto-dispatched into a block by the engine: the
    /// agent's `MoveReplay` is what decides between the run-up and `FIRE_TERMINAL`, and Java's
    /// engine only dispatches BLITZ from the CLIENT_BLOCK arm of `handleCommand`.
    ///
    /// This test replaces one that asserted the auto-dispatch, i.e. that encoded the invented
    /// early-out this step used to carry (vampire ITER3).
    #[test]
    fn blood_lust_blitzer_is_offered_its_move_not_auto_dispatched() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.acting_player.suffering_blood_lust = true;
        game.defender_id = Some("a1".into());
        let mut step = StepInitMoving::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Move { .. })),
            "Java parks and asks; the engine must not decide for the agent: {:?}", out.prompt);
        assert!(!out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Blitz)))),
            "the BLITZ dispatch belongs to the CLIENT_BLOCK arm, not to executeStep");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    /// The POST-BLOCK leg of the same blitz. Java has no early-out in `StepInitMoving`: an empty
    /// MOVE_STACK leaves `executeStep` with no next action, so the step parks and the client is
    /// asked — ParityRunner answers `case INIT_MOVING` with `sendMoveAction`. Measured on bb2025
    /// vampire seed 3 step 54: Java carried the blood-lust blitzer four squares past its block
    /// (JSTATE INIT_MOVING cm=1 -> cm=5); ending the player action here diverged the post-hash on
    /// an otherwise identical declaration.
    #[test]
    fn blood_lust_blitzer_is_offered_its_move_after_the_block() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.acting_player.suffering_blood_lust = true;
        game.acting_player.has_blocked = true;
        game.defender_id = Some("a1".into());
        let mut step = StepInitMoving::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Move { .. })),
            "the post-block leg must park and ask, like Java: {:?}", out.prompt);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "it must not end the activation before the move is offered");
    }

    /// A plain MOVE whose blood lust failed AFTER the first square was already popped. Java at
    /// bb2020 vampire seed 7 i=30: `JSTATE ... step=BLOOD_LUST ... moved=true cm=0` then two
    /// INIT_MOVING looks carrying the thrower to cm=4. `hasMoved` is what separates it from i=29,
    /// where the same failure with `moved=false` ended the activation with no move at all.
    #[test]
    fn blood_lust_move_already_under_way_is_offered_the_rest_of_its_move() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.suffering_blood_lust = true;
        game.acting_player.has_moved = true;
        let mut step = StepInitMoving::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Move { .. })),
            "an activation already under way must park and ask: {:?}", out.prompt);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    /// The plain-MOVE blood-lust case, ported from where Java actually decides it.
    ///
    /// `BloodLustBehaviour.handleExecuteStepHook` (bb2025), FAILURE branch:
    /// ```java
    /// step.publishParameter(new StepParameter(StepParameterKey.MOVE_STACK, null));
    /// getResult().setNextAction(StepAction.GOTO_LABEL, state.goToLabelOnFailure);   // END_MOVING
    /// ```
    /// The stack it throws away is the path the client delivered at `StepInitSelecting` phase 2,
    /// one step BEFORE the roll. Rust asks for that path here instead, so the discard is deferred
    /// onto the first command of the activation (`blood_lust_discards_move_stack`): the vampire
    /// takes NO square, the sequence goes to END_MOVING, and `StepEndMoving` pushes a fresh Move
    /// sequence whose prompt is Java's second look.
    #[test]
    fn blood_lusts_first_delivered_path_is_discarded_and_takes_no_square() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.suffering_blood_lust = true;
        game.acting_player.blood_lust_discards_move_stack = true;
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![ffb_model::types::FieldCoordinate::new(11, 8)] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(v) if v.is_empty())),
            "Java publishes MOVE_STACK = null");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "the discarded path must not move the vampire");
        assert!(!game.acting_player.has_moved);
        assert!(!game.acting_player.blood_lust_discards_move_stack,
            "the discard is owed exactly once, like Java's single BLOOD_LUST failure");
    }

    /// The SECOND look (Java's `case INIT_MOVING`) is an ordinary move prompt again: once the
    /// discard is spent, a path the agent re-plans is walked. bb2020 seed 8 i=26 is exactly this —
    /// a PICKUP plan re-plans at the second look and the blood-lusting vampire walks three squares.
    #[test]
    fn blood_lusts_second_delivered_path_is_walked() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.suffering_blood_lust = true;
        game.acting_player.blood_lust_discards_move_stack = false;
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![ffb_model::types::FieldCoordinate::new(11, 8)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "with the debt settled the move is processed exactly as any other");
    }

    /// `ActingPlayer::took_square` (Rust-only, U6.3) stands for Java's pop of `fMoveStack[0]`
    /// that ends in `actingPlayer.setHasMoved(true)` (`bb2025/move/StepInitMoving.java` :340-355): it
    /// is set exactly where that pop publishes COORDINATE_TO, and not before.
    #[test]
    fn a_square_pop_marks_took_square() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        assert!(!game.acting_player.took_square);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![ffb_model::types::FieldCoordinate::new(11, 8)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))));
        assert!(game.acting_player.took_square && game.acting_player.has_moved);
    }

    /// The debt is owed against the activation's FIRST command, whatever it is: Java's
    /// `MOVE_STACK, null` discards a stack if one is there and is a no-op otherwise. A blitzer
    /// whose first command is a BLOCK keeps its post-block movement (bb2025 seed 17 i=3, where
    /// discarding that walk ended the activation while Java walked it).
    #[test]
    fn a_first_command_that_is_not_a_move_still_settles_the_discard() {
        let mut game = make_game();
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.acting_player.suffering_blood_lust = true;
        game.acting_player.blood_lust_discards_move_stack = true;
        let mut step = StepInitMoving::new("end".into());
        let _ = step.handle_command(
            &Action::Block { defender_id: "a1".into() }, &mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.blood_lust_discards_move_stack,
            "the BLOCK settles the debt; Java had no stack to throw away either");
        let out = step.handle_command(
            &Action::Move { path: vec![ffb_model::types::FieldCoordinate::new(11, 8)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "the post-block movement must NOT be discarded");
    }

    #[test]
    fn end_turn_goes_to_label_with_end_turn_and_check_forgo() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    /// Java parity (chaos bb2025 seed 46 @0 i=75): deselecting a prone mover that stood up but
    /// never took a square must NOT count the stand-up as having acted — the harness deselects
    /// at phase 2 in Java, before StepStandUp runs, so hasActed() is false and the player
    /// reverts to PRONE at changeActingPlayer(null). A plain MOVE no longer gets here before its
    /// first square (it parks in StepInitSelecting, as in Java); the folded *_MOVE declarations
    /// that still dispatch at once (PASS_MOVE, HAND_OVER_MOVE, ...) do.
    #[test]
    fn deselect_before_any_square_unmarks_the_standup_move() {
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2025,
        );
        game.acting_player.player_id = Some("home_01".into());
        game.acting_player.standing_up = true;
        game.acting_player.has_moved = true; // StandUp's mark
        game.acting_player.took_square = false; // no square ever popped this activation
        let mut step = StepInitMoving::new(String::new());
        let _ = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.has_moved,
            "the never-moved stand-up must be unmarked so the deselect lands in the PRONE branch");

        // A player who stood AND moved keeps the mark (he has acted) — a Jump Up stand costs 0,
        // so this must key on took_square, never on current_move (amazon bb2020 100→59).
        game.acting_player.standing_up = true;
        game.acting_player.has_moved = true;
        game.acting_player.took_square = true;
        let mut step2 = StepInitMoving::new(String::new());
        let _ = step2.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert!(game.acting_player.has_moved, "a stood-up player who took squares HAS acted");
    }

    #[test]
    fn end_player_action_goes_to_label_with_end_player_action() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn empty_move_stack_returns_continue() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitMoving::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Move { .. })));
    }

    #[test]
    fn move_stack_pops_first_coord_and_publishes_coordinate_to() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        let sq1 = FieldCoordinate::new(5, 3);
        let sq2 = FieldCoordinate::new(6, 3);
        step.move_stack = vec![sq1, sq2];
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let has_to = out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(c) if *c == sq1));
        assert!(has_to, "CoordinateTo(sq1) must be published");
        let remaining = out.published.iter().find_map(|p| {
            if let StepParameter::MoveStack(v) = p { Some(v.clone()) } else { None }
        }).unwrap();
        assert_eq!(remaining, vec![sq2]);
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepInitMoving::new("end".into());
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn gaze_victim_causes_next_step_and_sets_gaze_action() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.gaze_victim_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.acting_player.player_action, Some(ffb_model::enums::PlayerAction::Gaze));
    }

    // ── handle_command dispatch tests ────────────────────────────────────────

    /// Java bb2025 StepInitMoving CLIENT_MOVE :172 stores the command's ballAndChainRrSetting and
    /// executeStep :339 publishes it (to StepMoveBallAndChain) with the move.
    #[test]
    fn a_gui_move_carries_its_ball_and_chain_re_roll_setting() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::MoveWithBallAndChainRr {
            path: vec![FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5)], setting: "ALWAYS".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(step.ball_and_chain_rr_setting.as_deref(), Some("ALWAYS"));
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::BallAndChainRrSetting(Some(s)) if s == "ALWAYS")), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "the move itself runs as an ordinary CLIENT_MOVE");
    }

    #[test]
    fn handle_command_move_sets_move_stack_and_executes() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        let path = vec![FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5)];
        let action = crate::action::Action::Move { path };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // execute_step processes move_stack → NextStep
        assert_eq!(out.action, StepAction::NextStep);
        let has_coord_to = out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_)));
        assert!(has_coord_to, "CoordinateTo should be published after Move command");
    }

    /// Java bb2025 StepInitMoving.java:147-157: CLIENT_BLITZ_MOVE publishes MOVE_START and takes
    /// the command's squares as the move stack only while none is held; the step then moves
    /// along the stack it holds.
    #[test]
    fn blitz_move_command_publishes_start_and_keeps_a_held_stack() {
        use ffb_model::types::FieldCoordinate;
        let setup = || {
            let mut game = make_game();
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::BlitzMove);
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game
        };
        let first_square = |out: &StepOutcome| out.published.iter().find_map(|p| match p {
            StepParameter::CoordinateTo(c) => Some(*c),
            _ => None,
        });

        let mut game = setup();
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::BlitzMove { path: vec![FieldCoordinate::new(6, 5)] }, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStart(c) if *c == FieldCoordinate::new(5, 5))));
        assert_eq!(first_square(&out), Some(FieldCoordinate::new(6, 5)), "the command's square is taken");

        let mut game = setup();
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![FieldCoordinate::new(4, 5)];
        let out = step.handle_command(&Action::BlitzMove { path: vec![FieldCoordinate::new(6, 5)] }, &mut game, &mut GameRng::new(0));
        assert_eq!(first_square(&out), Some(FieldCoordinate::new(4, 5)), "a held stack is kept");
    }

    #[test]
    fn handle_command_end_turn_goes_to_label() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&crate::action::Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn handle_command_block_on_blitz_move_dispatches_blitz() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.acting_player.has_blocked = false;
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::Block { defender_id: "def1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        let has_dispatch = out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Blitz))));
        assert!(has_dispatch, "should publish DispatchPlayerAction(Blitz)");
    }

    #[test]
    fn handle_command_block_not_dispatched_when_already_blocked() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.acting_player.has_blocked = true;
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::Block { defender_id: "def1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // Falls through to execute_step → cont (empty move_stack)
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn handle_command_foul_on_foul_move_dispatches_foul() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::FoulMove);
        game.acting_player.has_fouled = false;
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::Foul { target_id: "def1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        let has_dispatch = out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Foul))));
        assert!(has_dispatch, "should publish DispatchPlayerAction(Foul)");
    }

    #[test]
    fn handle_command_pass_on_pass_move_dispatches_pass() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::PassMove);
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::Pass { coord: FieldCoordinate::new(10, 10) };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        let has_dispatch = out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Pass))));
        assert!(has_dispatch, "should publish DispatchPlayerAction(Pass)");
    }

    /// Java mixed StepInitPassing CLIENT_PASS :125-139 runs for a Hail Mary as for any pass: the
    /// pass coordinate, the thrower and the thrower action (the acting player's, HAIL_MARY_PASS)
    /// are set from the command (bb2025 StepInitMoving :214-216 dispatches it). FUMBBL replay
    /// 1963617, tape command 535.
    #[test]
    fn handle_command_hail_mary_pass_sets_the_pass_coordinate_and_thrower() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::HailMaryPass);
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::Pass { coord: FieldCoordinate::new(20, 1) };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::HailMaryPass)))));
        assert_eq!(game.pass_coordinate, Some(FieldCoordinate::new(20, 1)));
        assert_eq!(game.thrower_id, game.acting_player.player_id);
        assert_eq!(game.thrower_action, Some(PlayerAction::HailMaryPass));
    }

    #[test]
    fn handle_command_gaze_sets_victim_and_executes() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::HypnoticGaze { target_id: "victim1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // execute_step with gaze_victim_id set → NextStep
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.gaze_victim_id.as_deref(), Some("victim1"));
    }

    /// n341 (e5bfba150): with no movement and no rush left the next square has no server move
    /// square, so the move ends with an empty MOVE_STACK from MOVE_NEEDS_SERVER_MOVE_SQUARE on
    /// (StepInitMoving.java:364-375 at 1121; upstream RushLimitTest); 3.2.0 takes the square.
    #[test]
    fn a_square_beyond_the_rush_limit_ends_the_move_from_the_switch_on() {
        use ffb_model::enums::{PlayerState, PS_MOVING};
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, rejected) in [("base", false), ("0909", false), ("1121", true)] {
            let mut game = make_game();
            game.server_revision = ServerRevision::at(rev).unwrap();
            game.home_playing = true;
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "runner".into(), movement: 1, strength: 3, agility: 3, passing: 5, armour: 8,
                ..Default::default() });
            game.field_model.set_player_coordinate("runner", FieldCoordinate::new(13, 7));
            game.field_model.set_player_state("runner", PlayerState::new(PS_MOVING));
            game.acting_player.set_player("runner".into(), PlayerAction::Move);
            game.acting_player.current_move = 3;
            let mut step = StepInitMoving::new("end".into());
            step.move_stack = vec![FieldCoordinate::new(14, 7)];
            let out = step.start(&mut game, &mut GameRng::new(0));
            let empty_stack = out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(v) if v.is_empty()));
            assert_eq!(out.action == StepAction::GotoLabel && empty_stack, rejected, "{rev}");
            assert_eq!(game.acting_player.took_square, !rejected, "{rev}");
        }
    }

    #[test]
    fn move_to_dodge_square_sets_dodging_flag() {
        use ffb_model::types::MoveSquare;
        let mut game = make_game();
        let dodge_coord = FieldCoordinate::new(5, 5);
        // Register as a dodging move square (minimum_roll_dodge > 0)
        game.field_model.add_move_square(MoveSquare::new(dodge_coord, 3, 0));
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![dodge_coord];
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.dodging, "actingPlayer.setDodging should be true");
        assert!(!game.acting_player.goes_for_it, "setGoingForIt should be false");
    }

    #[test]
    fn move_to_gfi_square_sets_goes_for_it_flag() {
        use ffb_model::types::MoveSquare;
        let mut game = make_game();
        let gfi_coord = FieldCoordinate::new(6, 5);
        game.field_model.add_move_square(MoveSquare::new(gfi_coord, 0, 2));
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![gfi_coord];
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.dodging, "setDodging should be false for GFI square");
        assert!(game.acting_player.goes_for_it, "setGoingForIt should be true");
    }

    #[test]
    fn move_to_unknown_square_clears_dodging_and_goes_for_it() {
        let mut game = make_game();
        // No move square registered for this coord
        let coord = FieldCoordinate::new(7, 5);
        game.acting_player.dodging = true;
        game.acting_player.goes_for_it = true;
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![coord];
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.dodging, "unknown square clears dodging");
        assert!(!game.acting_player.goes_for_it, "unknown square clears goes_for_it");
    }

    #[test]
    fn dodge_square_not_set_when_jumping() {
        use ffb_model::types::MoveSquare;
        let mut game = make_game();
        let dodge_coord = FieldCoordinate::new(5, 5);
        game.field_model.add_move_square(MoveSquare::new(dodge_coord, 3, 0));
        game.acting_player.jumping = true;
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![dodge_coord];
        step.start(&mut game, &mut GameRng::new(0));
        // Java: setDodging(moveSquare.isDodging() && !actingPlayer.isJumping()) → false when jumping
        assert!(!game.acting_player.dodging, "dodging suppressed while jumping");
    }

    #[test]
    fn declare_jump_sets_jumping_and_keeps_the_declared_action() {
        // BACKLOG E12, written FROM Java's `StepInitSelecting`/`StepInitMoving`
        // CLIENT_ACTING_PLAYER arm: a command naming the player who is ALREADY acting reaches
        // `UtilServerSteps.changePlayerAction(this, id, playerAction, isJumping())`, which sets
        // `ActingPlayer.jumping` and re-runs `updateMoveSquares(gameState, true)`. It must NOT
        // change the declared action — the client re-sends the one already in force, so a
        // BLITZ_MOVE stays a BLITZ_MOVE.
        use ffb_model::enums::{PlayerState, PS_MOVING};
        let mut game = make_game();
        let pid = "home_01".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            movement: 7, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_MOVING).change_active(true));
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);

        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::DeclareJump, &mut game, &mut GameRng::new(0));
        assert!(game.acting_player.jumping, "the declaration sets the jumping flag");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::BlitzMove),
            "the declared action is re-asserted, not downgraded to MOVE");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Move { .. })),
            "the step waits again with a fresh move prompt, now over the jump squares");
    }

    fn acting_mover(action: PlayerAction) -> (Game, String) {
        use ffb_model::enums::{PlayerState, PS_MOVING};
        let mut game = make_game();
        let pid = "home_01".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            movement: 7, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_MOVING).change_active(true));
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(action);
        (game, pid)
    }

    /// 3.2.0 bb2025 StepInitMoving CLIENT_MOVE :167-175: the path is taken whole, a first square
    /// two away included (the move goes there).
    #[test]
    fn base_a_move_path_is_taken_whole() {
        let (mut game, _) = acting_mover(PlayerAction::Move);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::Move { path: vec![FieldCoordinate::new(14, 7), FieldCoordinate::new(15, 7)] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(c) if *c == FieldCoordinate::new(14, 7))));
    }

    /// Upstream 0909 StepInitMoving :167-176 + trimUnsafeMoveStack + e9cb1348a executeStep
    /// :404-407: a first square two away (no flagged jump) empties the path and the step goes to
    /// its end label; a roll-free path is still moved.
    #[test]
    fn trim_unsafe_move_stack_ends_the_move_on_an_emptied_path() {
        let (mut game, _) = acting_mover(PlayerAction::Move);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::Move { path: vec![FieldCoordinate::new(14, 7), FieldCoordinate::new(15, 7)] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))));
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::Move { path: vec![FieldCoordinate::new(13, 7), FieldCoordinate::new(14, 7)] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.move_stack, vec![FieldCoordinate::new(14, 7)]);
    }

    #[test]
    fn an_acting_player_command_changes_the_action_and_the_jump_flag() {
        // Java :239-258 CLIENT_ACTING_PLAYER with a playerId:
        // `UtilServerSteps.changePlayerAction(this, id, action, isJumping())`, EXECUTE_STEP.
        let (mut game, pid) = acting_mover(PlayerAction::PassMove);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::ChangePlayerAction { player_id: pid.clone(), player_action: PlayerAction::Pass, jumping: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Pass));
        assert!(!game.acting_player.jumping);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(_))),
            "only PUNT dispatches from this arm");

        let (mut game, pid) = acting_mover(PlayerAction::Move);
        let mut step = StepInitMoving::new("end".into());
        step.handle_command(
            &Action::ChangePlayerAction { player_id: pid, player_action: PlayerAction::Move, jumping: true },
            &mut game, &mut GameRng::new(0));
        assert!(game.acting_player.jumping, "the command's jumping flag is taken");
    }

    #[test]
    fn an_acting_player_command_with_punt_dispatches_the_punt() {
        // Java: `case PUNT: commandStatus = dispatchPlayerAction(actingPlayer.getPlayerAction());`
        let (mut game, pid) = acting_mover(PlayerAction::PuntMove);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::ChangePlayerAction { player_id: pid, player_action: PlayerAction::Punt, jumping: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Punt));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Punt)))));
    }

    #[test]
    fn an_acting_player_command_with_putrid_regurgitation_blitz_clears_the_target_selection() {
        // Java: `case PUTRID_REGURGITATION_BLITZ: game.getFieldModel().setTargetSelectionState(null);`
        let (mut game, pid) = acting_mover(PlayerAction::BlitzMove);
        game.field_model.target_selection_state =
            Some(ffb_model::model::target_selection_state::TargetSelectionState::new("away_01"));
        let mut step = StepInitMoving::new("end".into());
        step.handle_command(
            &Action::ChangePlayerAction {
                player_id: pid, player_action: PlayerAction::PutridRegurgitationBlitz, jumping: false },
            &mut game, &mut GameRng::new(0));
        assert!(game.field_model.target_selection_state.is_none());
    }

    #[test]
    fn a_move_publishes_the_square_it_started_from() {
        // The other half of the same Java line, in `StepInitMoving`'s CLIENT_MOVE arm:
        // `publishParameter(new StepParameter(MOVE_START, fetchFromSquare(moveCommand, ...)))`.
        // `StepJump` builds its `JumpContext` from that square, so without it the jump's
        // tackle-zone modifier is counted at the LANDING square alone.
        use ffb_model::enums::{PlayerState, PS_MOVING};
        let mut game = make_game();
        let pid = "home_01".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            movement: 7, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        let from = FieldCoordinate::new(12, 7);
        game.field_model.set_player_coordinate(&pid, from);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_MOVING).change_active(true));
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);

        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![FieldCoordinate::new(13, 7)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStart(c) if *c == from)),
            "MOVE_START must carry the pre-move square, got {:?}", out.published);
    }

    #[test]
    fn use_fumblerooskie_adds_report_and_sets_pending_when_moving_and_carrying_ball() {
        // Java: playerAction.allowsFumblerooskie() (isMoving()) && UtilPlayer.hasBall(game, player)
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::UseSkill { skill_id: SkillId::Fumblerooskie, use_skill: true };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::FUMBLEROOSKIE),
            "expected FUMBLEROOSKIE report when moving and carrying the ball"
        );
        assert!(game.field_model.ball_moving, "ball should be set moving");
        assert!(game.acting_player.is_fumblerooskie_pending(), "fumblerooskie_pending should be set");
        // Java leaves the step parked (UNHANDLED_COMMAND); the agent must be asked for the move
        // again, or the driver waits on a prompt nothing raised (BACKLOG §K item 6).
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::Move { .. })),
            "the move prompt is re-emitted: {:?}", out.prompt);
    }

    #[test]
    fn use_fumblerooskie_is_noop_without_ball() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::UseSkill { skill_id: SkillId::Fumblerooskie, use_skill: true };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::FUMBLEROOSKIE));
        assert!(!game.acting_player.is_fumblerooskie_pending());
    }

    #[test]
    fn use_skill_non_block_die_does_not_add_report() {
        // Dodge does NOT have CAN_ADD_BLOCK_DIE -- no report should be added
        use ffb_model::enums::SkillId;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::UseSkill { skill_id: SkillId::Dodge, use_skill: true };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::SKILL_USE), "non-block-die UseSkill should not add report");
    }

    #[test]
    fn use_skill_false_does_not_add_report() {
        // use_skill: false -- no report should be added regardless of skill
        use ffb_model::enums::SkillId;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::UseSkill { skill_id: SkillId::Block, use_skill: false };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::SKILL_USE), "use_skill: false should not add report");
    }

    /// Java StepInitMoving.toJsonValue (:406-415) writes the six keys; initFrom (:418-428) reads
    /// them back.
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitMoving::new("END_SELECTING".into());
        step.move_stack = vec![FieldCoordinate::new(5, 3), FieldCoordinate::new(6, 4)];
        step.gaze_victim_id = Some("a1".into());
        step.end_turn = true;
        step.end_player_action = true;
        step.ball_and_chain_rr_setting = Some("ALWAYS".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["moveStack"], serde_json::json!([[5, 3], [6, 4]]));
        assert_eq!(obj["gazeVictimId"], "a1");
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["ballAndChainReRollSetting"], "ALWAYS");

        let mut back = StepInitMoving::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.move_stack, step.move_stack);
        assert_eq!(back.gaze_victim_id.as_deref(), Some("a1"));
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.ball_and_chain_rr_setting.as_deref(), Some("ALWAYS"));

        // an empty move stack is Java's null array
        let mut obj = serde_json::Map::new();
        StepInitMoving::new("END_SELECTING".into()).json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["moveStack"].is_null() && obj["gazeVictimId"].is_null());
    }
}
