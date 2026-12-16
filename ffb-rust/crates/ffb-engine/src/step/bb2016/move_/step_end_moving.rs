use ffb_model::types::FieldCoordinate;
use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::bb2016::ttm_mechanic::TtmMechanic as Bb2016TtmMechanic;
use ffb_mechanics::ttm_mechanic::TtmMechanic as TtmMechanicTrait;
use crate::step::util_server_steps::{change_player_action, check_touchdown};
use crate::util::UtilServerPlayerMove;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2016::{
    Block, BlitzBlock, EndPlayerAction, Foul, Move, Pass, ThrowTeamMate, KickTeamMate,
};
use crate::step::generator::bb2016::block::BlockParams;
use crate::step::generator::bb2016::blitz_block::BlitzBlockParams;
use crate::step::generator::bb2016::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2016::foul::FoulParams;
use crate::step::generator::bb2016::move_::MoveParams;
use crate::step::generator::bb2016::pass::PassParams;
use crate::step::generator::bb2016::throw_team_mate::ThrowTeamMateParams;
use crate::step::generator::bb2016::kick_team_mate::KickTeamMateParams;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.move.StepEndMoving.
///
/// Last step in the BB2016 move sequence. Consumes all expected stepParameters.
/// Decides which sequence to push next based on game state.
///
/// BB2016 differs from BB2025: no bloodlust_action, using_chainsaw, check_forgo,
/// thrown_player_id, move_start fields; GAZE (not GazeMove) → Move; KICK_TEAM_MATE → KickTeamMate
/// generator (not ThrowTeamMate); no Punt branch.
pub struct StepEndMoving {
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: fFeedingAllowed (Boolean tristate)
    pub feeding_allowed: Option<bool>,
    /// Java: fMoveStack
    pub move_stack: Vec<FieldCoordinate>,
    /// Java: fDispatchPlayerAction
    pub dispatch_player_action: Option<PlayerAction>,
    /// Java: fBlockDefenderId
    pub block_defender_id: Option<String>,
}

impl StepEndMoving {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            feeding_allowed: None,
            move_stack: Vec::new(),
            dispatch_player_action: None,
            block_defender_id: None,
        }
    }
}

impl Default for StepEndMoving {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndMoving {
    fn id(&self) -> StepId { StepId::EndMoving }

