use ffb_model::types::FieldCoordinate;
use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::bb2025::ttm_mechanic::TtmMechanic as Bb2025TtmMechanic;
use ffb_mechanics::ttm_mechanic::TtmMechanic as TtmMechanicTrait;
use crate::step::util_server_steps::{change_player_action, check_touchdown};
use crate::util::{ServerUtilBlock, UtilServerPlayerMove};
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2025::{
    EndPlayerAction, BlitzBlock, BlitzMove, Block, Foul, Move, Pass, Punt, ThrowTeamMate,
};
use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2025::block::BlockParams;
use crate::step::generator::bb2025::blitz_block::BlitzBlockParams;
use crate::step::generator::bb2025::blitz_move::BlitzMoveParams;
use crate::step::generator::bb2025::foul::FoulParams;
use crate::step::generator::bb2025::move_::MoveParams;
use crate::step::generator::bb2025::pass::PassParams;
use crate::step::generator::bb2025::throw_team_mate::ThrowTeamMateParams;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.move.StepEndMoving.
///
/// Finalises the move action.  Decides which sequence to push next:
/// 1. endTurn / endPlayerAction → EndPlayerAction sequence.
/// 2. fBlockDefenderId provided → Block sequence.
/// 3. PlayerAction not moving (PASS, BLOCK, FOUL, etc.) → push that action's sequence.
/// 4. fMoveStack provided → push Move / BlitzMove sequence.
/// 5. nextMovePossible / canHandOver / hasBall etc. → push Move / BlitzMove.
/// 6. Otherwise → EndPlayerAction sequence.
///
/// Also handles: CLIENT_BLOCK / CLIENT_FOUL / CLIENT_HAND_OVER / CLIENT_PASS /
///               CLIENT_THROW_TEAM_MATE / CLIENT_KICK_TEAM_MATE / CLIENT_ACTING_PLAYER commands.
///
/// checkTouchdown is wired via util_server_steps::check_touchdown.
/// allowSpecialBlocksWithBallAndChain option → askForBlockKind wired in ball-and-chain branch.
pub struct StepEndMoving {
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: usingChainsaw
    pub using_chainsaw: bool,
    /// Java: checkForgo
    pub check_forgo: bool,
    /// Java: fFeedingAllowed (Boolean tristate — None = not yet set)
    pub feeding_allowed: Option<bool>,
    /// Java: fMoveStack
    pub move_stack: Vec<FieldCoordinate>,
    /// Java: moveStart
    pub move_start: Option<FieldCoordinate>,
    /// Java: dispatchPlayerAction
    pub dispatch_player_action: Option<PlayerAction>,
    /// Java: bloodlustAction
    pub bloodlust_action: Option<PlayerAction>,
    /// Java: fBlockDefenderId
    pub block_defender_id: Option<String>,
    /// Java: thrownPlayerId
    pub thrown_player_id: Option<String>,
    /// The other block-kind flags of the CLIENT_BLOCK that dispatched a blitz (stab, vomit,
    /// breathe fire, chomp). Java replays that command into the block sequence's
    /// StepInitBlocking; here they travel with `block_defender_id` into the sequence.
    pub block_command_kinds: [bool; 4],
}

impl StepEndMoving {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            using_chainsaw: false,
            check_forgo: false,
            feeding_allowed: None,
            move_stack: Vec::new(),
            move_start: None,
            dispatch_player_action: None,
            bloodlust_action: None,
            block_defender_id: None,
            thrown_player_id: None,
            block_command_kinds: [false; 4],
        }
    }
}

impl Default for StepEndMoving {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndMoving {
    fn id(&self) -> StepId { StepId::EndMoving }

