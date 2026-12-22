use ffb_model::enums::PlayerAction;
use crate::util::turn_action_limit_service::TurnActionLimitService;
use ffb_mechanics::bb2025::squig_rage_service::SquigRageService;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::mixed::report_staller_detected::ReportStallerDetected;
use super::stalling_extension::StallingExtension;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::{Action, PlayerActionChoice};
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_steps;

/// Initialises the player-selection phase: waits for `ActivatePlayer` or `EndTurn` commands,
/// then dispatches to the appropriate action sequence via GOTO_LABEL or NEXT_STEP.
///
/// Java executeStep routing:
///   end_turn → GotoLabel(end) + publish EndTurn + CheckForgo
///   end_player_action → GotoLabel(end) + publish EndPlayerAction
///   dispatch_player_action set + acting player present:
///     publish DispatchPlayerAction
///     if standing_up && !force_goto → NextStep (proceed to JumpUp/StandUp)
///     else → GotoLabel(end)
///   otherwise → Continue (waiting for command)
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.shared.StepInitSelecting`.
pub struct StepInitSelecting {
    /// Java: fGotoLabelOnEnd (init param)
    pub goto_label_on_end: String,
    /// Java: fDispatchPlayerAction
    pub dispatch_player_action: Option<PlayerAction>,
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fEndPlayerAction
    pub end_player_action: bool,
    /// Java: forceGotoOnDispatch
    pub force_goto_on_dispatch: bool,
    /// Java: fUpdatePersistence (mandatory init param UPDATE_PERSISTENCE) — Java stores it
    /// purely to decide whether to persist the game state on start(); persistence is not
    /// modeled in this crate, so the value is stored but unused.
    pub update_persistence: bool,
    /// Rust bridging (BACKLOG §M 2b(e)): the post-BLITZ_SELECT continuation is waiting for the
    /// blitz block command because the blitzer holds an unused `canAddBlockDie` skill (Gored by
    /// the Bull). Java's client sends either CLIENT_BLOCK or CLIENT_USE_SKILL(gored) here; Rust's
    /// fold has no command at that point, so it raises `AgentPrompt::BlitzBlockSkill` instead.
    pub blitz_block_skill_pending: bool,
    /// Rust bridging, live for one handle_command only: the throw arrived as the GUI's
    /// CLIENT_THROW_TEAM_MATE (Java :290-308 publishes THROWN_PLAYER_ID, null or not, and sets
    /// no defender), so the agents' no-defender deselect in execute_step does not apply.
    thrown_by_command: bool,
    /// Rust bridging, live for one handle_command only: the target the agents fold into their
    /// `ActivatePlayer` (`block_defender_id`), or the keg target of CLIENT_THROW_KEG. Java's
    /// client sends it in the second command (CLIENT_BLOCK / CLIENT_FOUL / CLIENT_PASS /
    /// CLIENT_HAND_OVER / CLIENT_GAZE / CLIENT_THROW_TEAM_MATE / CLIENT_THROW_KEG), whose arm only
    /// PUBLISHES it (BLOCK_DEFENDER_ID, FOUL_DEFENDER_ID, TARGET_COORDINATE, GAZE_VICTIM_ID,
    /// THROWN_PLAYER_ID, TARGET_PLAYER_ID); no line of StepInitSelecting (bb2025 :107-142,
    /// :218-311, :430-434) calls `setDefenderId`. So the folded target rides here into
    /// `execute_step`'s parameters and `game.defender_id` stays whatever it was (e.g. the
    /// Shadowing player StepShadowing :90 made the defender).
    folded_target: Option<String>,
    /// Rust bridging, live for one handle_command only: the blitz's defender arrived in the
    /// command itself (CLIENT_BLOCK :229-246, or CLIENT_USE_SKILL canAddBlockDie :378-398, which
    /// publish BLOCK_DEFENDER_ID), so the agents' no-target blitz end in execute_step does not
    /// apply. It used to read a `game.defender_id` left over from before.
    block_by_command: bool,
}

impl StepInitSelecting {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            dispatch_player_action: None,
            end_turn: false,
            end_player_action: false,
            force_goto_on_dispatch: false,
            update_persistence: false,
            blitz_block_skill_pending: false,
            thrown_by_command: false,
            folded_target: None,
            block_by_command: false,
        }
    }
}

impl Step for StepInitSelecting {
    fn id(&self) -> StepId { StepId::InitSelecting }

    /// Java `toJsonValue` (:550-558): GOTO_LABEL_ON_END, DISPATCH_PLAYER_ACTION, END_TURN,
    /// END_PLAYER_ACTION, FORCE_GOTO_ON_DISPATCH.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        obj.insert("dispatchPlayerAction".into(), self.dispatch_player_action.map(|a| a.name()).into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("forceGotoOnDispatch".into(), self.force_goto_on_dispatch.into());
    }

    /// Java `bb2025.shared.StepInitSelecting.initFrom`: GOTO_LABEL_ON_END,
    /// DISPATCH_PLAYER_ACTION, END_TURN, END_PLAYER_ACTION, FORCE_GOTO_ON_DISPATCH.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.dispatch_player_action = j.opt_str("dispatchPlayerAction")
            .and_then(|a| ffb_model::enums::PlayerAction::for_name_loaded(&a));
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.force_goto_on_dispatch = j.bool("forceGotoOnDispatch");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java start() (:446-451): with UPDATE_PERSISTENCE, once, `gameCache.queueDbUpdate(
        // getGameState(), true)` -- the server queues it after the command (`db_update_pending`).
        if std::mem::take(&mut self.update_persistence) {
            game.db_update_pending = true;
        }
        // Post-special continuation (Treacherous bridging): the acting player still carries
        // PASS_MOVE and must now throw the declared pass — Java's select-sequence InitSelecting
        // leaves the acting player in place and the client sends CLIENT_PASS (ParityRunner
        // phase 2 → sendPassAction). Without this guard the activation-retire bridging below
        // CLEARED the acting player and re-opened the team-wide activation prompt, so the agent
        // activated a DIFFERENT player while Java threw the pass (renegades bb2020 seed 91
        // i=94). BombRethrow is the generic "acting player must pass now" window — both agents
        // answer it with sendPassAction's exact contract.
        // Post-BLITZ_SELECT continuation. StepSelectBlitzTargetEnd sets the acting action back to
        // BLITZ_MOVE and pushes the Select sequence, which re-enters this step with the target
        // already chosen. Java's :114 guard is `BLITZ_MOVE && targetSelectionState == null`, so on
        // this SECOND pass the state is non-null and Java falls through to the ordinary dispatch,
        // running the real move + block. Crucially Java does NOT consult hasActed anywhere on this
        // path: a mid-flight blitz is CONTINUED, never re-activated.
        //
        // This check therefore has to sit ABOVE the `!acted` gate below, which is a Rust-side
        // construct with no Java counterpart. While it was nested inside that gate it swallowed
        // the blitz of any player who had legally MOVED before declaring it - has_moved makes
        // `acted` true, so the step asked for a fresh activation and the blitz died having done
        // nothing. Measured on lineman bb2025 seed 3: 8 blitzes reached SelectBlitzTargetEnd but
        // only the 5 with has_moved=false were continued; the other 3 were lost exactly here.
        if game.acting_player.player_action == Some(PlayerAction::BlitzMove)
            && game.field_model.target_selection_state.is_some()
        {
            // BACKLOG §M 2b(e): this is where Java's client sends the blitz block -- CLIENT_BLOCK,
            // or CLIENT_USE_SKILL with an unused canAddBlockDie skill (Gored by the Bull,
            // BlitzLogicModule). Only for such a blitzer is there a choice, so only then ask.
            if let Some(prompt) = Self::blitz_block_skill_prompt(game) {
                self.blitz_block_skill_pending = true;
                return StepOutcome::cont().with_prompt(prompt);
            }
            // Java waits here for the client's second command (the CLIENT_BLOCK arm,
            // StepInitSelecting.java:229-246); it does not continue the blitz on its own. The
            // agents see the wait as a move prompt, as at any other parked select step.
            let player_id = game.acting_player.player_id.clone().unwrap_or_default();
            let squares = crate::legal_actions::legal_move_targets(game, &player_id);
            return StepOutcome::cont().with_prompt(AgentPrompt::Move { player_id, squares });
        }
        self.start_after_blitz_continuation(game, _rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Upstream dbf7c0891 (§U1.5 BLOCK_COMMAND_VALIDATOR) :284: CLIENT_BLOCK naming the acting
        // player is unhandled.
        if crate::step::block_command_validator::BlockCommandValidator::refuses(game, action) {
            return StepOutcome::cont();
        }
        // A blitz's first client command arrives here, on the second pass. Java rolled Blood Lust
        // earlier in the blitz chain, so its `MOVE_STACK null` had no delivered path to throw away,
        // and the debt Rust records for that discard (`ActingPlayer::blood_lust_discards_move_stack`,
        // settled by the activation's first command) is settled by this command, whatever it is.
        // Without it the debt ate the blitzer's post-block move (vampire bb2025 seed 1 i=63).
        if game.acting_player.player_action == Some(PlayerAction::BlitzMove)
            && game.field_model.target_selection_state.is_some()
        {
            game.acting_player.blood_lust_discards_move_stack = false;
        }
        // BACKLOG §M 2b(e): the answer to `AgentPrompt::BlitzBlockSkill`. A plain block is the
        // CLIENT_BLOCK continuation every other blitzer takes; the skill goes through the
        // CLIENT_USE_SKILL canAddBlockDie arm below.
        if self.blitz_block_skill_pending {
            match action {
                Action::Block { .. } => {
                    self.blitz_block_skill_pending = false;
                }
                Action::UseSkill { use_skill: false, .. } => {
                    self.blitz_block_skill_pending = false;
                    let selected = game.field_model.target_selection_state.as_ref()
                        .and_then(|t| t.get_selected_player_id().cloned())
                        .unwrap_or_default();
                    return self.client_block(selected, game, rng);
                }
                Action::UseSkill { use_skill: true, .. } => {
                    self.blitz_block_skill_pending = false;
                }
                _ => {}
            }
        }
        let out = self.handle_command_inner(action, game, rng);
        self.folded_target = None;
        out
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            // Java init(): UPDATE_PERSISTENCE (mandatory; stored for persistence only)
            StepParameter::UpdatePersistence(v) => { self.update_persistence = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            _ => false,
        }
    }
}

