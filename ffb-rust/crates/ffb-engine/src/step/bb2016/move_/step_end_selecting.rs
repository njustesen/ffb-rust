use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2016::{
    Block, BlitzBlock, BlitzMove, EndPlayerAction, Foul, Move, Pass, ThrowTeamMate, KickTeamMate,
    Select,
};
use crate::step::generator::bb2016::block::BlockParams;
use crate::step::generator::bb2016::blitz_block::BlitzBlockParams;
use crate::step::generator::bb2016::blitz_move::BlitzMoveParams;
use crate::step::generator::bb2016::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2016::foul::FoulParams;
use crate::step::generator::bb2016::move_::MoveParams;
use crate::step::generator::bb2016::pass::PassParams;
use crate::step::generator::bb2016::throw_team_mate::ThrowTeamMateParams;
use crate::step::generator::bb2016::kick_team_mate::KickTeamMateParams;
use crate::step::generator::bb2016::select::SelectParams;
use crate::step::util_server_steps::change_player_action;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.move.StepEndSelecting.
///
/// Last step in the BB2016 select sequence. Consumes all expected stepParameters.
/// Dispatches to the appropriate action sequence based on the player action.
///
/// Expects: BLOCK_DEFENDER_ID, DISPATCH_PLAYER_ACTION, END_PLAYER_ACTION, END_TURN,
///          FOUL_DEFENDER_ID, GAZE_VICTIM_ID, HAIL_MARY_PASS, MOVE_STACK,
///          TARGET_COORDINATE, THROWN_PLAYER_ID, KICKED_PLAYER_ID, NR_OF_DICE, USING_STAB.
///
/// isSufferingBloodLust, REMOVE_CONFUSION (with setHasMoved), STAND_UP / STAND_UP_BLITZ are all wired.
/// no-op: gameCache.queueDbUpdate — headless engine has no DB layer (confirmed intentional).
pub struct StepEndSelecting {
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: fDispatchPlayerAction
    pub dispatch_player_action: Option<PlayerAction>,
    /// Java: fMoveStack
    pub move_stack: Vec<FieldCoordinate>,
    /// Java: fGazeVictimId
    pub gaze_victim_id: Option<String>,
    /// Java: fBlockDefenderId
    pub block_defender_id: Option<String>,
    /// Java: fUsingStab
    pub using_stab: Option<bool>,
    /// Java: fFoulDefenderId
    pub foul_defender_id: Option<String>,
    /// Java: fTargetCoordinate
    pub target_coordinate: Option<FieldCoordinate>,
    /// Java: fHailMaryPass
    pub hail_mary_pass: bool,
    /// Java: fThrownPlayerId
    pub thrown_player_id: Option<String>,
    /// Java: fKickedPlayerId
    pub kicked_player_id: Option<String>,
    /// Java: fNumDice
    pub num_dice: i32,
}

impl StepEndSelecting {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            dispatch_player_action: None,
            move_stack: Vec::new(),
            gaze_victim_id: None,
            block_defender_id: None,
            using_stab: None,
            foul_defender_id: None,
            target_coordinate: None,
            hail_mary_pass: false,
            thrown_player_id: None,
            kicked_player_id: None,
            num_dice: 0,
        }
    }
}

impl Default for StepEndSelecting {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndSelecting {
    fn id(&self) -> StepId { StepId::EndSelecting }

    /// Java bb2016 `StepEndSelecting.toJsonValue` (:301-317). MOVE_STACK is null until the
    /// parameter arrives (Rust keeps an empty vector); `usingStab` is a Java `Boolean` (:67),
    /// absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("dispatchPlayerAction".into(), self.dispatch_player_action.map(|a| a.name()).into());
        obj.insert("moveStack".into(), if self.move_stack.is_empty() { serde_json::Value::Null }
            else { step_json::coordinates(&self.move_stack) });
        obj.insert("gazeVictimId".into(), self.gaze_victim_id.as_deref().into());
        obj.insert("blockDefenderId".into(), self.block_defender_id.as_deref().into());
        if let Some(stab) = self.using_stab {
            obj.insert("usingStab".into(), stab.into());
        }
        obj.insert("foulDefenderId".into(), self.foul_defender_id.as_deref().into());
        obj.insert("targetCoordinate".into(), step_json::coordinate(self.target_coordinate));
        obj.insert("hailMaryPass".into(), self.hail_mary_pass.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("kickedPlayerId".into(), self.kicked_player_id.as_deref().into());
        obj.insert("nrOfDice".into(), self.num_dice.into());
    }

