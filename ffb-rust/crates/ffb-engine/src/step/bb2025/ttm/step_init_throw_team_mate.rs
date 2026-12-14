use ffb_model::enums::{PS_PICKED_UP, PS_STANDING, PlayerAction, PlayerState};
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::bb2025::pass_mechanic::PassMechanic as Bb2025PassMechanic;
use ffb_mechanics::pass_mechanic::PassMechanic as PassMechanicTrait;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};
use ffb_model::prompts::agent_prompt::AgentPrompt;

/// Initialises the throw-team-mate sequence.
///
/// Java executeStep logic:
///   if endTurn:
///     publish END_TURN=true, CHECK_FORGO=true
///     GOTO gotoLabelOnEnd
///   else if endPlayerAction:
///     publish END_PLAYER_ACTION=true
///     GOTO gotoLabelOnEnd
///   else:
///     if thrownPlayerId provided:
///       if targetCoordinate provided:
///         game.setPassCoordinate(target)
///         game.fieldModel.setRangeRuler(UtilRangeRuler.createRangeRuler(...))
///         if rangeRuler != null -> NEXT_STEP
///       else (player chosen, no target yet):
///         game.setDefenderId(thrownPlayerId)
///         oldPlayerState = fieldModel.getPlayerState(defender)
///         thrownPlayerState = oldPlayerState.changeBase(PICKED_UP)
///         publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, OLD_DEFENDER_STATE,
///                THROWN_PLAYER_COORDINATE, THROWN_PLAYER_HAS_BALL
///         fieldModel.setPlayerState(defender, thrownPlayerState)
///         changePlayerAction(actingPlayer, KICK_TEAM_MATE or THROW_TEAM_MATE)
///   (implicit) if nothing was done: step waits (Continue) for client commands
///
/// Command handling (Java handleCommand):
///   CLIENT_THROW_TEAM_MATE:
///     if target already known (thrownPlayerId provided): update targetCoordinate -> EXECUTE_STEP
///     else: set thrownPlayerId from command -> EXECUTE_STEP
///   CLIENT_ACTING_PLAYER:
///     if playerId provided: changePlayerAction -> EXECUTE_STEP
///     else: endPlayerAction=true -> EXECUTE_STEP
///   CLIENT_END_TURN:
///     endTurn=true -> EXECUTE_STEP
///
/// Unported utilities:
///   ✓ UtilRangeRuler.createRangeRuler — the ruler object itself is client-side display only, but its
///     null-vs-not-null gate (legal TTM throw distance) is ported via `PassMechanic::find_passing_distance`;
///     an out-of-range target now correctly falls through to `Continue` instead of always advancing.
///   ✓ game.setPassCoordinate / game.setDefenderId / game.getDefender — implemented via `Game`/`FieldModel` fields.
///   ✓ game.fieldModel.setPlayerState / getPlayerState / getPlayerCoordinate — implemented.
///   ✓ UtilServerSteps.changePlayerAction — implemented directly (sets `acting_player.player_action`;
///     the `jumping` flag path in the Java version does not apply to the TTM/KTM case).
///   ✓ coordinate.transform() applied for away-team client commands
///   ✓ PICKED_UP base state
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.ttm.StepInitThrowTeamMate`.
pub struct StepInitThrowTeamMate {
    /// Java: gotoLabelOnEnd (mandatory init param GOTO_LABEL_ON_END)
    pub goto_label_on_end: String,
    /// Java: thrownPlayerId (optional init param THROWN_PLAYER_ID, or from CLIENT_THROW_TEAM_MATE)
    pub thrown_player_id: Option<String>,
    /// Java: targetCoordinate (optional init param, or from CLIENT_THROW_TEAM_MATE)
    pub target_coordinate: Option<FieldCoordinate>,
    /// Java: endTurn (set by CLIENT_END_TURN)
    pub end_turn: bool,
    /// Java: endPlayerAction (set by CLIENT_ACTING_PLAYER with null playerId)
    pub end_player_action: bool,
    /// Java: kicked (optional init param IS_KICKED_PLAYER)
    pub kicked: bool,
}

impl StepInitThrowTeamMate {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            thrown_player_id: None,
            target_coordinate: None,
            end_turn: false,
            end_player_action: false,
            kicked: false,
        }
    }
}

impl Default for StepInitThrowTeamMate {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepInitThrowTeamMate {
    fn id(&self) -> StepId { StepId::InitThrowTeamMate }

    /// Java bb2025 `StepInitThrowTeamMate.toJsonValue` (:181-190): END_TURN, END_PLAYER_ACTION,
    /// THROWN_PLAYER_ID, TARGET_COORDINATE, GOTO_LABEL_ON_END, IS_KICKED_PLAYER.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("targetCoordinate".into(), step_json::coordinate(self.target_coordinate));
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("isKickedPlayer".into(), self.kicked.into());
    }

    /// Java bb2025 `StepInitThrowTeamMate.initFrom` (:193-203).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.target_coordinate = j.coordinate("targetCoordinate");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.kicked = j.bool("isKickedPlayer");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_THROW_TEAM_MATE -> update thrownPlayerId / targetCoordinate -> EXECUTE_STEP
        // Java: CLIENT_ACTING_PLAYER -> endPlayerAction or changePlayerAction -> EXECUTE_STEP
        // Java: CLIENT_END_TURN -> endTurn=true -> EXECUTE_STEP
        match action {
            Action::EndTurn => {
                self.end_turn = true;
            }
            Action::ThrowTeamMate { player_id, coord } => {
                if self.thrown_player_id.is_some() {
                    // target chosen after player; transform if from away-team client
                    let is_home = game.acting_player.player_id.as_deref()
                        .map(|id| game.team_home.player(id).is_some())
                        .unwrap_or(game.home_playing);
                    self.target_coordinate = Some(if is_home { *coord } else { coord.transform() });
                } else {
                    self.thrown_player_id = Some(player_id.clone());
                }
            }
            Action::KickTeamMate { player_id, coord } => {
                if self.thrown_player_id.is_some() {
                    // target chosen after player; transform if from away-team client
                    let is_home = game.acting_player.player_id.as_deref()
                        .map(|id| game.team_home.player(id).is_some())
                        .unwrap_or(game.home_playing);
                    self.target_coordinate = Some(if is_home { *coord } else { coord.transform() });
                } else {
                    self.thrown_player_id = Some(player_id.clone());
                }
            }
            // Java CLIENT_THROW_TEAM_MATE :101-113, as the GUI sends it (the thrown player first,
            // the square in a second command):
            //     if (target != null && StringTool.isProvided(thrownPlayerId)) {
            //         targetCoordinate = game.isHomePlaying() ? target : target.transform();
            //     } else { thrownPlayerId = command.getThrownPlayerId(); targetCoordinate = null; }
            // Upstream 0909 (7cbcc32a2 + 948263e57) CLIENT_THROW_TEAM_MATE :104-120: the square
            // with a known thrown player executes; else a command naming a player takes it unless
            // that player is already PICKED_UP (SKIP_STEP, a duplicate); a command with neither is
            // left UNHANDLED. Only an executed command runs executeStep.
            Action::ThrowTeamMateCommand { thrown_player_id, target_coordinate, .. }
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::TTM_DUPLICATE_GUARD) =>
            {
                let known = self.thrown_player_id.as_deref().is_some_and(|id| !id.is_empty());
                match (target_coordinate, thrown_player_id.as_deref().filter(|id| !id.is_empty())) {
                    (Some(coord), _) if known => {
                        self.target_coordinate = Some(if game.home_playing { *coord } else { coord.transform() });
                    }
                    (_, Some(id)) => {
                        let picked_up = game.field_model.player_state(id)
                            .is_some_and(|s| s.base() == PS_PICKED_UP);
                        if picked_up {
                            return StepOutcome::cont();
                        }
                        self.thrown_player_id = Some(id.to_string());
                        self.target_coordinate = None;
                    }
                    _ => return StepOutcome::cont(),
                }
            }
            Action::ThrowTeamMateCommand { thrown_player_id, target_coordinate, .. } => {
                match target_coordinate {
                    Some(coord) if self.thrown_player_id.as_deref().is_some_and(|id| !id.is_empty()) => {
                        self.target_coordinate = Some(if game.home_playing { *coord } else { coord.transform() });
                    }
                    _ => {
                        self.thrown_player_id = thrown_player_id.clone();
                        self.target_coordinate = None;
                    }
                }
            }
            // Java CLIENT_ACTING_PLAYER :114-123.
            Action::ChangePlayerAction { player_id, player_action, jumping } => {
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT): SKIP_STEP when the action is not
                // available this turn.
                if !crate::util::turn_action_limit_service::TurnActionLimitService::allows(game, Some(player_id), Some(*player_action)) {
                    return StepOutcome::cont();
                }
                crate::step::util_server_steps::change_player_action(game, player_id, *player_action, *jumping);
            }
            Action::EndPlayerAction => {
                self.end_player_action = true;
            }
            Action::SelectPlayer { player_id
} => {
                // CLIENT_ACTING_PLAYER with playerId -> change action (not relevant for random agent)
                let _ = player_id;
            }
            Action::Acknowledge => {
                // CLIENT_ACTING_PLAYER with null playerId -> endPlayerAction
                self.end_player_action = true;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        // Java init(): GOTO_LABEL_ON_END (mandatory), TARGET_COORDINATE, THROWN_PLAYER_ID, IS_KICKED_PLAYER
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::TargetCoordinate(v) => { self.target_coordinate = Some(*v); true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::IsKickedPlayer(v) => { self.kicked = *v; true }
            _ => false,
        }
    }
}

impl StepInitThrowTeamMate {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if self.end_turn {
            // Java: publishParameter(END_TURN, true); publishParameter(CHECK_FORGO, true)
            return StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CheckForgo(true));
        }
        if self.end_player_action {
            return StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndPlayerAction(true));
        }
        if let Some(pid) = &self.thrown_player_id {
            if let Some(target) = &self.target_coordinate {
                // Java: game.setPassCoordinate(target)
                game.pass_coordinate = Some(*target);
                // Java: game.fieldModel.setRangeRuler(UtilRangeRuler.createRangeRuler(game, actingPlayer.getPlayer(), game.getPassCoordinate(), true));
                //       if (rangeRuler != null) NEXT_STEP;  (else: fall through -> implicit CONTINUE, wait for a new target)
                // The range ruler is only non-null when findPassingDistance() succeeds (i.e. the target is a
                // legal TTM throw distance); rendering the ruler itself is client-side display only.
                let thrower_coord = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.field_model.player_coordinate(id));
                let pass_mechanic = Bb2025PassMechanic::new();
                let in_range = pass_mechanic.find_passing_distance(game, thrower_coord, Some(*target), true).is_some();
                if in_range {
                    return StepOutcome::next();
                }
                return StepOutcome::cont();
            }
            // Player selected, no target yet: wire up thrown player state
            // Java: game.setDefenderId(thrownPlayerId)
            game.defender_id = Some(pid.clone());
            // Java: oldPlayerState = fieldModel.getPlayerState(defender)
            let old_state = game.field_model.player_state(pid)
                .unwrap_or(PlayerState::new(PS_STANDING));
            // Java: thrownPlayerState = oldPlayerState.changeBase(PICKED_UP)
            let thrown_state = old_state.change_base(PS_PICKED_UP);
            // Java: fieldModel.setPlayerState(defender, thrownPlayerState)
            game.field_model.set_player_state(pid, thrown_state);
            let coord = game.field_model.player_coordinate(pid);
            let has_ball = coord
                .map(|c| game.field_model.ball_coordinate == Some(c) && !game.field_model.ball_moving)
                .unwrap_or(false);
            // Java :165 UtilServerSteps.changePlayerAction(this, actingPlayer.getPlayerId(),
            // kicked ? KICK_TEAM_MATE : THROW_TEAM_MATE, false): the action, plus its move-square
            // refresh and dice decorations (FUMBBL 1964011: a re-declared throw left the squares
            // of THROW_TEAM_MATE_MOVE up).
            let action = if self.kicked { PlayerAction::KickTeamMate } else { PlayerAction::ThrowTeamMate };
            let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
            crate::step::util_server_steps::change_player_action(game, &acting_id, action, false);
            // Headless parity bridge: the real GUI client picks the throw target itself; the
            // deterministic agent needs a prompt to respond to, so surface one now that the thrown
            // player is picked up. The engine still waits (Continue) for the resulting
            // Action::ThrowTeamMate{coord}.
            let thrower_id = game.acting_player.player_id.clone().unwrap_or_default();
            return StepOutcome::cont()
                .with_prompt(AgentPrompt::ThrowTeamMateTarget {
                    thrower_id,
                    thrown_player_id: pid.clone(),
                })
                .publish(StepParameter::ThrownPlayerId(Some(pid.clone())))
                .publish(StepParameter::ThrownPlayerState(thrown_state))
                .publish(StepParameter::OldDefenderState(old_state))
                .publish(StepParameter::ThrownPlayerCoordinate(coord))
                .publish(StepParameter::ThrownPlayerHasBall(has_ball));
        }
        // No player chosen yet: wait for CLIENT_THROW_TEAM_MATE
        StepOutcome::cont()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn start_no_player_waits() {
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn end_turn_command_goes_to_label() {
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end_label".into());
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
    }

    // Java: executeStep() when endTurn publishes both END_TURN=true and CHECK_FORGO=true.
    #[test]
    fn end_turn_command_publishes_check_forgo() {
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end_label".into());
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "expected EndTurn(true) to be published");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))),
            "expected CheckForgo(true) to be published alongside EndTurn");
    }

    #[test]
    fn end_player_action_goes_to_label() {
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end_label".into());
        // Java CLIENT_ACTING_PLAYER (null player id) mapped to Acknowledge
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
    }

    #[test]
    fn the_gui_command_gives_the_thrown_player_then_the_square() {
        // Java :101-113: without a known thrown player the command's thrownPlayerId is taken
        // (and targetCoordinate nulled); with one, its square, un-mirrored when away is playing.
        let mut game = make_game();
        game.home_playing = false;
        let mut step = StepInitThrowTeamMate::new("end".into());
        step.target_coordinate = Some(FieldCoordinate { x: 1, y: 1 });
        step.handle_command(
            &Action::ThrowTeamMateCommand { thrown_player_id: Some("p1".into()), target_coordinate: None, kicked: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
        assert_eq!(step.target_coordinate, None);
        let coord = FieldCoordinate { x: 5, y: 6 };
        step.handle_command(
            &Action::ThrowTeamMateCommand { thrown_player_id: None, target_coordinate: Some(coord), kicked: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"), "the square does not replace the player");
        assert_eq!(step.target_coordinate, Some(coord.transform()));
    }

    fn ttm_game(revision: ffb_model::model::server_revision::ServerRevision) -> Game {
        use ffb_model::model::Player;
        let mut game = make_game();
        game.server_revision = revision;
        game.team_home.players.push(Player { id: "thrower".into(), movement: 6, strength: 5, ..Player::default() });
        game.team_home.players.push(Player { id: "mate".into(), movement: 6, strength: 2, ..Player::default() });
        game.field_model.set_player_coordinate("thrower", FieldCoordinate::new(10, 7));
        game.field_model.set_player_coordinate("mate", FieldCoordinate::new(11, 7));
        game.field_model.set_player_state("thrower", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("mate", PlayerState::new(PS_STANDING));
        game.home_playing = true;
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMateMove);
        game
    }

    fn pick(step: &mut StepInitThrowTeamMate, game: &mut Game) -> StepOutcome {
        step.handle_command(
            &Action::ThrowTeamMateCommand { thrown_player_id: Some("mate".into()), target_coordinate: None, kicked: false },
            game, &mut GameRng::new(0))
    }

    /// 3.2.0 StepInitThrowTeamMate.java:104-110: a second command naming the thrown player (a
    /// double click) runs executeStep again on the PICKED_UP player: its "old" state published is
    /// PICKED_UP.
    #[test]
    fn base_a_duplicate_thrown_player_command_picks_up_again() {
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = ttm_game(ServerRevision::base());
        let mut step = StepInitThrowTeamMate::new("end".into());
        pick(&mut step, &mut game);
        let out = pick(&mut step, &mut game);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::OldDefenderState(s) if s.base() == PS_PICKED_UP)));
    }

    /// Upstream 0909 (948263e57) StepInitThrowTeamMate.java:109-118: the duplicate names a
    /// PICKED_UP player and is skipped; a command with neither a player nor a usable square is
    /// unhandled.
    #[test]
    fn ttm_duplicate_guard_skips_a_picked_up_player() {
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = ttm_game(ServerRevision::at("0909").unwrap());
        let mut step = StepInitThrowTeamMate::new("end".into());
        let first = pick(&mut step, &mut game);
        assert!(first.published.iter().any(|p| matches!(p, StepParameter::OldDefenderState(s) if s.base() == PS_STANDING)));
        let out = pick(&mut step, &mut game);
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.published.is_empty() && out.prompt.is_none());
        assert_eq!(step.thrown_player_id.as_deref(), Some("mate"));
        let mut fresh = StepInitThrowTeamMate::new("end".into());
        let out = fresh.handle_command(
            &Action::ThrowTeamMateCommand { thrown_player_id: None, target_coordinate: Some(FieldCoordinate::new(15, 7)), kicked: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(fresh.target_coordinate, None);
    }

    /// Java :114-118 CLIENT_ACTING_PLAYER with a player: changePlayerAction(id, THROW_TEAM_MATE_MOVE)
    /// shows the move squares; executeStep :165 re-picks the thrown team-mate with
    /// `UtilServerSteps.changePlayerAction(this, id, THROW_TEAM_MATE, false)`, whose
    /// updateMoveSquares clears them again (not a moving action). Rust set the action field alone
    /// and left the squares up (FUMBBL 1964011, Rust tape diverged at command 94).
    #[test]
    fn a_redeclared_throw_re_picks_through_change_player_action() {
        use ffb_model::model::Player;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "thrower".into(), movement: 6, strength: 5, ..Player::default() });
        game.team_home.players.push(Player { id: "mate".into(), movement: 6, strength: 2, ..Player::default() });
        game.field_model.set_player_coordinate("thrower", FieldCoordinate::new(10, 7));
        game.field_model.set_player_coordinate("mate", FieldCoordinate::new(11, 7));
        game.field_model.set_player_state("thrower", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("mate", PlayerState::new(PS_STANDING));
        game.home_playing = true;
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMate);
        let mut step = StepInitThrowTeamMate::new("end".into());
        step.thrown_player_id = Some("mate".into());
        step.handle_command(
            &Action::ChangePlayerAction { player_id: "thrower".into(), player_action: PlayerAction::ThrowTeamMateMove, jumping: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::ThrowTeamMate));
        assert!(game.field_model.move_squares.is_empty(), "THROW_TEAM_MATE is no moving action");
    }

    #[test]
    fn a_deselect_ends_the_player_action() {
        // Java :119-122: CLIENT_ACTING_PLAYER without a player id -> endPlayerAction.
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end_label".into());
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn throw_team_mate_command_stores_player_id() {
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end".into());
        let coord = FieldCoordinate { x: 5, y: 5 };
        step.handle_command(&Action::ThrowTeamMate { player_id: "p1".into(), coord }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn throw_team_mate_command_stores_target_when_player_known() {
        let mut game = make_game();
        let mut step = StepInitThrowTeamMate::new("end".into());
        step.thrown_player_id = Some("p1".into());
        let coord = FieldCoordinate { x: 5, y: 5 };
        step.handle_command(&Action::ThrowTeamMate { player_id: "p1".into(), coord }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.target_coordinate, Some(coord));
    }

    // Java: UtilRangeRuler.createRangeRuler(...) returns null when the target square is beyond the
    // thrower's legal TTM distance (findPassingDistance == null); the step then falls through to the
    // default StepResult action (CONTINUE) instead of advancing. Previously this Rust port always
    // returned NEXT_STEP once a target coordinate was set, regardless of range.
    #[test]
    fn target_out_of_range_waits_instead_of_advancing() {
        let mut game = make_game();
        game.acting_player.player_id = Some("thrower".into());
        game.field_model.set_player_coordinate("thrower", FieldCoordinate { x: 5, y: 5 });
        let mut step = StepInitThrowTeamMate::new("end".into());
        step.thrown_player_id = Some("p1".into());
        // Far enough away (delta_x >= 14) that find_passing_distance returns None.
        step.target_coordinate = Some(FieldCoordinate { x: 25, y: 5 });
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "out-of-range target must not advance to NEXT_STEP");
    }

    #[test]
    fn target_in_range_advances_to_next_step() {
        let mut game = make_game();
        game.acting_player.player_id = Some("thrower".into());
        game.field_model.set_player_coordinate("thrower", FieldCoordinate { x: 5, y: 5 });
        let mut step = StepInitThrowTeamMate::new("end".into());
        step.thrown_player_id = Some("p1".into());
        step.target_coordinate = Some(FieldCoordinate { x: 7, y: 5 });
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2025 StepInitThrowTeamMate.toJsonValue (:181-190) / initFrom (:193-203).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitThrowTeamMate::new("END_SELECTING".into());
        step.end_turn = true;
        step.end_player_action = true;
        step.thrown_player_id = Some("t1".into());
        step.target_coordinate = Some(FieldCoordinate::new(11, 6));
        step.kicked = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["targetCoordinate"], serde_json::json!([11, 6]));
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["isKickedPlayer"], true);
        let mut back = StepInitThrowTeamMate::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_turn && back.end_player_action && back.kicked);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.target_coordinate, Some(FieldCoordinate::new(11, 6)));
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
    }
}