impl StepInitSelecting {
    /// Upstream 0909 (2986325bc) StepInitSelecting CLIENT_MOVE / CLIENT_BLITZ_MOVE :211-235:
    /// MOVE_STACK is `trimUnsafeMoveStack(gameState, moveStart, fetchMoveStack(..),
    /// actingPlayer.isJumping())`; 3.2.0 publishes the path whole. An emptied path travels as an
    /// empty MOVE_STACK: Java's empty-but-not-null array (StepInitMoving :404-407 then ends the
    /// move sequence) has no Rust twin across the sequence parameters, so Rust's StepInitMoving
    /// waits for a new path at once where Java passes END_MOVING first.
    fn trimmed_path(game: &Game, from: Option<ffb_model::types::FieldCoordinate>,
                    path: &[ffb_model::types::FieldCoordinate]) -> Vec<ffb_model::types::FieldCoordinate> {
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::TRIM_UNSAFE_MOVE_STACK) {
            crate::util::util_server_player_move::UtilServerPlayerMove::trim_unsafe_move_stack(
                game, from, path, game.acting_player.jumping)
        } else {
            path.to_vec()
        }
    }

    /// Java StepInitSelecting CLIENT_BLOCK (`StepInitSelecting.java:229-246`):
    /// ```java
    /// publishParameter(BLOCK_DEFENDER_ID, defenderId); publishParameter(USING_STAB, ...);
    /// publishParameter(USING_CHAINSAW, ...); publishParameter(USING_VOMIT, ...); ...
    /// publishParameter(USE_ALTERNATE_LABEL, true);
    /// fDispatchPlayerAction = (targetSelectionState != null) ? BLITZ : BLOCK;
    /// ```
    /// `Action::Block` is the plain block, so every block-kind flag is false. A blitz's block is
    /// its second pass: USE_ALTERNATE_LABEL makes the Select sequence's
    /// GOTO_LABEL(goto=NEXT, alternate=END_SELECTING) skip the negatraits already rolled on the
    /// first pass (goblin seed 1 i=47 rolled Bone Head / Really Stupid twice without it).
    fn client_block(&mut self, defender_id: String, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.client_block_with([false; 5], defender_id, game, rng)
    }

    /// Java CLIENT_BLOCK (bb2025 :229-246) with the command's five flags, in Java's order:
    /// usingStab, usingChainsaw, usingVomit, usingBreatheFire, usingChomp.
    fn client_block_with(&mut self, flags: [bool; 5], defender_id: String, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let blitz = game.field_model.target_selection_state.is_some();
        self.dispatch_player_action = Some(if blitz { PlayerAction::Blitz } else { PlayerAction::Block });
        self.block_by_command = true;
        let out = self.execute_step(game, rng);
        self.block_by_command = false;
        out
            .publish(StepParameter::BlockDefenderId(defender_id))
            .publish(StepParameter::UsingStab(flags[0]))
            .publish(StepParameter::UsingChainsaw(flags[1]))
            .publish(StepParameter::UsingVomit(flags[2]))
            .publish(StepParameter::UsingBreatheFire(flags[3]))
            .publish(StepParameter::UsingChomp(flags[4]))
            .publish(StepParameter::UseAlternateLabel(true))
    }

    /// Java bb2025 StepInitSelecting CLIENT_ACTING_PLAYER (:107-142) as a GUI coach sends it: the
    /// declaration alone. Then `executeStep` (:454-487): with no dispatch it runs
    /// `prepareStandingUp()` and parks, except REMOVE_CONFUSION / STAND_UP / STAND_UP_BLITZ, which
    /// go on to the next step. The concrete command that follows (CLIENT_MOVE, CLIENT_BLOCK,
    /// CLIENT_FOUL, CLIENT_PASS, CLIENT_HAND_OVER, CLIENT_GAZE, CLIENT_USE_SKILL,
    /// CLIENT_USE_TEAM_MATES_WISDOM, ...) reaches this step and dispatches through its own arm.
    /// The agents' folded `ActivatePlayer` is not touched by this.
    fn declare_player(&mut self, player_id: &str, pa: PlayerAction, jumping: bool,
                      game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // :111-112 the selection gate, else SKIP_STEP.
        let selectable = game.is_active_team_player(player_id)
            && game.field_model.player_state(player_id).map_or(false, |ps| ps.is_active())
            && !interrupted_by_dump_off(game, player_id);
        if !selectable {
            return self.skip_inactive_selection(game);
        }
        // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :117-120: part of the same gate.
        if !TurnActionLimitService::allows(game, Some(player_id), Some(pa)) {
            return self.skip_inactive_selection(game);
        }
        // Upstream d97d0232f (§U1.5 SQUIG_RAGE) :145: a Squig Rage player has to roll first (the
        // SQUIG_RAGE action), everybody else must not declare it.
        if Self::squig_rage(game) {
            let requires_roll = game.player(player_id)
                .is_some_and(|p| SquigRageService::new().requires_roll(game, p));
            if requires_roll != (pa == PlayerAction::SquigRage) {
                return self.skip_inactive_selection(game);
            }
        }
        // :119-121
        if pa.is_standing_up() {
            game.acting_player.standing_up = true;
        }
        // :122-130 PassState: a bomb declaration names the bombardier (ALL_YOU_CAN_EAT throws
        // two), anything else resets it.
        if pa.is_bomb() {
            game.original_bombardier = Some(player_id.to_string());
            if pa == PlayerAction::AllYouCanEat {
                game.throw_two_bombs = Some(true);
            }
        } else {
            game.original_bombardier = None;
            game.throw_two_bombs = None;
        }
        // :132-135
        self.force_goto_on_dispatch = pa.force_dispatch();
        if self.force_goto_on_dispatch {
            self.dispatch_player_action = Some(pa);
        }
        // :137-138 (no defender reset: Java leaves `defenderId` alone here, FUMBBL 1965764)
        util_server_steps::change_player_action(game, player_id, pa, jumping);
        // :141
        Self::check_for_staller(game);
        // :142 EXECUTE_STEP. executeStep's first two branches (:457-465: an enforced timeout or
        // fEndTurn ends the turn, fEndPlayerAction the action) come before the dispatch; the
        // no-dispatch tail below is only its last branch (FUMBBL 1963659: a timeout enforced on
        // the opponent's CLIENT_ILLEGAL_PROCEDURE ends the turn at the next declaration).
        if self.dispatch_player_action.is_some() || game.timeout_enforced || self.end_turn
            || self.end_player_action
        {
            return self.execute_step(game, rng);
        }
        // :479-486 no dispatch: prepareStandingUp() (:489-512), NEXT_STEP only for these three.
        if pa == PlayerAction::Blitz || pa == PlayerAction::BlitzMove || pa == PlayerAction::KickEmBlitz
            || pa.is_block_action() || pa == PlayerAction::MultipleBlock
        {
            crate::util::server_util_block::ServerUtilBlock::update_dice_decorations(game);
        }
        Self::apply_moving_activation_updates(game, player_id, pa);
        if matches!(pa, PlayerAction::RemoveConfusion | PlayerAction::StandUp | PlayerAction::StandUpBlitz) {
            return StepOutcome::next();
        }
        Self::parked_move_prompt(game)
    }

    /// The upstream Squig Rage arms (§U1.5 SQUIG_RAGE) are live: bb2025 at or after the switch.
    fn squig_rage(game: &Game) -> bool {
        crate::step::bb2025::shared::declared_action_change::applies(game)
    }

    /// The prompt of a step parked on a declaration. Java shows no dialog here; the agents see a
    /// parked MOVE as the move window (ParityRunner phase 2 answers it with sendMoveAction), any
    /// other parked declaration as the activation window.
    fn parked_move_prompt(game: &Game) -> StepOutcome {
        if game.acting_player.player_action == Some(PlayerAction::Move) {
            if let Some(player_id) = game.acting_player.player_id.clone() {
                let squares = crate::legal_actions::legal_move_targets(game, &player_id);
                return StepOutcome::cont().with_prompt(AgentPrompt::Move { player_id, squares });
            }
        }
        let eligible = crate::legal_actions::eligible_players_for_activation(game);
        StepOutcome::cont().with_prompt(AgentPrompt::ActivatePlayer { eligible_players: eligible })
    }

    /// Java's SKIP_STEP for a CLIENT_ACTING_PLAYER naming a player that cannot be selected (not on
    /// the acting team, or not active): the game is untouched and the step waits again, which
    /// here means showing the prompt it was waiting on once more.
    fn skip_inactive_selection(&mut self, game: &mut Game) -> StepOutcome {
        if let (Some(pid), Some(action)) =
            (game.acting_player.player_id.clone(), game.acting_player.player_action)
        {
            match action {
                PlayerAction::PassMove | PlayerAction::ThrowBomb =>
                    return StepOutcome::cont().with_prompt(AgentPrompt::BombRethrow { player_id: pid }),
                _ => {}
            }
        }
        let eligible = crate::legal_actions::eligible_players_for_activation(game);
        StepOutcome::cont().with_prompt(AgentPrompt::ActivatePlayer { eligible_players: eligible })
    }

    /// Java CLIENT_ACTING_PLAYER with no player while one is acting (:144-193), the deselect.
    /// A blitz or gaze whose target is chosen but which has not moved yet: with the selection
    /// committed the coach is asked to confirm (`DialogConfirmEndActionParameter`, SKIP_STEP);
    /// otherwise the blitz is given back, the old state restored, Incorporeal taken off and the
    /// move undone. Every other deselect ends the action (Incorporeal taken off when unmoved).
    /// No acting player: SKIP_STEP.
    fn deselect(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let Some(player_id) = game.acting_player.player_id.clone() else {
            return self.skip_inactive_selection(game);
        };
        let action = game.acting_player.player_action;
        let unused_blitz = action.map_or(false, |a| a.is_blitzing()) && !game.acting_player.has_blocked;
        let unused_gaze = action.map_or(false, |a| a.is_gaze())
            && util_server_steps::acting_unused_skill_with_property(game, &player_id, NamedProperties::INFLICTS_CONFUSION).is_some();
        // Java ActingPlayer.hasOnlyStandingUpMove: standing up and currentMove == 3.
        let only_marked_as_standing_up = game.acting_player.standing_up && game.acting_player.current_move == 3;
        // Java `player.hasActiveEnhancement(canAvoidDodging)`: the Incorporeal enhancement is on.
        let avoid_dodge_skill = game.player(&player_id).and_then(|p| p.all_skill_ids().find(|s| {
            s.has_property_in(game.rules, NamedProperties::CAN_AVOID_DODGING)
                && p.has_active_enhancement(s.category_and_name_for(game.rules).1)
        }));
        let unmoved = game.acting_player.current_move == 0 || only_marked_as_standing_up;
        let target_selection = game.field_model.target_selection_state.clone();
        match target_selection {
            Some(state) if (unused_blitz || unused_gaze) && unmoved => {
                if state.is_committed() {
                    let parameter = ffb_model::dialog::dialog_confirm_end_action_parameter::DialogConfirmEndActionParameter {
                        team_id: Some(game.active_team().id.clone()),
                        player_action: action,
                    };
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConfirmEndAction(parameter),
                        false,
                    );
                    let team_id = game.active_team().id.clone();
                    return StepOutcome::cont().with_prompt(AgentPrompt::ConfirmEndAction { team_id });
                }
                if action.map_or(false, |a| a.is_blitzing()) {
                    game.set_blitz_used(false);
                }
                if let Some(old_state) = state.get_old_acting_player_state() {
                    let old_state = if only_marked_as_standing_up {
                        old_state.change_base(ffb_model::enums::PS_PRONE)
                    } else {
                        old_state
                    };
                    // Upstream 47f456de4 (§U1.5 SQUIG_RAGE) :200-203: the player has been
                    // activated by rolling for Squig Rage, so the activation is used anyway.
                    let old_state = if Self::squig_rage(game) && SquigRageService::new().has_rolled(game) {
                        old_state.change_active(false)
                    } else {
                        old_state
                    };
                    game.field_model.set_player_state(&player_id, old_state);
                }
                if let Some(skill) = avoid_dodge_skill {
                    Self::remove_avoid_dodging(game, &player_id, skill);
                }
                game.acting_player.has_moved = false;
                game.acting_player.current_move = 0;
                game.acting_player.standing_up = false;
            }
            _ => {
                if let Some(skill) = avoid_dodge_skill.filter(|_| unmoved) {
                    Self::remove_avoid_dodging(game, &player_id, skill);
                }
            }
        }
        // §U1.5 ILL_CARRY_YOU (0909 :153-154, :180-182 / :191-193 / :198-200): every ending branch
        // first puts a carried partner back (`usingCarryPartner`).
        if game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU)
            && game.field_model.carried_player.is_some()
        {
            let carry_skill = game.player(&player_id)
                .and_then(|p| p.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER));
            if let Some(skill) = carry_skill {
                crate::util::util_server_game::UtilServerGame::undo_pick_up_partner(game, skill);
            }
        }
        // Java `getGameState().resetStalling()` on every ending branch.
        game.stalling = false;
        self.end_player_action = true;
        self.execute_step(game, rng)
    }

    /// Java `fieldModel.removeSkillEnhancements(player, incorporeal); actingPlayer.markSkillUnused(incorporeal)`.
    fn remove_avoid_dodging(game: &mut Game, player_id: &str, skill: ffb_model::enums::SkillId) {
        let name = skill.category_and_name_for(game.rules).1;
        if let Some(p) = game.player_mut(player_id) {
            p.remove_enhancements(name);
        }
        util_server_steps::mark_skill_unused(game, player_id, skill);
    }

    /// The rest of `start` once the post-BLITZ_SELECT continuation does not apply.
    ///
    /// **The `acted` gate (Rust-only, U6.3).** Java's `start` (:446-452) only queues the DB update
    /// and WAITS; what happens next is the client's choice. Its parity client decides it in
    /// `ParityRunner.java` INIT_SELECTING (:777-779): no acting player -> phase 1, pick the next
    /// player; an acting player -> phase 2 (:1204-1220), continue him with his concrete command.
    /// Java's own engine clears the acting player when an activation ends
    /// (`StepEndFeeding.java` :102/:125 `changePlayerAction(null)`, mirrored by Rust's
    /// `step_end_feeding.rs`), so phase 2 means "the Select sequence was pushed mid-activation"
    /// (StepEndFouling :97-102, StepSelectBlitzTargetEnd, the skill steps that hand back MOVE).
    /// The Rust agents answer every park with one folded `ActivatePlayer`, so this `start`
    /// raises the phase-1 / phase-2 choice itself: a player who has not acted
    /// (`has_moved || has_fouled || has_blocked || has_passed || hasTriggeredEffect || forgone`,
    /// Java `ActingPlayer.hasActed()` :461-464 without its used-skill term) is continued by the
    /// arms below, and one who has acted is retired (recorded in `acted_player_ids`, cleared)
    /// and the next activation is asked for, as the parity client's phase 1 does. The two
    /// mid-activation continuations where the player HAS acted are taken first: the blitz above
    /// (`target_selection_state` set) and the move after a foul (`move_after_foul`, or
    /// `has_fouled` with MOVE). The gate runs on the GUI path too (`start` comes before any
    /// command): a Select sequence pushed for a player who has acted, outside those two
    /// continuations, retires him where Java's GUI coach could still move him; listed in
    /// `docs/HEURISTIC_AGENT.md`, "Folded agent path vs parked GUI path". Pinned by
    /// `the_acted_gate_retires_a_player_who_has_acted`,
    /// `the_acted_gate_continues_an_unacted_move`,
    /// `the_move_after_foul_continuation_keeps_an_unfouled_player_acting`.
    fn start_after_blitz_continuation(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let acted = game.acting_player.has_moved
            || game.acting_player.has_fouled
            || game.acting_player.has_blocked
            || game.acting_player.has_passed
            || game.acting_player.has_triggered_effect
            || game.acting_player.forgone;
        // bb2020 post-GAZE_SELECT continuation (BACKLOG §K). StepSelectGazeTargetEnd sets the
        // action back to GAZE_MOVE and pushes the Select sequence; the client then sends
        // CLIENT_GAZE on the selected target (ParityRunner.sendGazeAction's bb2020 arm, no draw),
        // whose `StepInitSelecting:228` arm publishes GAZE_VICTIM_ID, changes the action to GAZE
        // and dispatches it -- no USE_ALTERNATE_LABEL, unlike the blitz's CLIENT_BLOCK.

        // Move-after-foul continuation (canMoveAfterFoul: bb2025 Sneaky Git / Quick Foul):
        // StepEndFouling changes the action to MOVE and pushes this Select sequence; Java leaves
        // the acting player in place and ParityRunner's phase 2 moves him (sendMoveAction). The
        // `acted` gate below (Rust-only) saw has_fouled and handed the activation to another
        // player (star tier: Dribl & Drull, slann vs khemri bb2025 seed 2).
        // StepEndFouling marks the continuation (`move_after_foul`): Java pushes it whether or not
        // the foul was made, so a deselect before the foul (has_fouled false) continues too
        // (FUMBBL 1963638 command 243).
        // Java's start (:446-452) then only WAITS with the player acting on MOVE: the coach's next
        // CLIENT_MOVE dispatches the move (:195-205), a deselect ends the action. The step parks
        // on the move window as for a declared MOVE (`parked_move_prompt`); dispatching the MOVE
        // at once put StepInitMoving on the stack where Java's has StepInitSelecting (bc RED
        // s1245977, stack digest at tape line 770).
        if (game.acting_player.has_fouled || game.acting_player.move_after_foul)
            && game.acting_player.player_action == Some(PlayerAction::Move)
            && game.acting_player.player_id.is_some()
        {
            game.acting_player.move_after_foul = false;
            return Self::parked_move_prompt(game);
        }

        // §U1.5 SQUIG_RAGE: after the Squig Rage roll the Select sequence comes back here with
        // the player still activated (awaiting a declaration, or on the BLOCK the rage forced).
        // Java's start only waits (the coach declares next, :136-139 blocks everybody else); the
        // Rust-only gate below must not retire him. Only the GUI path gets here: no agent declares
        // SQUIG_RAGE.
        if Self::squig_rage(game) && game.acting_player.player_id.is_some()
            && SquigRageService::new().has_rolled(game)
            && !SquigRageService::new().has_acted_apart_from_roll(game)
        {
            return Self::parked_move_prompt(game);
        }
        if !acted {
            match game.acting_player.player_action {
                Some(PlayerAction::PassMove) => {
                    if let Some(pid) = game.acting_player.player_id.clone() {
                        return StepOutcome::cont().with_prompt(AgentPrompt::BombRethrow { player_id: pid });
                    }
                }
                // MULTIPLE_BLOCK continuation: the declared player must now pick TWO targets —
                // Java waits for CLIENT_SYNCHRONOUS_MULTI_BLOCK; surface the window as a prompt.
                Some(PlayerAction::MultipleBlock) => {
                    if let Some(pid) = game.acting_player.player_id.clone() {
                        if let Some(coord) = game.field_model.player_coordinate(&pid) {
                            let inactive = game.inactive_team();
                            let mut elig: Vec<String> =
                                ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                                    game, inactive, coord,
                                ).into_iter().cloned().collect();
                            elig.sort_by_key(|id| {
                                game.field_model.player_coordinate(id)
                                    .map(|c| (c.x, c.y)).unwrap_or((i32::MAX, i32::MAX))
                            });
                            return StepOutcome::cont().with_prompt(
                                AgentPrompt::MultiBlockTargets { player_id: pid, eligible_players: elig });
                        }
                    }
                }
                // Post-Black-Ink continuation: the acting player still carries MOVE and Java's
                // phase 2 simply moves them (sendMoveAction). Re-dispatch the MOVE so
                // EndSelecting pushes the Move sequence and the agent gets the ordinary Move
                // prompt — clearing here handed the activation to a different player.
                Some(PlayerAction::Move) => {
                    self.dispatch_player_action = Some(PlayerAction::Move);
                    return self.execute_step(game, _rng);
                }
                // Post-BLITZ_SELECT continuation. StepSelectBlitzTargetEnd sets the acting action
                // back to BLITZ_MOVE and pushes the Select sequence, which lands here with the
                // target already chosen. Java's StepInitSelecting :114 guard is
                // `BLITZ_MOVE && targetSelectionState == null`, so on this SECOND pass the state
                // is non-null and it falls through to the ordinary dispatch, running the real
                // move + block. Without this arm the re-entered step asked for a NEW activation
                // instead and the blitz ended having done nothing (lineman bb2025 seed 1 i=1:
                // Java blocks and spends a die, Rust spends none).
                _ => {}
            }
        }
        // Rust bridging for Java's UtilActingPlayer.changeActingPlayer: Java deactivates the
        // previous acting player when the NEXT one is selected and leaves "already activated
        // this turn" tracking to the coach; here the engine records the finished activation
        // (turn_data.acted_player_ids feeds legal_activate_player_actions) when selection
        // resumes, so the eligible list shrinks for every agent. hasActed() is Java's
        // computed getter (moved || fouled || blocked || passed || triggeredEffect || forgone).
        if game.acting_player.player_id.is_some() {
            let acted = game.acting_player.has_moved
                || game.acting_player.has_fouled
                || game.acting_player.has_blocked
                || game.acting_player.has_passed
                || game.acting_player.has_triggered_effect
                || game.acting_player.forgone;
            if acted {
                if let Some(pid) = game.acting_player.player_id.clone() {
                    let td = if game.home_playing { &mut game.turn_data_home } else { &mut game.turn_data_away };
                    if !td.acted_player_ids.contains(&pid) { td.acted_player_ids.push(pid); }
                }
            }
            game.acting_player.clear();
        }
        // Java start() only updates persistence — it does NOT call executeStep().
        // Emit the activation prompt so the agent knows which players are available.
        let eligible = crate::legal_actions::eligible_players_for_activation(game);
        StepOutcome::cont()
            .with_prompt(AgentPrompt::ActivatePlayer { eligible_players: eligible })
    }

    fn handle_command_inner(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::Block { defender_id } => {
                return self.client_block(defender_id.clone(), game, rng);
            }
            // Java CLIENT_BLOCK (:229-246) with a block-kind flag, as the GUI sends it for a
            // parked player (`Action::DeclarePlayer`).
            Action::BlockKind { defender_id, using_stab, using_chainsaw, using_vomit, using_breathe_fire, using_chomp } => {
                return self.client_block_with(
                    [*using_stab, *using_chainsaw, *using_vomit, *using_breathe_fire, *using_chomp],
                    defender_id.clone(), game, rng);
            }
            Action::DeclarePlayer { player_id, player_action, jumping } => {
                // Upstream d97d0232f / 846e1a8c0 (§U1.5 SQUIG_RAGE) :124-139, ahead of the gate.
                if Self::squig_rage(game) {
                    use crate::step::bb2025::shared::declared_action_change::DeclaredActionChange;
                    // a block forced by Squig Rage has to be performed
                    if SquigRageService::new().is_block_forced(&game.acting_player) {
                        return self.skip_inactive_selection(game);
                    }
                    // after rolling for Squig Rage the declared action may be changed until the
                    // player does anything else
                    if DeclaredActionChange::is_requested(game, Some(player_id), Some(*player_action)) {
                        DeclaredActionChange::withdraw(game);
                        return self.execute_step(game, rng);
                    }
                    // after rolling for Squig Rage the player stays activated until they declare
                    // an action or end the activation
                    if SquigRageService::new().is_activation_blocked(game, Some(player_id)) {
                        return self.skip_inactive_selection(game);
                    }
                }
                return self.declare_player(player_id, *player_action, *jumping, game, rng);
            }
            // Java CLIENT_THROW_TEAM_MATE (:290-311) for a parked THROW_TEAM_MATE_MOVE: unless the
            // turn's TTM is used (a kick may still go), publish the (un-mirrored) target square,
            // THROWN_PLAYER_ID and IS_KICKED_PLAYER, changePlayerAction to THROW_TEAM_MATE /
            // KICK_TEAM_MATE and dispatch it (FUMBBL 1964184 tape command 177).
            Action::ThrowTeamMateCommand { thrown_player_id, target_coordinate, kicked } => {
                let ttm_action = if *kicked { PlayerAction::KickTeamMate } else { PlayerAction::ThrowTeamMate };
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :320-322: TurnActionLimitService
                // replaces `!ttmUsed || kicked` (a kick is now limited by ktmUsed).
                let available = if TurnActionLimitService::applies(game) {
                    TurnActionLimitService::new().is_action_available(
                        game, game.acting_player.player_id.as_deref(), Some(ttm_action))
                } else {
                    !game.turn_data().ttm_used || *kicked
                };
                if game.acting_player.player_id.is_some() && available {
                    let target = target_coordinate.map(|c| if game.home_playing { c } else { c.transform() });
                    if let Some(pid) = game.acting_player.player_id.clone() {
                        util_server_steps::change_player_action(game, &pid, ttm_action, false);
                    }
                    self.dispatch_player_action = Some(ttm_action);
                    // No defender here (Java :290-308): StepEndSelecting dispatches with the
                    // published THROWN_PLAYER_ID, and StepInitThrowTeamMate sets the defender after
                    // the Really Stupid / Bone Head check (FUMBBL 1964394 tape command 696).
                    // Java has no thrown-player condition here: a command without one (a field
                    // click with THROW_TEAM_MATE, ThrowTeamMateLogicModule :58-59) dispatches too,
                    // THROWN_PLAYER_ID null, and StepInitThrowTeamMate (:151) waits for the player.
                    self.thrown_by_command = true;
                    let mut out = self.execute_step(game, rng);
                    self.thrown_by_command = false;
                    if let Some(c) = target {
                        out = out.publish(StepParameter::TargetCoordinate(c));
                    }
                    return out
                        .publish(StepParameter::ThrownPlayerId(thrown_player_id.clone()))
                        .publish(StepParameter::IsKickedPlayer(*kicked));
                }
                let eligible = crate::legal_actions::eligible_players_for_activation(game);
                return StepOutcome::cont().with_prompt(AgentPrompt::ActivatePlayer { eligible_players: eligible });
            }
            // Java CLIENT_USE_TEAM_MATES_WISDOM (:425-428): dispatch WISDOM_OF_THE_WHITE_DWARF,
            // forceGotoOnDispatch, EXECUTE_STEP. The declared action is not changed.
            Action::UseTeamMatesWisdom => {
                self.dispatch_player_action = Some(PlayerAction::WisdomOfTheWhiteDwarf);
                self.force_goto_on_dispatch = true;
                return self.execute_step(game, rng);
            }
            // Java CLIENT_FOUL (:218-227): with an acting player and the foul unused this turn (or
            // an allowsAdditionalFoul player), publish FOUL_DEFENDER_ID and USING_CHAINSAW, change
            // the action to FOUL and dispatch it. Reached by a GUI coach's parked player.
            Action::Foul { target_id } | Action::FoulWithChainsaw { target_id } => {
                let chainsaw = matches!(action, Action::FoulWithChainsaw { .. });
                let Some(pid) = game.acting_player.player_id.clone() else {
                    return self.skip_inactive_selection(game);
                };
                let foul_used = if game.home_playing { game.turn_data_home.foul_used } else { game.turn_data_away.foul_used };
                let additional = game.player(&pid)
                    .map_or(false, |p| p.has_skill_property(NamedProperties::ALLOWS_ADDITIONAL_FOUL));
                if foul_used && !additional {
                    return self.skip_inactive_selection(game);
                }
                util_server_steps::change_player_action(game, &pid, PlayerAction::Foul, false);
                self.dispatch_player_action = Some(PlayerAction::Foul);
                return self.execute_step(game, rng)
                    .publish(StepParameter::FoulDefenderId(target_id.clone()))
                    .publish(StepParameter::UsingChainsaw(chainsaw));
            }
            // Java CLIENT_GAZE (:247-254): publish GAZE_VICTIM_ID, change the action to GAZE and
            // dispatch it. Reached by a GUI coach's parked player.
            Action::HypnoticGaze { target_id } => {
                let Some(pid) = game.acting_player.player_id.clone() else {
                    return self.skip_inactive_selection(game);
                };
                util_server_steps::change_player_action(game, &pid, PlayerAction::Gaze, false);
                self.dispatch_player_action = Some(PlayerAction::Gaze);
                return self.execute_step(game, rng)
                    .publish(StepParameter::GazeVictimId(Some(target_id.clone())));
            }
            // ParityRunner sendMoveAction DECLARE_JUMP (:5760-5778): the CLIENT_ACTING_PLAYER for
            // the player already acting, same PlayerAction, jumping = true. At a parked MOVE it
            // reaches this step's CLIENT_ACTING_PLAYER arm (:107-142) and parks again with the
            // jump squares (prepareStandingUp, :500-510).
            Action::DeclareJump => {
                if let (Some(pid), Some(pa)) =
                    (game.acting_player.player_id.clone(), game.acting_player.player_action)
                {
                    return self.declare_player(&pid, pa, true, game, rng);
                }
            }
            // Java CLIENT_USE_FUMBLEROOSKIE (:337-346): with an action that allows it and the ball
            // in hand, the ball is set moving and the Fumblerooskie is pending. The command
            // status stays UNHANDLED, so the step keeps waiting for the path.
            Action::UseSkill { skill_id: ffb_model::enums::SkillId::Fumblerooskie, use_skill: true } => {
                let player_id = game.acting_player.player_id.clone();
                let allows = game.acting_player.player_action.map_or(false, |a| a.allows_fumblerooskie());
                let has_ball = player_id.as_deref()
                    .map_or(false, |id| ffb_model::util::util_player::UtilPlayer::has_ball(game, id));
                if allows && has_ball {
                    game.field_model.ball_moving = true;
                    game.step_sound = Some(ffb_model::model::SoundId::BOUNCE);
                    game.report_list.add(ffb_model::report::mixed::report_fumblerooskie::ReportFumblerooskie::new(player_id, true));
                    game.acting_player.fumblerooskie_pending = true;
                }
                return Self::parked_move_prompt(game);
            }
            Action::EndTurn => {
                // Upstream d97d0232f (§U1.5 SQUIG_RAGE) :371-373: a block forced by Squig Rage has
                // to be performed before the turn can be ended.
                if Self::squig_rage(game) && SquigRageService::new().is_block_forced(&game.acting_player) {
                    return StepOutcome::cont();
                }
                self.end_turn = true;
            }
            // Java: CLIENT_ACTING_PLAYER(null, null, false) — the DESELECT. The agents send it
            // when a declared two-phase action can no longer proceed (e.g. a MULTIPLE_BLOCK
            // whose second target died between the turn-start snapshot and the activation —
            // ParityRunner's sendSynchronousMultiBlock injects the same null ActingPlayer).
            // Without this arm the command fell through and the MultiBlockTargets window
            // re-prompted forever (dark_elf bb2020 seed 2 i=6).
            Action::EndPlayerAction => {
                // Upstream d97d0232f (§U1.5 SQUIG_RAGE) :124-128 (a null player is neither a
                // withdrawal nor a blocked activation).
                if Self::squig_rage(game) && SquigRageService::new().is_block_forced(&game.acting_player) {
                    return self.skip_inactive_selection(game);
                }
                return self.deselect(game, rng);
            }
            // Java :103-106 CLIENT_CONFIRM, "confirms ending target select action like blitz or
            // gaze": end the action. The server decodes several commands to Acknowledge, so it
            // is CLIENT_CONFIRM here only while the confirm dialog is up.
            Action::Acknowledge if matches!(
                game.dialog_parameter,
                Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConfirmEndAction(_))
            ) => {
                // Upstream d97d0232f (§U1.5 SQUIG_RAGE) :113-116: a block forced by Squig Rage
                // has to be performed.
                if Self::squig_rage(game) && SquigRageService::new().is_block_forced(&game.acting_player) {
                    return StepOutcome::cont();
                }
                self.end_player_action = true;
                return self.execute_step(game, rng);
            }
            Action::ActivatePlayer { player_id, player_action, block_defender_id } => {
                // Java StepInitSelecting (bb2020 / bb2025) CLIENT_ACTING_PLAYER: the command only
                // selects a player when
                //   game.getActingTeam() == selectedPlayer.getTeam()
                //     && playerState != null && playerState.isActive()
                // and is otherwise SKIP_STEP: nothing changes and the step keeps waiting. A player
                // knocked down at the kick-off, after the turn-start refresh, is inactive all turn.
                let selectable = game.is_active_team_player(player_id)
                    && game.field_model.player_state(player_id).map_or(false, |ps| ps.is_active())
                    && !interrupted_by_dump_off(game, player_id);
                if !selectable {
                    return self.skip_inactive_selection(game);
                }
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :117-120: the declared action must
                // be available this turn (TurnActionLimitService), else SKIP_STEP. The bridged
                // Treacherous declaration is the client's CLIENT_ACTING_PLAYER(PASS_MOVE).
                let declared = match *player_action {
                    PlayerActionChoice::Treacherous => PlayerAction::PassMove,
                    pac => pac_to_player_action(pac),
                };
                if !TurnActionLimitService::allows(game, Some(player_id), Some(declared)) {
                    return self.skip_inactive_selection(game);
                }
                // A fired MOVE-form ball declaration acts as the immediate Pass / HandOff; only the
                // declaration report below differs (see `PlayerActionChoice::split_fired`).
                // Shot to Nothing rides on a plain PASS_MOVE declaration; its UseSkill is
                // replayed right after the declaration below.
                let (stn_pac, shot_to_nothing) = player_action.split_shot_to_nothing();
                // Incorporeal rides on a plain MOVE declaration the same way.
                let (stn_pac, incorporeal) = stn_pac.split_incorporeal();
                let (normalized_pac, fired_declaration) = stn_pac.split_fired();
                let player_action = &normalized_pac;
                if std::env::var_os("FFB_TRACE").is_some() {
                    eprintln!("RACT pid={player_id} pac={player_action:?} bdef={block_defender_id:?} game_def={:?}",
                        game.defender_id);
                }
                // Rust bridging: a TREACHEROUS "declaration" stands for the client's two
                // commands — CLIENT_ACTING_PLAYER(PASS_MOVE) then CLIENT_USE_SKILL(treacherous)
                // (bb2025 SelectLogicModule pairs sendUseSkill with the ball-action cases;
                // Treacherous ADDS those ball actions to a non-carrier's menu). Mirror both:
                // set the acting player with PASS_MOVE, then take the UseSkill chain's
                // dispatch (Java StepInitSelecting:354 canStabTeamMateForBall → TREACHEROUS,
                // forceGotoOnDispatch).
                // MULTIPLE_BLOCK is two-phase like Java: the declaration only sets the acting
                // player (CLIENT_ACTING_PLAYER); the engine then waits for
                // CLIENT_SYNCHRONOUS_MULTI_BLOCK with both targets (the MultiBlockTargets
                // continuation prompt below).
                if *player_action == PlayerActionChoice::MultipleBlock {
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::MultipleBlock, false);
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                // THROW_BOMB declared alone (`PlayerActionChoice::ThrowBombDeclare`): Java's
                // CLIENT_ACTING_PLAYER(THROW_BOMB) -- `passState.setOriginalBombardier`, the action
                // change, no dispatch -- after which the step waits for the CLIENT_PASS naming the
                // square (the `Action::Pass` arm below). The wait is surfaced as the generic "acting
                // player must throw now" prompt.
                if *player_action == PlayerActionChoice::ThrowBombDeclare {
                    game.original_bombardier = Some(player_id.clone());
                    game.throw_two_bombs = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::ThrowBomb, false);
                    Self::check_for_staller(game);
                    return StepOutcome::cont()
                        .with_prompt(AgentPrompt::BombRethrow { player_id: player_id.clone() });
                }
                // The GUI's Hail Mary toggle: CLIENT_ACTING_PLAYER(HAIL_MARY_BOMB / HAIL_MARY_PASS)
                // (:119-139). Neither is `isBomb` (PlayerAction :91-93), so `passState.reset()`;
                // not forceDispatch (:123-125), so `changePlayerAction` and no dispatch; then the
                // step waits for the CLIENT_PASS (`Action::Pass` arm, :268-271), surfaced as the
                // same "acting player must throw now" prompt as THROW_BOMB. The GUI's THROW_KEG
                // declaration (SelectLogicModule :204) takes the same path and waits for
                // CLIENT_THROW_KEG (`Action::ThrowKegAt`, :430-434).
                if matches!(*player_action,
                    PlayerActionChoice::HailMaryBombDeclare | PlayerActionChoice::HailMaryPassDeclare
                    | PlayerActionChoice::ThrowKegDeclare)
                {
                    game.original_bombardier = None;
                    game.throw_two_bombs = None;
                    util_server_steps::change_player_action(game, player_id, pac_to_player_action(*player_action), false);
                    Self::check_for_staller(game);
                    return StepOutcome::cont()
                        .with_prompt(AgentPrompt::BombRethrow { player_id: player_id.clone() });
                }
                // Rust bridging: BLACK_INK stands for ActingPlayer(MOVE) + UseSkill(blackInk)
                // — the client offers the ink from the ordinary action modules and the player
                // CONTINUES the declared move after the gaze (see the Move continuation in
                // start()).
                if *player_action == PlayerActionChoice::BlackInk {
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::BlackInk);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                // Rust bridging: WISDOM_OF_THE_WHITE_DWARF stands for
                // ActingPlayer(MOVE) + ClientCommandUseTeamMatesWisdom. Java's StepInitSelecting
                // handles CLIENT_USE_TEAM_MATES_WISDOM by setting ONLY the dispatch action
                // (fDispatchPlayerAction = WISDOM_OF_THE_WHITE_DWARF, forceGotoOnDispatch = true)
                // — it never calls changeActingPlayer, so the declared action stays MOVE. Same
                // shape as the BLACK_INK bridging above.
                // Rust bridging: AUTO_GAZE_ZOAT stands for ActingPlayer(MOVE) +
                // UseSkill("Excuse Me, Are You a Zoat?"), exactly like BLACK_INK — Java's
                // CLIENT_USE_SKILL chain dispatches AUTO_GAZE_ZOAT with forceGotoOnDispatch and
                // never calls changeActingPlayer, so the declared action stays MOVE.
                // Java StepInitSelecting :114 —
                //   if (playerAction == BLITZ_MOVE && targetSelectionState == null) {
                //     fDispatchPlayerAction = BLITZ_SELECT;
                //     changeActingPlayer(pid, BLITZ_MOVE, jumping);   // acting action stays BLITZ_MOVE
                //     forceGotoOnDispatch = true;
                //   }
                // This branch was entirely missing, which is why Rust never dispatched
                // SelectBlitzTarget/SelectBlitzTargetEnd on ANY blitz while Java runs them ~750
                // times per 100 games (docs/BACKLOG.md §12). The target is no longer folded into
                // the declaration: StepSelectBlitzTarget asks for it, at the same point in the
                // actionRng stream (before the negatrait rolls) as the old activation-time pick.
                if *player_action == PlayerActionChoice::Blitz
                    && game.field_model.target_selection_state.is_none()
                {
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::BlitzMove, false);
                    self.dispatch_player_action = Some(PlayerAction::BlitzSelect);
                    self.force_goto_on_dispatch = true;
                    // Java's :114 arm does NOT return - it falls through to the shared tail of the
                    // CLIENT_ACTING_PLAYER case. Run that tail here (see the helper's note): without
                    // it a prone blitzer skips the stand-up movement cost and owes no GO FOR IT.
                    Self::apply_moving_activation_updates(game, player_id, PlayerAction::BlitzMove);
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                // bb2020 Java StepInitSelecting :113 -- the gaze twin of the BLITZ_SELECT arm above:
                //   else if (playerAction == GAZE_MOVE && targetSelectionState == null) {
                //     fDispatchPlayerAction = GAZE_SELECT; changeActingPlayer(pid, GAZE_MOVE, ..);
                //     forceGotoOnDispatch = true; }   // then the shared CLIENT_ACTING_PLAYER tail
                // The victim is asked later, by StepSelectGazeTarget (AgentPrompt::GazeTarget).
                if *player_action == PlayerActionChoice::AutoGazeZoat {
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::AutoGazeZoat);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::WisdomOfTheWhiteDwarf {
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::WisdomOfTheWhiteDwarf);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::ThenIStartedBlastin {
                    // Java client: ActingPlayer + sendUseSkill(blastin); the server's
                    // CLIENT_USE_SKILL chain dispatches THEN_I_STARTED_BLASTIN with forceGoto.
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::ThenIStartedBlastin);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::CatchOfTheDay {
                    // Java client: ActingPlayer + sendUseSkill(catchOfTheDay); the server's
                    // CLIENT_USE_SKILL chain dispatches CATCH_OF_THE_DAY with forceGoto.
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::CatchOfTheDay);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::BalefulHex {
                    // Java client: ActingPlayer + sendUseSkill(balefulHex); the server's
                    // CLIENT_USE_SKILL chain dispatches BALEFUL_HEX with forceGoto.
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::BalefulHex);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::LookIntoMyEyes {
                    // Java client: ActingPlayer + sendUseSkill(lookIntoMyEyes); the server's
                    // CLIENT_USE_SKILL chain dispatches LOOK_INTO_MY_EYES with forceGoto.
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::LookIntoMyEyes);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::RaidingParty {
                    // Java client: sendActingPlayer(player, MOVE) then sendUseSkill(raidingSkill)
                    // (BlockLogicExtension/MoveLogicModule); the server's CLIENT_USE_SKILL chain
                    // dispatches RAIDING_PARTY with forceGotoOnDispatch.
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::Move, false);
                    self.dispatch_player_action = Some(PlayerAction::RaidingParty);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                if *player_action == PlayerActionChoice::Treacherous {
                    game.original_bombardier = None;
                    util_server_steps::change_player_action(game, player_id, PlayerAction::PassMove, false);
                    self.dispatch_player_action = Some(PlayerAction::Treacherous);
                    self.force_goto_on_dispatch = true;
                    Self::check_for_staller(game);
                    return self.execute_step(game, rng);
                }
                let pa = pac_to_player_action(*player_action);
                // Java CLIENT_ACTING_PLAYER: `if (playerAction.isBomb()) {
                //   passState.setOriginalBombardier(playerId); ... } else { passState.reset(); }`
                // — the Rust home of PassState.originalBombardier is game.original_bombardier
                // (read by StepSpecialEffect's bomber-turnover reset and StepEndBomb's
                // acting-player restore). Without the reset a bomber id lingered across
                // unrelated later actions.
                if pa.is_bomb() {
                    game.original_bombardier = Some(player_id.clone());
                    // Java: `if (playerAction == PlayerAction.ALL_YOU_CAN_EAT)
                    //          passState.setThrowTwoBombs(true);` — commit to two bombs.
                    if pa == PlayerAction::AllYouCanEat {
                        game.throw_two_bombs = Some(true);
                    }
                } else {
                    // Java: passState.reset() on a non-bomb declaration.
                    game.original_bombardier = None;
                    game.throw_two_bombs = None;
                }
                // THROW_KEG with NO valid target: ParityRunner (both agent paths) checks the targets
                // BEFORE declaring and, finding none, injects only the deselect
                // `ClientCommandActingPlayer(null, null, false)` — the THROW_KEG declaration is
                // never sent, so Java writes no `playerAction: throwKey` report and sets no acting
                // player. Rust declared it and then deselected (star tier: Thorsson Stoutmead,
                // bretonnian vs skaven bb2025 seeds 1/3/4).
                if pa == PlayerAction::ThrowKeg && block_defender_id.is_none() {
                    self.end_player_action = true;
                    return self.execute_step(game, rng);
                }
                // A foul is TWO client commands in Java: the declaration `ClientCommandActingPlayer
                // (FOUL_MOVE)` (ParityRunner.actionFromName maps "Foul" to FOUL_MOVE), then
                // CLIENT_FOUL, whose `StepInitSelecting:224` arm calls `changePlayerAction(FOUL)`.
                // Rust folds both into this one ActivatePlayer, so replay the pair: the declaration
                // reports `playerAction: foulMove` (UtilServerGame.changeActingPlayer), and the
                // FOUL that follows shares its PlayerActionType, so it reports nothing.
                if pa == PlayerAction::Foul {
                    util_server_steps::change_player_action(game, player_id, PlayerAction::FoulMove, false);
                }
                // Same two-command shape for a fired PASS_MOVE / HAND_OVER_MOVE: Java declares the
                // MOVE form and `StepInitSelecting:260` re-declares the immediate action when the
                // CLIENT_PASS / CLIENT_HAND_OVER arrives (same PlayerActionType, no second report).
                if let Some(declaration) = fired_declaration {
                    util_server_steps::change_player_action(game, player_id, declaration, false);
                }
                // bb2020/bb2025 GAZE (§K): the client declares GAZE_MOVE
                // (`SelectLogicModule: case GAZE -> sendActingPlayer(GAZE_MOVE)`), then CLIENT_GAZE,
                // whose `StepInitSelecting:247` arm changes the action to GAZE and dispatches it with
                // GAZE_VICTIM_ID. Rust folds the victim into this command; with no canBeGazed victim
                // ParityRunner.sendGazeAction deselects right after the GAZE_MOVE declaration.
                if pa == PlayerAction::Gaze {
                    util_server_steps::change_player_action(game, player_id, PlayerAction::GazeMove, false);
                    if block_defender_id.is_none() {
                        // Java: the GAZE_MOVE declaration is a CLIENT_ACTING_PLAYER, which runs
                        // `checkForStaller()` (a carrier with a free run reports stallerDetected),
                        // and the deselect that follows calls `getGameState().resetStalling()`
                        // (vampire + Count Luthor v dark_elf_league bb2025 seed 13).
                        Self::check_for_staller(game);
                        game.stalling = false;
                        self.end_player_action = true;
                        return self.execute_step(game, rng);
                    }
                }
                util_server_steps::change_player_action(game, player_id, pa, false);
                if incorporeal {
                    // The pair's second command, CLIENT_USE_SKILL(Incorporeal): Java
                    // StepInitSelecting's canAvoidDodging arm (no next action -- the move follows).
                    let skill = game.player(player_id).and_then(|p| p.all_skill_ids().find(|s|
                        s.has_property_in(game.rules, NamedProperties::CAN_AVOID_DODGING)
                            && !p.used_skills.contains(s)));
                    if let Some(skill) = skill {
                        Self::apply_avoid_dodging(game, skill);
                    }
                }
                let plain_move = pa == PlayerAction::Move && fired_declaration.is_none() && !shot_to_nothing;
                // The folded target (the second command's target) rides on the step-local carrier
                // into execute_step's parameters; `game.defender_id` is left alone, with or without
                // a target, because neither CLIENT_ACTING_PLAYER (:107-142) nor the second
                // command's arm (CLIENT_BLOCK :229-246, CLIENT_FOUL :218-227, CLIENT_GAZE :247-254,
                // CLIENT_PASS :256-277, CLIENT_HAND_OVER :279-289, CLIENT_THROW_TEAM_MATE :290-311)
                // sets it. A defender StepShadowing :90 left survives (cert35 s1323165); the
                // action's own init step sets it where Java does (StepInitBlocking :220,
                // StepInitFouling :141, StepInitThrowTeamMate :160, StepInitMoving :335).
                self.folded_target = block_defender_id.clone();
                // A plain MOVE declaration PARKS, as Java's fold and GUI do. ParityRunner's
                // sendMoveAction (:5724-5803) sends the CLIENT_ACTING_PLAYER(MOVE) alone and, at
                // phase 2, either the path (CLIENT_MOVE) or the deselect
                // `ClientCommandActingPlayer(null, null, false)`. StepInitSelecting
                // CLIENT_ACTING_PLAYER (:131-138) sets no dispatch for MOVE (not forceDispatch),
                // runs checkForStaller (:141) and EXECUTE_STEP; executeStep (:466-485) has no
                // fDispatchPlayerAction, so it only runs prepareStandingUp and sets no next action.
                // StandUp and the Select sequence's negatrait block run only once the CLIENT_MOVE
                // dispatches MOVE (:195-205, the `Action::Move` arm below); a deselect first never
                // rolls them.
                if plain_move {
                    self.force_goto_on_dispatch = false;
                    self.dispatch_player_action = None;
                    Self::check_for_staller(game);
                    Self::apply_moving_activation_updates(game, player_id, pa);
                    return Self::parked_move_prompt(game);
                }
                // Block/Blitz variants: go directly to label (forceGotoOnDispatch)
                let special_block = matches!(
                    player_action,
                    PlayerActionChoice::Stab | PlayerActionChoice::Chainsaw
                    | PlayerActionChoice::ProjectileVomit | PlayerActionChoice::BreatheFire
                    // KICK_EM_BLOCK + CLIENT_BLOCK(usingChainsaw): the same BLOCK dispatch.
                    | PlayerActionChoice::KickEmBlock
                    // VICIOUS_VINES + CLIENT_BLOCK on a target two squares away: BLOCK dispatch.
                    | PlayerActionChoice::ViciousVines
                    // CHOMP + CLIENT_BLOCK(usingChomp): BLOCK dispatch.
                    | PlayerActionChoice::Chomp
                    // THE_FLASHING_BLADE + CLIENT_BLOCK(usingStab): BLOCK dispatch.
                    | PlayerActionChoice::TheFlashingBlade
                );
                self.force_goto_on_dispatch = special_block || matches!(
                    player_action,
                    PlayerActionChoice::Block | PlayerActionChoice::Blitz
                    // Java PlayerAction.forceDispatch (:71) includes KICK_EM_BLITZ (:128-133).
                    | PlayerActionChoice::KickEmBlitz
                );
                // Java dispatch reads actingPlayer.getPlayerAction() (the DELEGATE) unless
                // forceDispatch set the raw action; ALL_YOU_CAN_EAT therefore dispatches as
                // THROW_BOMB (EndSelecting has no ALL_YOU_CAN_EAT case in Java either).
                // A declared block alternative (STAB/CHAINSAW/PROJECTILE_VOMIT/BREATHE_FIRE) keeps
                // that acting action, and its CLIENT_BLOCK — which Rust folds into this command —
                // dispatches BLOCK (`StepInitSelecting:229-243`, no target selection state).
                self.dispatch_player_action = if special_block {
                    Some(PlayerAction::Block)
                } else if *player_action == PlayerActionChoice::KickEmBlitz {
                    // forceDispatch: `fDispatchPlayerAction = playerAction` (the raw action).
                    Some(PlayerAction::KickEmBlitz)
                } else {
                    Some(pa.delegate().unwrap_or(pa))
                };
                // A prone Blitz/Block declared with NO target: Java resolves the target BEFORE the
                // stand-up (Blitz via SelectBlitzTarget; a plain Block reaches StepInitBlocking's
                // no-defender branch), so a null-target block/blitz ends the turn with the player still
                // PRONE. Rust stands up in the Select sequence first, so suppress the stand-up here —
                // the no-defender branch then ends the turn, leaving the player prone to match Java
                // (Blitz: seed 7 i=39 away_01; Block: halfling seed 5 i=25 — a thrown prone Treeman
                // home_03 at (17,8) with no adjacent opponent stayed Prone in Java, stood up in Rust).
                if matches!(player_action, PlayerActionChoice::Blitz | PlayerActionChoice::Block)
                    && block_defender_id.is_none()
                {
                    game.acting_player.standing_up = false;
                }
                // A prone player activated for Throw/Kick Team-Mate must NOT stand up. Java's
                // StepInitSelecting gates its whole stand-up block on
                // `playerAction.isMoving() || playerAction.isStandingUp()`, and THROW_TEAM_MATE /
                // KICK_TEAM_MATE are neither (only the *_MOVE variants count as "moving"), so Java
                // never pre-stands here. A prone player cannot legally TTM, so the action deselects
                // (see the empty-target ThrowTeamMate branch in execute_step) and the player stays
                // PRONE. Rust otherwise pre-stands via the `standing_up` flag (renegades seed 11 i=188 /
                // underworld seed 7: away_03, a prone Animal-Savagery lash-out victim, was activated for
                // ThrowTeamMate → Rust stood it up while Java left it prone). For a legal (standing)
                // thrower `standing_up` is already false, so this is a no-op.
                if matches!(player_action, PlayerActionChoice::ThrowTeamMate | PlayerActionChoice::KickTeamMate) {
                    game.acting_player.standing_up = false;
                }
                // Java: if (playerAction.isMoving() || playerAction.isStandingUp())
                //   UtilServerPlayerMove.updateMoveSquares(getGameState(), actingPlayer.isJumping())
                // — computes per-square dodging/GFI flags for the fresh activation. Without this
                // the MoveSquare table stays empty, StepInitMoving never sets
                // acting_player.dodging, and no dodge is ever rolled.
                Self::apply_moving_activation_updates(game, player_id, pa);
                // Java: checkForStaller() called after CLIENT_ACTIVATE_PLAYER
                Self::check_for_staller(game);
                if shot_to_nothing {
                    // The pair's second command, CLIENT_USE_SKILL(Shot to Nothing): Java
                    // StepInitSelecting's canGainHailMary arm (SKIP_STEP — the step keeps
                    // waiting for the move / pass that follows). A SECOND command: its skillUse
                    // report comes after the declaration's stallerDetected (slann v elf +
                    // Gloriel Summerbloom bb2025 seed 12).
                    Self::use_gain_hail_mary_skill(game);
                }
                // Java `StepInitSelecting` CLIENT_BLOCK (bb2025 :238, bb2020 :219) — the target
                // command Rust folds into this activation — publishes USE_ALTERNATE_LABEL=true, so
                // the Select sequence's GOTO_LABEL(NEXT, alternate=END_SELECTING) skips the select
                // JUMP_UP/STAND_UP and the Block sequence stands the player up AFTER its
                // FOUL_APPEARANCE. Without it a prone Jump-Up blocker rolled Jump Up first, on the
                // die Java spends on Foul Appearance (Akhorne vs Gretchen, khemri vs nippon bb2025
                // seed 1). A blitz's CLIENT_BLOCK is its second pass (the BlitzMove branch above).
                let client_block = block_defender_id.is_some()
                    && (special_block || *player_action == PlayerActionChoice::Block);
                let mut out = self.execute_step(game, rng);
                if client_block {
                    out = out.publish(StepParameter::UseAlternateLabel(true));
                }
                return out;
            }
            // Java: CLIENT_SYNCHRONOUS_MULTI_BLOCK (bb2025 shared StepInitSelecting:328-334) —
            // publish BLOCK_TARGETS, changePlayerAction(MULTIPLE_BLOCK), dispatch, EXECUTE.
            // Java `StepInitSelecting:177` CLIENT_MOVE — the FIRST move command of an activation
            // whose declared action is a `*_MOVE` variant reaches THIS step, not StepInitMoving:
            //
            //     case CLIENT_MOVE:
            //       ... publishParameter(MOVE_START, fetchFromSquare(...));
            //           publishParameter(MOVE_STACK, fetchMoveStack(...));
            //           fDispatchPlayerAction = PlayerAction.MOVE;
            //           commandStatus = EXECUTE_STEP;
            //
            // Note what it does NOT do: it never rewrites the acting player's action, so a
            // PASS_MOVE stays PASS_MOVE and a later CLIENT_PASS can still fire the throw. Only
            // the DISPATCH becomes MOVE.
            //
            // Rust normally raises its move prompt from the Move sequence's StepInitMoving, so
            // this arm was missing entirely and an `Action::Move` answered here fell through to
            // `execute_step`, which re-raised the same prompt forever. It is reachable now that
            // the heuristic answers the post-Treacherous PASS_MOVE park with a move (the Java
            // heuristic's `sendConcreteAction` does exactly that); nothing else sends
            // `Action::Move` to this step. Mirrors the bb2016 twin's CLIENT_MOVE arm
            // (`step/bb2016/move_/step_init_selecting.rs:111`).
            // Java :202: the same CLIENT_MOVE also publishes BALL_AND_CHAIN_RE_ROLL_SETTING.
            Action::MoveWithBallAndChainRr { path, setting } if !path.is_empty() => {
                return self.handle_command(&Action::Move { path: path.clone() }, game, rng)
                    .publish(StepParameter::BallAndChainRrSetting(Some(setting.clone())));
            }
            Action::Move { path } if !path.is_empty() => {
                let from = game.acting_player.player_id.clone()
                    .and_then(|pid| game.field_model.player_coordinate(&pid));
                self.dispatch_player_action = Some(PlayerAction::Move);
                let path = Self::trimmed_path(game, from, path);
                let mut out = self.execute_step(game, rng)
                    .publish(StepParameter::MoveStack(path));
                if let Some(c) = from {
                    out = out.publish(StepParameter::MoveStart(c));
                }
                return out;
            }
            Action::BlitzMove { path } if !path.is_empty() => {
                // Java bb2025 StepInitSelecting.java:207-216: CLIENT_BLITZ_MOVE publishes MOVE_START
                // (fetchFromSquare: the acting player's square) and MOVE_STACK, and dispatches
                // BLITZ_MOVE, only when `isValidMove` holds; an empty path fails it
                // (UtilServerPlayerMove.java:55-58) and the command is dropped.
                let from = game.acting_player.player_id.clone()
                    .and_then(|pid| game.field_model.player_coordinate(&pid));
                self.dispatch_player_action = Some(PlayerAction::BlitzMove);
                let path = Self::trimmed_path(game, from, path);
                let mut out = self.execute_step(game, rng)
                    .publish(StepParameter::MoveStack(path));
                if let Some(c) = from {
                    out = out.publish(StepParameter::MoveStart(c));
                }
                return out;
            }
            Action::MultiBlock { targets } => {
                if let Some(pid) = game.acting_player.player_id.clone() {
                    util_server_steps::change_player_action(game, &pid, PlayerAction::MultipleBlock, false);
                    self.dispatch_player_action = Some(PlayerAction::MultipleBlock);
                    return self.execute_step(game, rng)
                        // Java: publishParameter(BLOCK_TARGETS, command.getSelectedTargets()) -
                        // the client's list, verbatim, kinds and original states included.
                        .publish(StepParameter::BlockTargets(targets.clone()));
                }
                return self.execute_step(game, rng);
            }
            // Java: CLIENT_PASS (bb2025 shared StepInitSelecting:256-277) — publish the target
            // coordinate (transformed for the away side), change the action to PASS (unless the
            // acting action is already HAIL_MARY_PASS / THROW_BOMB / HAIL_MARY_BOMB, which keep
            // their own dispatch), dispatch, EXECUTE_STEP. NO passUsed gate — Java throws the
            // post-Treacherous pass even though markActionUsed already set passUsed. This arm is
            // the phase-2 continuation of the special-skill flow: after the stab the acting
            // player still carries PASS_MOVE and the client sends CLIENT_PASS.
            Action::Pass { coord } => {
                if let Some(pid) = game.acting_player.player_id.clone() {
                    // NO away-side transform: Java's CLIENT_PASS handler un-transforms the WIRE
                    // coordinate the away client sent, but the Rust agents answer prompts with
                    // REAL board coordinates (the BombRethrow/StepInitPassing::handle_command
                    // precedent). Transforming here threw the post-Treacherous pass at the
                    // mirrored square — (19,6) became (6,6), 15 squares out of range, and the
                    // turn ended with no roll (renegades bb2020 seed 85 i=142).
                    let target = *coord;
                    // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :282-287: the pass action
                    // (a Hail Mary pass or bomb keeps its own) must be available, else the command
                    // is unhandled and the step keeps waiting.
                    let pass_action = match game.acting_player.player_action {
                        Some(pa @ (PlayerAction::HailMaryPass | PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb)) => pa,
                        _ => PlayerAction::Pass,
                    };
                    if !TurnActionLimitService::allows(game, Some(&pid), Some(pass_action)) {
                        return self.skip_inactive_selection(game);
                    }
                    let dispatch = match game.acting_player.player_action {
                        Some(pa @ (PlayerAction::HailMaryPass
                            | PlayerAction::ThrowBomb
                            | PlayerAction::HailMaryBomb)) => pa,
                        _ => {
                            util_server_steps::change_player_action(game, &pid, PlayerAction::Pass, false);
                            PlayerAction::Pass
                        }
                    };
                    self.dispatch_player_action = Some(dispatch);
                    // Dispatch DIRECTLY: execute_step's no-defender deselect belongs to the
                    // FOLDED declaration model (a Pass declared with no receiver); this arm is
                    // Java's CLIENT_PASS, which always carries a target coordinate and always
                    // dispatches (routing it through execute_step ended the player action —
                    // renegades bb2020 seed 91: the post-Treacherous pass turned into the
                    // EndPlayerAction sequence).
                    let out = StepOutcome::goto(&self.goto_label_on_end)
                        .publish(StepParameter::DispatchPlayerAction(Some(dispatch)));
                    // From PASS_RANGE_GUARD the repeated CLIENT_PASS is ignored by mixed
                    // StepInitPassing when out of range (u14head :140-149): no target reaches it.
                    if crate::mechanic::pass_range_service::PassRangeService::ignores_client_pass(game, target) {
                        return out;
                    }
                    return out.publish(StepParameter::TargetCoordinate(target));
                }
                return self.execute_step(game, rng);
            }
            // Java StepInitSelecting CLIENT_THROW_KEG (:430-434): TARGET_PLAYER_ID from the command,
            // dispatch THROW_KEG, executeStep. The target goes through the same channel as the
            // agents' folded declaration (`folded_target`, turned into TARGET_PLAYER_ID by
            // execute_step), so standing up and the dispatch are the folded path's. Java sets no
            // defender here.
            Action::ThrowKegAt { player_id } => {
                self.folded_target = player_id.clone();
                self.dispatch_player_action = Some(PlayerAction::ThrowKeg);
                return self.execute_step(game, rng);
            }
            // Java StepInitSelecting CLIENT_HAND_OVER (bb2025 :279-289, bb2020 the same): with an
            // acting player, publish the catcher's square as TARGET_COORDINATE, re-declare
            // HAND_OVER and dispatch it. Before this arm the give only arrived folded into the
            // declaration (ActivatePlayer.block_defender_id).
            Action::HandOff { receiver_id } => {
                if let Some(pid) = game.acting_player.player_id.clone() {
                    // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :308-309.
                    if !TurnActionLimitService::allows(game, Some(&pid), Some(PlayerAction::HandOver)) {
                        return self.skip_inactive_selection(game);
                    }
                    let catcher_coordinate = game.field_model.player_coordinate(receiver_id);
                    util_server_steps::change_player_action(game, &pid, PlayerAction::HandOver, false);
                    self.dispatch_player_action = Some(PlayerAction::HandOver);
                    let mut out = StepOutcome::goto(&self.goto_label_on_end)
                        .publish(StepParameter::DispatchPlayerAction(Some(PlayerAction::HandOver)));
                    if let Some(c) = catcher_coordinate {
                        out = out.publish(StepParameter::TargetCoordinate(c));
                    }
                    return out;
                }
                return self.execute_step(game, rng);
            }
            // §U1.5 ILL_CARRY_YOU (0909 bb2025/shared/StepInitSelecting.java:435-443): using the
            // canCarryPartner skill pushes a fresh Select (UPDATE_PERSISTENCE) and the IllCarryYou
            // sequence on top of it, then NEXT_STEP. (The property sits only on I'll Carry You,
            // the last arm of Java's chain, so no earlier arm can take it.)
            Action::UseSkill { skill_id, use_skill: true } if Self::is_carry_partner_skill(game, *skill_id) => {
                use crate::step::generator::bb2025::select::{Select, SelectParams};
                let select = Select::build_sequence(&SelectParams {
                    update_persistence: true, rules: game.rules, ..Default::default() });
                let icy = crate::step::generator::bb2025::ill_carry_you::IllCarryYou::build_sequence();
                return StepOutcome::next().push_seq(select).push_seq(icy);
            }
            // 0909 :449-452: declining it ends the player action.
            Action::UseSkill { skill_id, use_skill: false } if Self::is_carry_partner_skill(game, *skill_id) => {
                return StepOutcome::next().publish(StepParameter::EndPlayerAction(true));
            }
            // Java: CLIENT_USE_SKILL — selected skills that are resolved immediately (SKIP_STEP).
            Action::UseSkill { skill_id, use_skill: true } => {
                // Java StepInitSelecting:354-378 — the star-special dispatch chain: a
                // CLIENT_USE_SKILL whose skill carries one of six properties turns into a
                // special-action dispatch (fDispatchPlayerAction = X, EXECUTE_STEP,
                // forceGotoOnDispatch). This is how the client's declare-action-then-
                // sendUseSkill pairing reaches the special sequences; there is no declared
                // TREACHEROUS/RAIDING_PARTY/... client action. The property check is on the
                // SKILL itself (each property is registered by exactly one mixed/special
                // skill in every edition, so the edition-agnostic union is safe here —
                // unlike the Ball & Chain case).
                {
                    use ffb_model::model::property::named_properties::NamedProperties as NP;
                    let props = skill_id.properties();
                    let special = if props.contains(&NP::CAN_STAB_TEAM_MATE_FOR_BALL) {
                        Some(PlayerAction::Treacherous)
                    } else if props.contains(&NP::CAN_MOVE_OPEN_TEAM_MATE) {
                        Some(PlayerAction::RaidingParty)
                    } else if props.contains(&NP::CAN_STEAL_BALL_FROM_OPPONENT) {
                        Some(PlayerAction::LookIntoMyEyes)
                    } else if props.contains(&NP::CAN_MAKE_OPPONENT_MISS_TURN) {
                        Some(PlayerAction::BalefulHex)
                    } else if props.contains(&NP::CAN_GET_BALL_ON_GROUND) {
                        Some(PlayerAction::CatchOfTheDay)
                    } else if props.contains(&NP::CAN_BLAST_REMOTE_PLAYER) {
                        Some(PlayerAction::ThenIStartedBlastin)
                    } else if props.contains(&NP::CAN_GAZE_AUTOMATICALLY) {
                        // Java :399 — Black Ink sits later in the chain, after canAddBlockDie.
                        Some(PlayerAction::BlackInk)
                    } else if props.contains(&NP::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY) {
                        Some(PlayerAction::AutoGazeZoat)
                    } else {
                        None
                    };
                    if let Some(pa) = special {
                        self.dispatch_player_action = Some(pa);
                        self.force_goto_on_dispatch = true;
                        return self.execute_step(game, rng);
                    }
                }
                // Java (bb2020 :383, bb2025 :403): `canIgnoreJumpModifiers` (Bounding Leap) --
                // setJumpsWithoutModifiers(true) + updateMoveSquares(gameState, true), EXECUTE_STEP.
                // The property sits on the SKILL (only Bounding Leap registers it).
                if skill_id.properties_for(game.rules).contains(&NamedProperties::CAN_IGNORE_JUMP_MODIFIERS) {
                    game.acting_player.set_jumps_without_modifiers(true);
                    crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, true);
                    return self.execute_step(game, rng);
                }
                let acting_player_id = game.acting_player.player_id.clone();
                // Collect skill property booleans before any mutable borrow of game.
                let (gain_hail_mary, avoid_dodging, add_block_die) = {
                    let p = acting_player_id.as_deref().and_then(|id| game.player(id));
                    p.map(|player| (
                        player.has_skill_property(NamedProperties::CAN_GAIN_HAIL_MARY) && player.has_skill(*skill_id),
                        player.has_skill_property_in(game.rules, NamedProperties::CAN_AVOID_DODGING) && player.has_skill(*skill_id),
                        player.has_skill_property(NamedProperties::CAN_ADD_BLOCK_DIE) && player.has_skill(*skill_id),
                    )).unwrap_or((false, false, false))
                };
                if gain_hail_mary {
                    Self::apply_gain_hail_mary(game, *skill_id);
                } else if avoid_dodging {
                    Self::apply_avoid_dodging(game, *skill_id);
                } else if add_block_die {
                    // Java bb2025 :378-398 / bb2020 :358-378 (BACKLOG §M 2b(e), Gored by the Bull):
                    //   if (targetSelectionState != null && hasUnusedSkill(actingPlayer, skill)) {
                    //     if (<decoration 1|2, or 3 and the defender can move first> && adjacent) {
                    //       targetSelectionState.addUsedSkill(skill);
                    //       addReport(new ReportSkillUse(skill, true, ADD_BLOCK_DIE));
                    //       ServerUtilBlock.updateDiceDecorations(gameState);
                    //     }
                    //     publish BLOCK_DEFENDER_ID(selected), USING_STAB/CHAINSAW/VOMIT(false),
                    //             USE_ALTERNATE_LABEL(false);
                    //     fDispatchPlayerAction = BLITZ; EXECUTE_STEP
                    //   }
                    // The skill is marked used later, by StepBlockRoll, once the die is added.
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
                        let selected = game.field_model.target_selection_state.as_ref()
                            .and_then(|t| t.get_selected_player_id().cloned());
                        self.dispatch_player_action = Some(PlayerAction::Blitz);
                        self.block_by_command = selected.is_some();
                        let mut out = self.execute_step(game, rng);
                        self.block_by_command = false;
                        if let Some(def) = selected {
                            out = out.publish(StepParameter::BlockDefenderId(def));
                        }
                        return out
                            .publish(StepParameter::UsingStab(false))
                            .publish(StepParameter::UsingChainsaw(false))
                            .publish(StepParameter::UsingVomit(false))
                            .publish(StepParameter::UseAlternateLabel(false));
                    }
                }
                return self.execute_step(game, rng);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    /// BACKLOG §M 2b(e): the blitz-block choice prompt, raised only when the blitzer holds an
    /// unused `canAddBlockDie` skill (Java `UtilCards.hasUnusedSkill(actingPlayer, skill)`, the
    /// gate of the CLIENT_USE_SKILL arm) and the selection state names a target.
    fn blitz_block_skill_prompt(game: &Game) -> Option<AgentPrompt> {
        let player_id = game.acting_player.player_id.clone()?;
        let defender_id = game.field_model.target_selection_state.as_ref()
            .filter(|t| t.is_selected())
            .and_then(|t| t.get_selected_player_id().cloned())?;
        let player = game.player(&player_id)?;
        let skill_id = player.all_skill_ids().find(|s| {
            s.properties_for(game.rules).contains(&NamedProperties::CAN_ADD_BLOCK_DIE)
                && !player.used_skills.contains(s)
                && !game.acting_player.used_skills.contains(s)
        })?;
        Some(AgentPrompt::BlitzBlockSkill { player_id, defender_id, skill_id })
    }

    /// Java StepInitSelecting CLIENT_USE_SKILL, `canGainHailMary` arm (bb2025 :351, bb2020 :331):
    ///
    /// ```java
    /// game.getFieldModel().addSkillEnhancements(actingPlayer.getPlayer(), skill);
    /// getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, GAIN_HAIL_MARY));
    /// ```
    fn apply_gain_hail_mary(game: &mut Game, skill_id: ffb_model::enums::SkillId) {
        let acting_player_id = game.acting_player.player_id.clone();
        if let (Some(id), Some(granted)) = (acting_player_id.as_deref(), skill_id.enhancement_skills()) {
            let name = skill_id.category_and_name_for(game.rules).1;
            if let Some(p) = game.player_mut(id) {
                p.add_skill_enhancement(name, granted);
            }
        }
        game.report_list.add(ReportSkillUse::new(
            acting_player_id,
            skill_id,
            true,
            SkillUse::GAIN_HAIL_MARY,
        ));
    }

    /// Java StepInitSelecting CLIENT_USE_SKILL, `canAvoidDodging` arm (bb2025 :411):
    ///
    /// ```java
    /// game.getFieldModel().addSkillEnhancements(actingPlayer.getPlayer(), skill);
    /// actingPlayer.markSkillUsed(skill);
    /// UtilServerPlayerMove.updateMoveSquares(getGameState(), actingPlayer.isJumping());
    /// getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, AVOID_DODGING));
    /// ```
    /// Incorporeal's enhancement is a PROPERTY (ignoreTacklezonesWhenMoving), sourced by name.
    fn apply_avoid_dodging(game: &mut Game, skill_id: ffb_model::enums::SkillId) {
        let Some(id) = game.acting_player.player_id.clone() else { return };
        let name = skill_id.category_and_name_for(game.rules).1;
        if let Some(p) = game.player_mut(&id) {
            if !p.has_active_enhancement(name) {
                p.begin_enhancement(name);
                p.add_temporary_properties(name, &[NamedProperties::IGNORE_TACKLEZONES_WHEN_MOVING]);
            }
        }
        util_server_steps::mark_skill_used(game, &id, skill_id);
        let jumping = game.acting_player.jumping;
        crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, jumping);
        game.report_list.add(ReportSkillUse::new(Some(id), skill_id, true, SkillUse::AVOID_DODGING));
    }

    /// The Shot to Nothing pair's UseSkill: the client sends the acting player's unused
    /// `canGainHailMary` skill (`UtilCards.getUnusedSkillWithProperty`, as ParityRunner does).
    fn use_gain_hail_mary_skill(game: &mut Game) {
        let skill = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.all_skill_ids().find(|s|
                s.properties().contains(&NamedProperties::CAN_GAIN_HAIL_MARY)
                    && !p.used_skills.contains(s)));
        if let Some(skill) = skill {
            Self::apply_gain_hail_mary(game, skill);
        }
    }

    /// Java `checkForStaller()`:
    ///
    /// ```java
    /// if (enableStallingCheck && !gameState.isStalling() && isConsideredStalling()) {
    ///     if (actingPlayer.getPlayerAction() != PlayerAction.FORGO) {
    ///         addReport(new ReportStallerDetected(actingPlayer.getPlayerId()));
    ///     }
    ///     gameState.stallingDetected();
    /// }
    /// ```
    ///
    /// This DETECTS a staller and raises the flag. Rust had the condition inverted -- it required
    /// `game.stalling` to be true already and never set it -- so the flag was never raised, and
    /// `StepStallingPlayer` (which is a faithful port, and reads exactly that flag) could never
    /// roll. Together with the two other gaps in the same rule that ITER65 fixed, the whole BB2025
    /// stalling check was dead: Java rolls a d6 for a lone carrier with an open path to the endzone
    /// and Rust rolled nothing, shifting every later die by one.
    /// Java `StepInitSelecting`, shared tail of the CLIENT_ACTING_PLAYER case: after the
    /// declaration branch (whichever it took) Java runs `updateMoveSquares` and, for a
    /// standing-up activation, charges the stand-up its movement.
    ///
    /// Extracted so the BLITZ_SELECT branch can run it too. That branch RETURNS EARLY, and Java
    /// does not - its `:114` arm sets the dispatch and falls through to exactly this code. The
    /// early return skipped the stand-up cost, so a prone blitzer reached its block with
    /// `current_move = 0` instead of `min(3, MA)`, owed no GO FOR IT, and the die Java spends on
    /// that rush was consumed by the block instead (khemri seed 38: block dice [6] vs [3], i.e.
    /// Pow vs Pushback and a defender left Standing).
    fn apply_moving_activation_updates(game: &mut Game, player_id: &str, pa: PlayerAction) {
        if pa.is_moving() || game.acting_player.standing_up {
            // Java StepInitSelecting: on a standing-up (was PRONE) activation without
            // canStandUpForFree, the stand-up consumes min(MINIMUM_MOVE_TO_STAND_UP=3, MA) of
            // movement — set current_move so the player can only move MA-3 more squares. Without
            // this a stood-up ball carrier ran its FULL MA (3 extra squares), diverging its final
            // position (seed 11 i=237: home_07 ended (14,2) in Rust vs (11,2) in Java).
            if game.acting_player.standing_up {
                let has_free = game.player(player_id)
                    .map(|p| p.has_skill_property(NamedProperties::CAN_STAND_UP_FOR_FREE))
                    .unwrap_or(false);
                let ma = game.player(player_id).map(|p| p.movement_with_modifiers()).unwrap_or(0);
                // A free stand-up (MA >= MINIMUM_MOVE_TO_STAND_UP=3, or canStandUpForFree) always
                // succeeds — apply STANDING now, BEFORE the activation's negatrait rolls (Bloodlust
                // etc.), so a failed negatrait that gotos the failure label and skips StepStandUp does
                // not leave the player prone. Java rolls the negatrait with the player already standing
                // (Bloodlust prone=false for a MA6 Vampire; vampire seed 1 i=43: a prone Vampire failing
                // Bloodlust ends STANDING in Java but stayed PRONE in Rust). MA<3 players still roll to
                // stand up in StepStandUp, so they are not pre-stood here.
                // The base is MOVING, not STANDING: Java's changeActingPlayer already put the
                // freshly activated player in MOVING ("show acting player as moving") and its
                // StepStandUp never writes STANDING on success — only a FAILED stand-up writes
                // PRONE. MOVING is Java's "standing" for every isStanding() test, and the acting
                // player must still read MOVING later in the activation: StepEndBlocking's
                // canMoveAfterBlock (Hit and Run) and canFoulAfterBlock (Pile Driver) both gate on
                // `playerState.getBase() == MOVING`, so writing STANDING here silently disabled
                // both for every player that stood up (amazon bb2020 seed 3 i=7: home_03's Hit
                // and Run window never opened in Rust while Java drove the move).
                if has_free || ma >= 3 {
                    if let Some(ps) = game.field_model.player_state(player_id) {
                        game.field_model.set_player_state(player_id, ps.change_base(ffb_model::enums::PS_MOVING));
                    }
                }
                if !has_free {
                    game.acting_player.current_move = 3.min(ma);
                    // Java: actingPlayer.setGoingForIt(UtilPlayer.isNextMoveGoingForIt(game)).
                    // When standing up consumes all remaining MA (e.g. MA-3 player), the next
                    // move is a rush; without this flag update_move_squares' is_next_move_possible
                    // returns false (extra_move=0 → current_move < MA) and CLEARS the freshly
                    // computed move squares — so StepInitMoving reads an empty table and never
                    // sets dodging/going_for_it (necromantic seed 38 i=116: away_03's stand-up
                    // rush+dodge was skipped, desyncing the RNG stream).
                    game.acting_player.goes_for_it =
                        ffb_model::util::util_player::UtilPlayer::is_next_move_going_for_it(game);
                }
            }
            crate::util::UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
        }
    }

    /// `skill.hasSkillProperty(canCarryPartner)`, live only in a bb2025 game whose revision has
    /// §U1.5 ILL_CARRY_YOU (the skill does not exist before it).
    fn is_carry_partner_skill(game: &Game, skill_id: ffb_model::enums::SkillId) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU)
            && skill_id.properties_for(game.rules).contains(&NamedProperties::CAN_CARRY_PARTNER)
    }

    fn check_for_staller(game: &mut Game) {
        // §U1.5 ILL_CARRY_YOU (0909 bb2025/shared/StepInitSelecting.java:144): right before
        // `checkForStaller()` -- the one call site Rust's folded activations all stand for --
        // Java records the pick-up partners adjacent at selection.
        if game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU)
        {
            if let Some(pid) = game.acting_player.player_id.clone() {
                let partners = ffb_model::util::util_player::UtilPlayer::find_pick_up_partners(game, &pid);
                game.acting_player.set_initial_adjacent_partner_ids(&partners);
            }
        }
        // BB2025 ONLY, and the gate is a CLASS split, not a condition: Java's
        // `bb2025/shared/StepInitSelecting` is the only StepInitSelecting with a `checkForStaller`
        // at all — grep `bb2020/shared/StepInitSelecting.java` and `bb2016/move/StepInitSelecting.java`
        // and there is none. This file is dispatched for BB2020 too (bb2016 has its own override),
        // so an ungated check both wrote `stallerDetected` reports Java never writes and set
        // `game.stalling`, which is BB2025-only STATE (chaos bb2020, 10 games: java 0, rust 2).
        // The whole method has to be skipped, not just the report.
        // Java :528-529 getOptionWithDefault(ENABLE_STALLING_CHECK): an unset option reads its
        // factory default (GameOptionFactory :268, true) -- a FUMBBL game does not list it.
        if !ffb_model::option::util_game_option::is_option_enabled(game, "enableStallingCheck") || game.stalling {
            return;
        }
        let Some(pid) = game.acting_player.player_id.clone() else {
            return;
        };
        if !StallingExtension::new().is_considered_stalling(game, &pid) {
            return;
        }
        // Java: if (actingPlayer.getPlayerAction() != PlayerAction.FORGO)
        if !game.acting_player.forgone && game.acting_player.player_action != Some(PlayerAction::Forgo) {
            game.report_list.add(ReportStallerDetected::new(Some(pid)));
        }
        // Java: gameState.stallingDetected()
        game.stalling = true;
    }

    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let label = &self.goto_label_on_end;

        // Java :457-462: `if (game.isTimeoutEnforced() || fEndTurn)` -- an enforced timeout
        // (AbstractStep.handleIllegalProcedure) ends the turn with CHECK_FORGO.
        if game.timeout_enforced && !self.end_turn {
            return StepOutcome::goto(label)
                .publish(StepParameter::CheckForgo(true))
                .publish(StepParameter::EndTurn(true));
        }
        if self.end_turn {
            return StepOutcome::goto(label)
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CheckForgo(true));
        }
        if self.end_player_action {
            return StepOutcome::goto(label)
                .publish(StepParameter::EndPlayerAction(true));
        }
        if let Some(dispatch) = self.dispatch_player_action {
            if game.acting_player.player_id.is_some() {
                // Java ParityRunner Phase 2 (sendHandOverAction / sendPassAction): a PASS or
                // HAND_OVER activation whose target list is empty is deselected at the passing step
                // (ClientCommandActingPlayer(null,null,false)) — the player is activated but does
                // nothing, and the turn continues with the next player. Rust chooses the target at
                // activation time, so a no-receiver hand-over arrives here with no defender; without
                // this, StepInitPassing would run with no target coordinate, set no thrower, and
                // return Continue with no prompt — the drive stalls and the game ends early (seed 22
                // i=184: ball carrier away_04 whose only turn-start-adjacent teammate had moved off).
                // Same no-target deselect for Throw/Kick Team-Mate: an activation whose thrown-player
                // list is empty (no adjacent standing Right Stuff teammate) is deselected — the
                // reference harness does the same, and StepInitThrowTeamMate would otherwise Continue
                // with no player and stall.
                // Same for THROW_BOMB / HAIL_MARY_BOMB (Bombardier secret weapon): the reference
                // ParityRunner has no THROW_BOMB dispatch case, so it hits its `default:` branch and
                // deselects (ClientCommandActingPlayer(null,null,false)) — the player is activated
                // (recorded as a step) then does nothing, 0 dice, turn continues. Rust's random agent
                // likewise supplies no bomb target (a bomb targets an empty square, which the
                // block_defender_id/player-id channel cannot carry), so a bomb always arrives here with
                // no defender; without this it routes into the Pass sequence and StepInitPassing returns
                // Continue with no target coordinate and no prompt → the drive stalls (goblin seed 1
                // i=56: away_03 Bombardier ThrowBomb). Deselecting matches Java exactly.
                // Same for THROW_KEG: targets are opponents within 3 (ThrowKegLogicModule.
                // isValidTarget); when none exists the coach has no square to click, so the
                // declaration never completes and ParityRunner (both agent paths) deselects with
                // NO target draw. Rust's fold likewise returns None; without this the keg ROLLED
                // with a null target — a fumble (roll 1) even ended the thrower's team turn
                // (dwarf bb2025 seed 2 i=34, seed 3 i=22).
                if matches!(dispatch,
                        PlayerAction::HandOver | PlayerAction::Pass
                        | PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate
                        | PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb
                        | PlayerAction::HailMaryPass | PlayerAction::ThrowKeg)
                    && self.folded_target.is_none()
                    && !(self.thrown_by_command
                        && matches!(dispatch, PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate))
                {
                    // Java's deselect (CLIENT_ACTING_PLAYER with no player) calls
                    // `getGameState().resetStalling()` in each of its three arms, so a staller
                    // detected at the declaration is not thrown at when the action is given up
                    // (chaos_pact + Morg v halfling bb2025 seed 6: a Throw Team-Mate with no
                    // team-mate to throw; Rust rolled throwAtStallingPlayer, Java did not).
                    game.stalling = false;
                    return StepOutcome::goto(label)
                        .publish(StepParameter::EndPlayerAction(true));
                }
                // A player that declared a BLITZ but has NO adjacent target: Java's SelectBlitzTarget
                // resolves the target (blockTarget == null → "BLITZ_TARGET_NONE") and ParityRunner ends
                // the turn (ClientCommandEndTurn) BEFORE any block sequence — so NO Bone-head / negatrait
                // is rolled, whether the blitzer is STANDING or PRONE (the EndTurn happens at target
                // selection, before the stand-up ACTIVATION either way). Rust otherwise dispatches the
                // block sequence, whose ACTIVATION rolls Bone-head — an extra game die that desyncs the
                // RNG stream for a negatrait carrier (human seed 7 i=196 standing Ogre → surfaced i=217;
                // human seed 36 i=170 PRONE Ogre → surfaced i=250). A skill-less lineman's ACTIVATION
                // rolls nothing here so this only ever removes a stray negatrait die. (Earlier this was
                // guarded to standing-only on the mistaken assumption a prone no-target blitz rolls
                // Bone-head during stand-up; seed 36 disproved it — Java rolls 0 dice in both cases.)
                // The folded blitz target rides on its own channel (StepSelectBlitzTarget(End)),
                // ahead of a defender_id an Animal Savagery lash-out may have overwritten.
                let folded_target = if matches!(dispatch, PlayerAction::Blitz) {
                    game.folded_blitz_target.take()
                } else {
                    None
                };
                if matches!(dispatch, PlayerAction::Blitz) && folded_target.is_none() && self.folded_target.is_none()
                    && !self.block_by_command
                {
                    return StepOutcome::goto(label)
                        .publish(StepParameter::EndTurn(true))
                        .publish(StepParameter::CheckForgo(true));
                }
                let standing_up = game.acting_player.standing_up;
                // Java `StepInitSelecting.executeStep` PARKS on a plain MOVE declaration: with
                // `fDispatchPlayerAction == null` it falls into the final `else`, runs
                // `prepareStandingUp()` and sets NO next action for a moving PlayerAction (only
                // REMOVE_CONFUSION / STAND_UP / STAND_UP_BLITZ get `NEXT_STEP`). The Select
                // sequence's activation block — BONE_HEAD, REALLY_STUPID, TAKE_ROOT,
                // UNCHANNELLED_FURY, BLOOD_LUST, JUMP_UP, STAND_UP — therefore runs only once a
                // CLIENT_MOVE arrives (`:185` then sets `fDispatchPlayerAction = MOVE`). A player
                // with no square to step into never gets that command: the client answers the move
                // window with `ClientCommandActingPlayer(null, null, false)`, which is
                // `fEndPlayerAction` → `GOTO END_SELECTING`, so Java rolls NO negatrait die at all
                // for that activation.
                //
                // Rust folds declaration and dispatch into one `ActivatePlayer`. For an
                // ALREADY-STANDING player that still matches Java: `goto(label)` pushes the Move
                // sequence and `StepInitMoving.execute_step` takes its own `end_player_action`
                // branch to END_MOVING, which is BEFORE `StepId::BoneHead` in the Move sequence.
                // The `standing_up` carve-out below is the one path that runs the activation block
                // immediately, so a PRONE negatrait carrier boxed in on all eight sides rolled a
                // Bone Head die Java never rolls (human bb2020 @0 seed 45 i=201: the away Ogre at
                // (13,7) with all eight neighbours occupied — one extra d6 that shifted every
                // later die and cost the seed).
                let no_step = game.acting_player.player_id.as_deref()
                    .map(|pid| crate::legal_actions::legal_move_targets(game, pid).is_empty())
                    .unwrap_or(false);
                // The same deselect for a PINNED (chomped / rooted) player that can gaze: Java's
                // StepEndSelecting (:287-291) turns a MOVE dispatch for exactly that player back
                // into a Select sequence (waiting for the gaze), so the folded dispatch here
                // re-entered StepInitSelecting, whose start() re-dispatched the MOVE -- an endless
                // loop with no die and no prompt (cert18 star view: bb2025 vampire v chaos_ogre
                // [Skrull | Guffle Pusmaw] seed 1048385, a Vampire chomped by Monstrous Mouth).
                // Java's client never sends the CLIENT_MOVE that would dispatch it: with no square
                // to step into the coach deselects, which is this EndPlayerAction (Java i=65: the
                // MOVE declaration, then the next player).
                let pinned_gazer = matches!(dispatch, PlayerAction::Move)
                    && game.acting_player.player_id.as_deref().is_some_and(|pid|
                        game.field_model.player_state(pid).is_some_and(|ps| ps.is_pinned())
                        && ffb_model::util::util_player::UtilPlayer::can_gaze(game, pid));
                // (Squares do not matter for the pinned gazer: Java's move squares ignore the pin,
                // but whatever CLIENT_MOVE its harness sends, StepEndSelecting diverts it into the
                // Select wait above and the coach deselects; no step, no die, either way.)
                if matches!(dispatch, PlayerAction::Move) && ((standing_up && no_step) || pinned_gazer) {
                    return StepOutcome::goto(label)
                        .publish(StepParameter::EndPlayerAction(true));
                }
                // Rust bridging: the agent chose its target at activation time
                // (Action::ActivatePlayer.block_defender_id → `self.folded_target`), whereas Java's
                // client sends it later via CLIENT_BLOCK/CLIENT_FOUL/CLIENT_PASS/CLIENT_HAND_OVER.
                // Thread it through to StepEndSelecting so the pushed action sequence starts with
                // the target already set instead of waiting forever for a command nothing sends.
                // Published only, as Java's arms do; `game.defender_id` is not the carrier.
                let mut target_params: Vec<StepParameter> = Vec::new();
                if let Some(def) = folded_target.or_else(|| self.folded_target.clone()) {
                    match dispatch {
                        PlayerAction::Block | PlayerAction::Blitz => {
                            target_params.push(StepParameter::BlockDefenderId(def));
                            // CLIENT_BLOCK's flags (`StepInitSelecting:233-237`). The client sets
                            // the one its declared acting action names (bb2025
                            // `BlockLogicModule.block`), so a declared STAB/CHAINSAW/VOMIT/FIRE
                            // block carries it into the Block sequence.
                            match game.acting_player.player_action {
                                // The Flashing Blade's client state is STAB (ClientStateFactory).
                                Some(PlayerAction::Stab) | Some(PlayerAction::TheFlashingBlade) =>
                                    target_params.push(StepParameter::UsingStab(true)),
                                // KickEmBlockLogicModule: extension.block(.., usingChainsaw=true, ..)
                                Some(PlayerAction::Chainsaw) | Some(PlayerAction::KickEmBlock) =>
                                    target_params.push(StepParameter::UsingChainsaw(true)),
                                Some(PlayerAction::ProjectileVomit) =>
                                    target_params.push(StepParameter::UsingVomit(true)),
                                Some(PlayerAction::BreatheFire) =>
                                    target_params.push(StepParameter::UsingBreatheFire(true)),
                                Some(PlayerAction::Chomp) =>
                                    target_params.push(StepParameter::UsingChomp(true)),
                                // bb2020 picks the kind at the block (§K agent policy, mirrored by
                                // ParityRunner.blockCommand): a declared BLOCK only, never a blitz.
                                Some(PlayerAction::Block) if dispatch == PlayerAction::Block => {
                                    if let Some(flag) = game.acting_player.player_id.as_deref()
                                        .and_then(|pid| crate::legal_actions::client_block_alternative(game, pid))
                                    {
                                        target_params.push(flag);
                                    }
                                }
                                _ => {}
                            }
                        }
                        PlayerAction::Foul => {
                            target_params.push(StepParameter::FoulDefenderId(def));
                        }
                        // CLIENT_GAZE's GAZE_VICTIM_ID (§K bb2020/bb2025 gaze).
                        PlayerAction::Gaze => {
                            target_params.push(StepParameter::GazeVictimId(Some(def)));
                        }
                        // A bomb travels the same route as a pass: it dispatches into the Pass
                        // sequence and `StepInitPassing` takes its target from TARGET_COORDINATE
                        // (Rust's stand-in for Java's CLIENT_PASS). Without ThrowBomb here the
                        // bomb reached that step with no coordinate, so thrower/throwerAction were
                        // never set and the step parked on `cont()` forever — both engines stalled
                        // three steps into goblin bb2025 seed 1.
                        PlayerAction::Pass | PlayerAction::HandOver | PlayerAction::ThrowBomb
                        | PlayerAction::HailMaryPass => {
                            if let Some(coord) = game.field_model.player_coordinate(&def) {
                                target_params.push(StepParameter::TargetCoordinate(coord));
                            }
                        }
                        // Throw/Kick Team-Mate: the agent chose the thrown player at activation time
                        // (block_defender_id → folded_target). Hand it to StepInitThrowTeamMate,
                        // which picks it up and then prompts for the target square.
                        PlayerAction::ThrowTeamMate => {
                            target_params.push(StepParameter::ThrownPlayerId(Some(def)));
                        }
                        PlayerAction::KickTeamMate => {
                            target_params.push(StepParameter::ThrownPlayerId(Some(def)));
                            target_params.push(StepParameter::IsKickedPlayer(true));
                        }
                        // Java: CLIENT_THROW_KEG publishes TARGET_PLAYER_ID (NOT defenderId) and
                        // sets fDispatchPlayerAction = THROW_KEG; StepEndSelecting reads
                        // target_player_id straight into ThrowKeg.SequenceParams. Java declares the
                        // keg in TWO commands — ActingPlayer(THROW_KEG) then
                        // ClientCommandThrowKeg(target) — and Rust folds them into one
                        // ActivatePlayer, so unfold the target back onto TARGET_PLAYER_ID here.
                        PlayerAction::ThrowKeg => {
                            target_params.push(StepParameter::TargetPlayerId(Some(def)));
                        }
                        _ => {}
                    }
                }
                // A prone player (standing_up) must run the Select sequence's StandUp before its
                // action, so it always proceeds via next() — even for Block/Blitz where
                // force_goto_on_dispatch is set. Java reaches the StandUp via SelectBlitzTarget (which
                // BLITZ_SELECT dispatches to); Rust skips SelectBlitzTarget and dispatches Blitz
                // straight to the block, so without this a prone blitzer with an adjacent target (no
                // move) never stood up. force_goto only skips StandUp for an already-standing player.
                //
                // §12: this standing_up carve-out is one more bridge built on "Rust skips
                // SelectBlitzTarget", and BLITZ_SELECT must be exempt from it. Java's :114 sets
                // forceGotoOnDispatch = true unconditionally. A prone blitzer still stands up:
                // NOT inside the SelectBlitzTarget sequence (the BB2025 ActivationSequenceBuilder
                // deliberately omits JUMP_UP/STAND_UP) but in the full Select sequence that
                // StepSelectBlitzTargetEnd pushes on the second pass, which carries both. Leaving
                // BLITZ_SELECT
                // inside the carve-out returned next(), the ordinary Select sequence carried on
                // into InitActivation, the chain was never pushed, and that blitz spent no target
                // draw - the single missing actionRng call behind the 26-red gate.
                // REMOVE_CONFUSION: Java sets no dispatch for it and its `executeStep` ends in
                // NEXT_STEP (`:481`), so the Select sequence's activation block runs before
                // StepEndSelecting ends the activation. Only `PlayerActionChoice::RemoveConfusion`
                // dispatches it.
                let mut outcome = if (standing_up && dispatch != PlayerAction::BlitzSelect)
                    || dispatch == PlayerAction::RemoveConfusion
                {
                    StepOutcome::next()
                } else {
                    StepOutcome::goto(label)
                };
                // REMOVE_CONFUSION is no forceDispatch action: Java publishes no dispatch, and
                // StepEndSelecting dispatches the acting player's action -- which differs once
                // Blood Lust has failed (MOVE, :252-269; FUMBBL 1964327).
                if dispatch != PlayerAction::RemoveConfusion {
                    outcome = outcome.publish(StepParameter::DispatchPlayerAction(Some(dispatch)));
                }
                for p in target_params { outcome = outcome.publish(p); }
                return outcome;
            }
        }
        // Post-special continuation: the select sequence re-enters with the acting player
        // still set and carrying PASS_MOVE (the Treacherous bridging's declared action). Java
        // shows no dialog here — its client just sends CLIENT_PASS, and ParityRunner's phase 2
        // calls sendPassAction. Emit the BombRethrow prompt: despite the name it is the generic
        // "acting player must pass now" window, and both agents answer it with sendPassAction's
        // exact contract (all on-pitch teammates coordinate-sorted, 1 actionRng; empty list →
        // 2 decisionRng for a random square) → Action::Pass, which the CLIENT_PASS arm above
        // dispatches. Without this the step rebuilt the team-wide activation prompt and the
        // agent activated a DIFFERENT player while Java threw the pass (renegades bb2020 seed
        // 91 i=94: Java home_11 PASS_MOVE rolls 3 dice, Rust home_07 Move).
        if game.acting_player.player_action == Some(PlayerAction::PassMove) {
            if let Some(pid) = game.acting_player.player_id.clone() {
                return StepOutcome::cont()
                    .with_prompt(AgentPrompt::BombRethrow { player_id: pid });
            }
        }
        // MULTIPLE_BLOCK declaration window: the declared player must pick TWO targets — Java
        // waits for CLIENT_SYNCHRONOUS_MULTI_BLOCK. (Same window also guarded in start() for
        // the select-sequence re-entry.)
        if game.acting_player.player_action == Some(PlayerAction::MultipleBlock) {
            if let Some(pid) = game.acting_player.player_id.clone() {
                if let Some(coord) = game.field_model.player_coordinate(&pid) {
                    let inactive = game.inactive_team();
                    let mut elig: Vec<String> =
                        ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                            game, inactive, coord,
                        ).into_iter().cloned().collect();
                    elig.sort_by_key(|id| {
                        game.field_model.player_coordinate(id)
                            .map(|c| (c.x, c.y)).unwrap_or((i32::MAX, i32::MAX))
                    });
                    return StepOutcome::cont().with_prompt(
                        AgentPrompt::MultiBlockTargets { player_id: pid, eligible_players: elig });
                }
            }
        }
        // Waiting: a parked MOVE waits for its path, anything else for an activation.
        Self::parked_move_prompt(game)
    }
}

