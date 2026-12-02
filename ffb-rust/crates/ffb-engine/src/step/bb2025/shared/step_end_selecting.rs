use ffb_model::enums::PlayerAction;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2025::auto_gaze_zoat::{AutoGazeZoat, AutoGazeZoatParams};
use crate::step::generator::bb2025::baleful_hex::{BalefulHex, BalefulHexParams};
use crate::step::generator::bb2025::black_ink::{BlackInk, BlackInkParams};
use crate::step::generator::bb2025::blitz_block::{BlitzBlock, BlitzBlockParams};
use crate::step::generator::bb2025::blitz_move::{BlitzMove, BlitzMoveParams};
use crate::step::generator::bb2025::block::{Block, BlockParams};
use crate::step::generator::bb2025::catch_of_the_day::{CatchOfTheDay, CatchOfTheDayParams};
use crate::step::generator::bb2025::end_player_action::{EndPlayerAction, EndPlayerActionParams};
use crate::step::generator::bb2025::foul::{Foul, FoulParams};
use crate::step::generator::bb2025::furious_outburst::FuriousOutburst;
use crate::step::generator::bb2025::look_into_my_eyes::{LookIntoMyEyes, LookIntoMyEyesParams};
use crate::step::generator::bb2025::move_::{Move, MoveParams};
use crate::step::generator::bb2025::multi_block::{MultiBlock, MultiBlockParams};
use crate::step::generator::bb2025::pass::{Pass, PassParams};
use crate::step::generator::bb2025::punt::Punt;
use crate::step::generator::bb2025::raiding_party::{RaidingParty, RaidingPartyParams};
use crate::step::generator::bb2025::select::{Select, SelectParams};
use crate::step::generator::bb2025::select_blitz_target::SelectBlitzTarget;
use crate::step::generator::bb2025::then_i_started_blastin::ThenIStartedBlastin as ThenIStartedBlastinGen;
use crate::step::generator::bb2025::throw_keg::{ThrowKeg, ThrowKegParams};
use crate::step::generator::bb2025::throw_team_mate::{ThrowTeamMate, ThrowTeamMateParams};
use crate::step::generator::bb2025::treacherous::{Treacherous, TreacherousParams};
use crate::step::generator::bb2025::activation_sequence_builder::ActivationSequenceBuilder;
use crate::step::generator::sequence::{Sequence, labels};
use ffb_model::enums::Rules;
#[cfg(test)]
use crate::step::framework::StepAction;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepEndSelecting.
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
    /// Java: usingChomp
    pub using_chomp: bool,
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
    /// Java: checkForgo
    pub check_forgo: bool,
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
            using_chomp: false,
            foul_defender_id: None,
            target_coordinate: None,
            hail_mary_pass: false,
            kicked: false,
            thrown_player_id: None,
            kicked_player_id: None,
            num_dice: 0,
            target_player_id: None,
            ball_and_chain_rr_setting: None,
            check_forgo: false,
            block_targets: Vec::new(),
        }
    }
}

impl Default for StepEndSelecting {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndSelecting {
    fn id(&self) -> StepId { StepId::EndSelecting }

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
            StepParameter::UsingChomp(v) => { self.using_chomp = *v; true }
            StepParameter::BlockTargets(v) => { self.block_targets = v.clone(); true }
            StepParameter::IsKickedPlayer(v) => { self.kicked = *v; true }
            StepParameter::TargetPlayerId(v) => { self.target_player_id = v.clone(); true }
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            StepParameter::BallAndChainRrSetting(v) => { self.ball_and_chain_rr_setting = v.clone(); true }
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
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
            | StepParameter::UsingBreatheFire(_) | StepParameter::UsingChomp(_)
            | StepParameter::BlockTargets(_) | StepParameter::IsKickedPlayer(_)
            | StepParameter::TargetPlayerId(_) | StepParameter::BloodLustAction(_)
            | StepParameter::BallAndChainRrSetting(_) | StepParameter::CheckForgo(_))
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
            // Java: game.getFieldModel().clearMultiBlockTargets() — field model method not yet translated, skip
            let params = EndPlayerActionParams {
                feeding_allowed: true,
                end_player_action: true,
                end_turn: self.end_turn,
                check_forgo: self.check_forgo,
                            rules: game.rules,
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
                    } else if dpa == PlayerAction::Gaze && game.rules == Rules::Bb2025 {
                        // Java bb2025 StepEndSelecting:261: fGazeVictimId = null. bb2020's
                        // StepEndSelecting has no such arm, so a Blood-Lusted bb2020 gazer still
                        // gazes its selected victim (§K bb2020 gaze, vampire seed 1 i=17).
                        self.gaze_victim_id = None;
                    }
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
            .map(|ps| ps.is_pinned())
            .unwrap_or(false);
        let can_gaze = game.acting_player.player_id.as_deref()
            .map(|pid| UtilPlayer::can_gaze(game, pid))
            .unwrap_or(false);
        if player_action == PlayerAction::Move && pinned_and_can_gaze && can_gaze {
            // Java: game.getFieldModel().clearMultiBlockTargets()
            let seq = Select::build_sequence(&SelectParams { update_persistence: false, is_blitz_move: false, ..Default::default() });
            return StepOutcome::next().push_seq(seq);
        }