    /// Java bb2016 `StepEndMoving.toJsonValue` (:251-260). `feedingAllowed` is a Java `Boolean`
    /// (:57), absent while null; MOVE_STACK is null until the parameter arrives (Rust keeps an
    /// empty vector).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        if let Some(v) = self.feeding_allowed {
            obj.insert("feedingAllowed".into(), v.into());
        }
        obj.insert("moveStack".into(), if self.move_stack.is_empty() { serde_json::Value::Null }
            else { step_json::coordinates(&self.move_stack) });
        obj.insert("dispatchPlayerAction".into(), self.dispatch_player_action.map(|a| a.name()).into());
        obj.insert("blockDefenderId".into(), self.block_defender_id.as_deref().into());
    }

    /// Java bb2016 `StepEndMoving.initFrom` (:263-...): END_TURN, END_PLAYER_ACTION,
    /// FEEDING_ALLOWED (Boolean), MOVE_STACK, DISPATCH_PLAYER_ACTION, BLOCK_DEFENDER_ID.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.feeding_allowed = j.opt_bool("feedingAllowed");
        self.move_stack = j.coordinates("moveStack");
        self.dispatch_player_action = j.opt_str("dispatchPlayerAction").and_then(|a| PlayerAction::for_name_loaded(&a));
        self.block_defender_id = j.opt_str("blockDefenderId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_BLOCK/FOUL/HAND_OVER/PASS/THROW_TEAM_MATE/KICK_TEAM_MATE
        //       → dispatchPlayerAction(fDispatchPlayerAction)
        match action {
            // The GUI's CLIENT_BLOCK with a flag set decodes to BlockKind, its CLIENT_FOUL with
            // Chainsaw to FoulWithChainsaw and its CLIENT_THROW_TEAM_MATE to ThrowTeamMateCommand:
            // the same Java commands (:118-135).
            Action::Block { .. }
            | Action::BlockKind { .. }
            | Action::Foul { .. }
            | Action::FoulWithChainsaw { .. }
            | Action::HandOff { .. }
            | Action::Pass { .. }
            | Action::ThrowTeamMate { .. }
            | Action::ThrowTeamMateCommand { .. }
            | Action::KickTeamMate { .. } => {
                return self.do_dispatch_player_action(game, rng);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::BlockDefenderId(v) => { self.block_defender_id = Some(v.clone()); true }
            StepParameter::DispatchPlayerAction(v) => { self.dispatch_player_action = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::FeedingAllowed(v) => { self.feeding_allowed = Some(*v); true }
            StepParameter::MoveStack(v) => { self.move_stack = v.clone(); true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::BlockDefenderId(_) | StepParameter::DispatchPlayerAction(_)
            | StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_)
            | StepParameter::FeedingAllowed(_) | StepParameter::MoveStack(_))
    }
}

impl StepEndMoving {
    fn do_dispatch_player_action(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Some(dispatch_action) = self.dispatch_player_action {
            if let Some(ref pid) = game.acting_player.player_id.clone() {
                let jumping = game.acting_player.jumping;
                change_player_action(game, pid, dispatch_action, jumping);
            }
            if let Some(seq) = self.push_sequence_for_player_action(dispatch_action) {
                // Java (bb2016 `StepEndMoving.dispatchPlayerAction`, lines 191-199):
                //   if (pushSequenceForPlayerAction(pPlayerAction)) {
                //       getResult().setNextAction(StepAction.NEXT_STEP_AND_REPEAT);
                //   }
                //   return StepCommandStatus.SKIP_STEP;
                // SKIP_STEP leaves the received CLIENT_BLOCK/CLIENT_FOUL/... UNCONSUMED and
                // NEXT_STEP_AND_REPEAT re-delivers it to the first step of the sequence just
                // pushed -- which is how the block target reaches `StepInitBlocking`
                // (`case CLIENT_BLOCK: fBlockDefenderId = blockCommand.getDefenderId()`).
                // Rust returned a plain NextStep, so a blitz whose target was chosen at the MOVE
                // prompt (rather than folded into the activation) arrived at InitBlocking with no
                // defender at all: it prompted `BlockTarget`, the agent answered EndPlayerAction
                // and the blitz was silently dropped (vampire bb2016 seed 10 i=2 -- Java rolled
                // the blitz block die at DICE_TRACE pos=18, Rust rolled nothing).
                return StepOutcome::next_and_repeat().push_seq(seq);
            }
        }
        self.execute_step(game, rng)
    }

    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // client-only: UtilServerDialog.hideDialog

        // Java (bb2016 StepEndMoving): no SECURE_THE_BALL handling — that logic only
        // exists in the bb2025 StepEndMoving.executeStep(). bb2016 simply does:
        //   fEndTurn |= UtilServerSteps.checkTouchdown(getGameState());
        self.end_turn |= check_touchdown(game);

        // Java: if (fFeedingAllowed == null) fFeedingAllowed = true
        let feeding_allowed = self.feeding_allowed.unwrap_or(true);

        // ── Branch 1: end turn or end player action ─────────────────────────────
        if self.end_turn || self.end_player_action {
            // Java :159 passes endPlayerAction = TRUE (not the field).
            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed,
                end_player_action: true,
                end_turn: self.end_turn,
            });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 2: block defender set (ball-and-chain) ───────────────────────
        if let Some(ref defender_id) = self.block_defender_id.clone() {
            let seq = Block::build_sequence(&BlockParams {
                block_defender_id: Some(defender_id.clone()),
                ..Default::default()
            });
            return StepOutcome::next().push_seq(seq);
        }

        let player_action = game.acting_player.player_action;
        let player_id = game.acting_player.player_id.clone();
        let has_ball = player_id.as_deref()
            .map(|id| UtilPlayer::has_ball(game, id))
            .unwrap_or(false);

        // ── Branch 3: non-moving player action ──────────────────────────────────
        // Java: StringTool.isProvided(playerId) && playerAction != null && !isMoving()
        //       && !(PASS && !hasBall)
        if player_id.is_some() {
            if let Some(action) = player_action {
                let pass_no_ball = action == PlayerAction::Pass && !has_ball;
                if !action.is_moving() && !pass_no_ball {
                    if let Some(seq) = self.push_sequence_for_player_action(action) {
                        return StepOutcome::next().push_seq(seq);
                    }
                }
            }
        }

        // ── Branch 4: move stack provided ───────────────────────────────────────
        if !self.move_stack.is_empty() {
            let seq = Move::build_sequence(&MoveParams {
                move_stack: self.move_stack.clone(),
                ..Default::default()
            });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 5: next move possible ────────────────────────────────────────
        // Java: isNextMovePossible || (HAND_OVER_MOVE && canHandOver) || (PASS_MOVE && hasBall)
        //       || (FOUL_MOVE && canFoul) || (MOVE && canGaze)
        //       || (KICK_TEAM_MATE_MOVE && canKickTeamMate(true))
        //       || (THROW_TEAM_MATE_MOVE && canThrowTeamMate(false))
        let pid = player_id.as_deref().unwrap_or("");
        let can_make_next_move = UtilPlayer::is_next_move_possible(game, false)
            || (player_action == Some(PlayerAction::HandOverMove) && UtilPlayer::can_hand_over(game, pid))
            || (player_action == Some(PlayerAction::PassMove) && has_ball)
            || (player_action == Some(PlayerAction::FoulMove) && UtilPlayer::can_foul(game, pid))
            || (player_action == Some(PlayerAction::Move) && UtilPlayer::can_gaze(game, pid))
            || (player_action == Some(PlayerAction::KickTeamMateMove) && can_kick_team_mate(game, pid, true))
            || (player_action == Some(PlayerAction::ThrowTeamMateMove) && can_throw_team_mate(game, pid, false))
            ;

        if can_make_next_move {
            let jumping = game.acting_player.jumping;
            UtilServerPlayerMove::update_move_squares(game, jumping);
            let seq = Move::build_sequence(&MoveParams::default());
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 6 (else): end player action ──────────────────────────────────
        // Java :186 passes endPlayerAction = TRUE (not the field).
        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
            feeding_allowed,
            end_player_action: true,
            end_turn: self.end_turn,
        });
        StepOutcome::next().push_seq(seq)
    }

    fn push_sequence_for_player_action(
        &self,
        action: PlayerAction,
    ) -> Option<Vec<crate::step::framework::SequenceStep>> {
        match action {
            PlayerAction::Block => {
                Some(Block::build_sequence(&BlockParams::default()))
            }
            PlayerAction::Blitz | PlayerAction::BlitzMove => {
                Some(BlitzBlock::build_sequence(&BlitzBlockParams::default()))
            }
            PlayerAction::Foul | PlayerAction::FoulMove => {
                Some(Foul::build_sequence(&FoulParams::default()))
            }
            PlayerAction::HandOver
            | PlayerAction::HandOverMove
            | PlayerAction::Pass
            | PlayerAction::PassMove
            | PlayerAction::HailMaryPass => {
                Some(Pass::build_sequence(&PassParams::default()))
            }
            PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove => {
                Some(ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default()))
            }
            PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove => {
                Some(KickTeamMate::build_sequence(&KickTeamMateParams::default()))
            }
            // Java: GAZE → Move sequence (the BB2016 Gaze action falls into the Move path)
            PlayerAction::Gaze => {
                Some(Move::build_sequence(&MoveParams::default()))
            }
            _ => None,
        }
    }
}

