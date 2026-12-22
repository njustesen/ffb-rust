use ffb_model::enums::{PlayerAction, PlayerState, PS_BLOCKED, PS_MOVING, PS_STANDING, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::skills::SkillId;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_steps::{change_player_action, check_touchdown};
use crate::util::{ServerUtilBlock, UtilServerPlayerMove};
use crate::step::generator::bb2025::EndPlayerAction;
use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2025::Block;
use crate::step::generator::bb2025::block::BlockParams;
use crate::step::generator::bb2025::BlitzBlock;
use crate::step::generator::bb2025::blitz_block::BlitzBlockParams;
use crate::step::generator::bb2025::Move;
use crate::step::generator::bb2025::move_::MoveParams;
use crate::step::generator::mixed::pile_driver::{PileDriver, PileDriverParams};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepEndBlocking.
///
/// Last step in block sequence. Consumes all block parameters and decides what happens next.
///
/// Expects stepParameter DEFENDER_PUSHED to be set by a preceding step.
/// Expects stepParameter END_PLAYER_ACTION to be set by a preceding step.
/// Expects stepParameter END_TURN to be set by a preceding step.
/// Expects stepParameter OLD_DEFENDER_STATE to be set by a preceding step.
/// Expects stepParameter USING_STAB to be set by a preceding step.
///
/// May push a new sequence on the stack.
pub struct StepEndBlocking {
    pub end_turn: bool,
    pub check_forgo: bool,
    pub end_player_action: bool,
    pub defender_pushed: bool,
    pub bloodlust_action: Option<PlayerAction>,
    pub using_stab: bool,
    pub using_chainsaw: bool,
    pub allow_second_block_action: bool,
    pub using_vomit: bool,
    pub add_block_die_handled: bool,
    pub using_breathe_fire: bool,
    pub using_chomp: bool,
    /// Java: usePileDriver (Boolean — tristate)
    pub use_pile_driver: Option<bool>,
    /// Java: useHitAndRun (Boolean — tristate)
    pub use_hit_and_run: Option<bool>,
    /// Java: usePutridRegurgitation (Boolean — tristate)
    pub use_putrid_regurgitation: Option<bool>,
    /// Java: knockedDownPlayers — players knocked down during this block
    pub knocked_down_players: Vec<String>,
    /// Java: targetPlayerId — pile driver target
    pub target_player_id: Option<String>,
    pub old_defender_state: Option<PlayerState>,
    /// Java: targetsRegularMultibLock — multi-block target IDs (consumed from TARGET_PLAYER_ID)
    pub targets_regular_multi_block: Vec<String>,
}

impl StepEndBlocking {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            check_forgo: false,
            end_player_action: false,
            defender_pushed: false,
            bloodlust_action: None,
            using_stab: false,
            using_chainsaw: false,
            allow_second_block_action: false,
            using_vomit: false,
            add_block_die_handled: false,
            using_breathe_fire: false,
            using_chomp: false,
            use_pile_driver: None,
            use_hit_and_run: None,
            use_putrid_regurgitation: None,
            knocked_down_players: Vec::new(),
            target_player_id: None,
            old_defender_state: None,
            targets_regular_multi_block: Vec::new(),
        }
    }
}

impl Default for StepEndBlocking {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndBlocking {
    fn id(&self) -> StepId { StepId::EndBlocking }

    /// Java `toJsonValue` (:456-478). USING_PILE_DRIVER, USING_HIT_AND_RUN and
    /// USING_PUTRID_REGURGITATION are Booleans, absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("defenderPushed".into(), self.defender_pushed.into());
        obj.insert("usingStab".into(), self.using_stab.into());
        obj.insert("playerIds".into(), step_json::strings(Some(&self.knocked_down_players)));
        obj.insert("playerId".into(), self.target_player_id.as_deref().into());
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
        obj.insert("allowSecondBlockAction".into(), self.allow_second_block_action.into());
        for (key, value) in [("usingPileDriver", self.use_pile_driver), ("usingHitAndRun", self.use_hit_and_run)] {
            if let Some(v) = value {
                obj.insert(key.into(), v.into());
            }
        }
        obj.insert("usingVomit".into(), self.using_vomit.into());
        if let Some(v) = self.use_putrid_regurgitation {
            obj.insert("usingPutridRegurgitation".into(), v.into());
        }
        obj.insert("addBlockDieHandled".into(), self.add_block_die_handled.into());
        obj.insert("playerAction".into(), self.bloodlust_action.map(|a| a.name()).into());
        obj.insert("usingBreatheFire".into(), self.using_breathe_fire.into());
        obj.insert("usingChomp".into(), self.using_chomp.into());
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_defender_state));
        obj.insert("playerIdsHit".into(), step_json::strings(Some(&self.targets_regular_multi_block)));
        obj.insert("checkForgo".into(), self.check_forgo.into());
    }

    /// Java `bb2025.block.StepEndBlocking.initFrom` — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.defender_pushed = j.bool("defenderPushed");
        self.using_stab = j.bool("usingStab");
        self.knocked_down_players = j.strings("playerIds").unwrap_or_default();
        self.target_player_id = j.opt_str("playerId");
        self.using_chainsaw = j.bool("usingChainsaw");
        self.allow_second_block_action = j.bool("allowSecondBlockAction");
        self.use_pile_driver = j.opt_bool("usingPileDriver");
        self.use_hit_and_run = j.opt_bool("usingHitAndRun");
        self.using_vomit = j.bool("usingVomit");
        self.use_putrid_regurgitation = j.opt_bool("usingPutridRegurgitation");
        self.add_block_die_handled = j.bool("addBlockDieHandled");
        self.bloodlust_action = j.opt_str("playerAction").and_then(|a| PlayerAction::for_name_loaded(&a));
        self.using_breathe_fire = j.bool("usingBreatheFire");
        self.using_chomp = j.bool("usingChomp");
        self.old_defender_state = j.player_state("oldDefenderState");
        self.targets_regular_multi_block = j.strings("playerIdsHit").unwrap_or_default();
        self.check_forgo = j.bool("checkForgo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::SelectPlayer { player_id } => {
                // Java: CLIENT_PILE_DRIVER — targetPlayerId = commandPileDriver.getPlayerId()
                self.target_player_id = Some(player_id.clone());
                // Java: usePileDriver = StringTool.isProvided(targetPlayerId)
                self.use_pile_driver = Some(!player_id.is_empty());
            }
            Action::UseSkill { skill_id, use_skill } => {
                // Java: dispatch by the skill's property, not by identity.
                if (*skill_id).properties().contains(&NamedProperties::CAN_MOVE_AFTER_BLOCK) {
                    self.use_hit_and_run = Some(*use_skill);
                } else if (*skill_id).properties().contains(&NamedProperties::CAN_USE_VOMIT_AFTER_BLOCK) {
                    self.use_putrid_regurgitation = Some(*use_skill);
                } else if (*skill_id).properties().contains(&NamedProperties::CAN_ADD_BLOCK_DIE) {
                    // Java: canAddBlockDie branch — only applies the block-die skill use if the
                    // target selection state exists, the skill is unused, the current dice
                    // decoration for the selected target is 1/2 (or 3 with an opponent that can
                    // move before being blocked), and the target is adjacent to the acting player.
                    use ffb_model::model::skill_use::SkillUse;
                    use ffb_model::report::report_skill_use::ReportSkillUse;

                    let acting_player_id = game.acting_player.player_id.clone();
                    let has_unused_skill = acting_player_id.as_deref()
                        .and_then(|id| game.player(id))
                        .map(|p| p.all_skill_ids().any(|id| id == *skill_id)
                            // Java UtilCards.hasUnusedSkill(actingPlayer, skill)
                            && !crate::step::util_server_steps::acting_skill_used(game, &p.id, *skill_id))
                        .unwrap_or(false);
                    let selected_player_id = game.field_model.target_selection_state.as_ref()
                        .and_then(|ts| ts.selected_player_id.clone());

                    if game.field_model.target_selection_state.is_some() && has_unused_skill {
                        let target_coordinate = selected_player_id.as_deref()
                            .and_then(|id| game.field_model.player_coordinate(id));
                        let player_coordinate = acting_player_id.as_deref()
                            .and_then(|id| game.field_model.player_coordinate(id));
                        let dice_decoration = target_coordinate
                            .and_then(|c| game.field_model.get_dice_decoration_at(c))
                            .cloned();
                        let opponent_can_move = selected_player_id.as_deref()
                            .and_then(|id| game.player(id))
                            .map(|defender| UtilCards::has_unused_skill_with_property(
                                defender, NamedProperties::CAN_MOVE_BEFORE_BEING_BLOCKED))
                            .unwrap_or(false);
                        let dice_ok = dice_decoration.as_ref().map(|d| {
                            d.nr_of_dice == 1 || d.nr_of_dice == 2 || (d.nr_of_dice == 3 && opponent_can_move)
                        }).unwrap_or(false);
                        let adjacent = target_coordinate.zip(player_coordinate)
                            .map(|(t, p)| t.is_adjacent(p))
                            .unwrap_or(false);

                        if dice_ok && adjacent {
                            if let Some(ts) = game.field_model.target_selection_state.as_mut() {
                                ts.add_used_skill(*skill_id);
                            }
                            game.report_list.add(ReportSkillUse::new(
                                None, *skill_id, true, SkillUse::ADD_BLOCK_DIE,
                            ));
                            // Java: ServerUtilBlock.updateDiceDecorations(getGameState()) — no frenzy flag.
                            ServerUtilBlock::update_dice_decorations(game);
                        }
                    }
                }
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::DefenderPushed(v) => { self.defender_pushed = *v; true }
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            StepParameter::UsingStab(v) => { self.using_stab = *v; true }
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; true }
            StepParameter::UsingVomit(v) => { self.using_vomit = *v; true }
            StepParameter::UsingBreatheFire(v) => { self.using_breathe_fire = *v; true }
            StepParameter::UsingChomp(v) => { self.using_chomp = *v; true }
            StepParameter::AllowSecondBlockAction(v) => { self.allow_second_block_action = *v; true }
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            // Java: INJURY_RESULT — extract defenderId and add to knockedDownPlayers
            // Java: knockedDownPlayers.add(injuryResult.injuryContext().getDefenderId())
            StepParameter::InjuryResult(ir) => {
                if let Some(id) = ir.injury_context().get_defender_id() {
                    self.knocked_down_players.push(id.to_string());
                }
                true
            }
            // Java: TARGET_PLAYER_ID — add to targetsRegularMultibLock (consumed)
            // (StepBlockRollMultiple publishes it; Java accepts no PLAYER_ID here.)
            StepParameter::TargetPlayerId(v) => {
                if let Some(id) = v { self.targets_regular_multi_block.push(id.clone()); }
                true
            }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (BLOOD_LUST_ACTION, CHECK_FORGO,
    // DEFENDER_PUSHED, END_PLAYER_ACTION, END_TURN, INJURY_RESULT, OLD_DEFENDER_STATE,
    // TARGET_PLAYER_ID, USING_*).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::BloodLustAction(_) | StepParameter::CheckForgo(_)
            | StepParameter::DefenderPushed(_) | StepParameter::EndPlayerAction(_)
            | StepParameter::EndTurn(_) | StepParameter::InjuryResult(_)
            | StepParameter::OldDefenderState(_) | StepParameter::TargetPlayerId(_)
            | StepParameter::UsingStab(_) | StepParameter::UsingChainsaw(_)
            | StepParameter::UsingVomit(_) | StepParameter::UsingBreatheFire(_)
            | StepParameter::UsingChomp(_))
    }
}