    /// Java bb2016 `StepEndSelecting.initFrom` (:320-...): every key `toJsonValue` writes.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.dispatch_player_action = j.opt_str("dispatchPlayerAction").and_then(|a| PlayerAction::for_name_loaded(&a));
        self.move_stack = j.coordinates("moveStack");
        self.gaze_victim_id = j.opt_str("gazeVictimId");
        self.block_defender_id = j.opt_str("blockDefenderId");
        self.using_stab = j.opt_bool("usingStab");
        self.foul_defender_id = j.opt_str("foulDefenderId");
        self.target_coordinate = j.coordinate("targetCoordinate");
        self.hail_mary_pass = j.bool("hailMaryPass");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.kicked_player_id = j.opt_str("kickedPlayerId");
        self.num_dice = j.i32("nrOfDice");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::BlockDefenderId(v) => { self.block_defender_id = Some(v.clone()); true }
            StepParameter::DispatchPlayerAction(v) => { self.dispatch_player_action = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::FoulDefenderId(v) => { self.foul_defender_id = Some(v.clone()); true }
            StepParameter::GazeVictimId(v) => { self.gaze_victim_id = v.clone(); true }
            StepParameter::HailMaryPassFlag(v) => { self.hail_mary_pass = *v; true }
            StepParameter::MoveStack(v) => { self.move_stack = v.clone(); true }
            StepParameter::TargetCoordinate(v) => { self.target_coordinate = Some(*v); true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerId(v) => { self.kicked_player_id = v.clone(); true }
            // Java NR_OF_DICE (:139-142), published by StepInitSelecting CLIENT_KICK_TEAM_MATE.
            StepParameter::NumDice(v) | StepParameter::NrOfDice(v) => { self.num_dice = *v; true }
            StepParameter::UsingStab(v) => { self.using_stab = Some(*v); true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::BlockDefenderId(_) | StepParameter::DispatchPlayerAction(_)
            | StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_)
            | StepParameter::FoulDefenderId(_) | StepParameter::GazeVictimId(_)
            | StepParameter::HailMaryPassFlag(_) | StepParameter::MoveStack(_)
            | StepParameter::TargetCoordinate(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::KickedPlayerId(_) | StepParameter::NumDice(_)
            | StepParameter::NrOfDice(_) | StepParameter::UsingStab(_))
    }
}

impl StepEndSelecting {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java StepEndSelecting:155 `UtilServerDialog.hideDialog(getGameState())`.
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        // ── Branch 1: end turn or end player action ─────────────────────────────
        if self.end_turn || self.end_player_action {
            // Java :161 `new EndPlayerAction.SequenceParams(getGameState(), true, true, fEndTurn)`.
            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: true,
                end_player_action: true,
                end_turn: self.end_turn,
            });
            return StepOutcome::next().push_seq(seq);
        }