/// Maps `PlayerActionChoice` (Rust engine action) to `PlayerAction` (model enum).
fn pac_to_player_action(pac: PlayerActionChoice) -> PlayerAction {
    match pac {
        PlayerActionChoice::Move => PlayerAction::Move,
        PlayerActionChoice::Blitz => PlayerAction::Blitz,
        PlayerActionChoice::Block => PlayerAction::Block,
        PlayerActionChoice::Stab => PlayerAction::Stab,
        PlayerActionChoice::Chainsaw => PlayerAction::Chainsaw,
        PlayerActionChoice::Foul => PlayerAction::Foul,
        PlayerActionChoice::Pass => PlayerAction::Pass,
        PlayerActionChoice::HandOff => PlayerAction::HandOver,
        // The real client's declarations: move first, then give/throw.
        PlayerActionChoice::HandOffMove => PlayerAction::HandOverMove,
        PlayerActionChoice::FoulMove => PlayerAction::FoulMove,
        PlayerActionChoice::GazeMove => PlayerAction::GazeMove,
        PlayerActionChoice::ThrowTeamMateMove => PlayerAction::ThrowTeamMateMove,
        PlayerActionChoice::KickTeamMateMove => PlayerAction::KickTeamMateMove,
        PlayerActionChoice::PuntMove => PlayerAction::PuntMove,
        PlayerActionChoice::RemoveConfusion => PlayerAction::RemoveConfusion,
        PlayerActionChoice::Forgo => PlayerAction::Forgo,
        PlayerActionChoice::ThrowBombDeclare => PlayerAction::ThrowBomb,
        PlayerActionChoice::HailMaryBombDeclare => PlayerAction::HailMaryBomb,
        PlayerActionChoice::HailMaryPassDeclare => PlayerAction::HailMaryPass,
        PlayerActionChoice::ThrowKegDeclare => PlayerAction::ThrowKeg,
        PlayerActionChoice::PassMove => PlayerAction::PassMove,
        // Normalised by `split_fired` before this is reached; the immediate form is what acts.
        PlayerActionChoice::PassMoveFired => PlayerAction::Pass,
        PlayerActionChoice::ShotToNothing => PlayerAction::PassMove,
        PlayerActionChoice::ShotToNothingFired => PlayerAction::Pass,
        PlayerActionChoice::KickEmBlock => PlayerAction::KickEmBlock,
        PlayerActionChoice::KickEmBlitz => PlayerAction::KickEmBlitz,
        PlayerActionChoice::ViciousVines => PlayerAction::ViciousVines,
        PlayerActionChoice::Chomp => PlayerAction::Chomp,
        PlayerActionChoice::TheFlashingBlade => PlayerAction::TheFlashingBlade,
        PlayerActionChoice::IncorporealMove => PlayerAction::Move,
        PlayerActionChoice::HandOffMoveFired => PlayerAction::HandOver,
        PlayerActionChoice::StandUp => PlayerAction::StandUp,
        PlayerActionChoice::StandUpBlitz => PlayerAction::StandUpBlitz,
        PlayerActionChoice::ThrowTeamMate => PlayerAction::ThrowTeamMate,
        PlayerActionChoice::KickTeamMate => PlayerAction::KickTeamMate,
        PlayerActionChoice::HypnoticGaze => PlayerAction::Gaze,
        PlayerActionChoice::ThrowBomb => PlayerAction::ThrowBomb,
        PlayerActionChoice::HailMaryPass => PlayerAction::HailMaryPass,
        PlayerActionChoice::MultipleBlock => PlayerAction::MultipleBlock,
        PlayerActionChoice::RaidingParty => PlayerAction::RaidingParty,
        PlayerActionChoice::LookIntoMyEyes => PlayerAction::LookIntoMyEyes,
        PlayerActionChoice::BalefulHex => PlayerAction::BalefulHex,
        PlayerActionChoice::CatchOfTheDay => PlayerAction::CatchOfTheDay,
        PlayerActionChoice::ThenIStartedBlastin => PlayerAction::ThenIStartedBlastin,
        PlayerActionChoice::FuriousOutburst => PlayerAction::FuriousOutburst,
        PlayerActionChoice::ThrowKeg => PlayerAction::ThrowKeg,
        PlayerActionChoice::WisdomOfTheWhiteDwarf => PlayerAction::WisdomOfTheWhiteDwarf,
        PlayerActionChoice::AutoGazeZoat => PlayerAction::AutoGazeZoat,
        PlayerActionChoice::AllYouCanEat => PlayerAction::AllYouCanEat,
        PlayerActionChoice::Treacherous => PlayerAction::Treacherous,
        PlayerActionChoice::BlackInk => PlayerAction::BlackInk,
        PlayerActionChoice::Swoop => PlayerAction::Swoop,
        PlayerActionChoice::Punt => PlayerAction::Punt,
        PlayerActionChoice::BreatheFire => PlayerAction::BreatheFire,
        PlayerActionChoice::ProjectileVomit => PlayerAction::ProjectileVomit,
        PlayerActionChoice::SecureTheBall => PlayerAction::SecureTheBall,
    }
}