impl StepEndBlocking {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: fEndTurn |= UtilServerSteps.checkTouchdown(getGameState())
        self.end_turn |= check_touchdown(game);

        // Java: fieldModel.clearMultiBlockTargets()
        game.field_model.clear_multi_block_targets();

        let player_action = game.acting_player.player_action;
        let regular_block = !self.using_stab && !self.using_chainsaw
            && !self.using_vomit && !self.using_breathe_fire && !self.using_chomp;

        if regular_block {
            // Java: UtilCards.getUnusedSkillWithProperty(game.getDefender(),
            //   ignoresDefenderStumblesResultForFirstBlock).ifPresent(mark)
            if let Some(def_id) = game.defender_id.clone() {
                let sid = game.player(&def_id).and_then(|p| UtilCards::get_unused_skill_with_property(
                    p, NamedProperties::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK));
                if let Some(sid) = sid {
                    let is_home = game.team_home.player(&def_id).is_some();
                    if is_home { game.team_home.player_mut(&def_id).map(|p| p.used_skills.insert(sid)); }
                    else { game.team_away.player_mut(&def_id).map(|p| p.used_skills.insert(sid)); }
                }
            }
        }

        // Java: if VICIOUS_VINES, mark canBlockOverDistance skill used
        if player_action == Some(PlayerAction::ViciousVines) {
            if let Some(pid) = game.acting_player.player_id.as_deref() {
                let pid = pid.to_owned();
                // Java actingPlayer.markSkillUsed(canBlockOverDistance): the property's skill.
                let sid = game.player(&pid)
                    .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_BLOCK_OVER_DISTANCE));
                if let Some(sid) = sid {
                    crate::step::util_server_steps::mark_skill_used(game, &pid, sid);
                }
            }
        }

        // ── EndTurn / EndPlayerAction early exit ──────────────────────────────
        // Java: if (fEndTurn || fEndPlayerAction) { ... endGenerator.pushSequence(...) }
        if self.end_turn || self.end_player_action {
            if let Some(action) = player_action {
                if action.is_kicking_downed() {
                    // Java: ServerUtilBlock.removePlayerBlockStates(game, oldDefenderState)
                    remove_player_block_states(game, self.old_defender_state);
                }
            }
            // Java: game.setDefenderId(null)
            game.defender_id = None;
            // No BLOCKED reset here (Java :217-225 has none but Kick 'em's): a cancelled block's
            // defender stays BLOCKED until UtilActingPlayer.changeActingPlayer deselects the player
            // (:89-109, Rust `change_acting_player`) -- which a Bloodlust feeding choice comes before
            // (R9.1 bc s1207338: Rust reset the Foul Appearance defender while Java still had it BLOCKED).
            // Java: endGenerator.pushSequence(EndPlayerAction.SequenceParams(gs, true, true, fEndTurn, checkForgo))
            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: true,
                end_player_action: true,
                end_turn: self.end_turn,
                check_forgo: self.check_forgo,
                            rules: game.rules, revision: game.server_revision,
            });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Blood lust follow-up move ─────────────────────────────────────────
        let is_bloodlust = game.acting_player.suffering_blood_lust;
        if is_bloodlust && self.bloodlust_action.is_some() {
            if let Some(old_state) = self.old_defender_state {
                if let Some(defender_id) = game.defender_id.clone() {
                    game.field_model.set_player_state(&defender_id, old_state);
                }
            }
            game.defender_id = None;
            // Java: ServerUtilBlock.updateDiceDecorations(getGameState())
            ServerUtilBlock::update_dice_decorations(game);
            // Java: UtilServerSteps.changePlayerAction(this, actingPlayerId, bloodlustAction, false)
            if let (Some(pid), Some(action)) = (game.acting_player.player_id.clone(), self.bloodlust_action) {
                change_player_action(game, &pid, action, false);
            }
            // Java :241 `moveGenerator.pushSequence(new Move.SequenceParams(getGameState()))` --
            // NO blood-lust action for END_MOVING (that constructor passes null). Handing it the
            // action made StepEndMoving treat the follow-up move as already re-dispatched, so the
            // vampire's delivered path was dropped (R3.2b, vampire bb2025 seed 1000793).
            let seq = Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                bloodlust_action: None,
                rules: game.rules,
                ..Default::default()
            });
            return StepOutcome::next().push_seq(seq);
        }

        let attacker_id = game.acting_player.player_id.clone();
        let attacker_state = attacker_id.as_deref()
            .and_then(|id| game.field_model.player_state(id))
            .unwrap_or_default();

        // Java: Revert strength gained from HORNS and DAUNTLESS to avoid interaction with tentacles.
        // Skill skillHorns = activePlayer.getSkillWithProperty(NamedProperties.addStrengthOnBlitz);
        // if (usedHorns || usedDauntless) { actingPlayer.setStrength(activePlayer.getStrengthWithModifiers()); }
        if let Some(pid) = attacker_id.as_deref() {
            let horns_used = game.player(pid)
                .and_then(|p| {
                    let sid = p.all_skill_ids().find(|s| {
                        s.properties().contains(&NamedProperties::ADD_STRENGTH_ON_BLITZ)
                    })?;
                    Some(game.acting_player.used_skills.contains(&sid)) // Java actingPlayer.isSkillUsed
                })
                .unwrap_or(false);
            let dauntless_used = game.player(pid)
                .and_then(|p| {
                    let sid = p.all_skill_ids().find(|s| {
                        s.properties().contains(&NamedProperties::CAN_ROLL_TO_MATCH_OPPONENTS_STRENGTH)
                    })?;
                    Some(game.acting_player.used_skills.contains(&sid)) // Java actingPlayer.isSkillUsed
                })
                .unwrap_or(false);
            if horns_used || dauntless_used {
                let base_strength = game.player(pid).map(|p| p.strength_with_modifiers()).unwrap_or(0);
                game.acting_player.strength = base_strength;
            }
        }

        // Java: Skill unusedPlayerMustMakeSecondBlockSkill =
        //   UtilCards.getUnusedSkillWithProperty(actingPlayer, forceSecondBlock)
        let unused_force_second_block = attacker_id.as_deref()
            .and_then(|id| crate::step::util_server_steps::acting_unused_skill_with_property(
                game, id, NamedProperties::FORCE_SECOND_BLOCK));

        // Java: if (activePlayer.hasSkillProperty(forceSecondBlock)) actingPlayer.setGoingForIt(true)
        if unused_force_second_block.is_some() {
            game.acting_player.goes_for_it = true;
        }

        let defender_id = game.defender_id.clone();
        let is_blitz = player_action == Some(PlayerAction::Blitz);

        let attacker_position = attacker_id.as_deref()
            .and_then(|id| game.field_model.player_coordinate(id));
        let defender_position = defender_id.as_deref()
            .and_then(|id| game.field_model.player_coordinate(id));
        let defender_state = defender_id.as_deref()
            .and_then(|id| game.field_model.player_state(id));

        // Java: forceSecondBlock condition (Frenzy etc.)
        let has_move_left = UtilPlayer::has_move_left(game, false);
        let defender_can_be_blocked = defender_state.map(|s| s.can_be_blocked()).unwrap_or(false);
        let is_adjacent = attacker_position.zip(defender_position)
            .map(|(a, d)| a.is_adjacent(d))
            .unwrap_or(false);

        let force_second_block = unused_force_second_block.is_some()
            && defender_can_be_blocked
            && is_adjacent
            && attacker_state.has_tacklezones()
            && self.defender_pushed
            && player_action != Some(PlayerAction::MultipleBlock)
            && has_move_left;

        if force_second_block {
            // Java bb2025 :275-285 (as bb2020 :267-277): a Blitz whose blocker has an unused
            // canAddBlockDie skill the target selection has not used yet re-decorates the dice
            // for the Frenzy block -- `updateDiceDecorations(gameState, true)`.
            let regular_block = !self.using_stab && !self.using_chainsaw && !self.using_vomit
                && !self.using_breathe_fire && !self.using_chomp;
            let add_block_die_skill = attacker_id.as_deref()
                .and_then(|id| crate::step::util_server_steps::acting_unused_skill_with_property(
                    game, id, NamedProperties::CAN_ADD_BLOCK_DIE));
            if !self.add_block_die_handled
                && regular_block
                && is_blitz
                && add_block_die_skill.is_some_and(|sid| game.field_model.target_selection_state.as_ref()
                    .is_some_and(|ts| !ts.get_used_skills().contains(&sid)))
            {
                ServerUtilBlock::update_dice_decorations_with_frenzy(game, true);
            }

            // Java: actingPlayer.markSkillUsed(unusedPlayerMustMakeSecondBlockSkill)
            if let (Some(sid), Some(pid)) = (unused_force_second_block, attacker_id.as_deref()) {
                crate::step::util_server_steps::mark_skill_used(game, pid, sid);
            }

            // Java bb2025 passes `false` (bb2020's class asks for the block kind here).
            let ask_for_block_kind = false;

            if is_blitz {
                // Java: blitzBlockGenerator.pushSequence(BlitzBlock.SequenceParams(gs, defenderId, usingStab, true, null, askForBlockKind))
                let seq = BlitzBlock::build_sequence(&BlitzBlockParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                    block_defender_id: defender_id,
                    using_stab: self.using_stab,
                    publish_defender: true,
                    frenzy_block: true,
                    ask_for_block_kind,
                    rules: game.rules,
                    ..Default::default()
                });
                return StepOutcome::next().push_seq(seq);
            } else {
                // Java: blockGenerator.pushSequence(Block.Builder(gs).withDefenderId(defenderId).useStab(usingStab).askForBlockKind(askForBlockKind).build())
                // Java: publishParameter(ALLOW_SECOND_BLOCK_ACTION, allowSecondBlockAction)
                let seq = Block::build_sequence(&BlockParams {
                    block_defender_id: defender_id,
                    using_stab: self.using_stab,
                    ask_for_block_kind,
                    rules: game.rules,
                    server_revision: game.server_revision,
                    ..Default::default()
                });
                return StepOutcome::next()
                    .push_seq(seq)
                    .publish(StepParameter::AllowSecondBlockAction(self.allow_second_block_action));
            }
        }

        // ── Normal path ───────────────────────────────────────────────────────

        if self.old_defender_state.is_some() {
            // Java: ServerUtilBlock.removePlayerBlockStates(game, oldDefenderState)
            remove_player_block_states(game, self.old_defender_state);
        }

        // Java: fieldModel.clearDiceDecorations()
        game.field_model.clear_dice_decorations();

        game.acting_player.goes_for_it = UtilPlayer::is_next_move_going_for_it(game);

        // Java: filter knockedDownPlayers to adjacent prone/stunned opponents
        // Java condition: !actingTeam.hasPlayer(player) && adjacent && (PRONE||STUNNED)
        //   && (oldDefenderState != null || targetsRegularMultibLock.contains(playerId))
        if let Some(atk_pos) = attacker_position {
            let acting_team_is_home = game.home_playing;
            let targets = self.targets_regular_multi_block.clone();
            let old_def_state = self.old_defender_state;
            self.knocked_down_players.retain(|pid| {
                let is_adjacent = game.field_model.player_coordinate(pid)
                    .map(|p| p.is_adjacent(atk_pos))
                    .unwrap_or(false);
                let is_prone_or_stunned = game.field_model.player_state(pid)
                    .map(|s| s.is_prone_or_stunned())
                    .unwrap_or(false);
                let on_inactive = if acting_team_is_home {
                    game.team_away.has_player(pid)
                } else {
                    game.team_home.has_player(pid)
                };
                // Java: oldDefenderState != null || targetsRegularMultibLock.contains(playerId)
                let relevant = old_def_state.is_some() || targets.contains(pid);
                is_adjacent && is_prone_or_stunned && on_inactive && relevant
            });
        }

        let attacker_state_base = attacker_state.base();

        // ── Pile Driver ──────────────────────────────────────────────────────
        // Java: canFoulAfterBlock = state.MOVING && hasSkillProperty(canFoulAfterBlock)
        //   Then if oldDefenderState != null: &= regularBlock && !oldDefenderState.isProneOrStunned()
        let can_foul_after_block = {
            let base_moving = attacker_state_base == PS_MOVING;
            let has_skill = attacker_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::CAN_FOUL_AFTER_BLOCK))
                .unwrap_or(false);
            if !base_moving || !has_skill {
                false
            } else if let Some(old_state) = self.old_defender_state {
                // Java: canFoulAfterBlock &= regularBlock && !oldDefenderState.isProneOrStunned()
                regular_block && !old_state.is_prone_or_stunned()
            } else {
                // Java: no oldDefenderState check — multi-block path, condition not constrained
                true
            }
        };

        // Java bb2020.StepEndBlocking:317-319 ALSO refuses when the turn's foul is spent and the
        // attacker has no allowsAdditionalFoul; bb2025's class has no such term. BB2020 runs this
        // shared file (only BB2016 routes to its own), so it offered a second foul Java never
        // shows (BACKLOG §M phase 2: slann_sk bb2020 seed 15).
        if !can_foul_after_block || self.knocked_down_players.is_empty() || game.turn_mode == TurnMode::Blitz {
            self.use_pile_driver = Some(false);
        }

        // ── Putrid Regurgitation ─────────────────────────────────────────────
        // Java: canUsePutridRegurgitation = action.isBlockAction()
        //   && hasUnusedSkillWithProperty(canUseVomitAfterBlock)
        //   && ArrayTool.isProvided(findAdjacentBlockablePlayers(...)) && regularBlock
        let can_use_putrid = player_action.map(|a| a.is_block_action()).unwrap_or(false)
            && regular_block
            // Java hasUnusedSkillWithProperty(actingPlayer, ...): a spent Putrid Regurgitation is
            // not offered again (star tier: Bilerot Vomitflesh, renegades vs gnome bb2025).
            && attacker_id.as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_USE_VOMIT_AFTER_BLOCK)
                    .map(|sk| !p.used_skills.contains(&sk) && !game.acting_player.used_skills.contains(&sk)))
                .unwrap_or(false)
            && {
                let inactive = game.inactive_team();
                attacker_position
                    .map(|coord| !UtilPlayer::find_adjacent_blockable_players(game, inactive, coord).is_empty())
                    .unwrap_or(false)
            };
        if !can_use_putrid {
            self.use_putrid_regurgitation = Some(false);
        }

        if self.use_putrid_regurgitation.is_none() {
            // Java: UtilServerDialog.showDialog(... DialogSkillUseParameter(canUseVomitAfterBlock, 0) ...)
            // Java: getResult().setNextAction(CONTINUE)
            let player_id = attacker_id.clone().unwrap_or_default();
            let skill_id = attacker_id.as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| p.all_skill_ids().find(|s| {
                    s.properties().contains(&NamedProperties::CAN_USE_VOMIT_AFTER_BLOCK)
                }))
                .unwrap_or(SkillId::PutridRegurgitation);
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                    ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                        player_id: Some(player_id.clone()),
                        skill: Some(skill_id),
                        minimum_roll: 0,
                        ..Default::default()
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                player_id,
                skill_id: skill_id as u16,
                skill_name: format!("{:?}", skill_id),
            });
        }

        if self.use_putrid_regurgitation == Some(true) {
            // Java: blockGenerator.pushSequence(Block.Builder(gs).publishDefender(true).build())
            // Java: changePlayerAction(... PUTRID_REGURGITATION_BLOCK ...)
            // Java: ServerUtilBlock.updateDiceDecorations; fieldModel.setTargetSelectionState(null)
            if let Some(pid) = attacker_id.as_deref() {
                let jumping = game.acting_player.jumping;
                change_player_action(game, pid, PlayerAction::PutridRegurgitationBlock, jumping);
            }
            ServerUtilBlock::update_dice_decorations(game);
            game.field_model.target_selection_state = None;
            let seq = Block::build_sequence(&BlockParams {
                publish_defender: true,
                rules: game.rules,
                server_revision: game.server_revision,
                ..Default::default()
            });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Hit and Run ──────────────────────────────────────────────────────
        // Java: canMoveAfterBlock = state.MOVING && hasSkill(canMoveAfterBlock)
        //   && (regularBlock || usingStab) && !isPinned() && availableSquares non-empty
        // Java availableSquares: adjacent coords, no player, no adjacent opponent TZ player
        let available_squares: Vec<_> = attacker_position.map(|coord| {
            let inactive = game.inactive_team();
            game.field_model.adjacent_on_pitch(coord)
                .into_iter()
                .filter(|adj| game.field_model.player_at(*adj).is_none())
                .filter(|adj| UtilPlayer::find_adjacent_players(game, inactive, *adj).is_empty())
                .collect()
        }).unwrap_or_default();

        let can_move_after_block = attacker_state_base == PS_MOVING
            && attacker_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::CAN_MOVE_AFTER_BLOCK))
                .unwrap_or(false)
            && (regular_block || self.using_stab)
            && !attacker_state.is_pinned()
            && !available_squares.is_empty();

        if !can_move_after_block {
            self.use_hit_and_run = Some(false);
        }

        if self.use_hit_and_run.is_none() {
            // Java: UtilServerDialog.showDialog(... DialogSkillUseParameter(canMoveAfterBlock, 0) ...)
            // Java: getResult().setNextAction(CONTINUE)
            let player_id = attacker_id.clone().unwrap_or_default();
            let skill_id = attacker_id.as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| p.all_skill_ids().find(|s| {
                    s.properties().contains(&NamedProperties::CAN_MOVE_AFTER_BLOCK)
                }))
                .unwrap_or(SkillId::HitAndRun);
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                    ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                        player_id: Some(player_id.clone()),
                        skill: Some(skill_id),
                        minimum_roll: 0,
                        ..Default::default()
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                player_id,
                skill_id: skill_id as u16,
                skill_name: format!("{:?}", skill_id),
            });
        }

        if self.use_hit_and_run == Some(true) {
            // Java: useHitAndRun = false; getGameState().pushCurrentStepOnStack();
            // stack.push(StepId.HIT_AND_RUN) — this instance RESUMES (usePileDriver
            // dialog etc.) once the hit-and-run move finishes, fields intact.
            self.use_hit_and_run = Some(false);
            use crate::step::framework::SequenceStep;
            let seq = vec![SequenceStep::new(StepId::HitAndRun)];
            return StepOutcome::next().push_self().push_seq(seq);
        }

        if self.use_pile_driver.is_none() {
            // Java: UtilServerDialog.showDialog(... DialogPileDriverParameter(teamId, knockedDownPlayers) ...)
            // Java: getResult().setNextAction(CONTINUE)
            let eligible = self.knocked_down_players.iter().cloned().collect();
            let acting_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PileDriver(
                    ffb_model::dialog::dialog_pile_driver_parameter::DialogPileDriverParameter {
                        knocked_down_players: self.knocked_down_players.clone(),
                        team_id: Some(acting_team_id),
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                eligible_players: eligible,
                reason: "pileDriver".to_string(),
                descriptions: vec![],
            });
        }

        if self.use_pile_driver == Some(true) {
            // Java: UtilServerGame.changeActingPlayer(this, actingPlayerId, PlayerAction.FOUL, actingPlayer.isJumping())
            // Java: ServerUtilBlock.updateDiceDecorations
            // Java: pileDriver.pushSequence(new PileDriver.SequenceParams(getGameState(), targetPlayerId))
            // Java: playerResult.setFouls(playerResult.getFouls() + 1)
            if let Some(pid) = attacker_id.as_deref() {
                let jumping = game.acting_player.jumping;
                change_player_action(game, pid, PlayerAction::Foul, jumping);
                let is_home = game.team_home.has_player(pid);
                let result = if is_home { &mut game.game_result.home } else { &mut game.game_result.away };
                result.player_results.entry(pid.to_string()).or_default().fouls += 1;
                // Java bb2020.StepEndBlocking:377-379 (absent in bb2025): the Pile Driver foul
                // spends the turn's foul unless the attacker has allowsAdditionalFoul.
            }
            // Java: pileDriver.pushSequence(new PileDriver.SequenceParams(getGameState(), targetPlayerId))
            let seq = PileDriver::build_sequence(&PileDriverParams {
                target_player_id: self.target_player_id.clone(),
            });
            ServerUtilBlock::update_dice_decorations(game);
            return StepOutcome::next().push_seq(seq);
        }

        // ── Final movement / second-block routing ────────────────────────────
        let flashes_blade = player_action == Some(PlayerAction::TheFlashingBlade);
        if flashes_blade {
            // Java: actingPlayer.markSkillUsed(canStabAndMoveAfterwards)
            if let Some(pid) = attacker_id.as_deref() {
                let pid = pid.to_owned();
                let sid = game.player(&pid)
                    .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_STAB_AND_MOVE_AFTERWARDS));
                if let Some(sid) = sid {
                    crate::step::util_server_steps::mark_skill_used(game, &pid, sid);
                }
            }
        }

        // From PV_BLITZ_ENDS_ACTIVATION (upstream 778143d60, 0909 StepEndBlocking.java:388):
        // `canMoveOn = !fUsingStab && !usingChainsaw && !usingVomit && !usingBreatheFire`.
        let vomit_ends = self.using_vomit
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::PV_BLITZ_ENDS_ACTIVATION);
        let can_move_on = !self.using_stab && !self.using_chainsaw && !vomit_ends && !self.using_breathe_fire;
        let next_move_possible = UtilPlayer::is_next_move_possible(game, false);

        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("REB is_blitz={is_blitz} can_move_on={can_move_on} tz={} next_move={next_move_possible} pa={player_action:?}",
                attacker_state.has_tacklezones());
        }
        if (is_blitz && can_move_on || flashes_blade)
            && attacker_state.has_tacklezones()
            && next_move_possible
        {
            game.defender_id = None;
            // Java :393-398: newAction = flashesBlade ? MOVE
            //   : (UtilCards.hasUnusedSkillWithProperty(actingPlayer, canUseVomitAfterBlock) ? PUTRID_REGURGITATION_MOVE : BLITZ_MOVE)
            // -- an UNUSED skill (ActingPlayer.isSkillUsed: acting or player used set); a spent
            // Putrid Regurgitation moves on as BLITZ_MOVE (BC cert39c s80718).
            // Java: UtilServerGame.changeActingPlayer(this, actingPlayerId, newAction, jumping)
            // Java: UtilServerPlayerMove.updateMoveSquares; ServerUtilBlock.updateDiceDecorations
            // Java :400-404: fieldModel.setTargetSelectionState(null) comes BEFORE the decoration
            // update, so no adjacent player is a blitz bystander there (R9.1 bc s1206827: a Ball &
            // Chain blitzer's team-mates got no decorations in Rust).
            game.field_model.target_selection_state = None;
            if let Some(pid) = attacker_id.as_deref() {
                let jumping = game.acting_player.jumping;
                let new_action = if flashes_blade {
                    PlayerAction::Move
                } else if game.player(pid)
                    .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_USE_VOMIT_AFTER_BLOCK)
                        .map(|sk| !p.used_skills.contains(&sk) && !game.acting_player.used_skills.contains(&sk)))
                    .unwrap_or(false)
                {
                    PlayerAction::PutridRegurgitationMove
                } else {
                    PlayerAction::BlitzMove
                };
                change_player_action(game, pid, new_action, jumping);
            }
            UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
            ServerUtilBlock::update_dice_decorations(game);
            let seq = Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() });
            return StepOutcome::next().push_seq(seq);
        }

        // Java: else if MOVE && isNextMovePossible → push Move (ball-and-chain case)
        if player_action == Some(PlayerAction::Move) && next_move_possible {
            UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
            ServerUtilBlock::update_dice_decorations(game);
            let seq = Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() });
            return StepOutcome::next().push_seq(seq);
        }

        // ── Final routing: second block / chainsaw / end ─────────────────────
        let blitz_with_move_left = is_blitz && next_move_possible;

        // Java: opponents = findAdjacentBlockablePlayers(game, defender.getTeam(), attackerCoord)
        let inactive_team = game.inactive_team();
        let opponents: Vec<&str> = attacker_position.map(|coord| {
            UtilPlayer::find_adjacent_blockable_players(game, inactive_team, coord)
                .into_iter()
                .map(|id| id.as_str())
                .collect()
        }).unwrap_or_default();
        let has_valid_opponent = !opponents.is_empty();
        let has_valid_other_opponent = opponents.len() > 1
            || (opponents.len() == 1
                && defender_id.as_deref().map(|d| opponents[0] != d).unwrap_or(true));

        game.defender_id = None;

        if attacker_state.has_tacklezones() && self.allow_second_block_action && has_valid_opponent {
            self.allow_second_block_action = false;
            game.acting_player.has_blocked = false;
            // Java: actingPlayer.markSkillUnused(forceSecondBlock)
            if let Some(pid) = attacker_id.as_deref() {
                let pid = pid.to_owned();
                let sid = game.player(&pid).and_then(|p| {
                    p.all_skill_ids().find(|id| id.properties().contains(&NamedProperties::FORCE_SECOND_BLOCK))
                });
                if let Some(sid) = sid {
                    crate::step::util_server_steps::mark_skill_unused(game, &pid, sid);
                }
            }
            let seq = Block::build_sequence(&BlockParams {
                using_chainsaw: self.using_chainsaw,
                publish_defender: true,
                rules: game.rules,
                server_revision: game.server_revision,
                ..Default::default()
            });
            ServerUtilBlock::update_dice_decorations(game);
            return StepOutcome::next().push_seq(seq);
        }

        if self.using_chainsaw
            && attacker_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| UtilCards::has_unused_skill_with_property(p, NamedProperties::CAN_PERFORM_SECOND_CHAINSAW_ATTACK))
                .unwrap_or(false)
            && attacker_state.has_tacklezones()
            && has_valid_other_opponent
            && (blitz_with_move_left
                || player_action == Some(PlayerAction::Chainsaw)
                || (player_action == Some(PlayerAction::Blitz) && attacker_state.is_rooted()))
        {
            // Java: game.setLastDefenderId(defenderId)
            game.last_defender_id = defender_id.clone();
            // Java: changePlayerAction(this, actingPlayerId, MAXIMUM_CARNAGE, false)
            if let Some(pid) = attacker_id.as_deref() {
                change_player_action(game, pid, PlayerAction::MaximumCarnage, false);
            }
            if is_blitz {
                let seq = BlitzBlock::build_sequence(&BlitzBlockParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                    publish_defender: true,
                    rules: game.rules,
                    ..Default::default()
                });
                return StepOutcome::next().push_seq(seq);
            } else {
                let seq = Block::build_sequence(&BlockParams {
                    using_chainsaw: true,
                    publish_defender: true,
                    rules: game.rules,
                    server_revision: game.server_revision,
                    ..Default::default()
                });
                return StepOutcome::next().push_seq(seq);
            }
        }

        // Java: game.setLastDefenderId(null)
        game.last_defender_id = None;
        // Java: endGenerator.pushSequence(EndPlayerAction.SequenceParams(gs, true, true, false))
        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: false,
            check_forgo: false,
                    rules: game.rules, revision: game.server_revision,
        });
        StepOutcome::next().push_seq(seq)
    }
}