        // Common end-player-action params used by several cases below.
        let end_params = EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: false,
            check_forgo: false,
                    rules: game.rules,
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
            // The gaze-target steps are `@RulesCollection(BB2020)` and BB2025 has no gaze-target
            // path at all (only AutoGazeZoat), so this arm is edition-gated. The push lived ONLY in
            // `step/bb2020/move_/step_end_selecting.rs`, which is DEAD — BB2020 and BB2025 both run
            // THIS shared step — so `SelectGazeTarget`/`SelectGazeTargetEnd` were never pushed in any
            // edition. Gated here rather than by routing BB2020 to its twin: whole-set routing has
            // been measured worse twice (see `step/driver.rs`).
            PlayerAction::GazeSelect if game.rules == Rules::Bb2020 => {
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
                    ThrowTeamMateParams {
                        thrown_player_id: self.thrown_player_id.clone(),
                        is_kicked,
                        target_coordinate: self.target_coordinate,
                        rules: game.rules,
                    }
                } else {
                    // `rules` must be carried here too — the Default is BB2025, which would give a
                    // BB2020 game the wrong TTM tail.
                    ThrowTeamMateParams { rules: game.rules, is_kicked, ..Default::default() }
                };
                let seq = ThrowTeamMate::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── BLITZ ─────────────────────────────────────────────────────────
            PlayerAction::Blitz => {
                // Java sets blitzUsed during the BLITZ_MOVE phase (StepInitMoving) that precedes the
                // block. Rust's single-command blitz (agent picks blitz+target at once) force-gotos
                // straight here and SKIPS that BLITZ_MOVE/InitMoving phase (see the note below), so the
                // team's blitz would only get marked used by the BlitzBlock sequence's GO_FOR_IT — and
                // that GO_FOR_IT is skipped for a goForItAfterBlock player (Ball & Chain / secret weapon:
                // its run_gfi = (gfab == ball_and_chain_gfi=false) is false). Result: a gfab player's
                // blitz left blitz_used=false, letting the team blitz AGAIN the same turn (goblin seed 1
                // i=9: away_01 offered a 2nd Blitz where Java offers only Move). A blitz always consumes
                // the team's blitz, so mark it here at dispatch (mirrors the StandUpBlitz case below).
                game.turn_data_mut().blitz_used = true;
                let params = if with_param {
                    BlitzBlockParams {
                        block_defender_id: self.block_defender_id.clone(),
                        using_stab: self.using_stab.unwrap_or(false),
                        using_chainsaw: self.using_chainsaw,
                        using_vomit: self.using_vomit,
                        using_breathe_fire: self.using_breathe_fire,
                        using_chomp: self.using_chomp,
                        rules: game.rules,
                        ..Default::default()
                    }
                } else {
                    BlitzBlockParams { rules: game.rules, ..Default::default() }
                };
                // Rust bridging: Java resolves a blitz in two commands — CLIENT_ACTING_PLAYER
                // (BLITZ_MOVE) dispatches BLITZ_SELECT → the SelectBlitzTarget sequence, which runs
                // `ActivationSequenceBuilder` (the negatrait sub-sequence: Bone Head, Really Stupid,
                // Take Root, Unchannelled Fury, Blood Lust, Animal Savagery) BEFORE any movement or
                // block — then a later CLIENT_BLOCK dispatches BLITZ → the BlitzBlock sequence, which
                // (faithfully) has NO activation of its own. Rust's random agent picks the blitz and
                // its target in a single Action::ActivatePlayer, so StepInitSelecting force-gotos
                // straight here and SelectBlitzTarget is skipped. Without restoring its activation the
                // blitzer never rolls Bone Head, shifting every subsequent die by one (ogre seed 1
                // step 7: away_02's block rolled the wrong dice → wrong turnover). Prepend the same
                // plain activation SelectBlitzTarget would have run (failure → END_BLOCKING ends the
                // block, mirroring END_BLITZING ending the blitz) so the negatrait roll lands at the
                // Java dice position, immediately before the block.
                //
                // BACKLOG §M 2b(e): a BLITZ dispatched from the SECOND pass of the real chain (a
                // selected target selection state: StepSelectBlitzTarget DID run, with its
                // activation) is Java's own `case BLITZ` - just the BlitzBlock sequence. That is
                // the Gored by the Bull CLIENT_USE_SKILL arm of StepInitSelecting; the folded
                // single-command blitz never has a target selection state.
                let chain_second_pass = game.field_model.target_selection_state.as_ref()
                    .map(|t| t.is_selected())
                    .unwrap_or(false);
                if chain_second_pass {
                    return StepOutcome::next().push_seq(BlitzBlock::build_sequence(&params));
                }
                let mut activation = Sequence::new();
                ActivationSequenceBuilder::new()
                    .with_failure_label(labels::END_BLOCKING)
                    .add_to(&mut activation);
                // `bb2020/SelectBlitzTarget.java:35` runs FOUL_APPEARANCE at the END of the blitz
                // activation — after BLOOD_LUST, before JUMP_UP/STAND_UP and before the block's
                // GO_FOR_IT — while the BB2025 sequence Rust shares rolls it inside BlitzBlock,
                // after GO_FOR_IT. Restore the BB2020 position here (`in_select` makes the step a
                // no-op for every other edition/action, and `blitz_block.rs` drops its own copy
                // under BB2020, so the roll still happens exactly once).
                //
                // This is the STANDING blitzer's copy: StepInitSelecting force-gotos a standing
                // blitz straight to END_SELECTING, so the select sequence's copy never runs for it.
                // A PRONE blitzer runs the select body instead and rolls there — whichever fires
                // first marks the activation, and the other bails out.
                //
                // (ITER77 tried this and measured nurgle 86/100 → 0/100, because it ALSO set
                // `game.defender_id` at dispatch, which is visible to every step in the activation.
                // No such change is needed: StepInitSelecting already sets `defender_id` from the
                // activation command.)
                activation.add(StepId::FoulAppearance, vec![
                    StepParameter::GotoLabelOnFailure(labels::END_BLOCKING.into()),
                    StepParameter::InSelect(true),
                ]);
                // `bb2020/SelectBlitzTarget.java:36` DUMP_OFF follows FOUL_APPEARANCE, and
                // `bb2020/BlitzBlock.java` has none of its own (blitz_block.rs drops it under
                // BB2020), so the skipped select sequence's offer is restored here.
                if game.rules == ffb_model::enums::Rules::Bb2020 {
                    activation.add(StepId::DumpOff, vec![]);
                }
                let mut seq = activation.build();
                seq.extend(BlitzBlock::build_sequence(&params));
                StepOutcome::next().push_seq(seq)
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
                        using_chomp: self.using_chomp,
                        rules: game.rules,
                        ..Default::default()
                    }
                } else {
                    BlockParams { rules: game.rules, ..Default::default() }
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
                    FoulParams::default()
                };
                let seq = Foul::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── PUNT ──────────────────────────────────────────────────────────
            PlayerAction::Punt => {
                let seq = Punt::build_sequence();
                StepOutcome::next().push_seq(seq)
            }

            // ── MOVE (pinned) — falls into EndPlayerAction ────────────────────
            PlayerAction::Move if player_state.map(|ps| ps.is_pinned()).unwrap_or(false) => {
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
            | PlayerAction::GazeMove
            | PlayerAction::PuntMove
            | PlayerAction::SecureTheBall => {
                let params = if with_param {
                    MoveParams {
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                        move_start: self.move_start,
                        ball_and_chain_rr_setting: self.ball_and_chain_rr_setting.clone(),
                        bloodlust_action: None,
                                            rules: game.rules,
                    }
                } else {
                    MoveParams { rules: game.rules, ..Default::default() }
                };
                let seq = Move::build_sequence(&params);
                StepOutcome::next().push_seq(seq)
            }

            // ── BLITZ_MOVE / KICK_EM_BLITZ ────────────────────────────────────
            PlayerAction::BlitzMove | PlayerAction::KickEmBlitz => {
                let params = if with_param {
                    BlitzMoveParams {
                        move_stack: self.move_stack.clone(),
                        gaze_victim_id: self.gaze_victim_id.clone(),
                        move_start: self.move_start,
                        rules: game.rules,
                    }
                } else {
                    BlitzMoveParams { rules: game.rules, ..Default::default() }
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
                                    rules: game.rules,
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
                                    rules: game.rules,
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
                                    rules: game.rules,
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
                                    rules: game.rules,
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
                                    rules: game.rules,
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
                                    rules: game.rules,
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

            // ── AUTO_GAZE_ZOAT ────────────────────────────────────────────────
            PlayerAction::AutoGazeZoat => {
                // Java: selectGenerator.pushSequence(selectParams)
                //       autoGazeZoatGenerator.pushSequence(new AutoGazeZoat.SequenceParams(getGameState(), IStepLabel.END_SELECTING, playerState))
                let select_seq = Select::build_sequence(&select_params);
                let agz_seq = AutoGazeZoat::build_sequence(&AutoGazeZoatParams {
                    failure_label: labels::END_SELECTING.into(),
                    old_player_state: player_state,
                                    rules: game.rules,
                });
                StepOutcome::next()
                    .push_seq(select_seq)
                    .push_seq(agz_seq)
            }

            // ── FORGO ─────────────────────────────────────────────────────────
            PlayerAction::Forgo => {
                // Java: actingPlayer.setForgone(true); endGenerator.pushSequence(endParams)
                game.acting_player.forgone = true;
                let seq = EndPlayerAction::build_sequence(&end_params);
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
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{PlayerAction, Rules};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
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

    #[test]
    fn check_forgo_propagated_to_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.end_turn = true;
        step.check_forgo = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let seq = &out.pushes[0];
        // EndFeeding step (last) should have CheckForgo(true)
        let end_feeding = seq.iter().find(|s| s.step_id == StepId::EndFeeding).unwrap();
        assert!(end_feeding.params.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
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
    fn dispatch_player_action_blitz_prepends_activation_then_blitz_block() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Blitz);
        step.block_defender_id = Some("def3".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
        let seq = &out.pushes[0];
        // Rust collapses Java's SelectBlitzTarget (which carries the negatrait activation) into the
        // blitz dispatch, so the pushed sequence must lead with the activation sub-sequence
        // (InitActivation … BoneHead) BEFORE the BlitzBlock's InitBlocking — otherwise an Ogre's
        // Bone Head is never rolled and every subsequent die shifts (ogre seed 1 step 7).
        assert_eq!(seq[0].step_id, StepId::InitActivation,
            "blitz dispatch must lead with the activation sub-sequence");
        let bone_head_idx = seq.iter().position(|s| s.step_id == StepId::BoneHead)
            .expect("blitz dispatch must include a BoneHead negatrait step");
        let init_blocking_idx = seq.iter().position(|s| s.step_id == StepId::InitBlocking)
            .expect("blitz dispatch must still contain the BlitzBlock InitBlocking");
        assert!(bone_head_idx < init_blocking_idx,
            "BoneHead must roll before the block (matching Java's SelectBlitzTarget-then-block order)");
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
    fn dispatch_player_action_punt_pushes_punt_sequence() {
        let mut game = make_game();
        let mut step = StepEndSelecting::new();
        step.dispatch_player_action = Some(PlayerAction::Punt);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPunt);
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
    fn set_parameter_check_forgo() {
        let mut step = StepEndSelecting::default();
        let accepted = step.set_parameter(&StepParameter::CheckForgo(true));
        assert!(accepted);
        assert!(step.check_forgo);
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