        // Java: else if (actingPlayer.isSufferingBloodLust()) → force action to MOVE if not moving
        if game.acting_player.suffering_blood_lust {
            let effective_action = if let Some(da) = self.dispatch_player_action {
                // Java: `if (!fDispatchPlayerAction.isMoving()) fDispatchPlayerAction = MOVE;`
                // then `dispatchPlayerAction(fDispatchPlayerAction, false)`.
                //
                // Both the GUI client and ParityRunner declare a bb2016 blitz as **BLITZ_MOVE**
                // (`declared = (action == BLITZ) ? BLITZ_MOVE : action`), which IS moving — so Java
                // does NOT rewrite it to MOVE and dispatches the BlitzMove sequence with the
                // acting player's action still BLITZ_MOVE. Rust stores that same declaration as
                // `PlayerAction::Blitz` (see `prepare_standing_up`, which carries the identical
                // accommodation), and `Blitz.is_moving()` is false, so a blood-lusting blitzer was
                // rewritten to MOVE: it ran the Move sequence with `player_action == Blitz`, and the
                // agent's move handler — which mirrors `MoveReplay.decide`'s
                // `case BLITZ: "BlitzMove".equals(f.paNow) && !hasBlocked && targetAdjacent` — could
                // not fire its terminal, so Rust walked away where Java threw the block
                // (vampire bb2016 seed 2 i=75: Java `JMOVEP k=96 ans=FIRE_TERMINAL`, Rust
                // `RMOVEP k=96 ans=Move{...}`).
                if da == PlayerAction::Blitz {
                    let pid = game.acting_player.player_id.clone();
                    let jumping = game.acting_player.jumping;
                    if let Some(id) = pid.as_deref() {
                        change_player_action(game, id, PlayerAction::BlitzMove, jumping);
                    }
                    PlayerAction::BlitzMove
                } else if !da.is_moving() { PlayerAction::Move } else { da }
            } else {
                match game.acting_player.player_action {
                    Some(a) if !a.is_moving() => {
                        let pid = game.acting_player.player_id.clone();
                        let jumping = game.acting_player.jumping;
                        if let Some(id) = pid.as_deref() {
                            change_player_action(game, id, PlayerAction::Move, jumping);
                        }
                        PlayerAction::Move
                    }
                    Some(a) => a,
                    None => PlayerAction::Move,
                }
            };
            // dispatch without with_parameter
            let player_action = effective_action;
            let with_parameter = false;
            return self.dispatch_to_sequence(game, player_action, with_parameter);
        }

        // ── Dispatch ─────────────────────────────────────────────────────────────
        let player_action = if let Some(da) = self.dispatch_player_action {
            da
        } else {
            match game.acting_player.player_action {
                Some(a) => a,
                None => {
                    // Java: dispatchPlayerAction(null, false) → Select sequence
                    let seq = Select::build_sequence(&SelectParams { update_persistence: false });
                    return StepOutcome::next().push_seq(seq);
                }
            }
        };