/// 1121 bb2025 StepInitSelecting.java:117-119 (n283 351cdeed9, §U1.5 DUMP_OFF_PASS_BLOCK): the
/// moving player of a pass block is the one whose action was interrupted by a dump-off, and cannot
/// be selected. 3.2.0 has no such term.
fn interrupted_by_dump_off(game: &Game, player_id: &str) -> bool {
    game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::DUMP_OFF_PASS_BLOCK)
        && game.turn_mode.is_pass_block()
        && game.field_model.player_state(player_id).is_some_and(|ps| ps.base() == ffb_model::enums::PS_MOVING)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        // "p1": an active player of the acting (home) team, the only kind CLIENT_ACTING_PLAYER
        // selects (Java StepInitSelecting: acting team && playerState.isActive()).
        game.home_playing = true;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), name: "p1".into(), nr: 99, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.field_model.set_player_state("p1",
            ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
        game
    }

    /// 1121 bb2025 StepInitSelecting.java:117-119 (n283 351cdeed9, §U1.5 DUMP_OFF_PASS_BLOCK): in
    /// a pass block mode the MOVING (interrupted) player cannot be selected; 3.2.0 has no such term.
    #[test]
    fn the_interrupted_player_cannot_be_selected_in_a_pass_block_from_the_switch_on() {
        use ffb_model::enums::{PlayerState, PS_MOVING, TurnMode};
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, blocked) in [(ServerRevision::base(), false), (ServerRevision::at("1121").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.set_turn_mode(TurnMode::DumpOffPassBlock);
            game.field_model.set_player_state("p1", PlayerState::new(PS_MOVING).change_active(true));
            assert_eq!(interrupted_by_dump_off(&game, "p1"), blocked, "{rev:?}");
            game.set_turn_mode(TurnMode::Regular);
            assert!(!interrupted_by_dump_off(&game, "p1"));
        }
    }

    /// Q6.5: Java (bb2020 / bb2025) answers a CLIENT_ACTING_PLAYER for a player that is not
    /// active, or not on the acting team, with SKIP_STEP. The game is untouched and the step
    /// asks again.
    #[test]
    fn an_inactive_or_opposing_player_cannot_be_activated() {
        use ffb_model::enums::{PlayerState, PS_PRONE, PS_STANDING};
        let mut game = make_game();
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE));
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "a1".into(), name: "a1".into(), nr: 1, position_id: "pos".into(),
            ..Default::default()
        });
        game.field_model.set_player_state("a1", PlayerState::new(PS_STANDING).change_active(true));
        for pid in ["p1", "a1", "nobody"] {
            let mut step = StepInitSelecting::new("end_label".into());
            let out = step.handle_command(&Action::ActivatePlayer {
                player_id: pid.into(),
                player_action: PlayerActionChoice::Move,
                block_defender_id: None,
            }, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::Continue, "{pid}: the step keeps waiting");
            assert!(matches!(out.prompt, Some(AgentPrompt::ActivatePlayer { .. })), "{pid}: asks again");
            assert!(out.published.is_empty(), "{pid}: nothing is published");
            assert_eq!(game.acting_player.player_id, None, "{pid}: no acting player");
            assert_eq!(step.dispatch_player_action, None);
        }
        assert_eq!(game.field_model.player_state("p1").unwrap(), PlayerState::new(PS_PRONE));
    }

    /// Java `StepInitSelecting.executeStep` sets NO next action for a plain MOVE declaration (only
    /// REMOVE_CONFUSION / STAND_UP / STAND_UP_BLITZ get `NEXT_STEP`), so the Select sequence's
    /// activation block — BONE_HEAD, REALLY_STUPID, TAKE_ROOT, UNCHANNELLED_FURY, BLOOD_LUST,
    /// JUMP_UP, STAND_UP — runs only once a CLIENT_MOVE arrives (`:185`). A player with no square
    /// to step into never sends one: the client answers the move window with
    /// `ClientCommandActingPlayer(null, null, false)` → `fEndPlayerAction` → `GOTO END_SELECTING`,
    /// and Java rolls NO negatrait die for the activation.
    ///
    /// Rust folds declaration and dispatch into one `ActivatePlayer`, and the `standing_up`
    /// carve-out runs that block immediately — one extra Bone Head die for a prone Ogre boxed in on
    /// all eight sides (human bb2020 @0 seed 45 i=201).
    #[test]
    fn prone_move_with_no_move_targets_deselects_instead_of_running_the_activation_block() {
        use ffb_model::enums::{PS_PRONE, PS_STANDING, PlayerState as PSt, PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut mk = |id: &str, nr: i32, home: bool, x: i32, y: i32, prone: bool, g: &mut Game| {
            let p = Player {
                id: id.into(), name: id.into(), nr, position_id: "pos".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
                ..Default::default()
            };
            if home { g.team_home.players.push(p); } else { g.team_away.players.push(p); }
            g.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            g.field_model.set_player_state(id, PSt::new(if prone { PS_PRONE } else { PS_STANDING }).change_active(true));
        };
        mk("mover", 1, true, 13, 7, true, &mut game);
        let mut nr = 2;
        for (dx, dy) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
            mk(&format!("box{nr}"), nr, nr % 2 == 0, 13 + dx, 7 + dy, false, &mut game);
            nr += 1;
        }
        game.home_playing = true;
        game.acting_player.set_player("mover".into(), PlayerAction::Move);
        game.acting_player.standing_up = true;
        let mut step = StepInitSelecting::new("end".into());
        step.dispatch_player_action = Some(PlayerAction::Move);
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel,
            "Java's deselect is GOTO END_SELECTING, not NEXT_STEP into the activation block");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "the deselect publishes END_PLAYER_ACTION, got {:?}", out.published);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(_))),
            "no action is dispatched: the declaration never completed");
    }

    #[test]
    fn start_returns_cont() {
        let mut game = make_game();
        let mut step = StepInitSelecting::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepInitSelecting::new("end".into());
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_end_player_action_accepted() {
        let mut step = StepInitSelecting::new("end".into());
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

    #[test]
    fn start_emits_activate_player_prompt() {
        let mut game = make_game();
        let mut step = StepInitSelecting::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::ActivatePlayer { .. })));
    }

    /// Java StepInitSelecting:279-289 CLIENT_HAND_OVER: with an acting player, the catcher's square
    /// is published as TARGET_COORDINATE and HAND_OVER is declared and dispatched.
    #[test]
    fn hand_over_command_dispatches_hand_over_to_the_catcher_square() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        for (id, x) in [("h1", 12), ("h2", 13)] {
            game.team_home.players.push(Player {
                id: id.into(), name: id.into(), nr: x, position_id: "lineman".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                ..Default::default()
            });
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 7));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        crate::step::util_server_steps::change_player_action(&mut game, "h1", PlayerAction::HandOverMove, false);
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::HandOff { receiver_id: "h2".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::HandOver));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::HandOver));
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::TargetCoordinate(c) if *c == FieldCoordinate::new(13, 7))));
    }

    /// §9 UseSkill special chain (Java StepInitSelecting:354-378): a CLIENT_USE_SKILL whose
    /// skill carries canStabTeamMateForBall dispatches TREACHEROUS (forceGotoOnDispatch), and
    /// the TREACHEROUS "declaration" bridges the client's two-command pair (PASS_MOVE acting
    /// player + UseSkill).
    #[test]
    fn use_skill_with_stab_property_dispatches_treacherous() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "h1".into(), name: "h1".into(), nr: 1, position_id: "star".into(),
            player_type: PlayerType::Star, gender: PlayerGender::Male,
            movement: 9, strength: 3, agility: 2, passing: 3, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::Treacherous)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));

        // Route A: the bridged declaration.
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "h1".into(),
            player_action: PlayerActionChoice::Treacherous,
            block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Treacherous));
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::DispatchPlayerAction(Some(PlayerAction::Treacherous)))),
            "the outcome must publish the TREACHEROUS dispatch");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::PassMove),
            "the acting player carries the client's PASS_MOVE declaration");

        // Route B: the raw UseSkill command (what ParityRunner injects).
        let mut step2 = StepInitSelecting::new("end".into());
        crate::step::util_server_steps::change_player_action(
            &mut game, "h1", PlayerAction::PassMove, false);
        let out2 = step2.handle_command(&Action::UseSkill {
            skill_id: SkillId::Treacherous, use_skill: true,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(step2.dispatch_player_action, Some(PlayerAction::Treacherous));
        assert!(step2.force_goto_on_dispatch);
        let _ = out2;
    }

    /// Java `StepInitSelecting:177` CLIENT_MOVE: the FIRST move command of a `*_MOVE` activation
    /// lands on THIS step. It publishes MOVE_START + MOVE_STACK and sets
    /// `fDispatchPlayerAction = PlayerAction.MOVE` — and crucially it does NOT rewrite the acting
    /// player's action, so a PASS_MOVE is still a PASS_MOVE and its throw can still be fired later.
    ///
    /// Written from that Java arm, not from the Rust: before the fix there was no `Action::Move`
    /// arm at all here, the command fell through to `execute_step`, and the post-Treacherous
    /// PASS_MOVE park re-raised its own prompt forever.
    #[test]
    fn client_move_dispatches_move_and_keeps_the_declared_pass_move() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "h1".into(), name: "h1".into(), nr: 1, position_id: "star".into(),
            player_type: PlayerType::Star, gender: PlayerGender::Male,
            movement: 9, strength: 3, agility: 2, passing: 3, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));
        crate::step::util_server_steps::change_player_action(
            &mut game, "h1", PlayerAction::PassMove, false);

        let mut step = StepInitSelecting::new("end".into());
        let dest = FieldCoordinate::new(13, 7);
        let out = step.handle_command(
            &Action::Move { path: vec![dest] }, &mut game, &mut GameRng::new(0));

        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Move),
            "Java sets fDispatchPlayerAction = MOVE");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(v) if v == &vec![dest])),
            "Java publishes MOVE_STACK = fetchMoveStack(command)");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStart(c) if *c == FieldCoordinate::new(12, 7))),
            "Java publishes MOVE_START = fetchFromSquare(command)");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::PassMove),
            "the CLIENT_MOVE arm never rewrites the acting player's declared action");

        // Java :202: a CLIENT_MOVE carrying ballAndChainRrSetting also publishes it.
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(
            &Action::MoveWithBallAndChainRr { path: vec![dest], setting: "NEVER".into() },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Move));
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::BallAndChainRrSetting(Some(s)) if s == "NEVER")), "{:?}", out.published);
    }

    /// The activation pre-stand writes MOVING, not STANDING. Java's `changeActingPlayer` puts the
    /// freshly activated player in MOVING ("show acting player as moving") and its `StepStandUp`
    /// never writes STANDING on success. MOVING satisfies every `isStanding()` test and the
    /// activation-end `changeActingPlayer` reverts it to STANDING, so the compared state hash is
    /// unaffected — but MID-activation `StepEndBlocking` gates both `canMoveAfterBlock` (Hit and
    /// Run) and `canFoulAfterBlock` (Pile Driver) on `base == MOVING`, so STANDING here silently
    /// disabled both for any player that stood up (amazon bb2020 seed 3 i=7).
    #[test]
    fn a_prone_player_activated_for_a_move_is_left_moving_not_standing() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_PRONE, PS_MOVING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "h1".into(), name: "h1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("h1", PlayerState::new(PS_PRONE).change_active(true));

        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "h1".into(),
            player_action: PlayerActionChoice::Move,
            block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        let _ = out;

        assert!(game.acting_player.standing_up, "a PRONE activation is standing up");
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), PS_MOVING,
            "the pre-stand must leave the acting player MOVING, not STANDING");
    }

    #[test]
    fn blitz_declaration_dispatches_blitz_select_not_a_folded_end_turn() {
        // Rewritten for §12. This test used to assert that a no-target Blitz publishes EndTurn
        // FROM THIS STEP (regressions: human seed 7 i=196 standing, seed 36 i=170 prone). That was
        // correct only while Rust folded the blitz target into the declaration and skipped Java's
        // two-phase chain entirely. Java's :114 branch dispatches BLITZ_SELECT on every untargeted
        // blitz; the no-target turn-end is then decided far downstream, by the agent answering
        // StepSelectBlitzTarget's dialog the way ParityRunner.sendBlitzTargetSelection does
        // (BLITZ_TARGET_NONE -> ClientCommandEndTurn).
        //
        // So the ORIGINAL INTENT still holds - a no-target blitz ends the turn without rolling a
        // stray Bone-head - but it is now enforced where Java enforces it. That half is pinned by
        // random_agent::tests::blitz_target_prompt_with_no_candidates_ends_the_turn and by
        // step_select_blitz_target's two predicate tests. What belongs HERE is only the routing:
        // the declaration must reach BLITZ_SELECT and must NOT resolve the blitz itself.
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "h1".into(), name: "h1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepInitSelecting::new("end".into());
        let action = Action::ActivatePlayer {
            player_id: "h1".into(),
            player_action: PlayerActionChoice::Blitz,
            block_defender_id: None, // no adjacent target
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        let _ = out;

        assert_eq!(game.acting_player.player_action, Some(PlayerAction::BlitzMove),
            "Java's :114 branch keeps the ACTING action BLITZ_MOVE while dispatching BLITZ_SELECT");
        assert!(!game.turn_data().blitz_used,
            "the team blitz is consumed by StepSelectBlitzTargetEnd, not by the declaration");

        // Regression (human seed 36 i=170): a PRONE no-target Blitz must ALSO EndTurn before the block
        // sequence — Java rolls 0 dice in both cases (the earlier standing-only guard was wrong; a
        // prone Ogre otherwise rolled a stray Bone-head that desynced the RNG at i=250).
        use ffb_model::enums::PS_PRONE;
        let mut game2 = make_game();
        game2.home_playing = true;
        game2.team_home.players.push(Player {
            id: "h1".into(), name: "h1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game2.field_model.set_player_coordinate("h1", FieldCoordinate::new(12, 7));
        game2.field_model.set_player_state("h1", PlayerState::new(PS_PRONE).change_active(true));
        let mut step2 = StepInitSelecting::new("end".into());
        let out2 = step2.handle_command(&Action::ActivatePlayer {
            player_id: "h1".into(), player_action: PlayerActionChoice::Blitz, block_defender_id: None,
        }, &mut game2, &mut GameRng::new(0));
        let _ = out2;
        assert_eq!(game2.acting_player.player_action, Some(PlayerAction::BlitzMove),
            "a PRONE blitz declaration routes through BLITZ_SELECT too");
        assert!(!game2.turn_data().blitz_used);
    }

    #[test]
    fn end_turn_returns_goto_label_with_end_turn_param() {
        let mut game = make_game();
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    /// Java bb2025/shared/StepInitSelecting:457-462: an enforced timeout ends the turn (with
    /// CHECK_FORGO) whatever the coach sent.
    #[test]
    fn an_enforced_timeout_ends_the_turn() {
        let mut game = make_game();
        game.timeout_enforced = true;
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    /// A blitzer "p1" that has chosen its target and not moved yet.
    fn blitz_with_target(committed: bool) -> Game {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.set_blitz_used(true);
        let mut state = TargetSelectionState::new("a1");
        state.set_old_acting_player_state(Some(ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true)));
        if committed {
            state.commit();
        }
        game.field_model.target_selection_state = Some(state);
        game
    }

    /// Java StepInitSelecting :149-154: a committed blitz target and no move yet: the coach is
    /// asked (DialogConfirmEndActionParameter), the action goes on; CLIENT_CONFIRM (:103-106)
    /// then ends it.
    #[test]
    fn deselecting_a_committed_blitz_asks_to_confirm() {
        let mut game = blitz_with_target(true);
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::ConfirmEndAction { .. })));
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConfirmEndAction(_))));
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
        assert!(game.turn_data().blitz_used);

        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    /// :155-176: an uncommitted target: the blitz is given back, the old state restored, the
    /// move undone, the stalling reset, the action ended.
    #[test]
    fn deselecting_an_uncommitted_blitz_gives_the_blitz_back() {
        let mut game = blitz_with_target(false);
        game.stalling = true;
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_MOVING).change_active(true));
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
        assert!(!game.turn_data().blitz_used);
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), ffb_model::enums::PS_STANDING);
        assert!(!game.stalling);
    }

    /// :185-188: any other deselect ends the action; with nobody acting it is SKIP_STEP.
    #[test]
    fn a_plain_deselect_ends_the_action() {
        let mut game = make_game();
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "nobody acting: skip");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn end_player_action_returns_goto_label() {
        let mut game = make_game();
        let mut step = StepInitSelecting::new("end_label".into());
        step.end_player_action = true;
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    /// Java StepInitSelecting :132-135 sets fDispatchPlayerAction only for a forceDispatch action
    /// (PlayerAction :123-125: FURIOUS_OUTBURST, FORGO, PUNT), so REMOVE_CONFUSION dispatches
    /// nothing: :481 NEXT_STEP. StepEndSelecting :252-269 then turns a Blood-Lusted confused
    /// vampire's action into MOVE; a published REMOVE_CONFUSION dispatch ended it instead
    /// (FUMBBL 1964327 cmd 285).
    #[test]
    fn remove_confusion_dispatches_nothing() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::RemoveConfusion, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(_)))),
            "{:?}", out.published);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::RemoveConfusion));
    }

    /// R9.1 round 3: the folded MOVE parks as Java's fold does. ParityRunner sendMoveAction
    /// (:5724-5803) sends CLIENT_ACTING_PLAYER(MOVE) alone; StepInitSelecting :131-138 sets no
    /// dispatch for MOVE (not forceDispatch) and executeStep :466-485 only runs
    /// prepareStandingUp, with no next action. So nothing is dispatched or published, the
    /// stand-up is only charged (currentMove 3), and the step waits for the path.
    #[test]
    fn a_folded_move_parks_until_its_path() {
        use ffb_model::enums::{PlayerState, PS_PRONE};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE).change_active(true));
        game.turn_data_mut().turn_started = false;
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Move,
            block_defender_id: None,
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "the declaration parks");
        assert!(out.published.is_empty(), "{:?}", out.published);
        assert!(matches!(out.prompt, Some(AgentPrompt::Move { ref player_id, .. }) if player_id == "p1"));
        assert_eq!(step.dispatch_player_action, None);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
        assert!(game.acting_player.standing_up);
        assert_eq!(game.acting_player.current_move, 3, "prepareStandingUp charges the stand-up");
        assert!(!game.turn_data().turn_started, "StepStandUp (:84) has not run");
        assert!(!game.acting_player.has_moved);

        // Phase 2, the path: CLIENT_MOVE (:195-205) dispatches MOVE with MOVE_STACK, and a
        // standing-up player goes on to the Select sequence's stand-up and negatrait block
        // (executeStep :469-471, NEXT_STEP).
        let path = vec![FieldCoordinate::new(13, 7)];
        let out = step.handle_command(&Action::Move { path: path.clone() }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Move)))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(s) if *s == path)));
    }

    /// The other phase-2 answer, the deselect `ClientCommandActingPlayer(null, null, false)`
    /// (ParityRunner :5792-5803): StepInitSelecting :186-189 resets stalling and ends the action
    /// (GOTO END_SELECTING with END_PLAYER_ACTION). No MOVE is dispatched, so the stand-up and
    /// the negatrait rolls never run and turnStarted keeps its value.
    #[test]
    fn a_parked_move_deselected_dispatches_nothing() {
        use ffb_model::enums::{PlayerState, PS_PRONE};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE).change_active(true));
        game.turn_data_mut().turn_started = false;
        let mut step = StepInitSelecting::new("end_label".into());
        let _ = step.handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::Move, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        game.stalling = true;
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(_))));
        assert!(!game.stalling, "resetStalling");
        assert!(!game.turn_data().turn_started);
        assert!(!game.acting_player.has_moved);
    }

    /// A plain MOVE declaration leaves `game.defenderId` alone. ParityRunner sends it as
    /// `ClientCommandActingPlayer(pid, MOVE, false)` (:1325 random path, :1048 heuristic path);
    /// bb2025 StepInitSelecting CLIENT_ACTING_PLAYER (:107-142: passState.reset,
    /// changePlayerAction, checkForStaller) and executeStep (:479-486, prepareStandingUp) never
    /// set it. cert35 s1323165: StepShadowing :90 made the shadower the defender, and the
    /// shadower's pass-block MOVE (command 794) kept it in Java. The later CLIENT_MOVE dispatch
    /// (:195-205) publishes no target from it either.
    #[test]
    fn a_plain_move_declaration_keeps_the_defender() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.defender_id = Some("p1".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::Move, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::Move { .. })), "{:?}", out.prompt);
        assert_eq!(game.defender_id.as_deref(), Some("p1"), "CLIENT_ACTING_PLAYER(MOVE) keeps defenderId");
        let out = step.handle_command(&Action::Move { path: vec![FieldCoordinate::new(13, 7)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Move)))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(_)
            | StepParameter::FoulDefenderId(_) | StepParameter::GazeVictimId(_) | StepParameter::TargetCoordinate(_))),
            "{:?}", out.published);
        assert_eq!(game.defender_id.as_deref(), Some("p1"));
    }

    /// A folded ball action keeps `game.defenderId` and still gets its target. Java's client
    /// sends CLIENT_ACTING_PLAYER(HAND_OVER_MOVE) then CLIENT_HAND_OVER; bb2025 StepInitSelecting
    /// :107-142 and :279-289 publish the catcher's square as TARGET_COORDINATE and never call
    /// `setDefenderId`, so a defender StepShadowing :90 left survives. A no-receiver hand-over is
    /// ParityRunner's deselect (CLIENT_ACTING_PLAYER(null), :144-193), which keeps it too.
    #[test]
    fn a_folded_ball_action_keeps_the_defender_and_publishes_its_target() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_coordinate("p2", FieldCoordinate::new(13, 7));
        game.defender_id = Some("shadow".into());
        let out = StepInitSelecting::new("end_label".into()).handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::HandOff,
            block_defender_id: Some("p2".into()),
        }, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::HandOver)))),
            "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::TargetCoordinate(c) if *c == FieldCoordinate::new(13, 7))),
            "the receiver travels as TARGET_COORDINATE: {:?}", out.published);
        assert_eq!(game.defender_id.as_deref(), Some("shadow"), "CLIENT_HAND_OVER sets no defender");

        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.defender_id = Some("shadow".into());
        let out = StepInitSelecting::new("end_label".into()).handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::HandOff, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "no receiver: the deselect, not a hand-over at the stale defender: {:?}", out.published);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::TargetCoordinate(_))));
        assert_eq!(game.defender_id.as_deref(), Some("shadow"), "the deselect sets no defender");
    }

    /// BLITZ: bb2025 StepInitSelecting :114-116 (`BLITZ_MOVE && targetSelectionState == null`)
    /// sets fDispatchPlayerAction = BLITZ_SELECT, changeActingPlayer and forceGotoOnDispatch,
    /// and no defender; the target is chosen later by StepSelectBlitzTarget.
    #[test]
    fn a_blitz_declaration_keeps_the_defender() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.defender_id = Some("shadow".into());
        let out = StepInitSelecting::new("end_label".into()).handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::Blitz, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::BlitzSelect)))),
            "{:?}", out.published);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(_))));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::BlitzMove));
        assert_eq!(game.defender_id.as_deref(), Some("shadow"), "the BLITZ_SELECT arm sets no defender");
    }

    /// A bridged skill declaration (Black Ink = CLIENT_ACTING_PLAYER(MOVE) + CLIENT_USE_SKILL):
    /// bb2025 StepInitSelecting's CLIENT_USE_SKILL arm (:347-424, :400) sets fDispatchPlayerAction
    /// = BLACK_INK with forceGotoOnDispatch and no defender; the gaze target is asked later.
    #[test]
    fn a_bridged_skill_declaration_keeps_the_defender() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        game.defender_id = Some("shadow".into());
        let out = StepInitSelecting::new("end_label".into()).handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::BlackInk, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::BlackInk)))),
            "{:?}", out.published);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
        assert_eq!(game.defender_id.as_deref(), Some("shadow"), "CLIENT_USE_SKILL(blackInk) sets no defender");
    }

    /// ParityRunner sendMoveAction DECLARE_JUMP (:5760-5778) at a parked MOVE: the
    /// CLIENT_ACTING_PLAYER for the acting player with jumping = true reaches :107-142 again;
    /// the step stays parked, now jumping.
    #[test]
    fn a_jump_declared_at_a_parked_move_keeps_it_parked() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(12, 7));
        let mut step = StepInitSelecting::new("end_label".into());
        let _ = step.handle_command(&Action::ActivatePlayer {
            player_id: "p1".into(), player_action: PlayerActionChoice::Move, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::DeclareJump, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.published.is_empty(), "{:?}", out.published);
        assert!(matches!(out.prompt, Some(AgentPrompt::Move { .. })));
        assert!(game.acting_player.jumping);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
    }

    /// A folded BLOCK publishes its defender as BLOCK_DEFENDER_ID (CLIENT_BLOCK :229-246) and sets
    /// no game defender: StepInitBlocking (:220) does that, as in Java.
    #[test]
    fn a_folded_block_publishes_its_defender_and_sets_none() {
        let mut game = make_game();
        game.defender_id = Some("shadow".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Block,
            block_defender_id: Some("p2".into()),
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(d) if d == "p2")),
            "{:?}", out.published);
        assert_eq!(game.defender_id.as_deref(), Some("shadow"));
        assert_eq!(step.folded_target, None, "the carrier lives for one command");
    }

    #[test]
    fn hand_over_activation_without_receiver_deselects() {
        use ffb_model::enums::PlayerAction;
        // Java ParityRunner.sendHandOverAction: a HAND_OVER whose adjacent-teammate list is empty is
        // deselected (ClientCommandActingPlayer(null,null,false)). Rust picks the receiver at
        // activation time, so a no-receiver hand-off arrives with block_defender_id == None; the
        // dispatch must EndPlayerAction rather than push a passing sequence StepInitPassing can
        // never complete (it would stall with no target coordinate — seed 22 i=184).
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        // A stale defender from an earlier activation must not resurrect the hand-over.
        game.defender_id = Some("stale".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::HandOff,
            block_defender_id: None,
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "no-receiver hand-over must deselect");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::HandOver)))),
            "no-receiver hand-over must NOT dispatch a passing sequence");
    }

    #[test]
    fn throw_bomb_activation_without_target_deselects() {
        use ffb_model::enums::PlayerAction;
        // Bombardier THROW_BOMB: the reference ParityRunner has no THROW_BOMB dispatch case, so it
        // deselects (default branch). Rust's random agent supplies no bomb target, so the activation
        // arrives with block_defender_id == None; it must EndPlayerAction rather than route into the
        // Pass sequence (StepInitPassing would stall with no target coordinate — goblin seed 1 i=56).
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.defender_id = Some("stale".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::ThrowBomb,
            block_defender_id: None,
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "target-less ThrowBomb must deselect");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::ThrowBomb)))),
            "target-less ThrowBomb must NOT dispatch a passing sequence");
    }

    #[test]
    fn throw_keg_activation_without_target_deselects() {
        use ffb_model::enums::PlayerAction;
        // Java: a THROW_KEG whose valid-target list (opponents within 3, STANDING) is empty never
        // completes — the coach has no square to click and ParityRunner (both agent paths)
        // deselects with NO target draw. Rust's fold likewise returns None; the activation must
        // EndPlayerAction rather than roll a targetless keg (a fumble even ended the thrower's
        // team turn — dwarf bb2025 seed 2 i=34 / seed 3 i=22).
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.defender_id = None;
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::ThrowKeg,
            block_defender_id: None,
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "target-less ThrowKeg must deselect");
        assert!(out.pushes.is_empty(), "no keg sequence may be pushed for a targetless keg");
    }

    /// Rewritten for §12. This used to assert that a prone Blitz proceeds via `next()` so the
    /// ordinary Select sequence's StandUp runs, which was right only while Rust skipped
    /// SelectBlitzTarget and dispatched the block directly. Java's :114 sets
    /// forceGotoOnDispatch = true unconditionally, so a prone blitzer GOTOs like any other and
    /// stands up later - in the full Select sequence StepSelectBlitzTargetEnd pushes on the
    /// second pass (the BB2025 SelectBlitzTarget sequence itself omits JUMP_UP/STAND_UP).
    ///
    /// Keeping the old carve-out returned next(), so the ordinary Select sequence carried on into
    /// InitActivation, the chain was never pushed, and the blitz spent no target draw - the one
    /// missing actionRng call behind the 26-red bb2025 gate (chaos_dwarf 79 -> 94 when fixed).
    #[test]
    fn activate_prone_player_blitz_dispatches_blitz_select_and_gotos() {
        use ffb_model::enums::{PS_PRONE, PlayerState};
        let mut game = make_game();
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE).change_active(true));
        // NOTE: the acting player must NOT already be "p1" — Java sets standingUp only inside
        // `if (newPlayer != oldPlayer)`, so pre-assigning the same id would make this a re-dispatch.
        game.acting_player.player_id = None;
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Blitz,
            block_defender_id: Some("def".into()),
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(game.acting_player.standing_up, "prone blitz with a target sets standing_up");
        assert_eq!(out.action, StepAction::GotoLabel,
            "BLITZ_SELECT gotos even when standing_up - the chain does the stand-up");
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::BlitzSelect)))),
            "a prone blitz must still route through BLITZ_SELECT");
    }

    /// BACKLOG §M 2b(e): a blitz's second pass with an unused Gored by the Bull. `atk` (ST 4,
    /// Gored) stands next to `def` (ST `def_st`), target selected, action BLITZ_MOVE.
    fn gored_second_pass(def_st: i32) -> Game {
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::model::target_selection_state::TargetSelectionState;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut atk = Player {
            id: "atk".into(), name: "atk".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 4, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        };
        atk.add_skill(SkillId::GoredByTheBull);
        game.team_home.players.push(atk);
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: def_st, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("atk", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("atk", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING).change_active(true));
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.defender_id = Some("def".into());
        let mut tss = TargetSelectionState::new("def");
        tss.select();
        game.field_model.target_selection_state = Some(tss);
        game
    }

    #[test]
    fn gored_blitzer_second_pass_asks_for_the_blitz_block_choice() {
        let mut game = gored_second_pass(4);
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::BlitzBlockSkill { ref defender_id, .. })
            if defender_id == "def"), "an unused Gored by the Bull must raise the choice");
        // The plain block is the CLIENT_BLOCK every other blitzer sends: BLITZ, with a selection.
        let out = step.handle_command(&Action::Block { defender_id: "def".into() }, &mut game,
            &mut GameRng::new(0));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Blitz)))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UseAlternateLabel(true))));
    }

    /// The blitz's first client command (here, on the second pass) settles the Blood Lust
    /// move-stack debt: Java rolled Blood Lust earlier in the blitz chain, so its `MOVE_STACK
    /// null` threw nothing away and the post-block move must stand (vampire bb2025 seed 1 i=63).
    #[test]
    fn the_blitz_block_settles_the_blood_lust_move_stack_debt() {
        let mut game = gored_second_pass(4);
        game.acting_player.blood_lust_discards_move_stack = true;
        let mut step = StepInitSelecting::new("end_label".into());
        let _ = step.handle_command(&Action::Block { defender_id: "def".into() }, &mut game,
            &mut GameRng::new(0));
        assert!(!game.acting_player.blood_lust_discards_move_stack);
    }

    /// Java StepInitSelecting: on a blitz's second pass (BLITZ_MOVE, target selected) the step
    /// waits for the client's CLIENT_BLOCK; nothing is dispatched until it arrives.
    #[test]
    fn blitz_second_pass_waits_for_the_block() {
        let mut game = gored_second_pass(4);
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "atk") {
            p.remove_skill(ffb_model::enums::SkillId::GoredByTheBull);
        }
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::Move { ref player_id, .. }) if player_id == "atk"),
            "the step waits, got {:?}", out.prompt);
        assert!(out.published.is_empty(), "nothing is dispatched before the CLIENT_BLOCK");
        assert_eq!(step.dispatch_player_action, None);
    }

    /// Java StepInitSelecting.java:229-246, CLIENT_BLOCK: BLOCK_DEFENDER_ID, the block-kind flags
    /// (false for a plain block), USE_ALTERNATE_LABEL=true, and BLITZ with a target selection
    /// state or BLOCK without one.
    #[test]
    fn client_block_dispatches_blitz_with_a_selection_and_block_without() {
        let mut game = gored_second_pass(4);
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::Block { defender_id: "def".into() }, &mut game,
            &mut GameRng::new(0));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Blitz)))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(d) if d == "def")));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingStab(false))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UseAlternateLabel(true))));

        let mut game = gored_second_pass(4);
        game.field_model.target_selection_state = None;
        game.acting_player.player_action = Some(PlayerAction::Block);
        let mut step = StepInitSelecting::new("end_label".into());
        let out = step.handle_command(&Action::Block { defender_id: "def".into() }, &mut game,
            &mut GameRng::new(0));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Block)))));
    }

    /// Java bb2025 StepInitSelecting :378-398: a 1-die blitz takes the die (selection state +
    /// ReportSkillUse without a player id), and the arm dispatches BLITZ with
    /// USE_ALTERNATE_LABEL=false; the skill is NOT yet marked used (StepBlockRoll does that).
    #[test]
    fn gored_use_skill_adds_the_die_and_dispatches_blitz() {
        use ffb_model::enums::SkillId;
        let mut game = gored_second_pass(4);
        let mut step = StepInitSelecting::new("end_label".into());
        let _ = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::GoredByTheBull, use_skill: true },
            &mut game, &mut GameRng::new(0));
        let tss = game.field_model.target_selection_state.as_ref().unwrap();
        assert!(tss.get_used_skills().contains(&SkillId::GoredByTheBull));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
        assert!(!game.acting_player.used_skills.contains(&SkillId::GoredByTheBull));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Blitz)))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UseAlternateLabel(false))));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::BlockDefenderId(ref d) if d == "def")));
    }

    /// A 3-dice blitz (ST 4 + 0 vs ST 1) records nothing but still dispatches BLITZ; the agents'
    /// rule answers with the plain block there.
    #[test]
    fn gored_on_a_three_dice_block_records_nothing() {
        use ffb_model::enums::SkillId;
        let mut game = gored_second_pass(1);
        assert_eq!(crate::legal_actions::gored_blitz_block_action(&game, "def", SkillId::GoredByTheBull),
            Action::Block { defender_id: "def".into() });
        let mut step = StepInitSelecting::new("end_label".into());
        let _ = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::GoredByTheBull, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert!(game.field_model.target_selection_state.as_ref().unwrap().get_used_skills().is_empty());
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
        assert!(out.published.iter().any(|p|
            matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::Blitz)))));
    }

    #[test]
    fn gored_rule_uses_the_skill_on_a_one_die_blitz() {
        use ffb_model::enums::SkillId;
        let game = gored_second_pass(4);
        assert_eq!(crate::legal_actions::gored_blitz_block_action(&game, "def", SkillId::GoredByTheBull),
            Action::UseSkill { skill_id: SkillId::GoredByTheBull, use_skill: true });
    }

    #[test]
    fn activate_prone_player_blitz_no_target_suppresses_standup() {
        use ffb_model::enums::{PS_PRONE, PlayerState};
        // A prone Blitz with NO target must NOT stand up: Java resolves the blitz target before the
        // stand-up, so a null-target blitz (BLITZ_TARGET_NONE) ends the turn with the player prone.
        let mut game = make_game();
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE).change_active(true));
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Blitz,
            block_defender_id: None,
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.standing_up, "no-target blitz must not stand the player up");
        assert_eq!(out.action, StepAction::GotoLabel, "no-target blitz force-gotos to the (no-defender) block");
    }

    #[test]
    fn prone_move_activation_sets_current_move_to_stand_up_cost() {
        use ffb_model::enums::{PS_PRONE, PlayerState, PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        // Java StepInitSelecting: a prone (standing_up) player activated for a Move without
        // canStandUpForFree gets current_move = min(MINIMUM_MOVE_TO_STAND_UP=3, MA). The stand-up
        // costs 3 movement, so an MA-4 player can move only 1 more square. Without this the stood-up
        // carrier ran its full MA (3 extra squares), diverging its final position (seed 11 i=237).
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE).change_active(true));
        // NOTE: the acting player must NOT already be "p1" — Java sets standingUp only inside
        // `if (newPlayer != oldPlayer)`, so pre-assigning the same id would make this a re-dispatch.
        game.acting_player.player_id = None;
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Move,
            block_defender_id: None,
        };
        let _ = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(game.acting_player.standing_up, "prone Move activation stands the player up");
        assert_eq!(game.acting_player.current_move, 3, "stand-up costs min(3, MA=4) = 3 movement");
    }

    #[test]
    fn activate_standing_player_blitz_force_gotos() {
        use ffb_model::enums::{PS_STANDING, PlayerState};
        // A standing player's Blitz still force-gotos (skips StandUp) — the fix only changes prone.
        let mut game = make_game();
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitSelecting::new("end_label".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Blitz,
            block_defender_id: None,
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.standing_up);
        assert_eq!(out.action, StepAction::GotoLabel, "standing blitz force-gotos to the block");
    }

    #[test]
    fn activate_player_block_sets_force_goto_on_dispatch() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepInitSelecting::new("end".into());
        let action = Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Block,
            block_defender_id: Some("def".into()),
        };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(step.force_goto_on_dispatch);
        assert_eq!(out.action, StepAction::GotoLabel);
        // Java CLIENT_BLOCK publishes USE_ALTERNATE_LABEL=true (skip the select JUMP_UP/STAND_UP).
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UseAlternateLabel(true))));
    }

    #[test]
    fn use_skill_hail_mary_adds_report() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        use std::collections::HashSet;
        let mut game = make_game();
        // Add a player with ShotToNothing (canGainHailMary property — NOT HailMaryPass,
        // which registers canPassToAnySquare instead; see skill_id.rs properties()).
        game.team_home.players.push(Player {
            id: "hm1".into(), name: "HM".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::ShotToNothing, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.home_playing = true;
        game.acting_player.player_id = Some("hm1".into());
        let mut step = StepInitSelecting::new("end".into());
        step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::ShotToNothing, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(game.report_list.has_report(ReportId::SKILL_USE),
            "expected SKILL_USE report for ShotToNothing (GAIN_HAIL_MARY)");
        // Java: addSkillEnhancements(actingPlayer, skill) — Hail Mary Pass, sourced "Shot to Nothing".
        let p = game.player("hm1").unwrap();
        assert!(p.has_skill(ffb_model::enums::SkillId::HailMaryPass), "Shot to Nothing grants Hail Mary Pass");
        assert!(p.has_active_enhancement("Shot to Nothing"));
    }

    /// KICK_EM_BLOCK + CLIENT_BLOCK(usingChainsaw) on a downed opponent: the acting action is
    /// KICK_EM_BLOCK (StepInitBlocking marks the skill used off `isKickingDowned`), the dispatch
    /// is BLOCK and the block carries USING_CHAINSAW (KickEmBlockLogicModule).
    #[test]
    fn kick_em_block_declaration_dispatches_a_chainsaw_block() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING, PS_PRONE, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "n1".into(), name: "N".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Star, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Chainsaw),
                SkillWithValue::new(SkillId::KickEmWhileTheyReDown)],
            ..Default::default()
        });
        game.team_away.players.push(Player {
            id: "a1".into(), name: "A".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("n1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("n1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate("a1", FieldCoordinate::new(11, 7));
        game.field_model.set_player_state("a1", PlayerState::new(PS_PRONE).change_active(true));
        game.home_playing = true;
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "n1".into(),
            player_action: PlayerActionChoice::KickEmBlock,
            block_defender_id: Some("a1".into()),
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::KickEmBlock));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Block));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(true))),
            "the CLIENT_BLOCK carries usingChainsaw, got {:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(d) if d == "a1")));
    }

    /// Java StepInitSelecting :128-133 with PlayerAction.forceDispatch (:71) true for
    /// KICK_EM_BLITZ: the GUI's ACTING_PLAYER(KICK_EM_BLITZ) keeps that acting action and
    /// dispatches it raw (StepEndSelecting :384-391 pushes the BlitzMove sequence), not the
    /// BLITZ_SELECT a plain Blitz declaration opens.
    #[test]
    fn kick_em_blitz_declaration_force_dispatches_kick_em_blitz() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "n1".into(), name: "N".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Star, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::KickEmWhileTheyReDown)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("n1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("n1", PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = true;
        let mut step = StepInitSelecting::new("end".into());
        step.handle_command(&Action::ActivatePlayer {
            player_id: "n1".into(),
            player_action: PlayerActionChoice::KickEmBlitz,
            block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::KickEmBlitz));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::KickEmBlitz));
        assert!(step.force_goto_on_dispatch);
    }

    /// A chomped (pinned) Vampire that can gaze, declaring MOVE: Java's StepEndSelecting (:287-291)
    /// turns the MOVE dispatch for that player into a Select wait and the coach deselects (the
    /// cert18 star-view hang, vampire v chaos_ogre seed 1048385). The folded declaration ends the
    /// action at once instead of dispatching a MOVE that start() would re-dispatch forever.
    #[test]
    fn a_chomped_gazer_declaring_move_ends_the_action() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "v1".into(), name: "V".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 4, agility: 2, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::HypnoticGaze)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("v1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("v1",
            PlayerState::new(PS_STANDING).change_active(true).change_chomped(true));
        game.home_playing = true;
        let mut step = StepInitSelecting::new("end".into());
        // The declaration parks (R9.1 round 3, StepInitSelecting :131-138, :466-485) ...
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "v1".into(), player_action: PlayerActionChoice::Move, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.published.is_empty(), "{:?}", out.published);
        // ... and whatever CLIENT_MOVE follows ends the action instead of dispatching the MOVE.
        let out = step.handle_command(&Action::Move { path: vec![FieldCoordinate::new(11, 7)] },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "{:?}", out.published);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(_)))),
            "no MOVE dispatch: {:?}", out.published);
    }

    /// GUI audit item 7. Java StepInitSelecting CLIENT_ACTING_PLAYER (:119-139) with
    /// HAIL_MARY_BOMB: not `isBomb` (PlayerAction :91-93), so `passState.reset()` clears the
    /// bombardier the THROW_BOMB declaration set; the action changes and nothing dispatches. The
    /// CLIENT_PASS that follows (:268-271) dispatches HAIL_MARY_BOMB itself, not PASS.
    #[test]
    fn a_hail_mary_bomb_declaration_waits_for_the_pass_and_dispatches_itself() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        for (choice, action) in [
            (PlayerActionChoice::HailMaryBombDeclare, PlayerAction::HailMaryBomb),
            (PlayerActionChoice::HailMaryPassDeclare, PlayerAction::HailMaryPass),
        ] {
            let mut game = make_game();
            game.team_home.players.push(Player {
                id: "b1".into(), name: "B".into(), nr: 1, position_id: "pos".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
                ..Default::default()
            });
            game.field_model.set_player_coordinate("b1", FieldCoordinate::new(10, 7));
            game.field_model.set_player_state("b1", PlayerState::new(PS_STANDING).change_active(true));
            game.home_playing = true;
            let mut step = StepInitSelecting::new("end".into());
            step.handle_command(&Action::ActivatePlayer {
                player_id: "b1".into(), player_action: PlayerActionChoice::ThrowBombDeclare, block_defender_id: None,
            }, &mut game, &mut GameRng::new(0));
            assert_eq!(game.original_bombardier.as_deref(), Some("b1"));
            let out = step.handle_command(&Action::ActivatePlayer {
                player_id: "b1".into(), player_action: choice, block_defender_id: None,
            }, &mut game, &mut GameRng::new(0));
            assert_eq!(game.acting_player.player_action, Some(action), "{choice:?}");
            assert_eq!(game.original_bombardier, None, "{choice:?}: passState.reset()");
            assert_eq!(step.dispatch_player_action, None, "{choice:?}");
            assert!(matches!(out.prompt, Some(AgentPrompt::BombRethrow { .. })), "{choice:?} waits for CLIENT_PASS");
            let out = step.handle_command(&Action::Pass { coord: FieldCoordinate::new(20, 7) }, &mut game, &mut GameRng::new(0));
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(a)) if *a == action)),
                "{choice:?}: CLIENT_PASS dispatches the acting action");
            assert_eq!(game.acting_player.player_action, Some(action));
        }
    }

    /// R5.1b. Java StepInitSelecting: the GUI's CLIENT_ACTING_PLAYER(THROW_KEG) (:119-139, not
    /// forceDispatch) changes the action and dispatches nothing -- the player stays declared --
    /// and CLIENT_THROW_KEG (:430-434) publishes TARGET_PLAYER_ID and dispatches THROW_KEG. Before
    /// this the target-less declaration ended the action at once.
    #[test]
    fn a_keg_declared_alone_waits_for_the_throw_keg_command() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "k1".into(), name: "K".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Star, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("k1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("k1", PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = true;
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::ActivatePlayer {
            player_id: "k1".into(), player_action: PlayerActionChoice::ThrowKegDeclare, block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::ThrowKeg));
        assert_eq!(step.dispatch_player_action, None);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "the declaration alone must not end the action");
        let out = step.handle_command(&Action::ThrowKegAt { player_id: Some("away_1".into()) },
            &mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(PlayerAction::ThrowKeg)))),
            "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::TargetPlayerId(Some(t)) if t == "away_1")),
            "{:?}", out.published);
    }

    /// A GUI declaration on p1 at (10,7); returns the step parked after it.
    fn declared(pa: PlayerAction) -> (Game, StepInitSelecting, StepOutcome) {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::DeclarePlayer {
            player_id: "p1".into(), player_action: pa, jumping: false,
        }, &mut game, &mut GameRng::new(0));
        (game, step, out)
    }

    /// Java bb2025 StepInitSelecting :107-142: the CLIENT_ACTING_PLAYER declaration never touches
    /// `game.defenderId` (changePlayerAction / UtilActingPlayer.changeActingPlayer neither). A
    /// pass blocker declared after a pass keeps the defender the pass set (FUMBBL 1965764 cmd 656).
    #[test]
    fn a_gui_declaration_keeps_the_game_defender() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        game.defender_id = Some("away_1".into());
        let mut step = StepInitSelecting::new("end".into());
        step.handle_command(&Action::DeclarePlayer {
            player_id: "p1".into(), player_action: PlayerAction::Move, jumping: false,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.defender_id.as_deref(), Some("away_1"));
    }

    fn dispatches(out: &StepOutcome, pa: PlayerAction) -> bool {
        out.published.iter().any(|p| matches!(p, StepParameter::DispatchPlayerAction(Some(a)) if *a == pa))
    }

    /// Java bb2025 StepEndFouling :97-102 pushes the Select sequence with MOVE for a
    /// canMoveAfterFoul player whether or not he fouled (a deselect at StepInitFouling ends the
    /// foul with no victim); Java's StepInitSelecting keeps him acting. Rust's `acted` gate
    /// (has_moved) handed the activation away (FUMBBL 1963638 tape command 243).
    /// Java's start (:446-452) only waits there: no dispatch until the coach's CLIENT_MOVE
    /// (:195-205), which then dispatches MOVE with the path (bc RED s1245977: Rust dispatched at
    /// once and had StepInitMoving on the stack where Java waits in StepInitSelecting).
    #[test]
    fn the_move_after_foul_continuation_keeps_an_unfouled_player_acting() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        crate::step::util_server_steps::change_player_action(&mut game, "p1", PlayerAction::Move, false);
        game.acting_player.has_moved = true;
        game.acting_player.move_after_foul = true;
        let mut step = StepInitSelecting::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
        assert_eq!(out.action, StepAction::Continue, "Java waits for the coach");
        assert!(!dispatches(&out, PlayerAction::Move), "{:?}", out.published);
        assert!(matches!(out.prompt, Some(AgentPrompt::Move { .. })), "{:?}", out.prompt);
        assert!(!game.acting_player.move_after_foul, "consumed by the start it was set for");
        let path = vec![FieldCoordinate::new(11, 7)];
        let out = step.handle_command(&Action::Move { path: path.clone() }, &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Move), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(s) if *s == path)));
    }

    /// The `acted` gate (see `start_after_blitz_continuation`): an acting player who has acted
    /// (here `has_blocked`, Java `hasActed()` :461-464) at a Select sequence's start is retired, as
    /// the parity client's phase 1 (`ParityRunner.java` :777-779) picks the next player once
    /// Java's `StepEndFeeding` (:125) has cleared him: recorded, cleared, ActivatePlayer asked.
    #[test]
    fn the_acted_gate_retires_a_player_who_has_acted() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        crate::step::util_server_steps::change_player_action(&mut game, "p1", PlayerAction::Block, false);
        game.acting_player.has_blocked = true;
        let out = StepInitSelecting::new("end".into()).start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.player_id.is_none());
        assert!(game.turn_data().acted_player_ids.contains(&"p1".to_string()));
        assert!(matches!(out.prompt, Some(AgentPrompt::ActivatePlayer { .. })));
        assert!(out.published.is_empty(), "Java's start publishes nothing");
    }

    /// `Game::folded_blitz_target` (Rust-only, U6.3): Java's StepSelectBlitzTarget sets only the
    /// TargetSelectionState (bb2025 `StepSelectBlitzTarget.java`, no `setDefenderId`), and the
    /// defender reaches the blitz through the client's CLIENT_BLOCK at this step (:229-246,
    /// `BLOCK_DEFENDER_ID` + dispatch BLITZ because `targetSelectionState != null`). The channel
    /// carries the selected target to that dispatch for the agents' folded path, is taken by it
    /// (once), and names the same player the CLIENT_BLOCK does (the Java client blocks only the
    /// selected target, `BlitzLogicModule`).
    #[test]
    fn the_blitz_dispatch_takes_the_folded_target_once() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        crate::step::util_server_steps::change_player_action(&mut game, "p1", PlayerAction::BlitzMove, false);
        let mut ts = ffb_model::model::target_selection_state::TargetSelectionState::new("a1".to_string());
        ts.select();
        game.field_model.target_selection_state = Some(ts);
        game.folded_blitz_target = Some("a1".into());
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::Block { defender_id: "a1".into() }, &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Blitz), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(d) if d == "a1")));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(d) if d != "a1")));
        assert!(game.folded_blitz_target.is_none(), "taken by the dispatch");
        assert_eq!(game.defender_id, None, "Java sets no game defender before StepInitBlocking");
    }

    /// The `acted` gate's other side: a MOVE player who has not acted (Java `hasActed()` false) is
    /// continued, as the parity client's phase 2 (`ParityRunner.java` :1204-1220) sends his move;
    /// the dispatch is the one Java's CLIENT_MOVE arm (:195-205) sets.
    #[test]
    fn the_acted_gate_continues_an_unacted_move() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(10, 7));
        crate::step::util_server_steps::change_player_action(&mut game, "p1", PlayerAction::Move, false);
        let out = StepInitSelecting::new("end".into()).start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
        assert!(dispatches(&out, PlayerAction::Move), "{:?}", out.published);
    }

    /// Java bb2025 StepInitSelecting CLIENT_ACTING_PLAYER ends in EXECUTE_STEP (:142), and
    /// executeStep's first branch (:457-462) ends the turn when a timeout was enforced
    /// (AbstractStep.handleIllegalProcedure on the opponent's CLIENT_ILLEGAL_PROCEDURE). FUMBBL
    /// 1963659 cmd 292: Rust parked the MOVE and the away turn went on.
    #[test]
    fn a_declaration_after_an_enforced_timeout_ends_the_turn() {
        let mut game = make_game();
        game.field_model.set_player_coordinate("p1", ffb_model::types::FieldCoordinate::new(10, 7));
        game.timeout_enforced = true;
        let mut step = StepInitSelecting::new("end".into());
        let out = step.handle_command(&Action::DeclarePlayer {
            player_id: "p1".into(), player_action: PlayerAction::Move, jumping: false,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    /// GUI audit item 5. Java bb2025 StepInitSelecting CLIENT_ACTING_PLAYER (:107-142) changes the
    /// action and dispatches nothing for an action that is not forceDispatch; executeStep
    /// (:479-486) then parks. Every declaration the GUI parks behaves this way, PASS and
    /// HAND_OVER included (the folded form with no receiver ends the action instead).
    #[test]
    fn a_gui_declaration_parks_without_dispatching() {
        for pa in [PlayerAction::Move, PlayerAction::Block, PlayerAction::Foul, PlayerAction::FoulMove,
                   PlayerAction::Pass, PlayerAction::PassMove, PlayerAction::HandOver,
                   PlayerAction::HandOverMove, PlayerAction::Gaze, PlayerAction::GazeMove,
                   PlayerAction::PuntMove] {
            let (game, step, out) = declared(pa);
            assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"), "{pa:?}");
            assert_eq!(game.acting_player.player_action, Some(pa), "{pa:?}");
            assert_eq!(step.dispatch_player_action, None, "{pa:?}");
            assert!(out.published.is_empty(), "{pa:?}: {:?}", out.published);
            // the agents see a parked MOVE as the move window, the rest as the activation window
            if pa == PlayerAction::Move {
                assert!(matches!(out.prompt, Some(AgentPrompt::Move { .. })), "{pa:?} parks");
            } else {
                assert!(matches!(out.prompt, Some(AgentPrompt::ActivatePlayer { .. })), "{pa:?} parks");
            }
        }
    }

    /// Java bb2025 StepInitSelecting CLIENT_THROW_TEAM_MATE (:290-311): a parked
    /// THROW_TEAM_MATE_MOVE takes the GUI's throw command in this step: THROWN_PLAYER_ID and
    /// IS_KICKED_PLAYER are published, the action becomes THROW_TEAM_MATE and is dispatched
    /// (FUMBBL 1964184 tape command 177).
    #[test]
    fn a_parked_throw_team_mate_move_takes_the_throw_command() {
        let (mut game, mut step, _) = declared(PlayerAction::ThrowTeamMateMove);
        let out = step.handle_command(&Action::ThrowTeamMateCommand {
            thrown_player_id: Some("p2".into()), target_coordinate: None, kicked: false,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::ThrowTeamMate));
        // :290-308 sets no defender; StepInitThrowTeamMate does, after the Really Stupid / Bone
        // Head check (FUMBBL 1964394 tape command 696: a failed Really Stupid waits for its
        // re-roll with no defender in Java).
        assert_eq!(game.defender_id, None);
        assert!(dispatches(&out, PlayerAction::ThrowTeamMate), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerId(Some(t)) if t == "p2")),
            "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::IsKickedPlayer(false))),
            "{:?}", out.published);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "the throw must not end the action: {:?}", out.published);
    }

    /// Java bb2025 StepInitSelecting CLIENT_THROW_TEAM_MATE (:290-311) has no thrown-player
    /// condition: with the acting player and `!isTtmUsed() || isKicked()` it publishes
    /// THROWN_PLAYER_ID (here null), IS_KICKED_PLAYER and the square if any (:294-302), changes
    /// the action and dispatches it; executeStep (:466-477) dispatches because the acting player
    /// and its action are set. StepInitThrowTeamMate (:151) then waits for the thrown player.
    /// A GUI field click with the action THROW_TEAM_MATE sends exactly this
    /// (ThrowTeamMateLogicModule.fieldInteraction :58-59). Rust deselected it after c1a6d5c8a
    /// (no stale `game.defender_id` any more); a kick (:303) the same.
    #[test]
    fn a_throw_team_mate_command_without_a_thrown_player_still_dispatches() {
        use ffb_model::types::FieldCoordinate;
        for (kicked, pa) in [(false, PlayerAction::ThrowTeamMate), (true, PlayerAction::KickTeamMate)] {
            let (mut game, mut step, _) = declared(if kicked { PlayerAction::KickTeamMateMove } else { PlayerAction::ThrowTeamMateMove });
            game.home_playing = true;
            let out = step.handle_command(&Action::ThrowTeamMateCommand {
                thrown_player_id: None, target_coordinate: Some(FieldCoordinate::new(14, 7)), kicked,
            }, &mut game, &mut GameRng::new(0));
            assert!(dispatches(&out, pa), "{:?}", out.published);
            assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
                "no deselect: {:?}", out.published);
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerId(None))), "{:?}", out.published);
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::IsKickedPlayer(k) if *k == kicked)));
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::TargetCoordinate(c) if *c == FieldCoordinate::new(14, 7))));
            assert_eq!(game.acting_player.player_action, Some(pa));
            assert_eq!(game.defender_id, None, ":290-311 sets no defender");
        }
    }

    /// Java :132-135: a forceDispatch declaration (PUNT, FORGO, FURIOUS_OUTBURST) dispatches itself.
    #[test]
    fn a_force_dispatch_declaration_dispatches_at_once() {
        let (game, step, out) = declared(PlayerAction::Punt);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Punt));
        assert_eq!(step.dispatch_player_action, Some(PlayerAction::Punt));
        assert!(dispatches(&out, PlayerAction::Punt), "{:?}", out.published);
    }

    /// Java :195-205: CLIENT_MOVE dispatches MOVE for the parked player and leaves a *_MOVE
    /// declaration as it is.
    #[test]
    fn a_parked_declaration_dispatches_move_on_the_move_command() {
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut step, _) = declared(PlayerAction::PassMove);
        let out = step.handle_command(&Action::Move { path: vec![FieldCoordinate::new(11, 7)] },
            &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Move), "{:?}", out.published);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::PassMove));
    }

    /// Java :347-378: the declare-then-use-skill specials. A parked MOVE followed by
    /// CLIENT_USE_SKILL(Treacherous, canStabTeamMateForBall) dispatches TREACHEROUS.
    #[test]
    fn a_parked_declaration_takes_a_special_skill() {
        use ffb_model::enums::SkillId;
        let (mut game, mut step, _) = declared(PlayerAction::Move);
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Treacherous, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Treacherous), "{:?}", out.published);
    }

    /// U9.3: u14head bb2025 StepInitSelecting.java:475-483: CLIENT_USE_SKILL with a
    /// canCarryPartner skill (I'll Carry You) pushes a Select sequence (`SequenceParams(gameState,
    /// true)`) and the IllCarryYou sequence (generator/bb2025/IllCarryYou.java:18-19) on top of it,
    /// NEXT_STEP; :489-492 declining it publishes END_PLAYER_ACTION. 3.2.0 has no such arm.
    #[test]
    fn using_ill_carry_you_pushes_select_and_its_sequence_from_the_switch_on() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::server_revision::ServerRevision;
        let (mut game, mut step, _) = declared(PlayerAction::Move);
        game.server_revision = ServerRevision::at("u14head").unwrap();
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::IllCarryYou, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 2, "select + ill carry you sequences");
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting, "Select is pushed first, so it runs after");
        assert_eq!(out.pushes[1].len(), 1);
        assert_eq!(out.pushes[1][0].step_id, StepId::IllCarryYou);

        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::IllCarryYou, use_skill: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));

        game.server_revision = ServerRevision::base();
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::IllCarryYou, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert!(!out.pushes.iter().flatten().any(|s| s.step_id == StepId::IllCarryYou), "3.2.0 pushes nothing");
    }

    /// Java :425-428: CLIENT_USE_TEAM_MATES_WISDOM dispatches WISDOM_OF_THE_WHITE_DWARF with
    /// forceGotoOnDispatch and does not change the declared action (here BLOCK).
    #[test]
    fn team_mates_wisdom_dispatches_from_a_parked_declaration() {
        let (mut game, mut step, _) = declared(PlayerAction::Block);
        let out = step.handle_command(&Action::UseTeamMatesWisdom, &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::WisdomOfTheWhiteDwarf), "{:?}", out.published);
        assert!(step.force_goto_on_dispatch);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Block));
    }

    /// Java :218-227: CLIENT_FOUL publishes FOUL_DEFENDER_ID and USING_CHAINSAW and dispatches
    /// FOUL; with the team's foul already used (and no allowsAdditionalFoul) it is ignored.
    #[test]
    fn a_parked_foul_takes_the_foul_command_once_per_turn() {
        let (mut game, mut step, _) = declared(PlayerAction::FoulMove);
        let out = step.handle_command(&Action::FoulWithChainsaw { target_id: "a1".into() },
            &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Foul), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::FoulDefenderId(d) if d == "a1")));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(true))));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Foul));

        let (mut game, mut step, _) = declared(PlayerAction::Foul);
        game.turn_data_home.foul_used = true;
        let out = step.handle_command(&Action::Foul { target_id: "a1".into() }, &mut game, &mut GameRng::new(0));
        assert!(!dispatches(&out, PlayerAction::Foul), "{:?}", out.published);
        assert_eq!(step.dispatch_player_action, None);
    }

    /// Java :247-254: CLIENT_GAZE publishes GAZE_VICTIM_ID, changes the action to GAZE, dispatches.
    #[test]
    fn a_parked_gaze_takes_the_gaze_command() {
        let (mut game, mut step, _) = declared(PlayerAction::GazeMove);
        let out = step.handle_command(&Action::HypnoticGaze { target_id: "a1".into() },
            &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Gaze), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::GazeVictimId(Some(d)) if d == "a1")));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Gaze));
    }

    /// Java :229-246: CLIENT_BLOCK carries its five flags into the dispatch.
    #[test]
    fn a_parked_block_carries_the_block_kind_flags() {
        let (mut game, mut step, _) = declared(PlayerAction::Block);
        let out = step.handle_command(&Action::BlockKind {
            defender_id: "a1".into(), using_stab: false, using_chainsaw: false,
            using_vomit: true, using_breathe_fire: false, using_chomp: false,
        }, &mut game, &mut GameRng::new(0));
        assert!(dispatches(&out, PlayerAction::Block), "{:?}", out.published);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingVomit(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingStab(false))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(d) if d == "a1")));
    }

    /// The SHOT_TO_NOTHING declaration is the client's ActingPlayer(PASS_MOVE) +
    /// UseSkill(canGainHailMary) pair: the acting action stays PASS_MOVE and the player gains
    /// Hail Mary Pass with the GAIN_HAIL_MARY report.
    #[test]
    fn shot_to_nothing_declaration_is_pass_move_plus_use_skill() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "g1".into(), name: "G".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Star, gender: PlayerGender::Female,
            movement: 7, strength: 2, agility: 2, passing: 2, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::ShotToNothing)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("g1", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("g1", PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = true;
        let mut step = StepInitSelecting::new("end".into());
        step.handle_command(&Action::ActivatePlayer {
            player_id: "g1".into(),
            player_action: PlayerActionChoice::ShotToNothing,
            block_defender_id: None,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::PassMove));
        let p = game.player("g1").unwrap();
        assert!(p.has_skill(SkillId::HailMaryPass));
        let gains = game.report_list.get_reports().iter().filter(|r| {
            r.get_id() == ffb_model::report::report_id::ReportId::SKILL_USE
        }).count();
        assert_eq!(gains, 1, "one GAIN_HAIL_MARY skill-use report");
    }

    /// `checkForStaller` DETECTS a staller and raises the flag; it does not react to a flag that
    /// is already up.
    ///
    /// This test previously asserted the opposite — it set `game.stalling = true` and expected a
    /// report — which is what the Rust code did and Java does not. Java's guard is
    /// `!gameState.isStalling() && isConsideredStalling()`, and the body ENDS with
    /// `gameState.stallingDetected()`. With the condition inverted the flag was never raised, so
    /// `StepStallingPlayer` (a faithful port that reads exactly that flag) could never roll, and
    /// the whole BB2025 stalling rule was dead.
    #[test]
    fn check_for_staller_raises_the_flag_for_a_lone_carrier() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        game.options.set("enableStallingCheck", "true");
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "p1".into(), name: "P1".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        // A lone carrier with nobody near him and a clear run at the away endzone: stalling.
        // WITHIN his movement -- Java's `hasOpenPathToEndzone` asks the pathfinder for a route of
        // at most MA squares (`getShortestPath(..., player, 0)`), so "open path" means he could
        // score THIS turn and chose not to. From (5,5) the endzone is 20 squares away and no
        // carrier is ever stalling.
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(20, 7));
        game.field_model
            .set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(20, 7));
        game.field_model.ball_in_play = true;
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.forgone = false;

        assert!(!game.stalling, "the flag starts down");
        StepInitSelecting::check_for_staller(&mut game);
        assert!(game.stalling, "detecting a staller must RAISE the flag");
        assert!(game.report_list.has_report(ReportId::STALLER_DETECTED));

        // Already flagged: Java's `!isStalling()` guard makes a second call a no-op.
        let reports_before = game.report_list.size();
        StepInitSelecting::check_for_staller(&mut game);
        assert_eq!(game.report_list.size(), reports_before,
            "a second call must not re-report while the flag is up");

        // The option off is the other half of Java's guard.
        let mut off = make_game();
        off.home_playing = true;
        off.acting_player.player_id = Some("p1".into());
        // explicitly off: an unset option reads the factory default, true (GameOptionFactory :268)
        off.options.set("enableStallingCheck", "false");
        StepInitSelecting::check_for_staller(&mut off);
        assert!(!off.stalling, "with enableStallingCheck off nothing is detected");
    }

    /// Java: a GAZE_MOVE declaration is a CLIENT_ACTING_PLAYER (`checkForStaller()`), and the
    /// deselect that follows a gaze with no victim calls `resetStalling()`: the report stays,
    /// the flag goes down.
    #[test]
    fn a_gaze_without_a_victim_still_reports_the_staller() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        game.options.set("enableStallingCheck", "true");
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "p1".into(), name: "P1".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(20, 7));
        game.field_model
            .set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(20, 7));
        game.field_model.ball_in_play = true;

        let mut step = StepInitSelecting::new(String::new());
        let mut rng = GameRng::new(1);
        step.handle_command(
            &Action::ActivatePlayer {
                player_id: "p1".into(),
                player_action: PlayerActionChoice::HypnoticGaze,
                block_defender_id: None,
            },
            &mut game,
            &mut rng,
        );
        assert!(game.report_list.has_report(ReportId::STALLER_DETECTED));
        assert!(!game.stalling, "the deselect resets the flag");
    }

    /// Java bb2025 StepInitSelecting.java:174, :182, :186: each of the three arms of the
    /// deselect (CLIENT_ACTING_PLAYER with no player) calls `getGameState().resetStalling()`.
    /// A Throw Team-Mate declared by a staller with no team-mate to throw is given up that way:
    /// the staller is reported at the declaration (`checkForStaller()`), and the flag is down
    /// afterwards, so no throwAtStallingPlayer roll follows.
    #[test]
    fn a_throw_team_mate_without_a_team_mate_resets_stalling() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        game.options.set("enableStallingCheck", "true");
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "p1".into(), name: "P1".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(20, 7));
        game.field_model
            .set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(20, 7));
        game.field_model.ball_in_play = true;

        let mut step = StepInitSelecting::new(String::new());
        let out = step.handle_command(
            &Action::ActivatePlayer {
                player_id: "p1".into(),
                player_action: PlayerActionChoice::ThrowTeamMate,
                block_defender_id: None,
            },
            &mut game,
            &mut GameRng::new(1),
        );
        assert!(game.report_list.has_report(ReportId::STALLER_DETECTED), "reported at the declaration");
        assert!(!game.stalling, "the deselect resets the flag");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    /// Java bb2025 StepInitSelecting.java:207-216: CLIENT_BLITZ_MOVE publishes MOVE_START (the
    /// acting player's square) and MOVE_STACK and dispatches BLITZ_MOVE; an empty path fails
    /// `isValidMove` (UtilServerPlayerMove.java:55-58) and the command is dropped.
    #[test]
    fn blitz_move_command_dispatches_blitz_move_with_start_and_stack() {
        use ffb_model::types::FieldCoordinate;
        for path in [vec![], vec![FieldCoordinate::new(6, 5)]] {
            let mut game = make_game();
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::BlitzMove);
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            let mut step = StepInitSelecting::new(String::new());
            let out = step.handle_command(&Action::BlitzMove { path: path.clone() }, &mut game, &mut GameRng::new(0));
            if path.is_empty() {
                assert_eq!(step.dispatch_player_action, None, "an empty CLIENT_BLITZ_MOVE is dropped");
                assert!(!out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(_))));
                continue;
            }
            assert_eq!(step.dispatch_player_action, Some(PlayerAction::BlitzMove), "path {path:?}");
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStack(s) if *s == path)));
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::MoveStart(c) if *c == FieldCoordinate::new(5, 5))));
        }
    }

    #[test]
    fn pac_to_player_action_all_variants() {
        assert_eq!(pac_to_player_action(PlayerActionChoice::Move), PlayerAction::Move);
        assert_eq!(pac_to_player_action(PlayerActionChoice::Block), PlayerAction::Block);
        assert_eq!(pac_to_player_action(PlayerActionChoice::Foul), PlayerAction::Foul);
        assert_eq!(pac_to_player_action(PlayerActionChoice::HandOff), PlayerAction::HandOver);
    }
}
