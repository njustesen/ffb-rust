use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepAction};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2016::KickTeamMate;
use crate::step::generator::bb2016::kick_team_mate::KickTeamMateParams;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.move.StepInitMoving.
///
/// Initialises the move sequence. Handles client move commands and dispatches
/// player actions.
///
/// Init params: GOTO_LABEL_ON_END (mandatory), GAZE_VICTIM_ID (optional),
///              MOVE_STACK (optional).
///
/// On start/execute:
/// - fEndTurn → publish END_TURN + GOTO_LABEL_ON_END
/// - fEndPlayerAction → publish END_PLAYER_ACTION + GOTO_LABEL_ON_END
/// - fGazeVictimId → setDefenderId + setPlayerAction(GAZE) + NEXT_STEP
/// - fKickedPlayerId → push KickTeamMate sequence + publish KICKED_PLAYER_ID + NR_OF_DICE + NEXT_STEP
/// - fMoveStack provided → publish COORDINATE_FROM / COORDINATE_TO / MOVE_STACK (shifted),
///   set dodging/goingForIt/hasMoved, update turnStarted, NEXT_STEP
///
/// no-op: UtilServerPlayerMove.isValidMove check — headless engine trusts agent-provided paths.
pub struct StepInitMoving {
    /// Java: fGotoLabelOnEnd (init param)
    pub goto_label_on_end: String,
    /// Java: fMoveStack
    pub move_stack: Vec<FieldCoordinate>,
    /// Java: fGazeVictimId
    pub gaze_victim_id: Option<String>,
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: fKickedPlayerId
    pub kicked_player_id: Option<String>,
    /// Java: fNumDice
    pub num_dice: i32,
}

impl StepInitMoving {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            move_stack: Vec::new(),
            gaze_victim_id: None,
            end_turn: false,
            end_player_action: false,
            kicked_player_id: None,
            num_dice: 0,
        }
    }
}

impl Default for StepInitMoving {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepInitMoving {
    fn id(&self) -> StepId { StepId::InitMoving }

    /// Java `bb2016.move.StepInitMoving.toJsonValue` (:318-326): GOTO_LABEL_ON_END, MOVE_STACK
    /// (null until set; Rust keeps an empty vector), GAZE_VICTIM_ID, END_TURN, END_PLAYER_ACTION.
    /// fKickedPlayerId and fNumDice are not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("moveStack".into(), if self.move_stack.is_empty() { serde_json::Value::Null }
            else { step_json::coordinates(&self.move_stack) });
        obj.insert("gazeVictimId".into(), self.gaze_victim_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
    }