        let with_parameter = self.dispatch_player_action.is_some();
        self.dispatch_to_sequence(game, player_action, with_parameter)
    }

    fn dispatch_to_sequence(&self, game: &mut Game, player_action: PlayerAction, with_parameter: bool) -> StepOutcome {
        // Java: if (pPlayerAction == null || (pPlayerAction == MOVE && playerState.isRooted()
        //           && UtilPlayer.canGaze(game, actingPlayer.getPlayer()))) → Select sequence
        // (the null case is handled by the caller before dispatch_to_sequence is invoked)
        if player_action == PlayerAction::Move {
            let player_id = game.acting_player.player_id.clone();
            let is_rooted = player_id.as_deref()
                .and_then(|id| game.field_model.player_state(id))
                .map(|s| s.is_rooted())
                .unwrap_or(false);
            let can_gaze = player_id.as_deref()
                .map(|id| UtilPlayer::can_gaze(game, id))
                .unwrap_or(false);
            if is_rooted && can_gaze {
                let seq = Select::build_sequence(&SelectParams { update_persistence: false });
                return StepOutcome::next().push_seq(seq);
            }
        }
        match player_action {
            // Java bb2016 StepEndSelecting groups PASS / HAIL_MARY_PASS / THROW_BOMB /
            // HAIL_MARY_BOMB / HAND_OVER into one arm. The two bomb variants were missing here,
            // so a declared bomb dispatched to NOTHING: the activation completed as a pure no-op
            // (post_hash == pre_hash) while Java threw the bomb and ended the turn.
            PlayerAction::Pass
            | PlayerAction::HailMaryPass
            | PlayerAction::ThrowBomb
            | PlayerAction::HailMaryBomb
            | PlayerAction::HandOver => {
                // Thread the chosen target square into the Pass generator so StepInitPassing
                // receives TARGET_COORDINATE — same bug class as the FOUL dispatch: building with
                // PassParams::default() dropped the target, so the pass had no destination and the
                // bb2016 pass sequence stalled (amazon seed1 i=201 rust=None).
                StepOutcome::next().push_seq(Pass::build_sequence(&PassParams {
                    target_coordinate: self.target_coordinate,
                }))
            }
            PlayerAction::ThrowTeamMate => {
                let seq = ThrowTeamMate::build_sequence(&ThrowTeamMateParams {
                    thrown_player_id: self.thrown_player_id.clone(),
                    ..Default::default()
                });
                StepOutcome::next().push_seq(seq)
            }
            // Java :224-230: with parameters the kick carries fNumDice and fKickedPlayerId.
            PlayerAction::KickTeamMate => {
                let params = if with_parameter {
                    KickTeamMateParams { kicked_player_id: self.kicked_player_id.clone(), num_dice: self.num_dice }
                } else {
                    KickTeamMateParams::default()
                };
                StepOutcome::next().push_seq(KickTeamMate::build_sequence(&params))
            }
            PlayerAction::Blitz => {
                let seq = if with_parameter {
                    BlitzBlock::build_sequence(&BlitzBlockParams {
                        block_defender_id: self.block_defender_id.clone(),
                        using_stab: self.using_stab.unwrap_or(false),
                        ..Default::default()
                    })
                } else {
                    BlitzBlock::build_sequence(&BlitzBlockParams::default())
                };
                StepOutcome::next().push_seq(seq)
            }
            // Java: `case BLOCK: case MULTIPLE_BLOCK:` -- a bb2016 Multiple Block is an ordinary
            // Block sequence; StepEndBlocking pushes the second one (MULTI_BLOCK_DEFENDER_ID).
            PlayerAction::Block | PlayerAction::MultipleBlock => {
                let seq = if with_parameter {
                    Block::build_sequence(&BlockParams {
                        block_defender_id: self.block_defender_id.clone(),
                        using_stab: self.using_stab.unwrap_or(false),
                        ..Default::default()
                    })
                } else {
                    Block::build_sequence(&BlockParams::default())
                };
                StepOutcome::next().push_seq(seq)
            }
            PlayerAction::Foul => {
                // Java StepEndSelecting.dispatch FOUL: when dispatching with parameters, push
                // `new Foul.SequenceParams(gameState, fFoulDefenderId, false)` — the chosen foul
                // target MUST be threaded into the Foul generator (usingChainsaw=false; the
                // FoulChainsaw step decides chainsaw use at runtime). Passing FoulParams::default()
                // dropped the target → StepInitFouling never set game.defender_id → StepFoul rolled
                // no armour → StepReferee saw no injury → NEXT → EjectPlayer wrongly ejected the
                // fouler (turnover). Mirror the BLOCK case's `with_parameter` gate.
                let seq = if with_parameter {
                    Foul::build_sequence(&FoulParams {
                        fouled_defender_id: self.foul_defender_id.clone(),
                        using_chainsaw: false,
                    })
                } else {
                    Foul::build_sequence(&FoulParams::default())
                };
                StepOutcome::next().push_seq(seq)
            }
            PlayerAction::Move
            | PlayerAction::FoulMove
            | PlayerAction::PassMove
            | PlayerAction::ThrowTeamMateMove
            | PlayerAction::KickTeamMateMove
            | PlayerAction::HandOverMove
            | PlayerAction::Gaze => {
                // Java: case MOVE: if (playerState.isRooted()) → EndPlayerAction; else fall through
                if player_action == PlayerAction::Move {
                    let is_rooted = game.acting_player.player_id.as_deref()
                        .and_then(|id| game.field_model.player_state(id))
                        .map(|s| s.is_rooted())
                        .unwrap_or(false);
                    if is_rooted {
                        // Java :254-256 `endGenerator.pushSequence(endParams)`, endParams (:200) =
                        // `new EndPlayerAction.SequenceParams(getGameState(), true, true, false)`.
                        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                            feeding_allowed: true,
                            end_player_action: true,
                            end_turn: false,
                        });
                        return StepOutcome::next().push_seq(seq);
                    }
                }
                let seq = if with_parameter {
                    Move::build_sequence(&MoveParams {
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                        ..Default::default()
                    })
                } else {
                    Move::build_sequence(&MoveParams::default())
                };
                StepOutcome::next().push_seq(seq)
            }
            PlayerAction::BlitzMove => {
                let seq = if with_parameter {
                    BlitzMove::build_sequence(&BlitzMoveParams {
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                    })
                } else {
                    BlitzMove::build_sequence(&BlitzMoveParams::default())
                };
                StepOutcome::next().push_seq(seq)
            }
            PlayerAction::RemoveConfusion => {
                // Java :278-281: actingPlayer.setHasMoved(true); endGenerator.pushSequence(endParams),
                // endParams (:200) = (true, true, false).
                game.acting_player.has_moved = true;
                let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                    feeding_allowed: true,
                    end_player_action: true,
                    end_turn: false,
                });
                StepOutcome::next().push_seq(seq)
            }
            PlayerAction::StandUp => {
                // Java: if inflictsConfusion → move seq; else → end seq
                let has_gaze = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::INFLICTS_CONFUSION))
                    .unwrap_or(false);
                let seq = if has_gaze {
                    Move::build_sequence(&MoveParams {
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                        ..Default::default()
                    })
                } else {
                    // Java :286 endParams (:200) = (true, true, false).
                    EndPlayerAction::build_sequence(&EndPlayerActionParams {
                        feeding_allowed: true,
                        end_player_action: true,
                        end_turn: false,
                    })
                };
                StepOutcome::next().push_seq(seq)
            }
            PlayerAction::StandUpBlitz => {
                // Java :289-292: game.getTurnData().setBlitzUsed(true); endGenerator.pushSequence(endParams),
                // endParams (:200) = (true, true, false).
                game.set_blitz_used(true);
                let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                    feeding_allowed: true,
                    end_player_action: true,
                    end_turn: false,
                });
                StepOutcome::next().push_seq(seq)
            }
            _ => {
                let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                    feeding_allowed: true,
                    end_player_action: false,
                    end_turn: false,
                });
                StepOutcome::next().push_seq(seq)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState};
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    #[test]
    fn end_turn_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push EndPlayerAction sequence");
    }

    /// The END_PLAYER_ACTION / END_TURN init parameters of the pushed EndPlayerAction sequence's
    /// INIT_FEEDING step (Java `generator/bb2016/EndPlayerAction`).
    fn end_flags(out: &StepOutcome) -> (bool, bool) {
        let init = out.pushes.iter().flatten().find(|s| s.step_id == StepId::InitFeeding)
            .expect("the EndPlayerAction sequence is pushed");
        let epa = init.params.iter().find_map(|p| match p { StepParameter::EndPlayerAction(v) => Some(*v), _ => None });
        let et = init.params.iter().find_map(|p| match p { StepParameter::EndTurn(v) => Some(*v), _ => None });
        (epa.expect("END_PLAYER_ACTION"), et.expect("END_TURN"))
    }

    /// Java bb2016 `StepEndSelecting.executeStep` :158-161: `if (fEndTurn || fEndPlayerAction)`
    /// pushes `new EndPlayerAction.SequenceParams(getGameState(), true, true, fEndTurn)` --
    /// endPlayerAction is the literal `true`, also when only fEndTurn is set.
    #[test]
    fn an_ended_turn_pushes_end_player_action_true() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(end_flags(&out), (true, true));

        let mut step = StepEndSelecting::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(end_flags(&out), (true, false));
    }

    /// Java bb2016 `StepEndSelecting.dispatchPlayerAction` :200:
    /// `endParams = new EndPlayerAction.SequenceParams(getGameState(), true, true, false)`, pushed
    /// by `case MOVE` when the player is rooted (:254-256), `case REMOVE_CONFUSION` (:278-281),
    /// `case STAND_UP` without inflictsConfusion (:282-288) and `case STAND_UP_BLITZ` (:289-292).
    #[test]
    fn the_dispatch_arms_that_end_the_action_push_end_player_action_true() {
        // :254-256 a rooted MOVE
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING).change_rooted(true));
        let out = StepEndSelecting::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(end_flags(&out), (true, false), "rooted MOVE");

        for action in [PlayerAction::RemoveConfusion, PlayerAction::StandUp, PlayerAction::StandUpBlitz] {
            let mut game = make_game();
            let mut step = StepEndSelecting::new();
            step.dispatch_player_action = Some(action);
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(end_flags(&out), (true, false), "{action:?}");
        }
    }

    #[test]
    fn end_player_action_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
    }

    /// Java `bb2016/move/StepEndSelecting.executeStep`, the blood-lust branch:
    /// ```java
    /// } else if (actingPlayer.isSufferingBloodLust()) {
    ///     if (fDispatchPlayerAction != null) {
    ///         if (!fDispatchPlayerAction.isMoving()) { fDispatchPlayerAction = PlayerAction.MOVE; }
    ///         dispatchPlayerAction(fDispatchPlayerAction, false);
    /// ```
    /// The client declares a bb2016 blitz as **BLITZ_MOVE**, which `isMoving()` accepts, so Java
    /// keeps it and dispatches the **BlitzMove** sequence with the acting player's action still
    /// BLITZ_MOVE. Rust stores that declaration as `PlayerAction::Blitz`, whose `is_moving()` is
    /// false — so it must be recognised here or a blood-lusting blitzer is downgraded to a plain
    /// MOVE and the agent can never fire its block (`MoveReplay.decide` requires
    /// `"BlitzMove".equals(f.paNow)`).
    #[test]
    fn blood_lust_keeps_a_declared_blitz_as_blitz_move() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let pid = "home_01".to_string();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));
        game.acting_player.set_player(pid.clone(), PlayerAction::Blitz);
        game.acting_player.suffering_blood_lust = true;
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Blitz);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::BlitzMove),
            "Java's acting player is BLITZ_MOVE here, not MOVE");
        let pushed = out.pushes.first().expect("a sequence must be pushed");
        let ids: Vec<_> = pushed.iter().map(|s| s.step_id).collect();
        let want: Vec<_> = BlitzMove::build_sequence(&BlitzMoveParams::default())
            .iter().map(|s| s.step_id).collect();
        assert_eq!(ids, want, "Java dispatches BLITZ_MOVE -> the BlitzMove sequence");
    }

    #[test]
    fn dispatch_block_pushes_block_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Block);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "BLOCK should push Block sequence");
    }

    /// Java bb2016 StepEndSelecting: `case BLOCK: case MULTIPLE_BLOCK:` push the same Block
    /// sequence (Q6.9: Rust ended the action instead, so a declared Multiple Block did nothing).
    #[test]
    fn dispatch_multiple_block_pushes_the_block_sequence() {
        let ids = |action: PlayerAction| {
            let mut game = make_game();
            let mut step = StepEndSelecting::new();
            step.dispatch_player_action = Some(action);
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            out.pushes.iter().flatten().map(|s| format!("{:?}", s.step_id)).collect::<Vec<_>>()
        };
        let block = ids(PlayerAction::Block);
        assert!(!block.is_empty());
        assert_eq!(ids(PlayerAction::MultipleBlock), block);
    }

    #[test]
    fn dispatch_foul_pushes_foul_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Foul);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "FOUL should push Foul sequence");
    }

    /// Java bb2016 StepEndSelecting :139-142 consumes NR_OF_DICE and :224-226 pushes the
    /// KickTeamMate sequence with fNumDice and fKickedPlayerId.
    #[test]
    fn dispatch_kick_team_mate_threads_the_kicked_player_and_the_dice() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        assert!(step.set_parameter(&StepParameter::NrOfDice(1)));
        assert!(step.consumes_parameter(&StepParameter::NrOfDice(1)));
        step.set_parameter(&StepParameter::KickedPlayerId(Some("kicked".into())));
        step.dispatch_player_action = Some(PlayerAction::KickTeamMate);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let init = out.pushes.iter().flatten().find(|s| s.step_id == StepId::InitKickTeamMate)
            .expect("the kick sequence is pushed");
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::NrOfDice(1))));
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::KickedPlayerId(Some(id)) if id == "kicked")));
    }

    #[test]
    fn dispatch_foul_threads_foul_defender_id_into_init_fouling() {
        // Regression: dispatching a FOUL with a chosen target must thread that target into the
        // Foul generator so StepInitFouling sets game.defender_id (else StepFoul rolls no armour,
        // StepReferee sees no injury and NEXTs → EjectPlayer wrongly ejects the fouler = turnover).
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Foul);
        step.foul_defender_id = Some("victim".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        let has_target = out.pushes.iter().flatten().any(|s| {
            s.step_id == StepId::InitFouling
                && s.params.iter().any(|p| matches!(p, StepParameter::FoulDefenderId(id) if id == "victim"))
        });
        assert!(has_target,
            "dispatched FOUL must push an InitFouling carrying FoulDefenderId(\"victim\")");
    }

    #[test]
    fn dispatch_pass_pushes_pass_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Pass);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "PASS should push Pass sequence");
    }

    /// Java bb2016 StepEndSelecting.dispatchPlayerAction groups THROW_BOMB and HAIL_MARY_BOMB
    /// into the same arm as PASS. Both were missing, so a declared bomb dispatched to nothing and
    /// the activation was a pure no-op (post_hash == pre_hash) while Java threw the bomb.
    #[test]
    fn dispatch_bomb_actions_push_pass_sequence() {
        for pa in [PlayerAction::ThrowBomb, PlayerAction::HailMaryBomb] {
            let mut game = make_game();
            let mut step = StepEndSelecting::new();
            step.dispatch_player_action = Some(pa);
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert!(!out.pushes.is_empty(), "{pa:?} must push the Pass sequence, like Java");
        }
    }

    #[test]
    fn dispatch_move_pushes_move_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Move);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "MOVE should push Move sequence");
    }

    #[test]
    fn dispatch_blitz_move_pushes_blitz_move_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::BlitzMove);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "BLITZ_MOVE should push BlitzMove sequence");
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndSelecting::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_dispatch_player_action_accepted() {
        let mut step = StepEndSelecting::new();
        assert!(step.set_parameter(&StepParameter::DispatchPlayerAction(Some(PlayerAction::Block))));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Block));
    }

    #[test]
    fn set_parameter_move_stack_accepted() {
        let mut step = StepEndSelecting::new();
        let stack = vec![FieldCoordinate::new(5, 5)];
        assert!(step.set_parameter(&StepParameter::MoveStack(stack.clone())));
        assert_eq!(step.move_stack, stack);
    }

    #[test]
    fn no_action_fallback_returns_next_step() {
        let mut game = make_game();
        // No dispatch_player_action and no acting_player.player_action → Select sequence
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn move_action_when_rooted_pushes_end_player_action() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let rooted_state = PlayerState::new(PS_STANDING).change_rooted(true);
        game.field_model.set_player_state("p1", rooted_state);
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "rooted Move player should push EndPlayerAction, not Move");
    }

    #[test]
    fn move_action_when_rooted_and_can_gaze_pushes_select_sequence() {
        // Java: dispatchPlayerAction() guard —
        //   if (pPlayerAction == MOVE && playerState.isRooted() && UtilPlayer.canGaze(...))
        //       → Select.pushSequence(...); return;
        // A rooted player who still has a gaze option available must be routed back to
        // Select (not straight to EndPlayerAction) so they can choose to gaze instead.
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;

        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "gazer".into(), name: "gazer".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::HypnoticGaze)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("gazer", FieldCoordinate::new(5, 5));
        let rooted_state = PlayerState::new(PS_STANDING).change_active(true).change_rooted(true);
        game.field_model.set_player_state("gazer", rooted_state);
        // adjacent target with a tackle zone, required for canGaze() to be true
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "target".into(), name: "target".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("target", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("target", PlayerState::new(PS_STANDING));

        game.acting_player.player_id = Some("gazer".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.first().and_then(|seq| seq.first()).map(|s| s.step_id), Some(StepId::InitSelecting),
            "rooted player who canGaze must be routed back to Select, not EndPlayerAction");
    }

    #[test]
    fn move_action_when_not_rooted_pushes_move_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
    }

    #[test]
    fn blood_lust_non_moving_action_redirected_to_move_sequence() {
        // isSufferingBloodLust=true with a non-moving action (Block) → redirected to MOVE sequence
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.acting_player.suffering_blood_lust = true;
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "blood lust should push Move sequence for non-moving action");
    }

    #[test]
    fn blood_lust_already_moving_keeps_move_sequence() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.suffering_blood_lust = true;
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "blood lust should still push Move sequence for moving action");
    }

    #[test]
    fn remove_confusion_sets_has_moved_and_pushes_end_player_action() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::RemoveConfusion);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "RemoveConfusion should push EndPlayerAction sequence");
        assert!(game.acting_player.has_moved, "RemoveConfusion must set has_moved=true");
    }

    #[test]
    fn stand_up_without_gaze_pushes_end_player_action() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::StandUp);
        // acting_player has no player_id set → no gaze skill → EndPlayerAction path
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "StandUp without HypnoticGaze should push EndPlayerAction");
    }

    #[test]
    fn stand_up_blitz_sets_blitz_used_and_pushes_end_player_action() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::StandUpBlitz);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "StandUpBlitz should push EndPlayerAction sequence");
        assert!(game.turn_data().blitz_used, "StandUpBlitz must set blitz_used=true");
    }
}