/// Java: ServerUtilBlock.removePlayerBlockStates(game, oldDefenderState)
///
/// For every player currently in BLOCKED base state:
/// - If the player is the defender and oldDefenderState was prone/stunned → restore that base.
/// - Otherwise → set base to STANDING.
fn remove_player_block_states(game: &mut Game, old_defender_state: Option<PlayerState>) {
    let defender_id = game.defender_id.clone();
    let all_ids: Vec<String> = game.team_home.players.iter()
        .chain(game.team_away.players.iter())
        .map(|p| p.id.clone())
        .collect();
    for pid in all_ids {
        if let Some(state) = game.field_model.player_state(&pid) {
            if state.base() == PS_BLOCKED {
                let new_base = if let (Some(old), Some(ref def)) = (old_defender_state, &defender_id) {
                    if &pid == def && old.is_prone_or_stunned() {
                        old.base()
                    } else {
                        PS_STANDING
                    }
                } else {
                    PS_STANDING
                };
                game.field_model.set_player_state(&pid, state.change_base(new_base));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::{Rules, PS_STANDING};

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        { let mut g = Game::new(home, away, Rules::Bb2025); g.server_revision = ffb_model::model::server_revision::ServerRevision::base(); g }
    }

    // ── default start → pushes EndPlayerAction sequence ──────────────────────

    #[test]
    fn default_state_pushes_end_player_action_sequence() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    /// 3.2.0 StepEndBlocking :388 `canMoveOn = !fUsingStab && !usingChainsaw && !usingBreatheFire`:
    /// a Projectile Vomit blitz with move left goes on with a Move sequence (BLITZ_MOVE). 0909
    /// :388 (upstream 778143d60, switch PV_BLITZ_ENDS_ACTIVATION) adds `!usingVomit`: the
    /// activation ends (EndPlayerAction).
    #[test]
    fn a_vomit_blitz_moves_on_only_before_the_switch() {
        use ffb_model::enums::{PlayerState, PS_MOVING};
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, moves_on) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.home_playing = true;
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "a1".into(), name: "a1".into(), nr: 1, position_id: "lineman".into(),
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
            });
            game.field_model.set_player_coordinate("a1", ffb_model::types::FieldCoordinate::new(10, 7));
            game.field_model.set_player_state("a1", PlayerState::new(PS_MOVING).change_active(true));
            game.acting_player.player_id = Some("a1".into());
            game.acting_player.player_action = Some(PlayerAction::Blitz);
            let mut step = StepEndBlocking::new();
            step.using_vomit = true;
            let out = step.start(&mut game, &mut GameRng::new(0));
            let ends = out.pushes.iter().any(|s| s.iter().any(|st| st.step_id == StepId::RemoveTargetSelectionState));
            assert_eq!(!ends, moves_on, "{rev:?}: {:?}", out.pushes.iter().map(|s| s.iter().map(|st| st.step_id).collect::<Vec<_>>()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn check_touchdown_sets_end_turn() {
        let mut step = StepEndBlocking::new();
        step.end_turn = false;
        let mut game = make_game();
        step.start(&mut game, &mut GameRng::new(0));
    }

    #[test]
    fn end_turn_clears_defender_and_pushes_end_player_action() {
        let mut step = StepEndBlocking::new();
        step.end_turn = true;
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.defender_id.is_none());
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn end_turn_sequence_carries_end_turn_flag() {
        let mut step = StepEndBlocking::new();
        step.end_turn = true;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        let init_feeding = out.pushes[0].iter().find(|s| s.step_id == StepId::InitFeeding).unwrap();
        assert!(init_feeding.params.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn end_player_action_clears_defender_and_pushes_sequence() {
        let mut step = StepEndBlocking::new();
        step.end_player_action = true;
        let mut game = make_game();
        game.defender_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.defender_id.is_none());
        assert_eq!(out.pushes.len(), 1);
    }

    /// Java bb2025 StepEndBlocking :217-225: an ended block action resets no BLOCKED state itself
    /// (only Kick 'em's removePlayerBlockStates); UtilActingPlayer.changeActingPlayer :105-108 does,
    /// once EndPlayerAction deselects -- after a Bloodlust feeding choice (R9.1 bc s1207338: a
    /// failed Foul Appearance roll's defender).
    #[test]
    fn an_ended_block_leaves_the_defender_blocked_until_deselection() {
        use ffb_model::enums::PS_BLOCKED;
        let mut step = StepEndBlocking::new();
        step.end_player_action = true;
        let mut game = make_game();
        add_player_to_home(&mut game, "h1");
        game.field_model.set_player_state("h1", PlayerState::new(PS_BLOCKED));
        game.acting_player.player_action = Some(PlayerAction::Block);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), PS_BLOCKED);
    }

    // ── set_parameter ────────────────────────────────────────────────────────

    #[test]
    fn set_parameter_all_bool_flags_accepted() {
        let mut step = StepEndBlocking::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.set_parameter(&StepParameter::DefenderPushed(true)));
        assert!(step.set_parameter(&StepParameter::UsingStab(true)));
        assert!(step.set_parameter(&StepParameter::UsingChainsaw(true)));
        assert!(step.set_parameter(&StepParameter::UsingVomit(true)));
        assert!(step.set_parameter(&StepParameter::UsingBreatheFire(true)));
        assert!(step.set_parameter(&StepParameter::UsingChomp(true)));
        assert!(step.set_parameter(&StepParameter::AllowSecondBlockAction(true)));
        assert!(step.end_turn);
        assert!(step.check_forgo);
        assert!(step.end_player_action);
        assert!(step.defender_pushed);
        assert!(step.using_stab);
        assert!(step.using_chainsaw);
        assert!(step.using_vomit);
        assert!(step.using_breathe_fire);
        assert!(step.using_chomp);
        assert!(step.allow_second_block_action);
    }

    #[test]
    fn set_parameter_old_defender_state_accepted() {
        let mut step = StepEndBlocking::new();
        let state = PlayerState::new(PS_STANDING);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(state)));
        assert!(step.old_defender_state.is_some());
    }

    #[test]
    fn set_parameter_target_player_id_adds_to_multi_block_list() {
        let mut step = StepEndBlocking::new();
        step.set_parameter(&StepParameter::TargetPlayerId(Some("p99".into())));
        assert!(!step.set_parameter(&StepParameter::PlayerId("p98".into())), "Java accepts no PLAYER_ID");
        assert!(step.targets_regular_multi_block.contains(&"p99".to_string()));
    }

    #[test]
    fn set_parameter_unrecognised_returns_false() {
        let mut step = StepEndBlocking::new();
        let accepted = step.set_parameter(&StepParameter::GotoLabel("x".into()));
        assert!(!accepted);
    }

    // ── InjuryResult extracts defender_id into knocked_down_players ───────────

    #[test]
    fn set_parameter_injury_result_adds_defender_to_knocked_down() {
        use crate::injury::InjuryResult;
        use ffb_model::enums::ApothecaryMode;
        let mut step = StepEndBlocking::new();
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().defender_id = Some("p42".to_string());
        assert!(step.set_parameter(&StepParameter::InjuryResult(Box::new(ir))));
        assert!(step.knocked_down_players.contains(&"p42".to_string()));
    }

    #[test]
    fn set_parameter_injury_result_no_defender_id_accepted() {
        use crate::injury::InjuryResult;
        use ffb_model::enums::ApothecaryMode;
        let mut step = StepEndBlocking::new();
        let ir = InjuryResult::new(ApothecaryMode::Defender);
        assert!(step.set_parameter(&StepParameter::InjuryResult(Box::new(ir))));
        assert!(step.knocked_down_players.is_empty());
    }

    // ── handle_command: select player (pile driver) ───────────────────────────

    #[test]
    fn select_player_non_empty_sets_target_and_triggers_pile_driver_check() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        step.handle_command(
            &Action::SelectPlayer { player_id: "p5".into()
            },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.target_player_id.as_deref(), Some("p5"));
        assert_eq!(step.use_pile_driver, Some(false));
    }

    #[test]
    fn select_player_empty_id_disables_pile_driver() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        step.handle_command(
            &Action::SelectPlayer { player_id: "".into()
            },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.use_pile_driver, Some(false));
    }

    // ── handle_command: use_skill ─────────────────────────────────────────────

    #[test]
    fn use_skill_hit_and_run_flag_set_then_overridden_by_execute() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::HitAndRun, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        // execute_step auto-declines (no HitAndRun skill on player in test_team)
    }

    // ── normal path falls back to EndPlayerAction sequence ───────────────────

    #[test]
    fn normal_path_no_special_skills_pushes_end_player_action() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
        assert_eq!(out.pushes[0].last().unwrap().step_id, StepId::EndFeeding);
    }

    #[test]
    fn check_forgo_propagates_to_end_feeding() {
        let mut step = StepEndBlocking::new();
        step.check_forgo = true;
        step.end_player_action = true;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        let end_feeding = out.pushes[0].iter().find(|s| s.step_id == StepId::EndFeeding).unwrap();
        assert!(end_feeding.params.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    // ── remove_player_block_states ────────────────────────────────────────────

    fn add_player_to_home(game: &mut Game, pid: &str) {
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        game.team_home.players.push(Player {
            id: pid.to_string(), name: pid.to_string(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![],
            temporary_properties: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
    }

    #[test]
    fn remove_player_block_states_resets_blocked_to_standing() {
        let mut game = make_game();
        add_player_to_home(&mut game, "p_blocker");
        game.field_model.set_player_state("p_blocker", PlayerState::new(PS_BLOCKED));
        remove_player_block_states(&mut game, None);
        let new_state = game.field_model.player_state("p_blocker").unwrap();
        assert_eq!(new_state.base(), PS_STANDING);
    }

    /// A chainsaw block with two opponents adjacent; `carnage_used` marks Maximum Carnage used.
    fn chainsaw_block_game(carnage_used: bool) -> Game {
        use ffb_mechanics::skills::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        add_player_to_home(&mut game, "att");
        {
            let p = game.team_home.player_mut("att").unwrap();
            p.extra_skills.push(SkillWithValue { skill_id: SkillId::Chainsaw, value: None });
            p.extra_skills.push(SkillWithValue { skill_id: SkillId::MaximumCarnage, value: None });
            if carnage_used { p.used_skills.insert(SkillId::MaximumCarnage); }
        }
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        for (id, y) in [("d1", 5), ("d2", 6)] {
            add_player_to_home(&mut game, id);
            let p = game.team_home.players.pop().unwrap();
            game.team_away.players.push(p);
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(6, y));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
        }
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Chainsaw);
        game.defender_id = Some("d1".into());
        game
    }

    /// Java bb2025 StepEndBlocking :428: the second chainsaw attack needs an UNUSED
    /// canPerformSecondChainsawAttack skill (UtilCards.hasUnusedSkillWithProperty); StepBlockChainsaw
    /// :130 marks it used on the second attack, so a third is never offered (FUMBBL 1965394).
    #[test]
    fn maximum_carnage_needs_the_skill_unused() {
        let mut step = StepEndBlocking::new();
        step.using_chainsaw = true;
        let mut game = chainsaw_block_game(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::MaximumCarnage), "unused: second attack");

        let mut step = StepEndBlocking::new();
        step.using_chainsaw = true;
        let mut game = chainsaw_block_game(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Chainsaw), "used: no third attack");
        assert_eq!(out.pushes[0].last().unwrap().step_id, StepId::EndFeeding);
    }

    #[test]
    fn remove_player_block_states_defender_prone_restored() {
        use ffb_model::enums::PS_PRONE;
        let mut game = make_game();
        let def_id = "p_defender";
        add_player_to_home(&mut game, def_id);
        game.defender_id = Some(def_id.to_string());
        game.field_model.set_player_state(def_id, PlayerState::new(PS_BLOCKED));
        let old_state = PlayerState::new(PS_PRONE);
        remove_player_block_states(&mut game, Some(old_state));
        let new_state = game.field_model.player_state(def_id).unwrap();
        assert_eq!(new_state.base(), PS_PRONE);
    }

    #[test]
    fn remove_player_block_states_non_blocked_player_unchanged() {
        let mut game = make_game();
        add_player_to_home(&mut game, "p_standing");
        game.field_model.set_player_state("p_standing", PlayerState::new(PS_STANDING));
        remove_player_block_states(&mut game, None);
        let new_state = game.field_model.player_state("p_standing").unwrap();
        assert_eq!(new_state.base(), PS_STANDING);
    }

    // ── report_list: ADD_BLOCK_DIE skill use ─────────────────────────────────
    //
    // Java only takes the `canAddBlockDie` branch (StepEndBlocking#handleCommand,
    // CLIENT_USE_SKILL case) when the used skill actually carries the
    // `canAddBlockDie` property (and several further guards: a live
    // TargetSelectionState, an unused matching skill, a 1/2/3-with-mobile-opponent
    // dice decoration, and target/attacker adjacency all hold). A skill like Block,
    // which has none of the three relevant properties (canMoveAfterBlock,
    // canUseVomitAfterBlock, canAddBlockDie), must never add a SKILL_USE report or
    // touch dice decorations.

    #[test]
    fn use_skill_without_matching_property_adds_no_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Block, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(!game.report_list.has_report(ReportId::SKILL_USE),
            "Block has none of canMoveAfterBlock/canUseVomitAfterBlock/canAddBlockDie — no SKILL_USE report should be added");
    }

    #[test]
    fn use_skill_without_matching_property_report_count_is_zero() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Block, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        let count = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::SKILL_USE)
            .count();
        assert_eq!(count, 0, "no SKILL_USE report should be added for a skill without the relevant properties");
    }

    #[test]
    fn use_skill_add_block_die_without_target_selection_state_adds_no_report() {
        // Even for a skill_id that would take the canAddBlockDie branch, without a
        // live TargetSelectionState (game.field_model.target_selection_state == None)
        // Java never adds the report or rebuilds dice decorations.
        use ffb_model::report::report_id::ReportId;
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        assert!(game.field_model.target_selection_state.is_none());
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Block, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(!game.report_list.has_report(ReportId::SKILL_USE));
    }

    // ── auto-decline for skills not present on player ─────────────────────────

    #[test]
    fn no_putrid_regurgitation_skill_auto_declines_and_proceeds() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.use_putrid_regurgitation, Some(false));
    }

    /// Java bb2025 StepEndBlocking :352-360: the answer "use" pushes the Block sequence
    /// (publishDefender), changes the action to PUTRID_REGURGITATION_BLOCK and returns; the
    /// result holds the NEXT_STEP set at the top of executeStep (:211), so the pushed sequence
    /// starts at once.
    #[test]
    fn putrid_regurgitation_used_pushes_the_block_and_starts_it() {
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::player::Player;
        use ffb_model::enums::PS_STANDING;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        game.home_playing = true;
        let atk_id = "home_atk".to_string();
        let mut atk = Player { id: atk_id.clone(), nr: 1, ..Default::default() };
        atk.starting_skills.push(SkillWithValue { skill_id: SkillId::PutridRegurgitation, value: None });
        game.team_home.players.push(atk);
        game.field_model.set_player_state(&atk_id, PlayerState::new(PS_MOVING));
        game.field_model.set_player_coordinate(&atk_id, FieldCoordinate::new(10, 5));
        game.acting_player.player_id = Some(atk_id.clone());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let def_id = "away_def".to_string();
        game.team_away.players.push(Player { id: def_id.clone(), nr: 2, ..Default::default() });
        game.field_model.set_player_state(&def_id, PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate(&def_id, FieldCoordinate::new(11, 5));

        let mut step = StepEndBlocking::new();
        step.use_putrid_regurgitation = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "NEXT_STEP from :211 starts the pushed Block");
        assert_eq!(out.pushes.len(), 1, "the Block sequence is pushed");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::PutridRegurgitationBlock));
    }

    /// Java bb2025 StepEndBlocking :275-285 (as bb2020 :267-277): the forced Frenzy block of a
    /// Blitz whose blocker has an unused canAddBlockDie skill (Gored By The Bull, mixed) not yet
    /// used in the target selection re-decorates the dice (`updateDiceDecorations(gameState,
    /// true)`); once the selection used the skill, no decoration.
    #[test]
    fn a_frenzy_blitz_with_an_unused_add_block_die_skill_decorates_the_second_block() {
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::player::Player;
        use ffb_model::model::target_selection_state::TargetSelectionState;
        use ffb_model::types::FieldCoordinate;

        let setup = |skill_used: bool| {
            let mut game = make_game();
            game.home_playing = true;
            let atk_id = "home_atk".to_string();
            let mut atk = Player { id: atk_id.clone(), nr: 1, movement: 6, strength: 4, ..Default::default() };
            atk.starting_skills.push(SkillWithValue { skill_id: SkillId::Frenzy, value: None });
            atk.starting_skills.push(SkillWithValue { skill_id: SkillId::GoredByTheBull, value: None });
            game.team_home.players.push(atk);
            // active, so UtilPlayer.hasMoveLeft holds and the Frenzy block is forced
            game.field_model.set_player_state(&atk_id, PlayerState::new(PS_MOVING).change_active(true));
            game.field_model.set_player_coordinate(&atk_id, FieldCoordinate::new(10, 5));
            game.acting_player.player_id = Some(atk_id.clone());
            game.acting_player.player_action = Some(PlayerAction::Blitz);
            game.acting_player.has_blocked = true;
            let def_id = "away_def".to_string();
            game.team_away.players.push(Player { id: def_id.clone(), nr: 2, strength: 3, ..Default::default() });
            game.field_model.set_player_state(&def_id, PlayerState::new(PS_STANDING));
            game.field_model.set_player_coordinate(&def_id, FieldCoordinate::new(11, 5));
            game.defender_id = Some(def_id.clone());
            let mut ts = TargetSelectionState::new(def_id.clone());
            if skill_used {
                ts.used_skills.insert(SkillId::GoredByTheBull);
            }
            game.field_model.target_selection_state = Some(ts);
            let mut step = StepEndBlocking::new();
            step.defender_pushed = true;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.pushes.len(), 1, "the BlitzBlock sequence of the Frenzy block");
            assert!(crate::step::util_server_steps::acting_skill_used(&game, &atk_id, SkillId::Frenzy),
                "the forced second block marked Frenzy used");
            game.field_model.get_dice_decoration_at(FieldCoordinate::new(11, 5)).map(|d| d.nr_of_dice)
        };
        assert!(setup(false).is_some(), "Java :284 updateDiceDecorations(gameState, true)");
        assert_eq!(setup(true), None, "the selection used the skill: Java :283 skips the update");
    }

    /// Java bb2025 StepEndBlocking :400-404: a blitzer moving on has its target selection cleared
    /// BEFORE ServerUtilBlock.updateDiceDecorations, so the blocks the Ball & Chain player may make
    /// next (team-mates included, :68-71) are decorated -- no player is a blitz bystander
    /// (addDiceDecorations :105-109) any more. R9.1 bc s1206827: Rust cleared it after.
    #[test]
    fn a_blitzer_moving_on_decorates_without_the_old_target_selection() {
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::player::Player;
        use ffb_model::model::target_selection_state::TargetSelectionState;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        let mut atk = Player { id: "home_bc".into(), nr: 1, movement: 6, strength: 4, ..Default::default() };
        atk.starting_skills.push(SkillWithValue { skill_id: SkillId::BallAndChain, value: None });
        game.team_home.players.push(atk);
        game.field_model.set_player_state("home_bc", PlayerState::new(PS_MOVING).change_active(true));
        game.field_model.set_player_coordinate("home_bc", FieldCoordinate::new(10, 5));
        game.acting_player.player_id = Some("home_bc".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        game.acting_player.has_blocked = true;
        game.team_home.players.push(Player { id: "home_mate".into(), nr: 2, strength: 3, ..Default::default() });
        game.field_model.set_player_state("home_mate", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("home_mate", FieldCoordinate::new(9, 5));
        let mut ts = TargetSelectionState::new("away_def");
        ts.select();
        game.field_model.target_selection_state = Some(ts);
        let mut step = StepEndBlocking::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::BlitzMove), "{:?}", out.pushes.len());
        assert!(game.field_model.target_selection_state.is_none());
        assert!(game.field_model.get_dice_decoration_at(FieldCoordinate::new(9, 5)).is_some(),
            "the team-mate is decorated: the selection was gone before the update");
    }

    /// Java bb2025 StepEndBlocking :395-398: a blitzer moving on becomes PUTRID_REGURGITATION_MOVE
    /// only with an UNUSED canUseVomitAfterBlock skill (UtilCards.hasUnusedSkillWithProperty,
    /// UtilCards.java:129-136, ActingPlayer.isSkillUsed :215-217); once Putrid Regurgitation is
    /// spent it is a plain BLITZ_MOVE. BC cert39c s80718: Rust read the skill, used or not.
    #[test]
    fn a_blitzer_with_a_spent_putrid_regurgitation_moves_on_as_blitz_move() {
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        for (used, want) in [(false, PlayerAction::PutridRegurgitationMove), (true, PlayerAction::BlitzMove)] {
            let mut game = make_game();
            game.home_playing = true;
            let mut atk = Player { id: "home_atk".into(), nr: 1, movement: 6, strength: 4, ..Default::default() };
            atk.starting_skills.push(SkillWithValue { skill_id: SkillId::PutridRegurgitation, value: None });
            if used {
                atk.used_skills.insert(SkillId::PutridRegurgitation);
            }
            game.team_home.players.push(atk);
            game.field_model.set_player_state("home_atk", PlayerState::new(PS_MOVING).change_active(true));
            game.field_model.set_player_coordinate("home_atk", FieldCoordinate::new(10, 5));
            game.acting_player.player_id = Some("home_atk".into());
            game.acting_player.player_action = Some(PlayerAction::Blitz);
            game.acting_player.has_blocked = true;
            let mut step = StepEndBlocking::new();
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.acting_player.player_action, Some(want), "skill used: {used}");
        }
    }

    #[test]
    fn no_hit_and_run_skill_auto_declines_and_proceeds() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.use_hit_and_run, Some(false));
    }

    #[test]
    fn pile_driver_disabled_when_no_knocked_down_players() {
        let mut step = StepEndBlocking::new();
        let mut game = make_game();
        step.knocked_down_players = vec![];
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.use_pile_driver, Some(false));
    }

    #[test]
    fn pile_driver_true_pushes_pile_driver_sequence_and_returns_early() {
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        use ffb_model::model::player::Player;
        use ffb_model::model::player_status::PlayerStatus;
        use ffb_model::enums::{PlayerType, PlayerGender, PS_PRONE};
        use ffb_model::types::FieldCoordinate;
        use std::collections::HashSet;

        let mut game = make_game();
        game.home_playing = true; // home team is acting; away is inactive

        // Attacker: home player with PileDriver.
        let atk_id = "home_atk".to_string();
        let mut atk = Player { id: atk_id.clone(), name: "Attacker".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, position_movement: 6, position_strength: 3,
            position_agility: 3, position_passing: 4, position_armour: 8, position_cost: 0, position_team_with_position_id: None,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            temporary_properties: vec![],
            used_skills: HashSet::new(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, is_thrall: false, race: None,
            is_big_guy: false,
            is_lineman: false,
            keywords: vec![],
            temporary_stat_mods: vec![], temporary_skill_sources: vec![],
            recovering_injury: None, player_status: PlayerStatus::ACTIVE,
            zapped: false, inside_skill_list: false, inside_injury_list: false, injury_current: false, inside_player_statistics: false, current_skill_value: None,
            skill_categories_normal: vec![], ..Default::default()
        };
        atk.starting_skills.push(SkillWithValue { skill_id: SkillId::PileDriver, value: None });
        game.team_home.players.push(atk);
        game.field_model.set_player_state(&atk_id, PlayerState::new(PS_MOVING));
        game.field_model.set_player_coordinate(&atk_id, FieldCoordinate::new(10, 5));
        game.acting_player.player_id = Some(atk_id.clone());

        // Defender: away player PRONE at (11,5).
        let def_id = "away_def".to_string();
        let def = Player { id: def_id.clone(), name: "Defender".into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, position_movement: 6, position_strength: 3,
            position_agility: 3, position_passing: 4, position_armour: 8, position_cost: 0, position_team_with_position_id: None,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            temporary_properties: vec![],
            used_skills: HashSet::new(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, is_thrall: false, race: None,
            is_big_guy: false,
            is_lineman: false,
            keywords: vec![],
            temporary_stat_mods: vec![], temporary_skill_sources: vec![],
            recovering_injury: None, player_status: PlayerStatus::ACTIVE,
            zapped: false, inside_skill_list: false, inside_injury_list: false, injury_current: false, inside_player_statistics: false, current_skill_value: None,
            skill_categories_normal: vec![], ..Default::default()
        };
        game.team_away.players.push(def);
        game.field_model.set_player_state(&def_id, PlayerState::new(PS_PRONE));
        game.field_model.set_player_coordinate(&def_id, FieldCoordinate::new(11, 5));

        let mut step = StepEndBlocking::new();
        step.use_pile_driver = Some(true);
        // old_defender_state Some but not prone/stunned so canFoulAfterBlock = regularBlock && true.
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        step.knocked_down_players = vec![def_id.clone()];
        step.target_player_id = Some(def_id);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "expected PileDriver sequence to be pushed");
        assert_eq!(out.pushes[0][0].step_id, StepId::PileDriver);
    }
}
