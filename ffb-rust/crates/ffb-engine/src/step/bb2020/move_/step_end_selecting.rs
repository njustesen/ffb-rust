use ffb_model::enums::PlayerAction;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2020::baleful_hex::{BalefulHex, BalefulHexParams};
use crate::step::generator::bb2020::black_ink::{BlackInk, BlackInkParams};
use crate::step::generator::bb2020::blitz_block::{BlitzBlock, BlitzBlockParams};
use crate::step::generator::bb2025::blitz_move::{BlitzMove, BlitzMoveParams};
use crate::step::generator::bb2020::block::{Block, BlockParams};
use crate::step::generator::bb2020::catch_of_the_day::{CatchOfTheDay, CatchOfTheDayParams};
use crate::step::generator::bb2025::end_player_action::{EndPlayerAction, EndPlayerActionParams};
use crate::step::generator::bb2025::foul::{Foul, FoulParams};
use crate::step::generator::bb2025::furious_outburst::FuriousOutburst;
use crate::step::generator::bb2025::look_into_my_eyes::{LookIntoMyEyes, LookIntoMyEyesParams};
use crate::step::generator::bb2025::move_::{Move, MoveParams};
use crate::step::generator::bb2025::multi_block::{MultiBlock, MultiBlockParams};
use crate::step::generator::bb2025::pass::{Pass, PassParams};
use crate::step::generator::bb2020::raiding_party::{RaidingParty, RaidingPartyParams};
use crate::step::generator::bb2025::select::{Select, SelectParams};
use crate::step::generator::bb2025::select_blitz_target::SelectBlitzTarget;
use crate::step::generator::bb2025::then_i_started_blastin::ThenIStartedBlastin as ThenIStartedBlastinGen;
use crate::step::generator::bb2020::throw_keg::{ThrowKeg, ThrowKegParams};
use crate::step::generator::bb2025::throw_team_mate::{ThrowTeamMate, ThrowTeamMateParams};
use crate::step::generator::bb2020::treacherous::{Treacherous, TreacherousParams};
use crate::step::generator::bb2025::activation_sequence_builder::ActivationSequenceBuilder;
use crate::step::generator::sequence::{Sequence, labels};
use ffb_model::enums::Rules;
#[cfg(test)]
use crate::step::framework::StepAction;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.move.StepEndSelecting (no USING_CHOMP,
/// no CHECK_FORGO; `isRooted()` where bb2025 has `isPinned()`; GAZE_SELECT; no PUNT, PUNT_MOVE,
/// SECURE_THE_BALL, AUTO_GAZE_ZOAT or FORGO case; a Blood-Lusted gazer keeps its victim).
///
/// The last step in any SELECT sequence.  It reads all accumulated StepParameters
/// and dispatches to the appropriate action sequence by pushing generators onto
/// the step stack.
pub struct StepEndSelecting {
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: fDispatchPlayerAction
    pub dispatch_player_action: Option<PlayerAction>,
    /// Java: bloodlustAction
    pub bloodlust_action: Option<PlayerAction>,
    /// Java: fMoveStack (FieldCoordinate[])
    pub move_stack: Vec<FieldCoordinate>,
    /// Java: moveStart
    pub move_start: Option<FieldCoordinate>,
    /// Java: fGazeVictimId
    pub gaze_victim_id: Option<String>,
    /// Java: fBlockDefenderId
    pub block_defender_id: Option<String>,
    /// Java: fUsingStab (Boolean tristate)
    pub using_stab: Option<bool>,
    /// Java: usingChainsaw
    pub using_chainsaw: bool,
    /// Java: usingVomit
    pub using_vomit: bool,
    /// Java: usingBreatheFire
    pub using_breathe_fire: bool,
    /// Java: fFoulDefenderId
    pub foul_defender_id: Option<String>,
    /// Java: fTargetCoordinate
    pub target_coordinate: Option<FieldCoordinate>,
    /// Java: fHailMaryPass
    pub hail_mary_pass: bool,
    /// Java: kicked
    pub kicked: bool,
    /// Java: fThrownPlayerId
    pub thrown_player_id: Option<String>,
    /// Java: fKickedPlayerId
    pub kicked_player_id: Option<String>,
    /// Java: fNumDice
    pub num_dice: i32,
    /// Java: targetPlayerId
    pub target_player_id: Option<String>,
    /// Java: ballAndChainRrSetting
    pub ball_and_chain_rr_setting: Option<String>,
    /// Java: blockTargets (List<BlockTarget> — here stored as defender IDs)
    /// Java `StepEndSelecting.fBlockTargets` is `List<BlockTarget>` - each carries its own
    /// `BlockKind`, which BB2020's multiple-block STAB group is grouped by.
    pub block_targets: Vec<ffb_model::model::block_target::BlockTarget>,
}

impl StepEndSelecting {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            dispatch_player_action: None,
            bloodlust_action: None,
            move_stack: Vec::new(),
            move_start: None,
            gaze_victim_id: None,
            block_defender_id: None,
            using_stab: None,
            using_chainsaw: false,
            using_vomit: false,
            using_breathe_fire: false,
            foul_defender_id: None,
            target_coordinate: None,
            hail_mary_pass: false,
            kicked: false,
            thrown_player_id: None,
            kicked_player_id: None,
            num_dice: 0,
            target_player_id: None,
            ball_and_chain_rr_setting: None,
            block_targets: Vec::new(),
        }
    }
}