    /// Java `toJsonValue` (:359-372). FEEDING_ALLOWED is a Boolean, absent while null; MOVE_STACK
    /// arrives with the move sequence's parameters (an empty array when the move ended at once).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        if let Some(v) = self.feeding_allowed {
            obj.insert("feedingAllowed".into(), v.into());
        }
        obj.insert("moveStack".into(), step_json::coordinates(&self.move_stack));
        obj.insert("dispatchPlayerAction".into(), self.dispatch_player_action.map(|a| a.name()).into());
        obj.insert("blockDefenderId".into(), self.block_defender_id.as_deref().into());
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("playerAction".into(), self.bloodlust_action.map(|a| a.name()).into());
        obj.insert("checkForgo".into(), self.check_forgo.into());
    }

    /// Java `bb2025.move.StepEndMoving.initFrom` — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        use ffb_model::enums::PlayerAction;
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.feeding_allowed = j.opt_bool("feedingAllowed");
        self.move_stack = j.coordinates("moveStack");
        self.dispatch_player_action = j.opt_str("dispatchPlayerAction").and_then(|a| PlayerAction::from_name(&a));
        self.block_defender_id = j.opt_str("blockDefenderId");
        self.using_chainsaw = j.bool("usingChainsaw");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.bloodlust_action = j.opt_str("playerAction").and_then(|a| PlayerAction::from_name(&a));
        self.check_forgo = j.bool("checkForgo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // A DISPATCH_PLAYER_ACTION published by an EARLIER step must be honoured here. The
        // blitz path arrives this way: StepInitMoving answers CLIENT_BLOCK by publishing
        // DispatchPlayerAction(Blitz) and GOTOing END_MOVING, so this step is entered through
        // `start`, not `handle_command`. `start` went straight to execute_step and never looked
        // at the field, so the dispatch was silently dropped and the blitz ended without a block
        // (lineman bb2025 seed 1 i=1). Java's generator marks this exact spot: "may insert
        // endTurn or block sequence at this point".
        if self.dispatch_player_action.is_some() {
            return self.do_dispatch_player_action(game, rng);
        }
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_BLOCK / CLIENT_FOUL / CLIENT_HAND_OVER / CLIENT_PASS /
        //       CLIENT_THROW_TEAM_MATE / CLIENT_KICK_TEAM_MATE → dispatchPlayerAction(dispatchPlayerAction)
        // Java: CLIENT_USE_SKILL (canAddBlockDie + isSkillUsed) → dispatchPlayerAction(dispatchPlayerAction)
        // a foul's target travels with its command (Java CLIENT_FOUL's defender id)
        if let Action::Foul { target_id } = action {
            self.block_defender_id = Some(target_id.clone());
        }
        match action {
            Action::Block { .. }
            | Action::Foul { .. }
            | Action::HandOff { .. }
            | Action::Pass { .. }
            | Action::ThrowTeamMate { .. }
            | Action::KickTeamMate { .. } => {
                return self.do_dispatch_player_action(game, rng);
            }
            Action::UseSkill { skill_id, use_skill: true } => {
                if skill_id.properties().contains(&NamedProperties::CAN_ADD_BLOCK_DIE) {
                    return self.do_dispatch_player_action(game, rng);
                }
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; true }
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            StepParameter::FeedingAllowed(v) => { self.feeding_allowed = Some(*v); true }
            StepParameter::MoveStack(v) => { self.move_stack = v.clone(); true }
            StepParameter::MoveStart(v) => { self.move_start = Some(*v); true }
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            StepParameter::BlockDefenderId(v) => { self.block_defender_id = Some(v.clone()); true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::UsingStab(v) => { self.block_command_kinds[0] = *v; true }
            StepParameter::UsingVomit(v) => { self.block_command_kinds[1] = *v; true }
            StepParameter::UsingBreatheFire(v) => { self.block_command_kinds[2] = *v; true }
            StepParameter::UsingChomp(v) => { self.block_command_kinds[3] = *v; true }
            StepParameter::DispatchPlayerAction(v) => {
                self.dispatch_player_action = *v; true
            }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (BLOCK_DEFENDER_ID, BLOOD_LUST_ACTION,
    // CHECK_FORGO, DISPATCH_PLAYER_ACTION, END_PLAYER_ACTION, END_TURN, FEEDING_ALLOWED,
    // MOVE_STACK, MOVE_START, THROWN_PLAYER_ID, USING_CHAINSAW).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::BlockDefenderId(_) | StepParameter::BloodLustAction(_)
            | StepParameter::CheckForgo(_) | StepParameter::DispatchPlayerAction(_)
            | StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_)
            | StepParameter::FeedingAllowed(_) | StepParameter::MoveStack(_)
            | StepParameter::MoveStart(_) | StepParameter::ThrownPlayerId(_)
            | StepParameter::UsingChainsaw(_))
    }
}

