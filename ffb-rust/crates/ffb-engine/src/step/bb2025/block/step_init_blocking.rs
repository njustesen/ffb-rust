use ffb_model::types::FieldCoordinate;
use ffb_model::enums::{PlayerAction, PlayerState, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepInitBlocking.
/// Initializes the block sequence: sets defender, marks skills used, publishes OldDefenderState.
pub struct StepInitBlocking {
    pub goto_label_on_end: String,
    pub block_defender_id: Option<String>,
    pub using_stab: bool,
    pub using_chainsaw: bool,
    pub using_vomit: bool,
    pub using_breathe_fire: bool,
    pub using_chomp: bool,
    pub multi_block_defender_id: Option<String>,
    pub end_turn: bool,
    pub end_player_action: bool,
    pub ask_for_block_kind: bool,
    pub publish_defender: bool,
}

impl StepInitBlocking {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            block_defender_id: None,
            using_stab: false,
            using_chainsaw: false,
            using_vomit: false,
            using_breathe_fire: false,
            using_chomp: false,
            multi_block_defender_id: None,
            end_turn: false,
            end_player_action: false,
            ask_for_block_kind: false,
            publish_defender: false,
        }
    }
}

impl Step for StepInitBlocking {
    fn id(&self) -> StepId { StepId::InitBlocking }

    /// Java `toJsonValue` (bb2025/block/StepInitBlocking.java:249-264). Every flag is a primitive
    /// boolean, so all twelve keys are always written; the ids are Strings (null when unset).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("blockDefenderId".into(), self.block_defender_id.as_deref().into());
        obj.insert("usingStab".into(), self.using_stab.into());
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
        obj.insert("multiBlockDefenderId".into(), self.multi_block_defender_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("usingVomit".into(), self.using_vomit.into());
        obj.insert("askForBlockKind".into(), self.ask_for_block_kind.into());
        obj.insert("publishDefender".into(), self.publish_defender.into());
        obj.insert("usingBreatheFire".into(), self.using_breathe_fire.into());
        obj.insert("usingChomp".into(), self.using_chomp.into());
    }

    /// Java `initFrom` (bb2025/block/StepInitBlocking.java:267-283).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.block_defender_id = j.opt_str("blockDefenderId");
        self.using_stab = j.bool("usingStab");
        self.using_chainsaw = j.bool("usingChainsaw");
        self.multi_block_defender_id = j.opt_str("multiBlockDefenderId");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.using_vomit = j.bool("usingVomit");
        self.ask_for_block_kind = j.bool("askForBlockKind");
        self.publish_defender = j.bool("publishDefender");
        self.using_breathe_fire = j.bool("usingBreatheFire");
        self.using_chomp = j.bool("usingChomp");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Upstream dbf7c0891 (§U1.5 BLOCK_COMMAND_VALIDATOR) :137: CLIENT_BLOCK naming the
        // acting player is unhandled.
        if crate::step::block_command_validator::BlockCommandValidator::refuses(game, action) {
            return StepOutcome::cont();
        }
        match action {
            Action::EndTurn => {
                self.end_turn = true;
            }
            Action::Block { defender_id } => {
                // If multiBlockDefenderId is set and matches this defender, skip (Java: don't override)
                let is_multi_block_same = self.multi_block_defender_id.as_deref() == Some(defender_id.as_str());
                if !is_multi_block_same {
                    self.block_defender_id = Some(defender_id.clone());
                    self.using_stab = false;
                    self.using_chainsaw = false;
                    self.using_vomit = false;
                    self.using_breathe_fire = false;
                    self.using_chomp = false;
                }
            }
            // Java CLIENT_BLOCK :132-145: the defender and the five block-kind flags.
            Action::BlockKind { defender_id, using_stab, using_chainsaw, using_vomit, using_breathe_fire, using_chomp } => {
                let is_multi_block_same = self.multi_block_defender_id.as_deref() == Some(defender_id.as_str());
                if !is_multi_block_same {
                    self.block_defender_id = Some(defender_id.clone());
                    self.using_stab = *using_stab;
                    self.using_chainsaw = *using_chainsaw;
                    self.using_vomit = *using_vomit;
                    self.using_breathe_fire = *using_breathe_fire;
                    self.using_chomp = *using_chomp;
                }
            }
            // Java CLIENT_ACTING_PLAYER :166-175: with a player id `changePlayerAction(id,
            // action, isJumping())`, without one `fEndPlayerAction = true`; EXECUTE_STEP both ways.
            Action::ChangePlayerAction { player_id, player_action, jumping } => {
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT) :171-176: SKIP_STEP when the
                // action is not available this turn.
                if !crate::util::turn_action_limit_service::TurnActionLimitService::allows(game, Some(player_id), Some(*player_action)) {
                    return StepOutcome::cont();
                }
                crate::step::util_server_steps::change_player_action(game, player_id, *player_action, *jumping);
            }
            Action::EndPlayerAction => {
                self.end_player_action = true;
            }
            Action::Stab { defender_id } => {
                self.block_defender_id = Some(defender_id.clone());
                self.using_stab = true;
                self.using_chainsaw = false;
                self.using_vomit = false;
                self.using_breathe_fire = false;
                self.using_chomp = false;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::BlockDefenderId(v) => { self.block_defender_id = Some(v.clone()); true }
            StepParameter::UsingStab(v) => { self.using_stab = *v; true }
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; true }
            StepParameter::UsingVomit(v) => { self.using_vomit = *v; true }
            StepParameter::UsingBreatheFire(v) => { self.using_breathe_fire = *v; true }
            StepParameter::UsingChomp(v) => { self.using_chomp = *v; true }
            // Java init(): MULTI_BLOCK_DEFENDER_ID, ASK_FOR_BLOCK_KIND, PUBLISH_DEFENDER
            StepParameter::MultiBlockDefenderId(v) => { self.multi_block_defender_id = v.clone(); true }
            StepParameter::AskForBlockKind(v) => { self.ask_for_block_kind = *v; true }
            StepParameter::PublishDefender(v) => { self.publish_defender = *v; true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }
}