impl Default for StepEndSelecting {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndSelecting {
    fn id(&self) -> StepId { StepId::EndSelecting }

    /// Java bb2020.move.StepEndSelecting `toJsonValue` (:421-445). MOVE_STACK is null until the
    /// parameter arrives (Rust keeps an empty vector); USING_STAB is a Boolean, absent while null.
    /// No CHECK_FORGO / USING_CHOMP in bb2020.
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
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
        obj.insert("usingVomit".into(), self.using_vomit.into());
        obj.insert("usingBreatheFire".into(), self.using_breathe_fire.into());
        obj.insert("foulDefenderId".into(), self.foul_defender_id.as_deref().into());
        obj.insert("targetCoordinate".into(), step_json::coordinate(self.target_coordinate));
        obj.insert("hailMaryPass".into(), self.hail_mary_pass.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("kickedPlayerId".into(), self.kicked_player_id.as_deref().into());
        obj.insert("nrOfDice".into(), self.num_dice.into());
        obj.insert("selectedBlockTargets".into(),
            serde_json::Value::Array(self.block_targets.iter().map(|t| t.to_json_value()).collect()));
        obj.insert("targetPlayerId".into(), self.target_player_id.as_deref().into());
        obj.insert("playerAction".into(), self.bloodlust_action.map(|a| a.name()).into());
    }

    /// Java bb2020.move.StepEndSelecting `initFrom` (:448-475), in its order: END_TURN,
    /// END_PLAYER_ACTION, DISPATCH_PLAYER_ACTION, MOVE_STACK (null reads as the empty vector),
    /// GAZE_VICTIM_ID, BLOCK_DEFENDER_ID, USING_CHAINSAW, USING_VOMIT, USING_STAB (a Boolean),
    /// FOUL_DEFENDER_ID, TARGET_COORDINATE, HAIL_MARY_PASS, THROWN_PLAYER_ID, KICKED_PLAYER_ID,
    /// NR_OF_DICE, SELECTED_BLOCK_TARGETS (cleared, then each `BlockTarget.initFrom`),
    /// TARGET_PLAYER_ID, PLAYER_ACTION, USING_BREATHE_FIRE. moveStart, kicked and
    /// ballAndChainRrSetting are not in Java's JSON.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.dispatch_player_action = j.opt_str("dispatchPlayerAction").and_then(|a| PlayerAction::for_name_java(&a));
        self.move_stack = j.coordinates("moveStack");
        self.gaze_victim_id = j.opt_str("gazeVictimId");
        self.block_defender_id = j.opt_str("blockDefenderId");
        self.using_chainsaw = j.bool("usingChainsaw");
        self.using_vomit = j.bool("usingVomit");
        self.using_stab = j.opt_bool("usingStab");
        self.foul_defender_id = j.opt_str("foulDefenderId");
        self.target_coordinate = j.coordinate("targetCoordinate");
        self.hail_mary_pass = j.bool("hailMaryPass");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.kicked_player_id = j.opt_str("kickedPlayerId");
        self.num_dice = j.i32("nrOfDice");
        self.block_targets = obj.get("selectedBlockTargets").and_then(|v| v.as_array())
            .map(|a| a.iter().map(ffb_model::model::block_target::BlockTarget::from_json).collect())
            .unwrap_or_default();
        self.target_player_id = j.opt_str("targetPlayerId");
        self.bloodlust_action = j.opt_str("playerAction").and_then(|a| PlayerAction::for_name_java(&a));
        self.using_breathe_fire = j.bool("usingBreatheFire");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: no commands handled — only executeStep() in start()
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
            // Java: HAIL_MARY_PASS (published from a client command field, FINISH_BACKLOG R5.1).
            StepParameter::HailMaryPassFlag(v) => { self.hail_mary_pass = *v; true }
            StepParameter::MoveStart(v) => { self.move_start = Some(*v); true }
            StepParameter::MoveStack(v) => { self.move_stack = v.clone(); true }
            StepParameter::TargetCoordinate(v) => { self.target_coordinate = Some(*v); true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerId(v) => { self.kicked_player_id = v.clone(); true }
            StepParameter::NrOfDice(v) => { self.num_dice = *v; true }
            StepParameter::UsingStab(v) => { self.using_stab = Some(*v); true }
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; true }
            StepParameter::UsingVomit(v) => { self.using_vomit = *v; true }
            StepParameter::UsingBreatheFire(v) => { self.using_breathe_fire = *v; true }
            StepParameter::BlockTargets(v) => { self.block_targets = v.clone(); true }
            StepParameter::IsKickedPlayer(v) => { self.kicked = *v; true }
            StepParameter::TargetPlayerId(v) => { self.target_player_id = v.clone(); true }
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            StepParameter::BallAndChainRrSetting(v) => { self.ball_and_chain_rr_setting = v.clone(); true }
            _ => false,
        }
    }

    // Java: setParameter consume()s every key it accepts (the full list above).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::BlockDefenderId(_) | StepParameter::DispatchPlayerAction(_)
            | StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_)
            | StepParameter::FoulDefenderId(_) | StepParameter::GazeVictimId(_)
            | StepParameter::HailMaryPassFlag(_) | StepParameter::MoveStart(_)
            | StepParameter::MoveStack(_) | StepParameter::TargetCoordinate(_)
            | StepParameter::ThrownPlayerId(_) | StepParameter::KickedPlayerId(_)
            | StepParameter::NrOfDice(_) | StepParameter::UsingStab(_)
            | StepParameter::UsingChainsaw(_) | StepParameter::UsingVomit(_)
            | StepParameter::UsingBreatheFire(_)
            | StepParameter::BlockTargets(_) | StepParameter::IsKickedPlayer(_)
            | StepParameter::TargetPlayerId(_) | StepParameter::BloodLustAction(_)
            | StepParameter::BallAndChainRrSetting(_))
    }
}