impl StepEndMoving {
    /// Java: dispatchPlayerAction(pPlayerAction).
    /// Called from handle_command when a redirected client command arrives.
    fn do_dispatch_player_action(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if std::env::var_os("FFB_EM_TRACE").is_some() {
            eprintln!(
                "EM dispatch={:?} endTurn={} endPA={} acting={:?} pa={:?} thrower={:?} taction={:?}",
                self.dispatch_player_action, self.end_turn, self.end_player_action,
                game.acting_player.player_id, game.acting_player.player_action,
                game.thrower_id, game.thrower_action
            );
        }
        if let Some(dispatch_action) = self.dispatch_player_action {
            if let Some(ref pid) = game.acting_player.player_id.clone() {
                let jumping = game.acting_player.jumping;
                change_player_action(game, pid, dispatch_action, jumping);
            }
            // Java's StepInitBlocking (:132-136) takes the defender from the replayed CLIENT_BLOCK
            // command, so the id that command carried wins; `game.defender_id` is only the
            // fallback for a dispatch with no command id. It can be stale: a Shadowing roll just
            // before leaves the shadower there (FUMBBL 1963651).
            let defender = self.block_defender_id.clone().or_else(|| game.defender_id.clone());
            if let Some(seq) = self.push_sequence_for_player_action(dispatch_action, game.rules, defender, game.server_revision) {
                return StepOutcome::next().push_seq(seq);
            }
        }
        self.execute_step(game, rng)
    }

    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // From END_MOVING_CLEARS_DEFENDER (upstream 9519cdc3f, 0909 StepEndMoving.java:198-199):
        // "steps like shadowing may leave a defender behind" -> game.setDefenderId(null).
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::END_MOVING_CLEARS_DEFENDER) {
            game.defender_id = None;
        }
        // Java: UtilServerDialog.hideDialog(gameState)
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        // Java: triesToSecureBall = playerAction == SECURE_THE_BALL && !(isSufferingBloodLust && bloodlustAction == MOVE)
        // Java: secureTheBallFailed = endPlayerAction && triesToSecureBall && !UtilPlayer.hasBall(...)
        let player_action = game.acting_player.player_action;
        let tries_to_secure_ball = player_action == Some(PlayerAction::SecureTheBall)
            && !(game.acting_player.suffering_blood_lust
                && self.bloodlust_action == Some(PlayerAction::Move));
        let has_ball = game.acting_player.player_id.as_deref()
            .map(|id| UtilPlayer::has_ball(game, id))
            .unwrap_or(false);
        let secure_the_ball_failed = self.end_player_action && tries_to_secure_ball && !has_ball;

        // Java: if (secureTheBallFailed) getResult().addReport(new ReportPlayerEvent(...))
        if secure_the_ball_failed {
            game.report_list.add(ReportPlayerEvent::new(
                game.acting_player.player_id.clone(),
                Some("could not secure the ball, causing a turnover".into()),
            ));
        }

        // Java: fEndTurn |= checkTouchdown(gameState) || secureTheBallFailed
        self.end_turn |= check_touchdown(game) || secure_the_ball_failed;

        // Java: if (fFeedingAllowed == null) fFeedingAllowed = true
        let feeding_allowed = self.feeding_allowed.unwrap_or(true);

        // ── Branch 1: end turn or end player action ─────────────────────────────
        if self.end_turn || self.end_player_action {
            // Java :231 passes endPlayerAction = TRUE (not the field).
            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed,
                end_player_action: true,
                end_turn: self.end_turn,
                check_forgo: self.check_forgo,
                            rules: game.rules, revision: game.server_revision,
            });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 2: block defender set (ball-and-chain) ───────────────────────
        if let Some(ref defender_id) = self.block_defender_id.clone() {
            // Java: askForBlockKind check (GameOptionBoolean ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN)
            let ask_for_block_kind = if game.options.is_enabled("allowSpecialBlocksWithBallAndChain") {
                let defender_state = game.field_model.player_state(defender_id);
                let acting_has_alt = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::PROVIDES_BLOCK_ALTERNATIVE))
                    .unwrap_or(false);
                let defender_not_prone_stunned = defender_state
                    .map(|s| !s.is_stunned() && !s.is_prone_or_stunned())
                    .unwrap_or(false);
                if acting_has_alt && defender_not_prone_stunned {
                    game.defender_id = Some(defender_id.clone());
                    true
                } else {
                    false
                }
            } else {
                false
            };
            let seq = Block::build_sequence(&BlockParams {
                block_defender_id: Some(defender_id.clone()),
                using_chainsaw: self.using_chainsaw,
                ask_for_block_kind,
                rules: game.rules,
                server_revision: game.server_revision,
                ..Default::default()
            });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 3: non-moving player action ──────────────────────────────────
        let player_action = game.acting_player.player_action;
        let player_id = game.acting_player.player_id.clone();
        let has_ball = player_id.as_deref()
            .map(|id| UtilPlayer::has_ball(game, id))
            .unwrap_or(false);

        if player_id.is_some() {
            if let Some(action) = player_action {
                // Java: !playerAction.isMoving() && !(PASS/HAND_OVER without ball)
                let pass_or_handover_no_ball = (action == PlayerAction::Pass
                    || action == PlayerAction::HandOver)
                    && !has_ball;
                if !action.is_moving() && !pass_or_handover_no_ball {
                    if let Some(seq) = self.push_sequence_for_player_action(action, game.rules, game.defender_id.clone(), game.server_revision) {
                        return StepOutcome::next().push_seq(seq);
                    }
                }
            }
        }

        // ── Branch 4: move stack provided ───────────────────────────────────────
        if !self.move_stack.is_empty() {
            let seq = if player_action == Some(PlayerAction::BlitzMove) {
                BlitzMove::build_sequence(&BlitzMoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                    move_stack: self.move_stack.clone(),
                    move_start: self.move_start,
                    rules: game.rules,
                    ..Default::default()
                })
            } else {
                Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                    move_stack: self.move_stack.clone(),
                    move_start: self.move_start,
                    bloodlust_action: self.bloodlust_action,
                    rules: game.rules,
                    ..Default::default()
                })
            };
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 5: next move possible ────────────────────────────────────────
        // Java: isNextMovePossible || canHandOver || (PASS_MOVE && hasBall) || (FOUL_MOVE && canFoul)
        //       || (GAZE_MOVE && hasAdjacentGazeTarget) || canKickTeamMate || canThrowTeamMate
        //       || (blitzMove && adjacentTarget) || (PUNT_MOVE && hasBall)
        let pid = player_id.as_deref().unwrap_or("");

        // Java: adjacentTarget from TargetSelectionState.getSelectedPlayerId()
        let adjacent_target = game.field_model.target_selection_state.as_ref()
            .and_then(|tss| tss.get_selected_player_id())
            .and_then(|target_id| {
                let target_coord = game.field_model.player_coordinate(target_id)?;
                let acting_coord = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.field_model.player_coordinate(id))?;
                Some(target_coord.is_adjacent(acting_coord))
            })
            .unwrap_or(false);

        let is_blitz_move = player_action.map(|a| a.is_blitz_move()).unwrap_or(false);
        let can_make_next_move = UtilPlayer::is_next_move_possible(game, false)
            || (player_action == Some(PlayerAction::HandOverMove) && UtilPlayer::can_hand_over(game, pid))
            || (player_action == Some(PlayerAction::PassMove) && has_ball)
            || (player_action == Some(PlayerAction::FoulMove) && UtilPlayer::can_foul(game, pid))
            || (player_action == Some(PlayerAction::GazeMove)
                && UtilPlayer::has_adjacent_gaze_target(game, pid))
            || (player_action == Some(PlayerAction::KickTeamMateMove) && can_kick_team_mate(game, pid, false))
            || (player_action == Some(PlayerAction::ThrowTeamMateMove) && can_throw_team_mate(game, pid, false))
            || (is_blitz_move && adjacent_target)
            || (player_action == Some(PlayerAction::PuntMove) && has_ball);
        if can_make_next_move {
            // Java: UtilServerPlayerMove.updateMoveSquares(gameState, actingPlayer.isJumping())
            UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
            let seq = if is_blitz_move {
                // Java: ServerUtilBlock.updateDiceDecorations(gameState) — only for blitz move
                ServerUtilBlock::update_dice_decorations(game);
                BlitzMove::build_sequence(&BlitzMoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() })
            } else {
                Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                    bloodlust_action: self.bloodlust_action,
                    rules: game.rules,
                    ..Default::default()
                })
            };
            return StepOutcome::next().push_seq(seq);
        }

        // ── Branch 6 (else): end player action ──────────────────────────────────
        // Java :287 passes endPlayerAction = TRUE (not the field).
        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
            feeding_allowed,
            end_player_action: true,
            end_turn: self.end_turn,
            check_forgo: self.check_forgo,
                    rules: game.rules, revision: game.server_revision,
        });
        StepOutcome::next().push_seq(seq)
    }

    /// Java: pushSequenceForPlayerAction(pPlayerAction).
    /// Returns the sequence to push, or None if the action isn't handled.
    /// `rules` is threaded in because the shared BB2025 generators edition-gate a few entries for
    /// BB2020 (see `throw_team_mate.rs`); Java picks the edition's own generator instead.
    fn push_sequence_for_player_action(
        &self,
        action: PlayerAction,
        rules: ffb_model::enums::Rules,
        block_defender_id: Option<String>,
        revision: ffb_model::model::server_revision::ServerRevision,
    ) -> Option<Vec<crate::step::framework::SequenceStep>> {
        match action {
            // Java: VICIOUS_VINES | BLOCK → Block sequence
            PlayerAction::ViciousVines | PlayerAction::Block => {
                Some(Block::build_sequence(&BlockParams {
                    using_chainsaw: self.using_chainsaw,
                    // Same edition gate as the BlitzBlock arm below: `bb2020/Block.java` has no
                    // PICK_UP before the block dice (it has a later, post-follow-up one), and the
                    // shared BB2025 generator's Default is BB2025. Measured parity-neutral across
                    // 3000 BB2020 games with and without; kept because it is what Java does.
                    rules,
                    server_revision: revision,
                    ..Default::default()
                }))
            }
            // Java: BLITZ | BLITZ_MOVE | PUTRID_REGURGITATION_MOVE | KICK_EM_BLITZ → BlitzBlock
            PlayerAction::Blitz
            | PlayerAction::BlitzMove
            | PlayerAction::PutridRegurgitationMove
            | PlayerAction::KickEmBlitz => {
                // Java EndSelecting passes fBlockDefenderId into BlitzBlock.SequenceParams;
                // StepInitBlocking only ever learns the defender from the BLOCK_DEFENDER_ID step
                // parameter that the generator adds from it. Building with ..Default::default()
                // left it None, so the blitz block ran with no defender, rolled nothing and ended
                // the turn (lineman bb2025 seed 1 i=1: rng_calls stayed 12).
                Some(BlitzBlock::build_sequence(&BlitzBlockParams { server_revision: revision,
                    block_defender_id,
                    using_chainsaw: self.using_chainsaw,
                    using_stab: self.block_command_kinds[0],
                    using_vomit: self.block_command_kinds[1],
                    using_breathe_fire: self.block_command_kinds[2],
                    using_chomp: self.block_command_kinds[3],
                    // The shared BB2025 BlitzBlock generator edition-gates two entries on this
                    // field (PICK_UP and the primary blitz's FOUL_APPEARANCE); its Default is
                    // BB2025, so omitting it silently gave a BB2020 blitz the BB2025 sequence.
                    // `rules` is threaded into this function for exactly that reason, and the
                    // sibling push site in step_end_selecting.rs already passes it.
                    rules,
                    ..Default::default()
                }))
            }
            // Java: FOUL | FOUL_MOVE → Foul
            // Java's CLIENT_FOUL carries the defender into the Foul sequence. Building with
            // FoulParams::default() left StepInitFouling without one: it rolled no armour, the
            // referee read "no injury result" as a spotted foul and the fouler was sent off every
            // time (found 2026-11-29: every model foul made from the move prompt ended this way).
            // `rules` as for BlitzBlock above (the edition-gated default).
            PlayerAction::Foul | PlayerAction::FoulMove => {
                // The chainsaw flag rides with the target (the GUI's CLIENT_FOUL(usingChainsaw),
                // which Java's StepInitFouling reads at :97, arrives here as USING_CHAINSAW).
                Some(Foul::build_sequence(&FoulParams {
                    fouled_defender_id: block_defender_id, using_chainsaw: self.using_chainsaw, rules }))
            }
            // Java: HAND_OVER | HAND_OVER_MOVE | PASS | PASS_MOVE | HAIL_MARY_PASS → Pass
            PlayerAction::HandOver
            | PlayerAction::HandOverMove
            | PlayerAction::Pass
            | PlayerAction::PassMove
            | PlayerAction::HailMaryPass => {
                // `PassParams::default()` hard-codes `rules: Rules::Bb2025`, and
                // `generator/bb2025/pass.rs` uses that field for
                // `insert_hooks(params.rules, HookPoint::PassIntercept, …)`. The PASS_INTERCEPT
                // hook set is per-EDITION (BB2016 -> StepSafeThrow, BB2020 -> StepCloudBurster,
                // BB2025 -> nothing), so defaulting it made the call an unconditional no-op for
                // every pass that reaches the sequence through THIS step — i.e. every PASS_MOVE,
                // hand-over move and Hail Mary. `bb2025/shared/step_end_selecting.rs` already
                // passes `game.rules`, so a plain PASS was fine and a PASS_MOVE was not:
                // BB2020's StepCloudBurster never dispatched, its forced interception re-roll
                // never happened, and a deflection Java undoes stood (high_elf bb2020 @0 seed 71
                // i=200 — Java re-rolls the interception at dice pos 165 and fails it, Rust keeps
                // the deflection and scatters the ball three squares Java never scatters).
                Some(Pass::build_sequence(&PassParams { target_coordinate: None, rules }))
            }
            // Java: THROW_TEAM_MATE | THROW_TEAM_MATE_MOVE → ThrowTeamMate(thrown, false)
            PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove => {
                Some(ThrowTeamMate::build_sequence(&ThrowTeamMateParams { server_revision: revision,
                    thrown_player_id: self.thrown_player_id.clone(),
                    is_kicked: false,
                    rules,
                    ..Default::default()
                }))
            }
            // Java: KICK_TEAM_MATE | KICK_TEAM_MATE_MOVE → ThrowTeamMate(thrown, true)
            PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove => {
                Some(ThrowTeamMate::build_sequence(&ThrowTeamMateParams { server_revision: revision,
                    thrown_player_id: self.thrown_player_id.clone(),
                    is_kicked: true,
                    rules,
                    ..Default::default()
                }))
            }
            // Java: GAZE → Move sequence (empty params)
            PlayerAction::Gaze => {
                Some(Move::build_sequence(&MoveParams { server_revision: revision,
                    bloodlust_action: self.bloodlust_action,
                    rules,
                    ..Default::default()
                }))
            }
            // Java: PUNT → Punt sequence
            PlayerAction::Punt => {
                Some(Punt::build_sequence())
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
    let mechanic = Bb2025TtmMechanic::new();
    !mechanic.find_kickable_team_mates(game, player).is_empty()
}

/// Java: UtilPlayer.canThrowTeamMate(game, thrower, checkPassUsed).
fn can_throw_team_mate(game: &Game, player_id: &str, check_pass_used: bool) -> bool {
    let player = match game.player(player_id) { Some(p) => p, None => return false };
    let mechanic = Bb2025TtmMechanic::new();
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
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // No move stack, no block defender → falls through to EndPlayerAction sequence push
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// 0909 StepEndMoving.executeStep :198-199 (upstream 9519cdc3f, switch
    /// END_MOVING_CLEARS_DEFENDER): a defender left behind (Shadowing) is cleared at the move's
    /// end; 3.2.0 StepEndMoving.executeStep has no such line and keeps it.
    #[test]
    fn a_stale_defender_is_cleared_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, kept) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.defender_id = Some("shadow".into());
            StepEndMoving::new().start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.defender_id.is_some(), kept, "{rev:?}");
        }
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
        assert!(!out.pushes.is_empty(), "should push EndPlayerAction sequence");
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
        assert!(!out.pushes.is_empty(), "should push Move sequence for move stack");
    }

    #[test]
    fn blitz_move_action_with_stack_pushes_blitz_move_sequence() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        let mut step = StepEndMoving::new();
        step.move_stack = vec![FieldCoordinate::new(5, 5)];
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push BlitzMove sequence");
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_feeding_allowed_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::FeedingAllowed(false)));
        assert_eq!(step.feeding_allowed, Some(false));
    }

    #[test]
    fn set_parameter_block_defender_id_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::BlockDefenderId("def1".into())));
        assert_eq!(step.block_defender_id.as_deref(), Some("def1"));
    }

    #[test]
    fn set_parameter_move_stack_accepted() {
        let mut step = StepEndMoving::new();
        let stack = vec![FieldCoordinate::new(5, 5)];
        assert!(step.set_parameter(&StepParameter::MoveStack(stack.clone())));
        assert_eq!(step.move_stack, stack);
    }

    #[test]
    fn set_parameter_dispatch_player_action_accepted() {
        let mut step = StepEndMoving::new();
        assert!(step.set_parameter(&StepParameter::DispatchPlayerAction(Some(PlayerAction::Block))));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Block));
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepEndMoving::new();
        assert!(!step.set_parameter(&StepParameter::DodgeRoll(3)));
    }

    #[test]
    fn feeding_allowed_defaults_to_true_when_not_set() {
        let mut game = make_game();
        let mut step = StepEndMoving::new();
        // feeding_allowed not set → defaults to true in EndPlayerAction sequence
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // should push sequence (non-empty pushes)
        assert!(!out.pushes.is_empty());
    }

    #[test]
    fn block_action_when_not_moving_pushes_block_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "BLOCK action should push Block sequence");
    }

    #[test]
    fn foul_action_when_not_moving_pushes_foul_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Foul);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "FOUL action should push Foul sequence");
    }

    #[test]
    fn pass_action_when_not_moving_pushes_pass_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Pass);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "PASS action should push Pass sequence");
    }

    #[test]
    fn punt_action_when_not_moving_pushes_punt_sequence() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Punt);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "PUNT action should push Punt sequence");
    }

    // ── handle_command dispatch tests ────────────────────────────────────────

    #[test]
    fn handle_command_block_dispatches_player_action() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Block);
        let action = crate::action::Action::Block { defender_id: "def1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "Block dispatch should push Block sequence");
    }

    #[test]
    fn handle_command_foul_dispatches_player_action() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Foul);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Foul);
        let action = crate::action::Action::Foul { target_id: "def1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "Foul dispatch should push Foul sequence");
    }

    /// A foul's target reaches StepInitFouling: Java's CLIENT_FOUL carries it. Without it the
    /// foul rolled no armour and the referee sent the fouler off every time.
    #[test]
    fn foul_command_passes_its_target_to_init_fouling() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::FoulMove);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Foul);
        let action = crate::action::Action::Foul { target_id: "def1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        let init = out.pushes.iter().flatten().find(|s| s.step_id == StepId::InitFouling).expect("InitFouling pushed");
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::FoulDefenderId(d) if d == "def1")),
                "InitFouling must get the foul's target: {:?}", init.params);
    }

    /// GUI audit 11: the CLIENT_FOUL's usingChainsaw (published by StepInitMoving as
    /// USING_CHAINSAW) reaches StepInitFouling with the target, as Java's StepInitFouling reads
    /// it from the command (:97).
    #[test]
    fn a_chainsaw_foul_passes_the_flag_to_init_fouling() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::FoulMove);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Foul);
        step.set_parameter(&StepParameter::UsingChainsaw(true));
        let out = step.handle_command(&crate::action::Action::Foul { target_id: "def1".into() }, &mut game, &mut GameRng::new(0));
        let init = out.pushes.iter().flatten().find(|s| s.step_id == StepId::InitFouling).expect("InitFouling pushed");
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(true))), "{:?}", init.params);
    }

    #[test]
    fn handle_command_pass_dispatches_player_action() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Pass);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Pass);
        let action = crate::action::Action::Pass { coord: FieldCoordinate::new(5, 5) };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "Pass dispatch should push Pass sequence");
    }

    #[test]
    fn handle_command_hand_off_dispatches_player_action() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::HandOver);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::HandOver);
        let action = crate::action::Action::HandOff { receiver_id: "rcv1".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "HandOff dispatch should push Pass sequence");
    }

    #[test]
    fn handle_command_throw_team_mate_dispatches_player_action() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::ThrowTeamMate);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::ThrowTeamMate);
        let action = crate::action::Action::ThrowTeamMate {
            player_id: "ttm1".into(),
            coord: FieldCoordinate::new(5, 5),
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "ThrowTeamMate dispatch should push TTM sequence");
    }

    #[test]
    fn handle_command_kick_team_mate_dispatches_player_action() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::KickTeamMate);
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::KickTeamMate);
        let action = crate::action::Action::KickTeamMate {
            player_id: "ktm1".into(),
            coord: FieldCoordinate::new(5, 5),
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "KickTeamMate dispatch should push TTM(kicked) sequence");
    }

    #[test]
    fn handle_command_use_skill_non_block_die_falls_through_to_execute_step() {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepEndMoving::new();
        // Dodge does NOT have CAN_ADD_BLOCK_DIE — should fall through to execute_step
        let action = crate::action::Action::UseSkill { skill_id: SkillId::Dodge, use_skill: true };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // execute_step falls through to EndPlayerAction sequence
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_command_no_dispatch_action_falls_through() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepEndMoving::new();
        // dispatch_player_action is None → falls through to execute_step
        let action = crate::action::Action::Block { defender_id: "def1".into() };
        step.dispatch_player_action = None;
        // do_dispatch_player_action with None falls through to execute_step
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn adjacent_target_blitz_move_pushes_blitz_move_sequence() {
        use ffb_model::types::FieldCoordinate;
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        // Place acting player at (5,5) and target at (6,5) — adjacent
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("target1", FieldCoordinate::new(6, 5));
        let mut tss = TargetSelectionState::new("target1");
        tss.select();
        game.field_model.target_selection_state = Some(tss);
        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "adjacent blitz target should push BlitzMove sequence");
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
    fn secure_the_ball_failed_triggers_end_turn() {
        // Java: secureTheBallFailed = endPlayerAction && triesSecure && !hasBall
        // Player has SecureTheBall action but does NOT have the ball → endTurn is forced
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        // Ball is elsewhere — player does not have it
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepEndMoving::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // secureTheBallFailed → end_turn → push EndPlayerAction with end_turn=true
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
    }

    #[test]
    fn secure_the_ball_succeeded_does_not_trigger_end_turn() {
        // Player has SecureTheBall and has the ball → normal end_player_action path
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        // Ball IS at player's square
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 5));
        game.field_model.ball_in_play = true;
        let mut step = StepEndMoving::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2025 StepInitBlocking :132-136 takes the defender from the CLIENT_BLOCK command the
    /// blitz dispatch replays (`fBlockDefenderId = blockCommand.getDefenderId()`), whatever
    /// `game.getDefenderId()` holds. A Shadowing roll just before leaves the SHADOWER there
    /// (FUMBBL 1963651 cmd 452: Rust blocked the shadower instead of the blitz target).
    #[test]
    fn the_blitz_block_takes_the_command_defender_over_a_stale_game_defender() {
        let mut game = make_game();
        game.defender_id = Some("shadower".into());
        let mut step = StepEndMoving::new();
        step.dispatch_player_action = Some(PlayerAction::Blitz);
        step.block_defender_id = Some("target".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        let params: Vec<&StepParameter> = out.pushes.iter().flatten().flat_map(|s| s.params.iter()).collect();
        assert!(params.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "target")),
            "the block must name the command's defender: {params:?}");
        assert!(!params.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "shadower")));
    }

    #[test]
    fn block_defender_without_option_does_not_set_defender_id() {
        let mut game = make_game();
        // option disabled (default)
        let mut step = StepEndMoving::new();
        step.block_defender_id = Some("def1".into());
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.defender_id.is_none(), "defender_id must not be set when option is disabled");
    }

    #[test]
    fn block_defender_with_option_enabled_but_player_lacks_alt_skill_does_not_set_defender_id() {
        let mut game = make_game();
        game.options.set("allowSpecialBlocksWithBallAndChain", "true");
        // acting player has NO PROVIDES_BLOCK_ALTERNATIVE skill
        add_player_at(&mut game, true, "atk", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("atk".into());
        add_player_at(&mut game, false, "def1", FieldCoordinate::new(6, 5));
        let mut step = StepEndMoving::new();
        step.block_defender_id = Some("def1".into());
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.defender_id.is_none(), "defender_id must not be set when player lacks providesBlockAlternative");
    }

    #[test]
    fn secure_the_ball_failed_adds_player_event_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepEndMoving::new();
        step.end_player_action = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PLAYER_EVENT), "ReportPlayerEvent must be added when secure_the_ball_failed");
    }

    #[test]
    fn no_player_event_report_when_secure_the_ball_succeeds() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player_at(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 5));
        game.field_model.ball_in_play = true;
        let mut step = StepEndMoving::new();
        step.end_player_action = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PLAYER_EVENT), "no ReportPlayerEvent when player has the ball");
    }

    /// Java Branch 5: `(PlayerAction.KICK_TEAM_MATE_MOVE == playerAction) &&
    /// UtilPlayer.canKickTeamMate(game, actingPlayer.getPlayer(), false)` — the third
    /// argument (checkBlitzUsed) is hardcoded `false`, so `turnData.blitzUsed` must NOT
    /// gate whether the next move (kicking a team-mate) is offered. Before the fix, the
    /// Rust call site passed `true`, so a prior blitz in the turn would incorrectly
    /// suppress the KickTeamMateMove continuation and fall through to EndPlayerAction.
    #[test]
    fn kick_team_mate_move_ignores_blitz_used_flag() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        let kicker = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::KickTeamMate, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(kicker);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        // A kickable team-mate adjacent to the kicker: needs the RightStuff skill
        // (canBeThrown / canBeKicked) to be a valid kick target (Player::can_be_thrown).
        let mate = Player {
            id: "mate".into(), name: "mate".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::RightStuff, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(mate);
        game.field_model.set_player_coordinate("mate", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("mate", PlayerState::new(PS_STANDING));

        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::KickTeamMateMove);
        // Simulate a blitz already used this turn — must not block KickTeamMateMove.
        game.turn_data_mut().blitz_used = true;

        let mut step = StepEndMoving::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "KickTeamMateMove should still push Move sequence despite blitz_used");
    }

    /// §12: BB2020's Block/BlitzBlock sequences have no PICK_UP **before the block dice** -
    /// `bb2020/Block.java` goes TRICKSTER -> CATCH_SCATTER_THROW_IN -> STAB. (They do have one
    /// later, after the follow-up; that entry is BB2020-only and is asserted in block.rs.) The
    /// shared BB2025 generators edition-gate the early entry on `params.rules`, whose Default is
    /// BB2025, and this push site omitted the field even though `rules` is threaded into the
    /// function for exactly that purpose.
    ///
    /// It stayed invisible until the blitz chain: the folded blitz reached the generator through
    /// step_end_selecting.rs, which does pass `rules`. The chain routes through EndMoving instead,
    /// so a BB2020 blitzer got a BB2025 PICK_UP - and a goblin blitzer standing on the loose ball
    /// rolled a scatter Java never rolls (goblin bb2020 seed 85, the last red of the campaign).
    #[test]
    fn bb2020_block_sequences_have_no_pick_up_before_the_block_dice() {
        use crate::step::framework::StepId;

        let pick_ups_before_block_roll = |action: PlayerAction, rules: Rules| {
            let steps = StepEndMoving::default()
                .push_sequence_for_player_action(action, rules, Some("def".into()),
                    ffb_model::model::server_revision::ServerRevision::base())
                .expect("sequence must be built");
            let block_roll = steps.iter().position(|s| s.step_id == StepId::BlockRoll)
                .expect("every block sequence must contain BLOCK_ROLL");
            steps[..block_roll].iter().filter(|s| s.step_id == StepId::PickUp).count()
        };

        for action in [PlayerAction::Block, PlayerAction::Blitz] {
            assert_eq!(pick_ups_before_block_roll(action, Rules::Bb2020), 0,
                "BB2020 {action:?} must not pick up before the block dice");
            // The BB2025 sequence does, so this pins the gate rather than the absence.
            assert_eq!(pick_ups_before_block_roll(action, Rules::Bb2025), 1,
                "BB2025 {action:?} must still pick up before the block dice");
        }
    }

    /// The same `..Default::default()` trap, one push site over. `generator/bb2025/pass.rs` calls
    /// `insert_hooks(params.rules, HookPoint::PassIntercept, …)`, and Java's PASS_INTERCEPT hook
    /// set is per-EDITION: `CloudBursterBehaviour` (BB2020) registers a whole standalone
    /// `StepId.CLOUD_BURSTER` at that hook point, BB2016 registers `StepSafeThrow`, BB2025
    /// registers nothing. This push site used `PassParams::default()`, whose `rules` is BB2025, so
    /// the insertion was an unconditional no-op for every pass that reaches the sequence through
    /// EndMoving — every PASS_MOVE and hand-over move. BB2020's Cloud Burster therefore never
    /// forced its interception re-roll, and a deflection Java undoes stood (high_elf bb2020 @0
    /// seed 71 i=200). A plain PASS was unaffected because `step_end_selecting.rs` already passes
    /// `game.rules`.
    #[test]
    fn a_bb2020_pass_move_sequence_contains_the_cloud_burster_hook() {
        use crate::step::framework::StepId;

        let hooks = |action: PlayerAction, rules: Rules| {
            let steps = StepEndMoving::default()
                .push_sequence_for_player_action(action, rules, None,
                    ffb_model::model::server_revision::ServerRevision::base())
                .expect("sequence must be built");
            (
                steps.iter().filter(|s| s.step_id == StepId::CloudBurster).count(),
                steps.iter().filter(|s| s.step_id == StepId::SafeThrow).count(),
            )
        };

        for action in [PlayerAction::PassMove, PlayerAction::Pass, PlayerAction::HandOverMove] {
            assert_eq!(hooks(action, Rules::Bb2020), (1, 0),
                "BB2020 {action:?} must insert StepCloudBurster at PASS_INTERCEPT");
            assert_eq!(hooks(action, Rules::Bb2016), (0, 1),
                "BB2016 {action:?} must insert StepSafeThrow at PASS_INTERCEPT");
            assert_eq!(hooks(action, Rules::Bb2025), (0, 0),
                "BB2025 registers no PASS_INTERCEPT hook (matching Java's own StepFactory)");
        }
    }
}