    /// Java `initFrom` (:329-338), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.move_stack = j.coordinates("moveStack");
        self.gaze_victim_id = j.opt_str("gazeVictimId");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Upstream dbf7c0891 (§U1.5 BLOCK_COMMAND_VALIDATOR): CLIENT_BLOCK naming the acting
        // player is unhandled.
        if crate::step::block_command_validator::BlockCommandValidator::refuses(game, action) {
            return StepOutcome::cont();
        }
        let player_action = game.acting_player.player_action;
        match action {
            Action::Move { path } if !path.is_empty() => {
                // A ROOTED player cannot take the first step of a MOVE.
                //
                // Java routes the FIRST move command of a `*_MOVE` activation through
                // `bb2016.move.StepInitSelecting`, whose CLIENT_MOVE arm sets
                // `fDispatchPlayerAction = PlayerAction.MOVE` — it does NOT re-use the declared
                // HAND_OVER_MOVE / PASS_MOVE / THROW_TEAM_MATE_MOVE. `bb2016.move.StepEndSelecting`
                // then runs `case MOVE: if (isRooted()) { endGenerator.pushSequence(endParams); break; }`
                // BEFORE the fall-through that pushes the Move sequence, so the activation ENDS: no
                // move, no `turnData.setHandOverUsed(true)` (that lives in StepInitMoving.executeStep,
                // which never runs), and since `actingPlayer.hasActed()` stays false
                // `UtilActingPlayer.changeActingPlayer` leaves the player STANDING and ACTIVE.
                //
                // Rust pushes the Move sequence at declaration time and raises the move prompt from
                // here, so this arm is where that first command lands; `!has_moved` is what makes it
                // the command Java hands to StepInitSelecting rather than to StepInitMoving (which
                // has no rooted guard).
                if !game.acting_player.has_moved
                    && game.acting_player.player_id.as_deref()
                        .and_then(|id| game.field_model.player_state(id))
                        .map(|ps| ps.is_rooted())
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
                // (slann bb2020 seed 17: Rust target 4, Java 5). Unreachable before the agent
                // could declare a jump - `StepGoForIt`'s only other reader gates on `jumping` too.
                let move_start = game.acting_player.player_id.clone()
                    .and_then(|pid| game.field_model.player_coordinate(&pid));
                if self.move_stack.is_empty() {
                    // Java: UtilServerPlayerMove.fetchMoveStack(moveCommand) -> fMoveStack
                    self.move_stack = path.clone();
                    let out = self.execute_step(game, rng);
                    return match move_start {
                        Some(c) => out.publish(StepParameter::MoveStart(c)),
                        None => out,
                    };
                }
            }
            Action::BlitzMove { path } => {
                // Java bb2016 StepInitMoving.java:139-148: CLIENT_BLITZ_MOVE publishes MOVE_STACK
                // only for a valid move (`isValidMove`, false for an empty path:
                // UtilServerPlayerMove.java:55-58) and while no move stack is held
                // (`!ArrayTool.isProvided(fMoveStack)`); bb2016 publishes no MOVE_START for it.
                if !path.is_empty() && self.move_stack.is_empty() {
                    self.move_stack = path.clone();
                    return self.execute_step(game, rng);
                }
            }
            // The GUI's CLIENT_BLOCK with a flag set (Chainsaw, Stab, ...) decodes to BlockKind;
            // Java's arm reads no flag here.
            Action::Block { .. } | Action::BlockKind { .. } => {
                // Java bb2016 StepInitMoving.java:161-167: BLITZ_MOVE + !hasBlocked →
                // dispatchPlayerAction(BLITZ); there is no move-stack condition.
                if player_action == Some(PlayerAction::BlitzMove)
                    && !game.acting_player.has_blocked
                {
                    return self.dispatch_player_action(PlayerAction::Blitz);
                }
            }
            // FoulWithChainsaw: the GUI's CLIENT_FOUL with Chainsaw set; bb2016 :168-174 reads no flag.
            Action::Foul { .. } | Action::FoulWithChainsaw { .. } => {
                if player_action == Some(PlayerAction::FoulMove)
                    && !game.acting_player.has_fouled
                    && self.move_stack.is_empty()
                {
                    return self.dispatch_player_action(PlayerAction::Foul);
                }
            }
            Action::HandOff { receiver_id } => {
                if player_action == Some(PlayerAction::HandOverMove)
                    || player_action == Some(PlayerAction::HandOver)
                {
                    // Java records the thrower and the target square from CLIENT_HAND_OVER inside
                    // StepInitPassing; Rust sees the command HERE instead, so the state has to be
                    // set here or `StepInitPassing` finds `thrower_id`/`thrower_action` unset,
                    // parks with a bare `cont()` and no prompt, and the game stops outright. The
                    // bb2025 twin has carried this since it was written; bb2016's arm dispatched
                    // the action and set none of it. Unreachable until ITER58 let a bb2016 give
                    // have a movement phase at all -- after which 82 of bb2016's 87 reds were this
                    // one stall.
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
            Action::Pass { coord } => {
                // Exactly the hand-over's problem one arm down (ITER59): Java's CLIENT_PASS sets
                // the pass coordinate, derives the catcher from that square and takes the thrower
                // from the acting player, all inside StepInitPassing. Rust sees the command here,
                // so without setting them that step finds `thrower_id`/`thrower_action` unset,
                // parks with no prompt, and the game stops mid-drive. Ported from the bb2025 twin,
                // which has always done it.
                //
                // HAIL_MARY_PASS too: bb2016 StepInitPassing :118-135 sets the same four for it
                // (thrower action = the acting player's, HAIL_MARY_PASS), as bb2025 and bb2020
                // do here (FUMBBL bb2020 1875810 command 652 parked without them).
                let catcher = game.field_model.player_at(*coord).cloned();
                match player_action {
                    Some(PlayerAction::PassMove) | Some(PlayerAction::Pass) => {
                        game.pass_coordinate = Some(*coord);
                        game.thrower_id = game.acting_player.player_id.clone();
                        game.thrower_action = Some(PlayerAction::Pass);
                        return self
                            .dispatch_player_action(PlayerAction::Pass)
                            .publish(StepParameter::CatcherId(catcher));
                    }
                    Some(PlayerAction::HailMaryPass) => {
                        game.pass_coordinate = Some(*coord);
                        game.thrower_id = game.acting_player.player_id.clone();
                        game.thrower_action = Some(PlayerAction::HailMaryPass);
                        return self
                            .dispatch_player_action(PlayerAction::HailMaryPass)
                            .publish(StepParameter::CatcherId(catcher));
                    }
                    _ => {}
                }
            }
            Action::ThrowTeamMate { .. } => {
                if player_action == Some(PlayerAction::ThrowTeamMateMove) && self.move_stack.is_empty() {
                    return self.dispatch_player_action(PlayerAction::ThrowTeamMate);
                }
            }
            // Java bb2016 StepInitMoving CLIENT_THROW_TEAM_MATE (:195-200) as the GUI sends it:
            // a THROW_TEAM_MATE_MOVE player dispatches THROW_TEAM_MATE.
            Action::ThrowTeamMateCommand { .. } => {
                if player_action == Some(PlayerAction::ThrowTeamMateMove) {
                    return self.dispatch_player_action(PlayerAction::ThrowTeamMate);
                }
            }
            Action::KickTeamMate { player_id, coord: _ } => {
                if player_action == Some(PlayerAction::KickTeamMateMove) && self.move_stack.is_empty() {
                    self.kicked_player_id = Some(player_id.clone());
                    // Java: fNumDice = kickTeamMateCommand.getNumDice()
                    return self.execute_step(game, rng);
                }
            }
            Action::HypnoticGaze { target_id } => {
                // Java: CLIENT_GAZE → fGazeVictimId = victimId, EXECUTE_STEP
                self.gaze_victim_id = Some(target_id.clone());
                return self.execute_step(game, rng);
            }
            // Java bb2016 StepInitMoving.handleCommand() has no CLIENT_USE_FUMBLEROOSKIE or
            // CLIENT_USE_SKILL cases (those only exist in the bb2025 StepInitMoving) — unhandled here.
            // Java: CLIENT_ACTING_PLAYER with no playerId (deselect) → fEndPlayerAction = true, EXECUTE_STEP
            Action::EndPlayerAction => {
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
            // Java bb2016 StepInitMoving CLIENT_ACTING_PLAYER (:218-227) as a GUI coach sends it:
            // a player id → `changePlayerAction(id, action, isJumping())`, then EXECUTE_STEP.
            Action::ChangePlayerAction { player_id, player_action: pa, jumping } => {
                crate::step::util_server_steps::change_player_action(game, player_id, *pa, *jumping);
                return self.execute_step(game, rng);
            }

            Action::EndTurn => {
                self.end_turn = true;
                return self.execute_step(game, rng);
            }
            _ => {}
        }
        // Unrecognized/guard-failed command: re-derive via execute_step (not a bare
        // `StepOutcome::cont()`) so the Move prompt is re-attached — bb2020/bb2025's
        // `handle_command` already falls through to `execute_step` here; bb2016 didn't,
        // which would otherwise silently clear the pending prompt.
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::MoveStack(v) => { self.move_stack = v.clone(); true }
            StepParameter::GazeVictimId(v) => { self.gaze_victim_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepInitMoving {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let label = self.goto_label_on_end.clone();

        if self.end_turn {
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndTurn(true));
        }

        if self.end_player_action {
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndPlayerAction(true));
        }

        if let Some(ref victim_id) = self.gaze_victim_id.clone() {
            // Java: game.setDefenderId(fGazeVictimId)
            game.defender_id = Some(victim_id.clone());
            game.acting_player.player_action = Some(PlayerAction::Gaze);
            return StepOutcome::next();
        }

        if let Some(ref kicked_id) = self.kicked_player_id.clone() {
            // Java: new KickTeamMate.SequenceParams(getGameState(), fNumDice, fKickedPlayerId)
            let seq = KickTeamMate::build_sequence(&KickTeamMateParams {
                kicked_player_id: Some(kicked_id.clone()),
                num_dice: self.num_dice,
            });
            return StepOutcome::next()
                .push_seq(seq)
                .publish(StepParameter::KickedPlayerId(Some(kicked_id.clone())))
                .publish(StepParameter::NrOfDice(self.num_dice));
        }

        if !self.move_stack.is_empty() {
            // Java: coordinateTo = fMoveStack[0]; newMoveStack = fMoveStack[1..]
            let coordinate_to = self.move_stack[0];
            let new_move_stack: Vec<FieldCoordinate> = self.move_stack[1..].to_vec();

            // Only proceed if coordinateTo is on the field
            if FieldCoordinateBounds::FIELD.is_in_bounds(coordinate_to) {
                let coordinate_from = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.field_model.player_coordinate(id))
                    .unwrap_or(FieldCoordinate::new(0, 0));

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
                game.acting_player.has_moved = true;

                game.turn_data_mut().turn_started = true;

                match game.acting_player.player_action {
                    Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickTeamMateMove) => {
                        game.turn_data_mut().blitz_used = true;
                    }
                    Some(PlayerAction::FoulMove) => {
                        game.turn_data_mut().foul_used = true;
                    }
                    Some(PlayerAction::HandOverMove) => {
                        game.turn_data_mut().hand_over_used = true;
                    }
                    Some(PlayerAction::PassMove) | Some(PlayerAction::ThrowTeamMateMove) => {
                        game.turn_data_mut().pass_used = true;
                    }
                    _ => {}
                }

                game.concession_possible = false;

                return StepOutcome::next()
                    .publish(StepParameter::MoveStack(new_move_stack))
                    .publish(StepParameter::CoordinateFrom(Some(coordinate_from)))
                    .publish(StepParameter::CoordinateTo(coordinate_to));
            }
        }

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

    fn dispatch_player_action(&self, action: PlayerAction) -> StepOutcome {
        // Java: publishParameter(DISPATCH_PLAYER_ACTION, pPlayerAction)
        //       setNextAction(GOTO_LABEL_AND_REPEAT, fGotoLabelOnEnd)
        let label = self.goto_label_on_end.clone();
        StepOutcome {
            action: StepAction::GotoLabelAndRepeat,
            goto_label: Some(label),
            published: vec![StepParameter::DispatchPlayerAction(Some(action))],
            pushes: vec![],
            events: vec![],
            prompt: None,
            clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    /// Java bb2016 StepInitMoving.toJsonValue :318-326, initFrom :329-338.
    #[test]
    fn json_round_trip() {
        let mut step = StepInitMoving::new("END_MOVING".into());
        step.move_stack = vec![FieldCoordinate::new(1, 2), FieldCoordinate::new(3, 4)];
        step.gaze_victim_id = Some("v".into());
        step.end_turn = true;
        step.end_player_action = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endMoving"));
        assert_eq!(obj["moveStack"], serde_json::json!([[1, 2], [3, 4]]));
        assert_eq!(obj["gazeVictimId"], serde_json::json!("v"));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        let mut back = StepInitMoving::new(String::new());
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.goto_label_on_end, "END_MOVING");
        assert_eq!(back.move_stack, step.move_stack);
        assert_eq!(back.gaze_victim_id.as_deref(), Some("v"));
        assert!(back.end_turn && back.end_player_action);
        let mut obj = serde_json::Map::new();
        StepInitMoving::new(String::new()).json_fields(Rules::Bb2016, &mut obj);
        assert!(obj["moveStack"].is_null());
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    /// Java bb2016 StepInitPassing :118-135 takes the Hail Mary's CLIENT_PASS as any other: the
    /// pass coordinate, the catcher on it, the thrower and the thrower action (the acting
    /// player's, HAIL_MARY_PASS). Rust takes the command here (bb2020 twin: FUMBBL 1875810 cmd 652).
    #[test]
    fn handle_command_hail_mary_pass_sets_the_thrower_and_the_target() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::HailMaryPass);
        let mut step = StepInitMoving::new("end".into());
        let action = crate::action::Action::Pass { coord: FieldCoordinate::new(23, 8) };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::DispatchPlayerAction(Some(PlayerAction::HailMaryPass)))));
        assert_eq!(game.pass_coordinate, Some(FieldCoordinate::new(23, 8)));
        assert_eq!(game.thrower_id.as_deref(), Some("p1"));
        assert_eq!(game.thrower_action, Some(PlayerAction::HailMaryPass));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(None))));
    }

    /// Java `bb2016/move/StepEndSelecting.dispatchPlayerAction`:
    /// ```java
    /// case MOVE:
    ///   if (game.getFieldModel().getPlayerState(actingPlayer.getPlayer()).isRooted()) {
    ///     endGenerator.pushSequence(endParams);
    ///     break;
    ///   }
    ///   // fall through … HAND_OVER_MOVE … → moveGenerator.pushSequence(...)
    /// ```
    /// The FIRST move command of a `*_MOVE` activation is dispatched as `PlayerAction.MOVE` by
    /// `bb2016/move/StepInitSelecting`'s CLIENT_MOVE arm, so a ROOTED player told to walk ends its
    /// activation: no square, no `setHandOverUsed(true)` (`StepInitMoving.executeStep` never runs),
    /// and `hasActed()` stays false so `changeActingPlayer` keeps the ACTIVE bit.
    #[test]
    fn a_rooted_players_first_move_ends_the_activation() {
        use ffb_model::enums::{PlayerState, PS_MOVING};
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        let pid = "home_01".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            movement: 2, strength: 6, agility: 1, passing: 10, armour: 10,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(13, 8));
        game.field_model.set_player_state(&pid,
            PlayerState::new(PS_MOVING).change_active(true).change_rooted(true));
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::HandOverMove);

        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Move { path: vec![FieldCoordinate::new(13, 9)] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))),
            "a rooted player never takes the square");
        assert!(!game.turn_data_home.hand_over_used,
            "the declared team hand-over is NOT consumed");
        assert!(!game.acting_player.has_moved,
            "hasActed() must stay false so the player keeps its ACTIVE bit");

        // The continuation command (Java: StepInitMoving's own CLIENT_MOVE arm) has no guard.
        game.acting_player.has_moved = true;
        let mut step2 = StepInitMoving::new("end".into());
        let out2 = step2.handle_command(
            &Action::Move { path: vec![FieldCoordinate::new(13, 9)] },
            &mut game, &mut GameRng::new(0));
        assert!(out2.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))));
    }

    /// Java bb2016 StepInitMoving CLIENT_ACTING_PLAYER (:218-227) with a player id:
    /// changePlayerAction(id, action, isJumping()) (UtilActingPlayer: same player, so the action
    /// and the jump flag change), then EXECUTE_STEP.
    #[test]
    fn a_gui_acting_player_command_changes_the_action_in_place() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
        game.acting_player.set_player("p1".into(), PlayerAction::Move);
        let mut step = StepInitMoving::new("end".into());
        step.handle_command(&Action::ChangePlayerAction {
            player_id: "p1".into(), player_action: PlayerAction::BlitzMove, jumping: true,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::BlitzMove));
        assert!(game.acting_player.jumping);
    }

    /// Java bb2016 StepInitMoving CLIENT_THROW_TEAM_MATE (:195-200): a THROW_TEAM_MATE_MOVE
    /// player dispatches THROW_TEAM_MATE (GOTO_LABEL_AND_REPEAT, :309-313); any other action
    /// leaves the command unhandled.
    #[test]
    fn a_gui_throw_team_mate_command_dispatches_from_a_ttm_move() {
        let cmd = Action::ThrowTeamMateCommand { thrown_player_id: Some("t".into()), target_coordinate: None, kicked: false };
        let mut game = make_game();
        game.acting_player.set_player("p1".into(), PlayerAction::ThrowTeamMateMove);
        let out = StepInitMoving::new("end".into()).handle_command(&cmd, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabelAndRepeat);
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::DispatchPlayerAction(Some(PlayerAction::ThrowTeamMate)))));
        let mut game = make_game();
        game.acting_player.set_player("p1".into(), PlayerAction::Move);
        let out = StepInitMoving::new("end".into()).handle_command(&cmd, &mut game, &mut GameRng::new(0));
        assert_ne!(out.action, StepAction::GotoLabelAndRepeat);
    }

    /// A give arriving mid-move must leave `StepInitPassing` everything it needs.
    ///
    /// That step opens with `if game.thrower_id.is_none() || game.thrower_action.is_none()` and
    /// parks on a bare `cont()` — no prompt — when either is unset, which stops the game outright
    /// rather than failing. Java sets both from `CLIENT_HAND_OVER` inside `StepInitPassing`; Rust
    /// sees the command here, so this arm has to set them. The bb2025 twin always did; bb2016's
    /// dispatched the action and set nothing, and once ITER58 gave a bb2016 give a movement phase
    /// at all, **82 of bb2016's 87 remaining reds were this single stall**.
    #[test]
    fn hand_off_during_a_move_sets_up_the_passing_step() {
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        for (id, nr, x, y) in [("p1", 1, 10, 7), ("p2", 2, 11, 7)] {
            game.team_home.players.push(ffb_model::model::player::Player {
                id: id.into(), name: id.into(), nr, position_id: "pos".into(),
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                ..Default::default()
            });
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
        }
        game.home_playing = true;
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::HandOverMove);

        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::HandOff { receiver_id: "p2".into() },
            &mut game,
            &mut GameRng::new(0),
        );

        assert_eq!(game.thrower_id.as_deref(), Some("p1"), "the thrower is the acting player");
        assert_eq!(game.thrower_action, Some(PlayerAction::HandOver));
        assert_eq!(
            game.pass_coordinate,
            Some(FieldCoordinate::new(11, 7)),
            "the target square is the RECEIVER's, not the thrower's"
        );
        assert!(
            out.published.iter().any(|p| matches!(
                p,
                StepParameter::CatcherId(Some(id)) if id == "p2"
            )),
            "the catcher must be published for the passing step"
        );
    }

    /// The same for a PASS thrown mid-move — the sibling arm, and the same defect.
    ///
    /// ITER59 fixed the give and predicted this one from the code; ITER60's stall census measured
    /// it before touching it (two of bb2016's twelve remaining stalls ended on `Pass`). A pass
    /// takes its catcher from the target SQUARE rather than from a receiver id, which is the only
    /// difference.
    #[test]
    fn pass_during_a_move_sets_up_the_passing_step() {
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        for (id, nr, x, y) in [("p1", 1, 10, 7), ("p2", 2, 14, 7)] {
            game.team_home.players.push(ffb_model::model::player::Player {
                id: id.into(), name: id.into(), nr, position_id: "pos".into(),
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                ..Default::default()
            });
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
        }
        game.home_playing = true;
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::PassMove);

        let target = FieldCoordinate::new(14, 7);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(
            &Action::Pass { coord: target },
            &mut game,
            &mut GameRng::new(0),
        );

        assert_eq!(game.thrower_id.as_deref(), Some("p1"));
        assert_eq!(game.thrower_action, Some(PlayerAction::Pass));
        assert_eq!(game.pass_coordinate, Some(target));
        assert!(
            out.published.iter().any(|p| matches!(
                p,
                StepParameter::CatcherId(Some(id)) if id == "p2"
            )),
            "the catcher is whoever stands on the target square"
        );
    }

    #[test]
    fn start_with_no_move_stack_waits_for_command() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitMoving::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn end_turn_publishes_and_gotos_label() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn end_player_action_publishes_and_gotos_label() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn gaze_victim_sets_defender_and_returns_next_step() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.gaze_victim_id = Some("victim".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.defender_id.as_deref(), Some("victim"));
    }

    #[test]
    fn move_stack_with_one_coord_publishes_from_to() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![FieldCoordinate::new(6, 5)];
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(_))));
    }

    #[test]
    fn move_stack_is_shifted_when_published() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepInitMoving::new("end".into());
        let remaining = FieldCoordinate::new(7, 5);
        step.move_stack = vec![FieldCoordinate::new(6, 5), remaining];
        let out = step.start(&mut game, &mut GameRng::new(0));
        let stack_param = out.published.iter().find(|p| matches!(p, StepParameter::MoveStack(_)));
        if let Some(StepParameter::MoveStack(s)) = stack_param {
            assert_eq!(s.len(), 1);
            assert_eq!(s[0], remaining);
        } else {
            panic!("MoveStack not published");
        }
    }

    #[test]
    fn set_parameter_move_stack_accepted() {
        let mut step = StepInitMoving::new("end".into());
        let stack = vec![FieldCoordinate::new(5, 5)];
        assert!(step.set_parameter(&StepParameter::MoveStack(stack.clone())));
        assert_eq!(step.move_stack, stack);
    }

    #[test]
    fn set_parameter_goto_label_on_end_accepted() {
        let mut step = StepInitMoving::new("old".into());
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("new".into())));
        assert_eq!(step.goto_label_on_end, "new");
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepInitMoving::new("end".into());
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn end_turn_command_publishes_and_gotos() {
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    fn make_game_with_player_at(coord: FieldCoordinate, action: PlayerAction) -> Game {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", coord);
        game.acting_player.player_action = Some(action);
        game
    }

    fn move_step_to(dest: FieldCoordinate, action: PlayerAction) -> (Game, StepOutcome) {
        let from = FieldCoordinate::new(5, 5);
        let mut game = make_game_with_player_at(from, action);
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![dest];
        let out = step.start(&mut game, &mut GameRng::new(0));
        (game, out)
    }

    #[test]
    fn move_sets_turn_started_and_concession_possible_false() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::Move);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().turn_started);
        assert!(!game.concession_possible);
    }

    /// Java bb2016 StepInitMoving.java:139-148: CLIENT_BLITZ_MOVE takes the command's squares as
    /// the move stack only while none is held (`!ArrayTool.isProvided(fMoveStack)`), then executes
    /// the step; with a stack already held the command is not taken.
    #[test]
    fn blitz_move_command_takes_its_squares_only_without_a_held_stack() {
        let dest = FieldCoordinate::new(6, 5);
        let mut game = make_game_with_player_at(FieldCoordinate::new(5, 5), PlayerAction::BlitzMove);
        let mut step = StepInitMoving::new("end".into());
        let out = step.handle_command(&Action::BlitzMove { path: vec![dest] }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "the square was taken and the move runs");
        assert!(game.turn_data().blitz_used);

        let mut game = make_game_with_player_at(FieldCoordinate::new(5, 5), PlayerAction::BlitzMove);
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![FieldCoordinate::new(4, 5)];
        step.handle_command(&Action::BlitzMove { path: vec![dest] }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.move_stack, vec![FieldCoordinate::new(4, 5)], "a held stack is kept");
    }

    #[test]
    fn blitz_move_sets_blitz_used() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::BlitzMove);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().blitz_used);
        assert!(!game.turn_data().foul_used);
        assert!(!game.turn_data().pass_used);
        assert!(!game.turn_data().hand_over_used);
    }

    #[test]
    fn kick_team_mate_move_sets_blitz_used() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::KickTeamMateMove);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().blitz_used);
    }

    #[test]
    fn foul_move_sets_foul_used() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::FoulMove);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().foul_used);
        assert!(!game.turn_data().blitz_used);
        assert!(!game.turn_data().pass_used);
        assert!(!game.turn_data().hand_over_used);
    }

    #[test]
    fn pass_move_sets_pass_used() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::PassMove);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().pass_used);
        assert!(!game.turn_data().blitz_used);
        assert!(!game.turn_data().foul_used);
        assert!(!game.turn_data().hand_over_used);
    }

    #[test]
    fn throw_team_mate_move_sets_pass_used() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::ThrowTeamMateMove);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().pass_used);
    }

    #[test]
    fn hand_over_move_sets_hand_over_used() {
        let dest = FieldCoordinate::new(6, 5);
        let (game, out) = move_step_to(dest, PlayerAction::HandOverMove);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data().hand_over_used);
        assert!(!game.turn_data().blitz_used);
        assert!(!game.turn_data().foul_used);
        assert!(!game.turn_data().pass_used);
    }

    #[test]
    fn move_to_dodge_square_sets_dodging_flag() {
        use ffb_model::types::MoveSquare;
        let dodge_coord = FieldCoordinate::new(6, 5);
        let from = FieldCoordinate::new(5, 5);
        let mut game = make_game_with_player_at(from, PlayerAction::Move);
        game.field_model.add_move_square(MoveSquare::new(dodge_coord, 3, 0));
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![dodge_coord];
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.dodging, "setDodging should be true for dodge square");
        assert!(!game.acting_player.goes_for_it);
    }

    #[test]
    fn move_to_gfi_square_sets_goes_for_it_flag() {
        use ffb_model::types::MoveSquare;
        let gfi_coord = FieldCoordinate::new(6, 5);
        let from = FieldCoordinate::new(5, 5);
        let mut game = make_game_with_player_at(from, PlayerAction::Move);
        game.field_model.add_move_square(MoveSquare::new(gfi_coord, 0, 2));
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![gfi_coord];
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.dodging);
        assert!(game.acting_player.goes_for_it, "setGoingForIt should be true for GFI square");
    }

    #[test]
    fn kicked_player_id_pushes_sequence_with_actual_params() {
        // Java: pushSequence(new KickTeamMate.SequenceParams(getGameState(), fNumDice, fKickedPlayerId))
        // The sub-sequence's InitKickTeamMate step must carry the real kicked_player_id/num_dice,
        // not defaults.
        let mut game = make_game();
        let mut step = StepInitMoving::new("end".into());
        step.kicked_player_id = Some("victim1".into());
        step.num_dice = 2;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "expected KickTeamMate sub-sequence to be pushed");
        let init_step = &out.pushes[0][0];
        assert!(init_step.params.iter().any(|p| matches!(p, StepParameter::KickedPlayerId(Some(id)) if id == "victim1")),
            "InitKickTeamMate step should receive the actual kicked_player_id");
        assert!(init_step.params.iter().any(|p| matches!(p, StepParameter::NrOfDice(2))),
            "InitKickTeamMate step should receive the actual num_dice");
    }

    #[test]
    fn dodge_suppressed_when_jumping() {
        use ffb_model::types::MoveSquare;
        let dodge_coord = FieldCoordinate::new(6, 5);
        let from = FieldCoordinate::new(5, 5);
        let mut game = make_game_with_player_at(from, PlayerAction::Move);
        game.field_model.add_move_square(MoveSquare::new(dodge_coord, 3, 0));
        game.acting_player.jumping = true;
        let mut step = StepInitMoving::new("end".into());
        step.move_stack = vec![dodge_coord];
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.dodging, "dodging suppressed while jumping");
    }
}