impl StepInitBlocking {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let label = self.goto_label_on_end.clone();

        // If coming back from SELECT_BLOCK_KIND, restore the last turn mode
        // Java `game.setTurnMode(game.getLastTurnMode())`: the setter records SELECT_BLOCK_KIND
        // as the new last mode.
        if game.turn_mode == TurnMode::SelectBlockKind {
            let restored = game.last_turn_mode.unwrap_or(TurnMode::Regular);
            if restored != TurnMode::SelectBlockKind {
                game.set_turn_mode(restored);
                game.last_turn_mode = Some(TurnMode::SelectBlockKind);
            }
        }

        if self.end_turn {
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CheckForgo(true));
        }
        if self.end_player_action {
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndPlayerAction(true));
        }

        let action_is_move = matches!(
            game.acting_player.player_action,
            Some(PlayerAction::Move) | Some(PlayerAction::BlitzMove)
        );
        if game.acting_player.suffering_blood_lust && action_is_move {
            return StepOutcome::goto(&label);
        }

        let defender_id = match self.block_defender_id.clone() {
            Some(id) => id,
            None => {
                // A Blitz declared with no valid block target: the turn-start eligibility snapshot
                // offered BLITZ, but by activation the only adjacent opponent had been knocked prone
                // (no standing target left, and the blitzer isn't adjacent to anyone blockable). Java's
                // SelectBlitzTarget prompts the agent, which returns EndTurn on a null target
                // (BLITZ_TARGET_NONE); Rust auto-resolves the target and would otherwise wait forever
                // for a CLIENT_BLOCK that never comes. The player has already stood up via the Select
                // StandUp, so just end the turn here to match Java. Restricted to blitz actions so the
                // interactive "wait for the block command" path (plain Block) is unaffected.
                let is_blitzing = game.acting_player.player_action
                    .map(|a| a.is_blitzing())
                    .unwrap_or(false);
                if is_blitzing {
                    return StepOutcome::goto(&label)
                        .publish(StepParameter::EndTurn(true))
                        .publish(StepParameter::CheckForgo(true));
                }
                // A plain BLOCK with no block_defender_id. Two cases, distinguished by whether any
                // blockable target actually exists:
                //   * No adjacent blockable opponent (the turn-start eligibility snapshot offered
                //     BLOCK, but the only adjacent opponent has since moved/been knocked away): Java's
                //     ParityRunner.sendBlockAction DESELECTS — ClientCommandActingPlayer(null), which
                //     StepInitBlocking turns into END_PLAYER_ACTION (NOT EndTurn; that is the separate
                //     blitz BLITZ_TARGET_NONE path above). Deselect here to match, instead of stalling
                //     on cont() forever (the headless runner breaks on the promptless wait — seed 30
                //     i=154).
                //   * A blockable target does exist but no defender has been chosen yet: this is the
                //     interactive GUI path — keep waiting for the CLIENT_BLOCK command.
                let side = if game.home_playing { crate::legal_actions::TeamSide::Home }
                    else { crate::legal_actions::TeamSide::Away };
                let has_target = game.acting_player.player_id.as_deref()
                    .map(|pid| !crate::legal_actions::legal_block_targets(game, pid, side).is_empty())
                    .unwrap_or(false);
                if !has_target {
                    return StepOutcome::goto(&label)
                        .publish(StepParameter::EndPlayerAction(true));
                }
                // A target exists but none was declared: only the re-block chains reach this (a
                // Putrid Regurgitation block, Maximum Carnage -- the agents always fold a defender
                // into a plain Block). Java waits for CLIENT_BLOCK, which ParityRunner never sends:
                // its INIT_BLOCKING arm falls to `UNHANDLED_STEP` + ClientCommandEndTurn. Rust parked
                // with no prompt -- a stall (star tier: Bilerot Vomitflesh, black_orc vs renegades
                // bb2025). End the turn the same way -- for those re-block actions only, so the
                // interactive plain-Block path still waits for CLIENT_BLOCK.
                // Every StepEndBlocking second-block chain (Fury of the Blood God's
                // allowSecondBlockAction, ...) pushes its Block sequence with PUBLISH_DEFENDER and
                // resets hasBlocked; with no defender folded in it is the same unhandled
                // INIT_BLOCKING → EndTurn in ParityRunner (star tier: Scyla Anfingrimm, bb2020
                // skaven vs chaos_chaostroll seed 2 — Rust stalled and the game ended at step 52).
                // Java sets no next action here and waits (CLIENT_BLOCK, the deselect or
                // CLIENT_END_TURN); the step used to end the turn itself, which a GUI or a FUMBBL
                // tape that deselects never does (1963805 tape command 816). The prompt lets the
                // agents send ParityRunner's EndTurn through handle_command instead.
                if matches!(game.acting_player.player_action,
                    Some(PlayerAction::PutridRegurgitationBlock) | Some(PlayerAction::MaximumCarnage))
                    || self.publish_defender
                {
                    if let Some(attacker_id) = game.acting_player.player_id.clone() {
                        return StepOutcome::cont()
                            .with_prompt(ffb_model::prompts::AgentPrompt::ReBlockTarget { attacker_id });
                    }
                }
                return StepOutcome::cont();
            }
        };

        // Ask for block kind (Trickster etc.) before proceeding
        if self.ask_for_block_kind {
            // Java `game.setTurnMode(SELECT_BLOCK_KIND)` records the mode it replaces as
            // `lastTurnMode`, which the CLIENT_BLOCK arm restores. Assigning the field directly left
            // a stale `last_turn_mode` (same bug as StepPlaceBall's Safe Pair of Hands, cert5).
            if game.turn_mode != TurnMode::SelectBlockKind {
                game.last_turn_mode = Some(game.turn_mode);
            }
            game.set_turn_mode(TurnMode::SelectBlockKind);
            self.ask_for_block_kind = false;
            // The wait for CLIENT_BLOCK surfaces as a prompt so the agent has something to answer.
            if let Some(player_id) = game.acting_player.player_id.clone() {
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::BlockKind {
                    player_id,
                    defender_id: defender_id.clone(),
                });
            }
            return StepOutcome::cont();
        }

        // Java: if (actingPlayer.getPlayerAction() != null) {
        //          if (actingPlayer.getPlayerAction().isKickingDowned()) markSkillUsed(canUseChainsawOnDownedOpponents);
        //          if (actingPlayer.getPlayerAction().isPutrid()) markSkillUsed(canUseVomitAfterBlock);
        //       }
        if let Some(player_id) = game.acting_player.player_id.as_deref() {
            let player_id = player_id.to_owned();
            let player_action = game.acting_player.player_action;
            let is_kicking_downed = player_action.map(|a| a.is_kicking_downed()).unwrap_or(false);
            let is_putrid = player_action.map(|a| a.is_putrid()).unwrap_or(false);
            let chainsaw_sid = if is_kicking_downed {
                game.player(&player_id)
                    .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_USE_CHAINSAW_ON_DOWNED_OPPONENTS))
            } else {
                None
            };
            let vomit_sid = if is_putrid {
                game.player(&player_id)
                    .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_USE_VOMIT_AFTER_BLOCK))
            } else {
                None
            };
            // Java: actingPlayer.markSkillUsed(canUseChainsawOnDownedOpponents / canUseVomitAfterBlock)
            if let Some(sid) = chainsaw_sid { crate::step::util_server_steps::mark_skill_used(game, &player_id, sid); }
            if let Some(sid) = vomit_sid { crate::step::util_server_steps::mark_skill_used(game, &player_id, sid); }
        }

        // Java `StepInitBlocking:220`: game.setDefenderId(defender.getId()).
        // Java `game.setDefenderId(defender.getId())`. Every later step that reads the game's
        // defender - notably `StepBlockChoice`, which restores OLD_DEFENDER_STATE onto
        // `game.getDefender()` - depends on it (Java's ActingPlayer has no defender field).
        game.defender_id = Some(defender_id.clone());

        // Java: actingPlayer.setStrength(actingPlayer.getPlayer().getStrengthWithModifiers())
        if let Some(player) = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
        {
            game.acting_player.strength = player.strength_with_modifiers();
        }

        let old_state = game.field_model.player_state(&defender_id)
            .unwrap_or(PlayerState::new(ffb_model::enums::PS_STANDING));

        // Set defender state to BLOCKED
        game.field_model.set_player_state(&defender_id, old_state.change_base(ffb_model::enums::PS_BLOCKED));

        // Java :236-239: UtilServerSteps.changePlayerAction(this, id, BLITZ, isJumping()) - which
        // also refreshes the move squares (BLITZ is not moving: they clear) and the dice
        // decorations. Rust set the field alone and kept the blitz-move squares (FUMBBL replay
        // tape 1897800 cmd 97).
        if game.acting_player.player_action == Some(PlayerAction::BlitzMove) {
            if let Some(pid) = game.acting_player.player_id.clone() {
                let jumping = game.acting_player.jumping;
                crate::step::util_server_steps::change_player_action(game, &pid, PlayerAction::Blitz, jumping);
            }
        }

        let mut outcome = StepOutcome::next()
            .publish(StepParameter::OldDefenderState(old_state))
            .publish(StepParameter::DefenderPosition(
                game.field_model.player_coordinate(&defender_id)
                    .unwrap_or(FieldCoordinate::new(0, 0))
            ))
            .publish(StepParameter::UsingStab(self.using_stab))
            .publish(StepParameter::UsingChainsaw(self.using_chainsaw))
            .publish(StepParameter::UsingVomit(self.using_vomit))
            .publish(StepParameter::UsingBreatheFire(self.using_breathe_fire))
            .publish(StepParameter::UsingChomp(self.using_chomp));

        if self.publish_defender {
            outcome = outcome.publish(StepParameter::BlockDefenderId(defender_id));
        }

        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING, PS_BLOCKED};

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn no_defender_id_with_adjacent_target_stays_cont() {
        use ffb_model::enums::{PlayerState, PlayerAction};
        use ffb_model::types::FieldCoordinate;
        // No block_defender_id yet, but an ADJACENT blockable opponent EXISTS → the interactive GUI
        // path: keep waiting for the CLIENT_BLOCK command (do NOT deselect).
        let mut step = StepInitBlocking::new("end".into());
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let mut atk = ffb_model::model::player::Player::default();
        atk.id = "atk".into();
        game.team_home.players.push(atk);
        game.field_model.set_player_coordinate("atk", FieldCoordinate::new(5, 5));
        let mut def = ffb_model::model::player::Player::default();
        def.id = "def".into();
        game.team_away.players.push(def);
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(5, 6)); // adjacent
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    /// Java bb2025 StepInitBlocking :186-243: with no defender, executeStep sets no next action,
    /// so the Block sequence StepEndBlocking pushed for Putrid Regurgitation (:352-360) waits;
    /// the client's deselect (:166-175) then ends the player action. Rust ended the turn itself
    /// and the half ran on (FUMBBL 1963805 tape command 816).
    #[test]
    fn a_putrid_re_block_waits_and_the_deselect_ends_the_action() {
        use ffb_model::enums::{PlayerState, PlayerAction};
        use ffb_model::types::FieldCoordinate;
        let mut step = StepInitBlocking::new("end".into());
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::PutridRegurgitationBlock);
        let mut atk = ffb_model::model::player::Player::default();
        atk.id = "atk".into();
        game.team_home.players.push(atk);
        game.field_model.set_player_coordinate("atk", FieldCoordinate::new(5, 5));
        let mut def = ffb_model::model::player::Player::default();
        def.id = "def".into();
        game.team_away.players.push(def);
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "Java waits for the client");
        assert!(out.published.is_empty(), "no END_TURN of its own");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReBlockTarget { .. })));
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn end_turn_publishes_end_turn_and_gotos_label() {
        let mut step = StepInitBlocking::new("end_label".into());
        step.end_turn = true;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn end_player_action_gotos_label() {
        let mut step = StepInitBlocking::new("end_label".into());
        step.end_player_action = true;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn set_parameter_block_defender_id_accepted() {
        let mut step = StepInitBlocking::new("end".into());
        step.set_parameter(&StepParameter::BlockDefenderId("p1".into()));
        assert_eq!(step.block_defender_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_using_flags_accepted() {
        let mut step = StepInitBlocking::new("end".into());
        step.set_parameter(&StepParameter::UsingStab(true));
        step.set_parameter(&StepParameter::UsingChainsaw(true));
        step.set_parameter(&StepParameter::UsingVomit(true));
        step.set_parameter(&StepParameter::UsingBreatheFire(true));
        step.set_parameter(&StepParameter::UsingChomp(true));
        assert!(step.using_stab);
        assert!(step.using_chainsaw);
        assert!(step.using_vomit);
        assert!(step.using_breathe_fire);
        assert!(step.using_chomp);
    }

    #[test]
    fn block_action_with_multi_block_same_defender_ignores_override() {
        let mut step = StepInitBlocking::new("end".into());
        step.multi_block_defender_id = Some("p1".into());
        step.block_defender_id = Some("p2".into()); // previously set to different player
        let mut game = make_game();
        // Sending a Block action for the multi-block defender should be ignored
        step.handle_command(
            &Action::Block { defender_id: "p1".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        // Should not have changed block_defender_id to p1
        // (it stays as whatever it was before — in this case p2 is untouched when is_multi_block_same == true)
        assert_eq!(step.block_defender_id.as_deref(), Some("p2"));
    }

    #[test]
    fn stab_action_sets_using_stab() {
        let mut step = StepInitBlocking::new("end".into());
        let mut game = make_game();
        step.handle_command(
            &Action::Stab { defender_id: "p3".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(step.using_stab);
        assert_eq!(step.block_defender_id.as_deref(), Some("p3"));
    }

    #[test]
    fn a_block_command_carries_all_five_block_kind_flags() {
        // Java CLIENT_BLOCK :136-141: fUsingStab / usingChainsaw / usingVomit / usingBreatheFire /
        // usingChomp are each taken from the command.
        for kind in 0..5 {
            let mut step = StepInitBlocking::new("end".into());
            let mut game = make_game();
            step.handle_command(
                &Action::BlockKind {
                    defender_id: "p3".into(),
                    using_stab: kind == 0, using_chainsaw: kind == 1, using_vomit: kind == 2,
                    using_breathe_fire: kind == 3, using_chomp: kind == 4,
                },
                &mut game, &mut GameRng::new(0));
            assert_eq!(step.block_defender_id.as_deref(), Some("p3"));
            assert_eq!(
                [step.using_stab, step.using_chainsaw, step.using_vomit, step.using_breathe_fire, step.using_chomp],
                [kind == 0, kind == 1, kind == 2, kind == 3, kind == 4]);
        }
    }

    #[test]
    fn a_deselect_ends_the_player_action() {
        // Java CLIENT_ACTING_PLAYER :171-174 without a player id: fEndPlayerAction, EXECUTE_STEP.
        let mut step = StepInitBlocking::new("end".into());
        let mut game = make_game();
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn an_acting_player_command_changes_the_action() {
        // Java CLIENT_ACTING_PLAYER :168-170 with a player id: changePlayerAction(id, action, jumping).
        let mut step = StepInitBlocking::new("end".into());
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        step.handle_command(
            &Action::ChangePlayerAction { player_id: "p1".into(), player_action: PlayerAction::Move, jumping: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
    }

    /// 3.2.0 StepInitBlocking CLIENT_ACTING_PLAYER :166-170 switches to a Blitz even with the
    /// turn's Blitz used; upstream 49b73d029 :171-176 skips the command
    /// (TurnActionLimitService).
    #[test]
    fn turn_action_limit_skips_a_used_action_switch() {
        for (revision, switched) in [(ffb_model::model::server_revision::ServerRevision::base(), true),
                                     (ffb_model::model::server_revision::ServerRevision::at("1121").unwrap(), false)] {
            let mut step = StepInitBlocking::new("end".into());
            let mut game = make_game();
            game.server_revision = revision;
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::Block);
            game.turn_data_mut().blitz_used = true;
            step.handle_command(
                &Action::ChangePlayerAction { player_id: "p1".into(), player_action: PlayerAction::Blitz, jumping: false },
                &mut game, &mut GameRng::new(0));
            assert_eq!(game.acting_player.player_action == Some(PlayerAction::Blitz), switched);
        }
    }

    /// 3.2.0 StepInitBlocking CLIENT_BLOCK :136 takes a block naming the acting player; upstream
    /// dbf7c0891 (BlockCommandValidator) leaves it unhandled.
    #[test]
    fn block_command_validator_refuses_a_self_block() {
        for (revision, taken) in [(ffb_model::model::server_revision::ServerRevision::base(), true),
                                  (ffb_model::model::server_revision::ServerRevision::newest(), false)] {
            let mut step = StepInitBlocking::new("end".into());
            let mut game = make_game();
            game.server_revision = revision;
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::Block);
            let out = step.handle_command(&Action::Block { defender_id: "p1".into() }, &mut game, &mut GameRng::new(0));
            assert_eq!(step.block_defender_id.as_deref() == Some("p1"), taken);
            if !taken {
                assert_eq!(out.action, StepAction::Continue);
            }
        }
    }

    /// Java `StepInitBlocking:220` calls `game.setDefenderId(defender.getId())`, so every later
    /// step that reads `game.getDefender()` sees THIS block's defender. Rust only set the
    /// Rust-only `actingPlayer.defenderId` mirror, leaving `game.defenderId` pointing at whatever
    /// the previous step had put there - e.g. the victim of an Animal Savagery lash-out earlier in
    /// the same activation. `StepBlockChoice` then restored OLD_DEFENDER_STATE onto that stale
    /// player, resurrecting a knocked-out victim to Standing (underworld bb2020 seed 2: Java has
    /// `h02:-1,-1,Ko` at i=56, Rust had `h02:-1,-1,Standing`).
    #[test]
    fn init_blocking_sets_the_game_defender_over_a_stale_one() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def1".into());
        let mut game = make_game();
        // A previous step in this activation left an unrelated player as the game's defender.
        game.defender_id = Some("stale_victim".into());
        game.field_model.set_player_state("def1", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("def1", ffb_model::types::FieldCoordinate::new(5, 7));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.defender_id.as_deref(), Some("def1"));
    }

    #[test]
    fn full_defender_flow_publishes_old_state_and_position() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def1".into());
        let mut game = make_game();
        // Place defender on the field
        game.field_model.set_player_state("def1", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("def1", ffb_model::types::FieldCoordinate::new(5, 7));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // OldDefenderState should be published
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::OldDefenderState(_))));
        // DefenderPosition should be published
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DefenderPosition(_))));
        // UsingStab should be published (false)
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingStab(false))));
    }

    #[test]
    fn defender_state_set_to_blocked_after_init() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def2".into());
        let mut game = make_game();
        game.field_model.set_player_state("def2", ffb_model::enums::PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(0));
        // Defender state should be changed to BLOCKED
        let state = game.field_model.player_state("def2").expect("state should exist");
        assert_eq!(state.base(), PS_BLOCKED);
    }

    #[test]
    fn publish_defender_true_publishes_block_defender_id() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def3".into());
        step.publish_defender = true;
        let mut game = make_game();
        game.field_model.set_player_state("def3", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "def3")));
    }

    #[test]
    fn publish_defender_false_does_not_publish_block_defender_id() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def4".into());
        step.publish_defender = false;
        let mut game = make_game();
        game.field_model.set_player_state("def4", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(_))));
    }

    #[test]
    fn no_defender_plain_block_deselects_ends_player_action() {
        use ffb_model::enums::PlayerAction;
        // A plain Block with no valid target (turn-start eligibility offered Block, the adjacent
        // opponent then moved away): Java's ParityRunner deselects (ClientCommandActingPlayer null →
        // END_PLAYER_ACTION). The engine must deselect too, not stall on cont() (seed 30 i=154).
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = None;
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Block);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "no-defender plain block deselects (EndPlayerAction), not EndTurn");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn no_defender_blitz_ends_the_turn() {
        use ffb_model::enums::PlayerAction;
        // A no-target BLITZ is the separate path (BLITZ_TARGET_NONE → EndTurn), not a deselect.
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = None;
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "no-defender blitz ends the turn");
    }

    #[test]
    fn blitz_move_transitions_to_blitz() {
        use ffb_model::enums::PlayerAction;
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def5".into());
        let mut game = make_game();
        game.acting_player.set_player("att".into(), PlayerAction::BlitzMove);
        game.field_model.set_player_state("def5", ffb_model::enums::PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Blitz));
    }

    /// Java :236-239 goes through UtilServerSteps.changePlayerAction, whose updateMoveSquares
    /// clears the blitz-move squares (BLITZ is not a moving action).
    #[test]
    fn blitz_move_to_blitz_clears_the_move_squares() {
        use ffb_model::enums::PlayerAction;
        use ffb_model::types::{FieldCoordinate, MoveSquare};
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def5".into());
        let mut game = make_game();
        game.acting_player.set_player("att".into(), PlayerAction::BlitzMove);
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(4, 7));
        game.field_model.set_player_state("def5", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("def5", FieldCoordinate::new(5, 7));
        game.field_model.move_squares.insert(FieldCoordinate::new(3, 7),
            MoveSquare::new(FieldCoordinate::new(3, 7), 0, 0));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.move_squares.is_empty());
    }

    #[test]
    fn ask_for_block_kind_sets_turn_mode_and_cont() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def6".into());
        step.ask_for_block_kind = true;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, ffb_model::enums::TurnMode::SelectBlockKind);
        // ask_for_block_kind should have been reset to false
        assert!(!step.ask_for_block_kind);
        // Should cont() waiting for a block-kind choice
        assert_eq!(out.action, StepAction::Continue);
    }

    /// The SELECT_BLOCK_KIND wait is surfaced to the acting coach's agent as `BlockKind`; a plain
    /// CLIENT_BLOCK answer restores the turn mode (SELECT_BLOCK_KIND becomes the last mode, as
    /// Java's `setTurnMode(getLastTurnMode())`).
    #[test]
    fn ask_for_block_kind_prompts_and_a_plain_block_restores_the_turn_mode() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def6".into());
        step.ask_for_block_kind = true;
        let mut game = make_game();
        game.acting_player.player_id = Some("att".into());
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockKind { ref defender_id, .. })
            if defender_id == "def6"));
        let _ = step.handle_command(&Action::Block { defender_id: "def6".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, ffb_model::enums::TurnMode::Regular);
        assert_eq!(game.last_turn_mode, Some(ffb_model::enums::TurnMode::SelectBlockKind));
    }

    #[test]
    fn select_block_kind_turn_mode_restored_before_execution() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def7".into());
        let mut game = make_game();
        game.set_turn_mode(ffb_model::enums::TurnMode::SelectBlockKind);
        game.last_turn_mode = Some(ffb_model::enums::TurnMode::Regular);
        game.field_model.set_player_state("def7", ffb_model::enums::PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(0));
        // TurnMode should have been restored from SelectBlockKind before execution
        assert_eq!(game.turn_mode, ffb_model::enums::TurnMode::Regular);
    }

    /// Java: StepInitBlocking only calls actingPlayer.markSkillUsed(canUseVomitAfterBlock) when
    /// actingPlayer.getPlayerAction().isPutrid() is true (and canUseChainsawOnDownedOpponents only
    /// when isKickingDowned()). A plain Block action must not consume the PutridRegurgitation skill.
    #[test]
    fn vomit_skill_not_marked_used_for_plain_block_action() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerAction, SkillId};

        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def9".into());
        let mut game = make_game();

        let attacker = Player {
            id: "attacker".into(), name: "a".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::PutridRegurgitation, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(attacker);
        game.acting_player.set_player("attacker".into(), PlayerAction::Block);
        game.field_model.set_player_state("def9", ffb_model::enums::PlayerState::new(PS_STANDING));

        step.start(&mut game, &mut GameRng::new(0));

        let player = game.player("attacker").expect("attacker should exist");
        assert!(
            !player.used_skills.contains(&SkillId::PutridRegurgitation),
            "plain Block action must not mark canUseVomitAfterBlock skill used (only isPutrid() actions should)"
        );
    }

    /// Same skill IS marked used when the acting player's action is a Putrid Regurgitation block variant.
    #[test]
    fn vomit_skill_marked_used_for_putrid_block_action() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerAction, SkillId};

        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def10".into());
        let mut game = make_game();

        let attacker = Player {
            id: "attacker".into(), name: "a".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::PutridRegurgitation, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(attacker);
        game.acting_player.set_player("attacker".into(), PlayerAction::PutridRegurgitationBlock);
        game.field_model.set_player_state("def10", ffb_model::enums::PlayerState::new(PS_STANDING));

        step.start(&mut game, &mut GameRng::new(0));

        let player = game.player("attacker").expect("attacker should exist");
        assert!(
            player.used_skills.contains(&SkillId::PutridRegurgitation),
            "PutridRegurgitationBlock action should mark canUseVomitAfterBlock skill used"
        );
        // Java StepInitBlocking:215 actingPlayer.markSkillUsed: the activation's set too, which
        // makes the derived hasActed() true.
        assert!(game.acting_player.used_skills.contains(&SkillId::PutridRegurgitation));
    }

    #[test]
    fn using_flags_published_correctly() {
        let mut step = StepInitBlocking::new("end".into());
        step.block_defender_id = Some("def8".into());
        step.using_stab = true;
        step.using_chainsaw = true;
        step.using_vomit = true;
        step.using_breathe_fire = true;
        step.using_chomp = true;
        let mut game = make_game();
        game.field_model.set_player_state("def8", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingStab(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingVomit(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingBreatheFire(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingChomp(true))));
    }

    /// Java StepInitBlocking.toJsonValue (:249-264) / initFrom (:267-283).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitBlocking::new("END_SELECTING".into());
        step.block_defender_id = Some("a1".into());
        step.using_stab = true;
        step.using_chainsaw = true;
        step.using_vomit = true;
        step.using_breathe_fire = true;
        step.using_chomp = true;
        step.multi_block_defender_id = Some("a2".into());
        step.end_turn = true;
        step.end_player_action = true;
        step.ask_for_block_kind = true;
        step.publish_defender = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let keys: Vec<&str> = obj.keys().map(String::as_str).collect();
        assert_eq!(keys.len(), 12);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["blockDefenderId"], "a1");
        assert_eq!(obj["multiBlockDefenderId"], "a2");
        for k in ["usingStab", "usingChainsaw", "endTurn", "endPlayerAction", "usingVomit",
                  "askForBlockKind", "publishDefender", "usingBreatheFire", "usingChomp"] {
            assert_eq!(obj[k], true, "{k}");
        }
        let mut back = StepInitBlocking::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.block_defender_id.as_deref(), Some("a1"));
        assert_eq!(back.multi_block_defender_id.as_deref(), Some("a2"));
        assert!(back.using_stab && back.using_chainsaw && back.using_vomit && back.using_breathe_fire
            && back.using_chomp && back.end_turn && back.end_player_action && back.ask_for_block_kind
            && back.publish_defender);
    }
}