impl StepEndSelecting {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        // Java: if (fEndTurn || fEndPlayerAction) {
        //   game.getFieldModel().clearMultiBlockTargets()
        //   EndPlayerAction generator push (feeding_allowed=true, end_player_action=true, end_turn=fEndTurn, check_forgo=checkForgo)
        // }
        if self.end_turn || self.end_player_action {
            // Java: game.getFieldModel().clearMultiBlockTargets()
            game.field_model.clear_multi_block_targets();
            let params = EndPlayerActionParams {
                feeding_allowed: true,
                end_player_action: true,
                end_turn: self.end_turn,
                check_forgo: false,
                            rules: game.rules, revision: game.server_revision,
            };
            let seq = EndPlayerAction::build_sequence(&params);
            return StepOutcome::next().push_seq(seq);
        }

        // Java: else if (actingPlayer.isSufferingBloodLust()) { ... complex bloodlust dispatch ... }
        let suffering_blood_lust = game.acting_player.suffering_blood_lust;
        if suffering_blood_lust {
            if self.dispatch_player_action.is_some() || self.bloodlust_action.is_some() {
                let action = if let Some(bl) = self.bloodlust_action {
                    // Java: fDispatchPlayerAction = bloodlustAction
                    if bl == PlayerAction::Move {
                        // Java: UtilServerSteps.changePlayerAction(this, actingPlayer.getPlayerId(), bloodlustAction, false)
                        if let Some(ref pid) = game.acting_player.player_id.clone() {
                            crate::step::util_server_steps::change_player_action(game, pid, bl, false);
                        }
                    }
                    bl
                } else {
                    let dpa = self.dispatch_player_action.unwrap();
                    if dpa == PlayerAction::Blitz {
                        // Java: UtilServerSteps.changePlayerAction(this, actingPlayer.getPlayerId(), fDispatchPlayerAction, actingPlayer.isJumping())
                        let jumping = game.acting_player.jumping;
                        if let Some(ref pid) = game.acting_player.player_id.clone() {
                            crate::step::util_server_steps::change_player_action(game, pid, dpa, jumping);
                        }
                    }
                    // Java bb2020 has no `GAZE -> fGazeVictimId = null` arm (bb2025 :261): a
                    // Blood-Lusted bb2020 gazer still gazes its selected victim.
                    dpa
                };
                let with_param = self.bloodlust_action.is_none()
                    || !action.is_moving();
                return self.dispatch_player_action(game, action, with_param);
            } else {
                // Java: if (!actingPlayer.getPlayerAction().isMoving()) changePlayerAction to MOVE
                let current_action = game.acting_player.player_action;
                if let Some(act) = current_action {
                    if !act.is_moving() {
                        let jumping = game.acting_player.jumping;
                        if let Some(ref pid) = game.acting_player.player_id.clone() {
                            crate::step::util_server_steps::change_player_action(game, pid, PlayerAction::Move, jumping);
                        }
                    }
                }
                let act = game.acting_player.player_action;
                return self.dispatch_player_action(game, act.unwrap_or(PlayerAction::Move), false);
            }
        }

        // Java: else if (fDispatchPlayerAction != null) {
        //   dispatchPlayerAction(fDispatchPlayerAction, true)
        // }
        if let Some(dpa) = self.dispatch_player_action {
            return self.dispatch_player_action(game, dpa, true);
        }