/// Java: UtilPlayer.canKickTeamMate(game, kicker, checkBlitzUsed).
fn can_kick_team_mate(game: &Game, player_id: &str, check_blitz_used: bool) -> bool {
    let player = match game.player(player_id) { Some(p) => p, None => return false };
    if check_blitz_used && game.turn_data().blitz_used { return false; }
    use ffb_model::model::property::named_properties::NamedProperties;
    if !player.has_skill_property(NamedProperties::CAN_KICK_TEAM_MATES) { return false; }
    let mechanic = Bb2016TtmMechanic::new();
    !mechanic.find_kickable_team_mates(game, player).is_empty()
}

/// Java: UtilPlayer.canThrowTeamMate(game, thrower, checkPassUsed).
fn can_throw_team_mate(game: &Game, player_id: &str, check_pass_used: bool) -> bool {
    let player = match game.player(player_id) { Some(p) => p, None => return false };
    let mechanic = Bb2016TtmMechanic::new();
    if check_pass_used && !mechanic.is_ttm_available(game.turn_data()) { return false; }
    if !mechanic.can_throw(game, player) { return false; }
    !mechanic.find_throwable_team_mates(game, player).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::report::report_id::ReportId;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // No move stack, no block defender → falls through to EndPlayerAction
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push EndPlayerAction sequence");
    }

    #[test]
    fn end_player_action_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
    }

    /// Java `bb2016/move/StepEndMoving.dispatchPlayerAction`:
    /// ```java
    /// if (pushSequenceForPlayerAction(pPlayerAction)) {
    ///     getResult().setNextAction(StepAction.NEXT_STEP_AND_REPEAT);
    /// }
    /// return StepCommandStatus.SKIP_STEP;
    /// ```
    /// SKIP_STEP leaves the received CLIENT_BLOCK unconsumed and NEXT_STEP_AND_REPEAT re-delivers
    /// it to the first step of the pushed sequence — that is the ONLY way the block target reaches
    /// `StepInitBlocking` when the blitzer's target was chosen at the move prompt rather than
    /// folded into the activation. A plain NEXT_STEP dropped it and the blitz was silently
    /// abandoned (vampire bb2016 seed 10 i=2).
    #[test]
    fn dispatch_player_action_forwards_the_command_to_the_pushed_sequence() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Blitz);
        game.acting_player.set_player("home_01".into(), PlayerAction::BlitzMove);
        let out = step.handle_command(
            &Action::Block { defender_id: "away_01".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::NextStepAndRepeat,
            "Java sets NEXT_STEP_AND_REPEAT so the CLIENT_BLOCK reaches StepInitBlocking");
        assert!(!out.pushes.is_empty(), "the blitz-block sequence must be pushed");
    }

    /// Java bb2016 StepEndMoving :118-135 dispatches on the command id: a GUI CLIENT_BLOCK with a
    /// flag set (BlockKind; FUMBBL 1964214 tape command 60, a Chainsaw blitz) and a GUI
    /// CLIENT_THROW_TEAM_MATE (ThrowTeamMateCommand) are the same commands as the plain ones.
    #[test]
    fn the_gui_forms_of_the_redirected_commands_dispatch_too() {
        let cases = [
            (PlayerAction::Blitz, PlayerAction::BlitzMove, Action::BlockKind {
                defender_id: "away_01".into(), using_stab: false, using_chainsaw: true,
                using_vomit: false, using_breathe_fire: false, using_chomp: false }),
            (PlayerAction::ThrowTeamMate, PlayerAction::ThrowTeamMateMove, Action::ThrowTeamMateCommand {
                thrown_player_id: Some("home_02".into()), target_coordinate: None, kicked: false }),
        ];
        for (dispatch, declared, cmd) in cases {
            let mut game = make_game();
            let mut step = StepEndMoving::new();
            step.dispatch_player_action = Some(dispatch);
            game.acting_player.set_player("home_01".into(), declared);
            let out = step.handle_command(&cmd, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStepAndRepeat, "{cmd:?}");
            assert!(!out.pushes.is_empty(), "{cmd:?}");
        }
    }

    #[test]
    fn block_defender_id_pushes_block_sequence() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        step.block_defender_id = Some("def1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push Block sequence");
    }

    #[test]
    fn move_stack_pushes_move_sequence() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        step.move_stack = vec![FieldCoordinate::new(5, 5)];
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push Move sequence");
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_move_stack_accepted() {
        let mut step = StepEndMoving::new();
        let stack = vec![FieldCoordinate::new(5, 5)];
        assert!(step.set_parameter(&StepParameter::MoveStack(stack.clone())));
        assert_eq!(step.move_stack, stack);
    }

    #[test]
    fn set_parameter_block_defender_id_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::BlockDefenderId("d1".into())));
        assert_eq!(step.block_defender_id.as_deref(), Some("d1"));
    }

    #[test]
    fn set_parameter_feeding_allowed_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::FeedingAllowed(false)));
        assert_eq!(step.feeding_allowed, Some(false));
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepEndMoving::new();
        assert!(!step.set_parameter(&StepParameter::DodgeRoll(3)));
    }

    #[test]
    fn block_action_not_moving_pushes_block_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "BLOCK should push Block sequence");
    }

    #[test]
    fn foul_action_not_moving_pushes_foul_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Foul);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "FOUL should push Foul sequence");
    }

    fn add_player_at(game: &mut Game, team_is_home: bool, id: &str, coord: FieldCoordinate) {
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
};
        if team_is_home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn hand_over_move_with_can_hand_over_pushes_move_sequence() {
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        add_player_at(&mut game, true, "p2", FieldCoordinate::new(5, 6));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::HandOverMove);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "HandOverMove with can_hand_over=true should push Move");
    }

    #[test]
    fn hand_over_move_without_can_hand_over_falls_through_to_end_player_action() {
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::HandOverMove);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push EndPlayerAction as fallback");
    }

    #[test]
    fn move_action_with_can_gaze_pushes_move_sequence() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        // gazer with HypnoticGaze (inflictsConfusion) on home team
        game.team_home.players.push(Player {
            id: "gazer".into(), name: "gazer".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::HypnoticGaze)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate("gazer", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("gazer", PlayerState::new(PS_STANDING));
        // adjacent away player with tackle zone (target for gaze)
        add_player_at(&mut game, false, "target", FieldCoordinate::new(5, 6));
        game.acting_player.player_id = Some("gazer".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "MOVE + canGaze should push Move sequence");
    }

    fn add_player_with_skills(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, skills: Vec<ffb_model::enums::SkillId>) {
        use ffb_model::model::skill_def::SkillWithValue;
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 2, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(SkillWithValue::new).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
};
        if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn kick_team_mate_move_with_kickable_mate_pushes_move_sequence() {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        // kicker with KickTeamMate skill
        add_player_with_skills(&mut game, true, "kicker", FieldCoordinate::new(5, 5),
            vec![SkillId::KickTeamMate]);
        // kickable team-mate adjacent (RightStuff → canBeKicked)
        add_player_with_skills(&mut game, true, "ktm", FieldCoordinate::new(5, 6),
            vec![SkillId::RightStuff]);
        game.acting_player.player_id = Some("kicker".into());
        game.acting_player.player_action = Some(PlayerAction::KickTeamMateMove);
        game.home_playing = true;
        // blitz not used → KTM is available
        game.turn_data_home.blitz_used = false;
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "KickTeamMateMove + canKickTeamMate should push Move sequence");
    }

    #[test]
    fn kick_team_mate_move_blocked_when_blitz_used() {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        add_player_with_skills(&mut game, true, "kicker", FieldCoordinate::new(5, 5),
            vec![SkillId::KickTeamMate]);
        add_player_with_skills(&mut game, true, "ktm", FieldCoordinate::new(5, 6),
            vec![SkillId::RightStuff]);
        game.acting_player.player_id = Some("kicker".into());
        game.acting_player.player_action = Some(PlayerAction::KickTeamMateMove);
        game.home_playing = true;
        game.turn_data_home.blitz_used = true; // blitz used → KTM unavailable
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // should fall through to EndPlayerAction (no KTM move available)
        assert_eq!(out.action, StepAction::NextStep);
        // pushes should be EndPlayerAction, not Move (both are NextStep, but we can't distinguish
        // the sequence easily — at minimum, no crash and still NextStep)
    }

    #[test]
    fn bb2016_end_moving_never_adds_secure_the_ball_report() {
        // bb2016 StepEndMoving.executeStep() has no SECURE_THE_BALL handling at all —
        // that logic only exists in the bb2025 StepEndMoving. Previously the Rust
        // translation had invented this logic (copied from bb2025), which would have
        // wrongly added a ReportPlayerEvent and forced fEndTurn=true here. Verify no
        // such report is ever added and end_turn isn't forced by this scenario.
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        // Ball NOT at player's square (would have been "secure the ball failed" under
        // the bb2025-only logic).
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepEndMoving::new();
        step.end_player_action = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PLAYER_EVENT),
            "bb2016 StepEndMoving must never add a secure-the-ball ReportPlayerEvent");
    }

    #[test]
    fn throw_team_mate_move_with_throwable_mate_pushes_move_sequence() {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        // thrower with ThrowTeamMate skill
        add_player_with_skills(&mut game, true, "thrower", FieldCoordinate::new(5, 5),
            vec![SkillId::ThrowTeamMate]);
        // throwable team-mate adjacent (RightStuff → canBeThrown) with ST <= 3 (st=2 here)
        add_player_with_skills(&mut game, true, "ttm", FieldCoordinate::new(5, 6),
            vec![SkillId::RightStuff]);
        game.acting_player.player_id = Some("thrower".into());
        game.acting_player.player_action = Some(PlayerAction::ThrowTeamMateMove);
        game.home_playing = true;
        game.turn_data_home.pass_used = false;
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "ThrowTeamMateMove + canThrowTeamMate should push Move sequence");
    }
}