        // Java: else {
        //   dispatchPlayerAction(actingPlayer.getPlayerAction(), false)
        // }
        let act = game.acting_player.player_action;
        self.dispatch_player_action(game, act.unwrap_or(PlayerAction::Move), false)
    }

    /// 1:1 translation of `private void dispatchPlayerAction(PlayerAction, boolean)`.
    ///
    /// Reads the acting player's state and pushes the appropriate sequence.
    /// `with_param` mirrors Java's `pWithParameter` — when true, the stored field values
    /// (block_defender_id, target_coordinate, move_stack, etc.) are forwarded as params.
    fn dispatch_player_action(
        &self,
        game: &mut Game,
        player_action: PlayerAction,
        with_param: bool,
    ) -> StepOutcome {
        // Java: PlayerState playerState = game.getFieldModel().getPlayerState(game.getActingPlayer().getPlayer())
        let player_state = game.acting_player.player_id.as_deref()
            .and_then(|id| game.field_model.player_state(id));

        // Java: if (pPlayerAction == null || (pPlayerAction == MOVE && playerState.isPinned() && UtilPlayer.canGaze(...)))
        //   → clearMultiBlockTargets; Select.push(false)
        let pinned_and_can_gaze = player_state
            .map(|ps| ps.is_rooted())
            .unwrap_or(false);
        let can_gaze = game.acting_player.player_id.as_deref()
            .map(|pid| UtilPlayer::can_gaze(game, pid))
            .unwrap_or(false);
        if player_action == PlayerAction::Move && pinned_and_can_gaze && can_gaze {
            // Java: game.getFieldModel().clearMultiBlockTargets()
            game.field_model.clear_multi_block_targets();
            let seq = Select::build_sequence(&SelectParams { update_persistence: false, is_blitz_move: false, rules: game.rules, ..Default::default() });
            return StepOutcome::next().push_seq(seq);
        }

        // Common end-player-action params used by several cases below.
        let end_params = EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: false,
            check_forgo: false,
                    rules: game.rules, revision: game.server_revision,
        };
        // Select params used by special-skill cases (Treacherous, RaidingParty, etc.).
        // Java: new Select.SequenceParams(getGameState(), true, blockTargets)
        let select_params = SelectParams {
            update_persistence: true,
            is_blitz_move: false,
            block_targets: self.block_targets.clone(),
                    rules: game.rules,
        };

        match player_action {
            // ── BLITZ_SELECT ──────────────────────────────────────────────────
            PlayerAction::BlitzSelect => {
                // Java: selectBlitzTarget.pushSequence(new SequenceGenerator.SequenceParams(getGameState()))
                let seq = SelectBlitzTarget::build_sequence(game.rules);
                StepOutcome::next().push_seq(seq)
            }

            // ── GAZE_SELECT ───────────────────────────────────────────────────
            // Java: `bb2020/move/StepEndSelecting:270` pushes SelectGazeTarget for GAZE_SELECT.
            PlayerAction::GazeSelect => {
                let seq = crate::step::generator::bb2020::SelectGazeTarget::build_sequence();
                StepOutcome::next().push_seq(seq)
            }

            // ── PASS / HAIL_MARY_PASS / THROW_BOMB / HAIL_MARY_BOMB / HAND_OVER ──
            PlayerAction::Pass
            | PlayerAction::HailMaryPass
            | PlayerAction::ThrowBomb
            | PlayerAction::HailMaryBomb
            | PlayerAction::HailMaryPass
            | PlayerAction::HandOver => {
                let params = PassParams {
                    target_coordinate: if with_param { self.target_coordinate } else { None },
                                    rules: game.rules,
                };
                let seq = Pass::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── THROW_TEAM_MATE / KICK_TEAM_MATE ─────────────────────────────
            pa @ (PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate) => {
                // Belt-and-braces: `self.kicked` comes from the published `IsKickedPlayer`
                // parameter, and the declared action says the same thing. (An earlier note here
                // claimed that parameter never reaches this step — that was WRONG, and verified
                // so by tracing the publish: it does arrive, and the same instance dispatches
                // with it. Kicks behaved as throws because the agent's `is_handled_acting_action`
                // omitted KickTeamMate, so a kick was deselected before any of this ran.)
                let is_kicked = self.kicked || pa == PlayerAction::KickTeamMate;
                let params = if with_param {
                    ThrowTeamMateParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                        thrown_player_id: self.thrown_player_id.clone(),
                        is_kicked,
                        target_coordinate: self.target_coordinate,
                        rules: game.rules,
                    }
                } else {
                    // `rules` must be carried here too — the Default is BB2025, which would give a
                    // BB2020 game the wrong TTM tail.
                    ThrowTeamMateParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, is_kicked, ..Default::default() }
                };
                let seq = ThrowTeamMate::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── BLITZ ─────────────────────────────────────────────────────────
            PlayerAction::Blitz => {
                let params = if with_param {
                    BlitzBlockParams {
                        block_defender_id: self.block_defender_id.clone(),
                        using_stab: self.using_stab.unwrap_or(false),
                        using_chainsaw: self.using_chainsaw,
                        using_vomit: self.using_vomit,
                        using_breathe_fire: self.using_breathe_fire,
                        ..Default::default()
                    }
                } else {
                    BlitzBlockParams::default()
                };
                // Java `case BLITZ`: the BlitzBlock sequence and nothing else. The activation ran
                // in the SelectBlitzTarget sequence (BLITZ_SELECT), where blitzUsed was set too.
                StepOutcome::next().push_seq(BlitzBlock::build_sequence(&params))
            }

            // ── BLOCK ─────────────────────────────────────────────────────────
            PlayerAction::Block => {
                let params = if with_param {
                    BlockParams {
                        block_defender_id: self.block_defender_id.clone(),
                        using_stab: self.using_stab.unwrap_or(false),
                        using_chainsaw: self.using_chainsaw,
                        using_vomit: self.using_vomit,
                        using_breathe_fire: self.using_breathe_fire,
                        ..Default::default()
                    }
                } else {
                    BlockParams::default()
                };
                let seq = Block::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── MULTIPLE_BLOCK ────────────────────────────────────────────────
            PlayerAction::MultipleBlock => {
                let params = if with_param {
                    MultiBlockParams { block_targets: self.block_targets.clone(), rules: game.rules, }
                } else {
                    MultiBlockParams { block_targets: Vec::new(), rules: game.rules, }
                };
                let seq = MultiBlock::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── FOUL ──────────────────────────────────────────────────────────
            PlayerAction::Foul => {
                let params = if with_param {
                    FoulParams {
                        fouled_defender_id: self.foul_defender_id.clone(),
                        using_chainsaw: self.using_chainsaw,
                                            rules: game.rules,
                    }
                } else {
                    // (`FoulParams::default()` carries `rules: Bb2025`.)
                    FoulParams { rules: game.rules, ..Default::default() }
                };
                let seq = Foul::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── MOVE (pinned) — falls into EndPlayerAction ────────────────────
            PlayerAction::Move if player_state.map(|ps| ps.is_rooted()).unwrap_or(false) => {
                let seq = EndPlayerAction::build_sequence(&end_params);
                StepOutcome::next().push_seq(seq)
            }

            // ── MOVE / FOUL_MOVE / PASS_MOVE / THROW_TEAM_MATE_MOVE / ─────────
            // ── KICK_TEAM_MATE_MOVE / HAND_OVER_MOVE / GAZE / PUNT_MOVE / ─────
            // ── SECURE_THE_BALL ──────────────────────────────────────────────
            PlayerAction::Move
            | PlayerAction::FoulMove
            | PlayerAction::PassMove
            | PlayerAction::ThrowTeamMateMove
            | PlayerAction::KickTeamMateMove
            | PlayerAction::HandOverMove
            | PlayerAction::Gaze
            // GAZE_MOVE has no case of its own in Java: the client's first CLIENT_MOVE after the
            // declaration dispatches the move. Rust's declare-only `PlayerActionChoice::GazeMove`
            // folds that step, so the declared action arrives here and opens the same Move sequence.
            | PlayerAction::GazeMove => {
                let params = if with_param {
                    MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                        move_start: self.move_start,
                        ball_and_chain_rr_setting: self.ball_and_chain_rr_setting.clone(),
                        bloodlust_action: None,
                                            rules: game.rules,
                    }
                } else {
                    MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() }
                };
                let seq = Move::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── BLITZ_MOVE / KICK_EM_BLITZ ────────────────────────────────────
            PlayerAction::BlitzMove | PlayerAction::KickEmBlitz => {
                let params = if with_param {
                    BlitzMoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                        move_start: self.move_start,
                        rules: game.rules,
                    }
                } else {
                    BlitzMoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() }
                };
                let seq = BlitzMove::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── REMOVE_CONFUSION ──────────────────────────────────────────────
            PlayerAction::RemoveConfusion => {
                // Java: actingPlayer.setHasMoved(true); endGenerator.pushSequence(endParams)
                game.acting_player.has_moved = true;
                let seq = EndPlayerAction::build_sequence(&end_params);
                StepOutcome::next().push_seq(seq)
            }

            // ── STAND_UP ──────────────────────────────────────────────────────
            PlayerAction::StandUp => {
                let seq = EndPlayerAction::build_sequence(&end_params);
                StepOutcome::next().push_seq(seq)
            }

            // ── STAND_UP_BLITZ ────────────────────────────────────────────────
            PlayerAction::StandUpBlitz => {
                // Java: game.getTurnData().setBlitzUsed(true); endGenerator.pushSequence(endParams)
                game.turn_data_mut().blitz_used = true;
                let seq = EndPlayerAction::build_sequence(&end_params);
                StepOutcome::next().push_seq(seq)
            }

            // ── TREACHEROUS ───────────────────────────────────────────────────
            PlayerAction::Treacherous => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       treacherousGenerator.pushSequence(new Treacherous.SequenceParams(getGameState(), IStepLabel.END_SELECTING))
                // Both sequences pushed; driver pushes in reverse so Treacherous runs first.
                let select_seq = Select::build_sequence(&select_params);
                let treacherous_seq = Treacherous::build_sequence(&TreacherousParams {
                    failure_label: labels::END_SELECTING.into(),
                });
                // Push order mirrors Java LITERALLY: selectGenerator.pushSequence first, the
                // special second — the stack is LIFO (driver drains outcome.pushes in order,
                // each sequence reversed onto the stack), so the LAST-pushed special runs FIRST,
                // then the select re-prompt. The old reversed order ran the SELECT sequence
                // first and the special was drained by end-of-activation gotos — 12 Treacherous
                // declarations in renegades bb2020 seed 1 produced ZERO StepTreacherous
                // dispatches while both engines stayed green (the skill never marked used).
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(treacherous_seq)
            }

            // ── RAIDING_PARTY ─────────────────────────────────────────────────
            PlayerAction::RaidingParty => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       radingParty.pushSequence(new RadingParty.SequenceParams(getGameState(), IStepLabel.END_SELECTING, null))
                let select_seq = Select::build_sequence(&select_params);
                let raiding_seq = RaidingParty::build_sequence(&RaidingPartyParams {
                    failure_label: labels::END_SELECTING.into(),
                    success_label: String::new(),
                });
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(raiding_seq)
            }

            // ── WISDOM_OF_THE_WHITE_DWARF ─────────────────────────────────────
            PlayerAction::WisdomOfTheWhiteDwarf => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       Sequence sequence = new Sequence(getGameState()); sequence.add(StepId.WISDOM_OF_THE_WHITE_DWARF)
                //       getGameState().getStepStack().push(sequence.getSequence())
                let select_seq = Select::build_sequence(&select_params);
                let wisdom_seq = vec![
                    crate::step::framework::SequenceStep::new(StepId::WisdomOfTheWhiteDwarf),
                ];
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(wisdom_seq)
            }

            // ── THROW_KEG ─────────────────────────────────────────────────────
            PlayerAction::ThrowKeg => {
                // Java: ThrowKeg.pushSequence(new ThrowKeg.SequenceParams(getGameState(), targetPlayerId))
                let seq = ThrowKeg::build_sequence(&ThrowKegParams {
                    player_id: self.target_player_id.clone(),
                });
                StepOutcome::next().push_seq(seq)
            }

            // ── LOOK_INTO_MY_EYES ─────────────────────────────────────────────
            PlayerAction::LookIntoMyEyes => {
                // Java: lookIntoMyEyes.pushSequence(new LookIntoMyEyes.SequenceParams(getGameState(), true, null))
                let seq = LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams {
                    push_select: true,
                    goto_on_end: String::new(),
                                    rules: game.rules,
                    server_revision: game.server_revision,
                });
                StepOutcome::next().push_seq(seq)
            }

            // ── BALEFUL_HEX ───────────────────────────────────────────────────
            PlayerAction::BalefulHex => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       balefulGenerator.pushSequence(new BalefulHex.SequenceParams(getGameState(), IStepLabel.END_SELECTING))
                let select_seq = Select::build_sequence(&select_params);
                let baleful_seq = BalefulHex::build_sequence(&BalefulHexParams {
                    failure_label: labels::END_SELECTING.into(),
                });
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(baleful_seq)
            }

            // ── BLACK_INK ─────────────────────────────────────────────────────
            PlayerAction::BlackInk => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       blackInkGenerator.pushSequence(new BlackInk.SequenceParams(getGameState(), IStepLabel.END_SELECTING, playerState))
                let select_seq = Select::build_sequence(&select_params);
                let black_ink_seq = BlackInk::build_sequence(&BlackInkParams {
                    failure_label: labels::END_SELECTING.into(),
                    old_player_state: player_state,
                });
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(black_ink_seq)
            }

            // ── CATCH_OF_THE_DAY ──────────────────────────────────────────────
            PlayerAction::CatchOfTheDay => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       cotdGenerator.pushSequence(new CatchOfTheDay.SequenceParams(getGameState(), IStepLabel.END_SELECTING))
                let select_seq = Select::build_sequence(&select_params);
                let cotd_seq = CatchOfTheDay::build_sequence(&CatchOfTheDayParams {
                    failure_label: labels::END_SELECTING.into(),
                });
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(cotd_seq)
            }

            // ── THEN_I_STARTED_BLASTIN ────────────────────────────────────────
            PlayerAction::ThenIStartedBlastin => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       tisbGenerator.pushSequence(new ThenIStartedBlastin.SequenceParams(getGameState()))
                let select_seq = Select::build_sequence(&select_params);
                let tisb_seq = ThenIStartedBlastinGen::build_sequence(game.rules);
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(tisb_seq)
            }

            // ── FURIOUS_OUTBURST ──────────────────────────────────────────────
            PlayerAction::FuriousOutburst => {
                // Java: FuriousOutburst.pushSequence(new SequenceGenerator.SequenceParams(getGameState()))
                let seq = FuriousOutburst::build_sequence(game.rules);
                StepOutcome::next().push_seq(seq)
            }

            // ── unhandled — Java throws IllegalStateException ─────────────────
            other => {
                // Java: throw new IllegalStateException("Unhandled player action " + pPlayerAction.getName() + ".")
                panic!("StepEndSelecting: unhandled player action {:?}", other);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2020 StepEndSelecting.initFrom (:448-475) reads back what toJsonValue (:421-445) writes.
    #[test]
    fn json_round_trip_restores_the_fields() {
        let rules = ffb_model::enums::Rules::Bb2020;
        let mut step = StepEndSelecting::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.dispatch_player_action = Some(PlayerAction::BlitzMove);
        step.move_stack = vec![FieldCoordinate::new(4, 5), FieldCoordinate::new(5, 5)];
        step.gaze_victim_id = Some("g".into());
        step.block_defender_id = Some("d".into());
        step.using_stab = Some(false);
        step.using_chainsaw = true;
        step.using_vomit = true;
        step.using_breathe_fire = true;
        step.foul_defender_id = Some("f".into());
        step.target_coordinate = Some(FieldCoordinate::new(9, 9));
        step.hail_mary_pass = true;
        step.thrown_player_id = Some("t".into());
        step.kicked_player_id = Some("k".into());
        step.num_dice = 2;
        step.block_targets = vec![ffb_model::model::block_target::BlockTarget::block("d1")];
        step.target_player_id = Some("tp".into());
        step.bloodlust_action = Some(PlayerAction::Move);
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepEndSelecting::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert_eq!(back.dispatch_player_action, Some(PlayerAction::BlitzMove));
        assert_eq!(back.move_stack.len(), 2);
        assert_eq!(back.using_stab, Some(false));
        assert_eq!(back.num_dice, 2);
        assert_eq!(back.block_targets.len(), 1);
        assert_eq!(back.bloodlust_action, Some(PlayerAction::Move));
    }
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{PlayerAction, Rules};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn start_returns_next() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_true_pushes_end_player_action_sequence() {
        // Java: fEndTurn → pushSequence(EndPlayerAction) → NEXT_STEP
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Should have pushed a sequence
        assert_eq!(out.pushes.len(), 1);
        // The EndPlayerAction sequence starts with RemoveTargetSelectionState
        let seq = &out.pushes[0];
        assert_eq!(seq[0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn end_player_action_true_pushes_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
    }

    /// §9 push-order lesson: outcome.pushes drain IN ORDER onto the LIFO stack (each sequence
    /// reversed), so the LAST-pushed sequence runs FIRST. Java pushes select first, the special
    /// second → the special runs first. The old reversed order ran the SELECT sequence first
    /// and the special was drained by end-of-activation gotos: 12 Treacherous declarations in
    /// renegades bb2020 seed 1 produced ZERO StepTreacherous dispatches while staying green.
    #[test]
    fn dispatch_treacherous_pushes_select_first_special_last() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Treacherous);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 2, "select + treacherous sequences");
        // pushes[0] = select (drains first, ends up UNDER), pushes[1] = special (runs first)
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting,
            "the select sequence must be pushed FIRST (runs after the special)");
        assert!(out.pushes[1].iter().any(|s| s.step_id == StepId::Treacherous),
            "the special sequence must be pushed LAST so it runs FIRST");
    }

    /// Java `generator/bb2020/{Treacherous,RaidingParty,BalefulHex,CatchOfTheDay,ThrowKeg}.java`
    /// list a plain BONE_HEAD (no GOTO_LABEL before it, no NEXT label), and
    /// `generator/bb2020/BlackInk.java` lists FOUL_APPEARANCE before BLACK_INK. The bb2025
    /// generators these arms used to build do neither.
    #[test]
    fn the_special_actions_build_the_bb2020_generators() {
        for action in [PlayerAction::Treacherous, PlayerAction::RaidingParty, PlayerAction::BalefulHex,
                       PlayerAction::CatchOfTheDay, PlayerAction::ThrowKeg] {
            let mut game = make_game();
            let mut step = StepEndSelecting::new();
            step.dispatch_player_action = Some(action);
            let out = step.start(&mut game, &mut GameRng::new(0));
            let special = out.pushes.last().unwrap();
            let bone = special.iter().find(|s| s.step_id == StepId::BoneHead).unwrap();
            assert_eq!(bone.label, None, "{action:?}: BONE_HEAD has no label in BB2020");
            assert!(!special.iter().any(|s| s.step_id == StepId::GotoLabel), "{action:?}");
        }
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::BlackInk);
        let out = step.start(&mut game, &mut GameRng::new(0));
        let ids: Vec<StepId> = out.pushes.last().unwrap().iter().map(|s| s.step_id).collect();
        let n = ids.len();
        assert_eq!(&ids[n - 2..], &[StepId::FoulAppearance, StepId::BlackInk]);
    }

    #[test]
    fn dispatch_player_action_block_pushes_block_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Block);
        step.block_defender_id = Some("def1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        // Block sequence starts with InitBlocking
        assert_eq!(out.pushes[0][0].step_id, StepId::InitBlocking);
    }

    #[test]
    fn dispatch_player_action_pass_pushes_pass_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Pass);
        step.target_coordinate = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPassing);
    }

    #[test]
    fn dispatch_player_action_move_pushes_move_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Move);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
        assert_eq!(out.pushes[0][0].step_id, StepId::InitMoving);
    }

    #[test]
    fn dispatch_player_action_foul_pushes_foul_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Foul);
        step.foul_defender_id = Some("def2".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
        assert_eq!(out.pushes[0][0].step_id, StepId::InitFouling);
    }

    #[test]
    fn dispatch_player_action_blitz_pushes_the_blitz_block_sequence_only() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Blitz);
        step.block_defender_id = Some("def3".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
        let seq = &out.pushes[0];
        // Java `case BLITZ`: blitzBlockGenerator.pushSequence(...) and nothing before it. The
        // activation (Bone Head and the like) ran in the SelectBlitzTarget sequence.
        assert_eq!(seq[0].step_id, StepId::InitBlocking);
        assert!(!seq.iter().any(|s| matches!(s.step_id, StepId::InitActivation | StepId::BoneHead)));
        // The block dice still resolve at the end of the same sequence.
        assert!(seq.iter().any(|s| s.step_id == StepId::BlockRoll));
    }

    #[test]
    fn dispatch_player_action_stand_up_pushes_end_player_action() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::StandUp);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn dispatch_player_action_stand_up_blitz_sets_blitz_used() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::StandUpBlitz);
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().blitz_used);
    }

    #[test]
    fn dispatch_player_action_remove_confusion_sets_has_moved() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::RemoveConfusion);
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.has_moved);
    }

    #[test]
    fn dispatch_player_action_treacherous_pushes_two_sequences() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Treacherous);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Two sequences: Treacherous + Select
        assert_eq!(out.pushes.len(), 2);
    }

    #[test]
    fn dispatch_player_action_blitz_select_pushes_select_blitz_target() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::BlitzSelect);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::SelectBlitzTarget);
    }

    /// Java `bb2020/move/StepEndSelecting:270` pushes SelectGazeTarget for GAZE_SELECT, and the
    /// gaze-target steps are `@RulesCollection(BB2020)` — BB2025 has no gaze-target path at all.
    /// The push lived only in the DEAD `step/bb2020/move_/step_end_selecting.rs` (BB2020 and BB2025
    /// both run THIS shared step), so `SelectGazeTarget`/`SelectGazeTargetEnd` were never pushed in
    /// any edition.
    ///
    /// Only BB2020 is asserted here: `GAZE_SELECT` is produced solely by
    /// `bb2020/shared/StepInitSelecting`, so it cannot arise under BB2025, and forcing it there just
    /// trips this step's unhandled-action invariant — which is the correct behaviour for a state
    /// Java never constructs, not something to paper over.
    #[test]
    fn gaze_select_pushes_the_gaze_target_sequence_in_bb2020() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::GazeSelect);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.iter()
            .any(|seq| seq.first().map(|s| s.step_id) == Some(StepId::SelectGazeTarget)),
            "BB2020 must push the gaze-target sequence");
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.move.StepEndSelecting`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::EndSelecting, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::move_::step_end_selecting::"));
    }

    /// Java bb2020 `setParameter` has no USING_CHOMP and no CHECK_FORGO case.
    #[test]
    fn chomp_and_check_forgo_are_not_taken() {
        let mut step = StepEndSelecting::new();
        assert!(!step.set_parameter(&StepParameter::UsingChomp(true)));
        assert!(!step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(!step.consumes_parameter(&StepParameter::CheckForgo(true)));
    }

    /// Java bb2020 :185-187: a Blood-Lusted player dispatching GAZE keeps `fGazeVictimId`
    /// (bb2025 nulls it), and the Move sequence gets it.
    #[test]
    fn a_blood_lusted_gazer_keeps_its_victim() {
        let mut game = make_game();
        game.acting_player.suffering_blood_lust = true;
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Gaze);
        step.gaze_victim_id = Some("victim".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.gaze_victim_id.as_deref(), Some("victim"));
    }

    #[test]
    fn dispatch_player_action_blitz_move_pushes_blitz_move_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::BlitzMove);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitMoving);
    }

    #[test]
    fn dispatch_player_action_furious_outburst_pushes_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::FuriousOutburst);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitFuriousOutburst);
    }

    #[test]
    fn dispatch_player_action_throw_keg_pushes_throw_keg_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::ThrowKeg);
        step.target_player_id = Some("p99".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        // ThrowKeg::build_sequence now starts with the ActivationSequenceBuilder sub-sequence
        // (InitActivation first); the ThrowKeg step itself follows those 13 steps.
        assert_eq!(out.pushes[0][0].step_id, StepId::InitActivation);
        assert!(out.pushes[0].iter().any(|s| s.step_id == StepId::ThrowKeg));
    }

    #[test]
    fn set_parameter_block_defender_id() {
        let mut step = StepEndSelecting::default();
        let accepted = step.set_parameter(&StepParameter::BlockDefenderId("def1".into()));
        assert!(accepted);
        assert_eq!(step.block_defender_id.as_deref(), Some("def1"));
    }

    #[test]
    fn set_parameter_move_stack() {
        let mut step = StepEndSelecting::default();
        let coords = vec![FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5)];
        let accepted = step.set_parameter(&StepParameter::MoveStack(coords.clone()));
        assert!(accepted);
        assert_eq!(step.move_stack, coords);
    }

    #[test]
    fn set_parameter_dispatch_player_action() {
        let mut step = StepEndSelecting::default();
        let accepted = step.set_parameter(&StepParameter::DispatchPlayerAction(Some(PlayerAction::Block)));
        assert!(accepted);
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Block));
    }

    #[test]
    fn set_parameter_using_stab() {
        let mut step = StepEndSelecting::default();
        let accepted = step.set_parameter(&StepParameter::UsingStab(true));
        assert!(accepted);
        assert_eq!(step.using_stab, Some(true));
    }

    #[test]
    fn set_parameter_block_targets() {
        let mut step = StepEndSelecting::default();
        let targets = vec!["p1".into(), "p2".into()];
        let accepted = step.set_parameter(&StepParameter::BlockTargets(targets.clone()));
        assert!(accepted);
        assert_eq!(step.block_targets, targets);
    }
}
