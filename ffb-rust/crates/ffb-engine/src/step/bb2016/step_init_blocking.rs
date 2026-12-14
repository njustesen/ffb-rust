/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepInitBlocking`.
///
/// Initialises a block sequence:
/// - EndTurn / EndPlayerAction → publish flag + goto end label.
/// - `Action::Block { defender_id }` → record defender, then execute.
/// - Otherwise: set defender, publish OldDefenderState / DefenderPosition / UsingStab,
///   mark defender as BLOCKED, change BLITZ_MOVE → BLITZ if needed.
///
/// Init parameters: GOTO_LABEL_ON_END (mandatory), BLOCK_DEFENDER_ID (optional),
///   USING_STAB (optional), MULTI_BLOCK_DEFENDER_ID (optional).
///
/// `actingPlayer.setStrength()` is wired: sets acting_player.strength = player.strength_with_modifiers().
use ffb_model::enums::{PlayerAction, PS_BLOCKED};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepInitBlocking` (bb2016).
pub struct StepInitBlocking {
    /// Java: `fGotoLabelOnEnd` — init param (mandatory).
    goto_label_on_end: String,
    /// Java: `fBlockDefenderId`
    block_defender_id: Option<String>,
    /// Java: `fUsingStab`
    using_stab: bool,
    /// Java: `fMultiBlockDefenderId` — optional init param.
    multi_block_defender_id: Option<String>,
    /// Java: `fEndTurn`
    end_turn: bool,
    /// Java: `fEndPlayerAction`
    end_player_action: bool,
}

impl StepInitBlocking {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            block_defender_id: None,
            using_stab: false,
            multi_block_defender_id: None,
            end_turn: false,
            end_player_action: false,
        }
    }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        if self.end_turn {
            return StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndTurn(true));
        }
        if self.end_player_action {
            return StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndPlayerAction(true));
        }

        // Java: actingPlayer.isSufferingBloodLust() && (action == MOVE || BLITZ_MOVE)
        let is_blood_lust = game.acting_player.suffering_blood_lust;
        let action_is_move = matches!(
            game.acting_player.player_action,
            Some(PlayerAction::Move) | Some(PlayerAction::BlitzMove)
        );
        if is_blood_lust && action_is_move {
            return StepOutcome::goto(&self.goto_label_on_end);
        }

        // Java: `Player<?> defender = game.getPlayerById(fBlockDefenderId); if (defender != null)
        // { ...; getResult().setNextAction(NEXT_STEP); }` — when there's no defender yet (the
        // player has chosen "Block" but not yet clicked a target), Java's `executeStep()` falls
        // through this whole `else` branch WITHOUT calling `setNextAction`, so the step keeps
        // `StepResult`'s default action (CONTINUE) and waits for a `CLIENT_BLOCK` command. The
        // sibling BB2020/BB2025 translations of this same step already return `cont()` here.
        let defender_id = match &self.block_defender_id {
            Some(id) => id.clone(),
            // Java keeps CONTINUE here and waits for a CLIENT_BLOCK, which the client supplies.
            // Rust chooses its block target at ACTIVATION time, so a sequence the ENGINE pushes
            // (StepEndBlocking's `isSufferingBloodLust() && !hasBlocked()` branch re-pushes a Block
            // with NO defender) had nobody to ask: a bare `cont()` left the driver with
            // `waiting_for_command = true` and `pending_prompt = None`, and the game stalled
            // (vampire bb2016 seed 1: 101 Rust steps against Java's 187). Ask the agent instead —
            // the Rust equivalent of Java's wait-for-CLIENT_BLOCK.
            None => {
                let attacker_id = game.acting_player.player_id.clone().unwrap_or_default();
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::BlockTarget {
                    attacker_id,
                    multi_block_defender_id: self.multi_block_defender_id.clone(),
                });
            }
        };

        if game.player(&defender_id).is_none() {
            return StepOutcome::cont();
        }

        game.defender_id = Some(defender_id.clone());
        // Java: actingPlayer.setStrength(actingPlayer.getPlayer().getStrengthWithModifiers())
        if let Some(pid) = game.acting_player.player_id.clone() {
            let attacker_strength = game.player(&pid)
                .map(|p| p.strength_with_modifiers())
                .unwrap_or(0);
            game.acting_player.strength = attacker_strength;
        }

        let old_state = game.field_model.player_state(&defender_id).unwrap_or_default();
        let defender_pos = game.field_model.player_coordinate(&defender_id);

        game.field_model.set_player_state(&defender_id, old_state.change_base(PS_BLOCKED));

        // Java bb2016 StepInitBlocking.java:162-165:
        //     if (actingPlayer.getPlayerAction() == BLITZ_MOVE)
        //         UtilServerSteps.changePlayerAction(this, id, BLITZ, actingPlayer.isJumping());
        // The whole helper, not a bare assignment: it also refreshes the move squares and the dice
        // decorations. It is where a bb2016 blitz becomes BLITZ, since the declaration leaves it
        // BLITZ_MOVE.
        if game.acting_player.player_action == Some(PlayerAction::BlitzMove) {
            if let Some(pid) = game.acting_player.player_id.clone() {
                let jumping = game.acting_player.jumping;
                crate::step::util_server_steps::change_player_action(game, &pid, PlayerAction::Blitz, jumping);
            }
        }

        let mut outcome = StepOutcome::next()
            .publish(StepParameter::OldDefenderState(old_state))
            .publish(StepParameter::UsingStab(self.using_stab));

        if let Some(pos) = defender_pos {
            outcome = outcome.publish(StepParameter::DefenderPosition(pos));
        }

        outcome
    }
}

impl StepInitBlocking {
    /// Java: a CLIENT_BLOCK naming the first target of a Multiple Block (MULTI_BLOCK_DEFENDER_ID)
    /// is not taken -- the command stays unhandled and the step keeps waiting for another one.
    fn wait_for_another_target(&self, game: &Game) -> StepOutcome {
        let attacker_id = game.acting_player.player_id.clone().unwrap_or_default();
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::BlockTarget {
            attacker_id,
            multi_block_defender_id: self.multi_block_defender_id.clone(),
        })
    }
}

impl Default for StepInitBlocking {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitBlocking {
    fn id(&self) -> StepId { StepId::InitBlocking }

    /// Java `bb2016.StepInitBlocking.toJsonValue` (:174-183): GOTO_LABEL_ON_END,
    /// BLOCK_DEFENDER_ID, USING_STAB, MULTI_BLOCK_DEFENDER_ID, END_TURN, END_PLAYER_ACTION.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        obj.insert("blockDefenderId".into(), self.block_defender_id.as_deref().into());
        obj.insert("usingStab".into(), self.using_stab.into());
        obj.insert("multiBlockDefenderId".into(), self.multi_block_defender_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
    }

    /// Java `initFrom` (:186-196), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.block_defender_id = j.opt_str("blockDefenderId");
        self.using_stab = j.bool("usingStab");
        self.multi_block_defender_id = j.opt_str("multiBlockDefenderId");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Upstream dbf7c0891 (§U1.5 BLOCK_COMMAND_VALIDATOR): CLIENT_BLOCK naming the acting
        // player is unhandled.
        if crate::step::block_command_validator::BlockCommandValidator::refuses(game, action) {
            return StepOutcome::cont();
        }
        match action {
            Action::EndTurn => {
                self.end_turn = true;
                self.execute_step(game)
            }
            // Java CLIENT_ACTING_PLAYER with no player (a deselect), StepInitBlocking.java:120-128:
            // fEndPlayerAction, then executeStep goes to the end label with END_PLAYER_ACTION.
            Action::EndPlayerAction => {
                self.end_player_action = true;
                self.execute_step(game)
            }
            Action::Block { defender_id } => {
                // Java: CLIENT_BLOCK; skip if same as multi_block_defender_id
                let is_multi = self.multi_block_defender_id.as_deref() == Some(defender_id.as_str());
                if !is_multi {
                    self.block_defender_id = Some(defender_id.clone());
                    self.using_stab = false;
                    self.execute_step(game)
                } else {
                    self.wait_for_another_target(game)
                }
            }
            Action::Stab { defender_id } => {
                let is_multi = self.multi_block_defender_id.as_deref() == Some(defender_id.as_str());
                if !is_multi {
                    self.block_defender_id = Some(defender_id.clone());
                    self.using_stab = true;
                    self.execute_step(game)
                } else {
                    self.wait_for_another_target(game)
                }
            }
            // Java bb2016 StepInitBlocking CLIENT_BLOCK (:104-112) as the GUI sends it with a flag
            // set: the defender (unless it is the multi-block defender) and `isUsingStab()`;
            // bb2016 reads no other flag.
            Action::BlockKind { defender_id, using_stab, .. } => {
                let is_multi = self.multi_block_defender_id.as_deref() == Some(defender_id.as_str());
                if !is_multi {
                    self.block_defender_id = Some(defender_id.clone());
                    self.using_stab = *using_stab;
                    self.execute_step(game)
                } else {
                    self.wait_for_another_target(game)
                }
            }
            // Java bb2016 StepInitBlocking CLIENT_ACTING_PLAYER (:120-129) with a player id:
            // changePlayerAction(id, action, isJumping()), EXECUTE_STEP.
            Action::ChangePlayerAction { player_id, player_action, jumping } => {
                crate::step::util_server_steps::change_player_action(game, player_id, *player_action, *jumping);
                self.execute_step(game)
            }
            _ => StepOutcome::next(),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(s)         => { self.goto_label_on_end = s.clone(); true }
            StepParameter::BlockDefenderId(s)        => { self.block_defender_id = Some(s.clone()); true }
            StepParameter::UsingStab(v)              => { self.using_stab = *v; true }
            StepParameter::MultiBlockDefenderId(id)  => { self.multi_block_defender_id = id.clone(); true }
            StepParameter::EndTurn(v)                => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v)        => { self.end_player_action = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2016 StepInitBlocking.toJsonValue :174-183, initFrom :186-196.
    #[test]
    fn json_round_trip() {
        let mut step = StepInitBlocking::new();
        step.goto_label_on_end = "END_BLOCKING".into();
        step.block_defender_id = Some("d".into());
        step.using_stab = true;
        step.multi_block_defender_id = Some("m".into());
        step.end_turn = true;
        step.end_player_action = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endBlocking"));
        assert_eq!(obj["blockDefenderId"], serde_json::json!("d"));
        assert_eq!(obj["usingStab"], serde_json::json!(true));
        assert_eq!(obj["multiBlockDefenderId"], serde_json::json!("m"));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        let mut back = StepInitBlocking::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.goto_label_on_end, "END_BLOCKING");
        assert_eq!(back.block_defender_id.as_deref(), Some("d"));
        assert!(back.using_stab);
        assert_eq!(back.multi_block_defender_id.as_deref(), Some("m"));
        assert!(back.end_turn && back.end_player_action);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(PS_STANDING));
    }

    #[test]
    fn end_turn_publishes_and_gotos_label() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::EndTurn(true));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::GotoLabel));
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn valid_defender_sets_state_to_blocked() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::BlockDefenderId("def".into()));
        let mut game = make_game();
        add_player(&mut game, "def");
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_BLOCKED);
        assert_eq!(game.defender_id.as_deref(), Some("def"));
    }

    /// Java bb2016 StepInitBlocking CLIENT_BLOCK (:104-112): a GUI block with a flag set (here
    /// Chainsaw, FUMBBL 1964214 tape command 60) takes the defender and `isUsingStab()` alone.
    #[test]
    fn a_gui_block_with_a_flag_takes_the_defender_and_the_stab_flag() {
        use crate::action::Action;
        for stab in [false, true] {
            let mut step = StepInitBlocking::new();
            step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
            let mut game = make_game();
            add_player(&mut game, "def");
            let out = step.handle_command(&Action::BlockKind {
                defender_id: "def".into(), using_stab: stab, using_chainsaw: !stab,
                using_vomit: false, using_breathe_fire: false, using_chomp: false,
            }, &mut game, &mut GameRng::new(0));
            assert!(matches!(out.action, StepAction::NextStep));
            assert_eq!(step.block_defender_id.as_deref(), Some("def"));
            assert_eq!(step.using_stab, stab);
        }
    }

    /// Java bb2016 StepInitBlocking CLIENT_ACTING_PLAYER (:120-129): a player id runs
    /// changePlayerAction(id, action, isJumping()).
    #[test]
    fn a_gui_acting_player_command_changes_the_action() {
        use crate::action::Action;
        let mut step = StepInitBlocking::new();
        let mut game = make_game();
        add_player(&mut game, "att");
        game.acting_player.set_player("att".into(), PlayerAction::Blitz);
        step.handle_command(&Action::ChangePlayerAction {
            player_id: "att".into(), player_action: PlayerAction::Block, jumping: false,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Block));
    }

    /// Java bb2016 StepInitBlocking CLIENT_BLOCK: `fMultiBlockDefenderId == null ||
    /// !fMultiBlockDefenderId.equals(defenderId)` -- the first target of a Multiple Block cannot be
    /// the second; the command is not taken and the step waits on (Q6.9).
    #[test]
    fn the_second_block_of_a_multiple_block_refuses_the_first_target() {
        use crate::action::Action;
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::MultiBlockDefenderId(Some("def".into())));
        let mut game = make_game();
        add_player(&mut game, "def");
        add_player(&mut game, "other");
        game.acting_player.player_id = Some("att".into());
        let mut rng = GameRng::new(0);
        let waiting = step.start(&mut game, &mut rng);
        assert!(matches!(waiting.action, StepAction::Continue));
        let refused = step.handle_command(&Action::Block { defender_id: "def".into() }, &mut game, &mut rng);
        assert!(matches!(refused.action, StepAction::Continue), "the step keeps waiting");
        assert!(matches!(refused.prompt, Some(ffb_model::prompts::AgentPrompt::BlockTarget { .. })));
        assert_eq!(game.defender_id, None);
        let taken = step.handle_command(&Action::Block { defender_id: "other".into() }, &mut game, &mut rng);
        assert!(matches!(taken.action, StepAction::NextStep));
        assert_eq!(game.defender_id.as_deref(), Some("other"));
    }

    /// R3.1: the ask for the second target names the first, so an agent can avoid it; a deselect
    /// (Java CLIENT_ACTING_PLAYER with no player, StepInitBlocking.java:120-128) ends the player
    /// action through the end label.
    #[test]
    fn the_second_target_ask_names_the_first_and_a_deselect_ends_the_action() {
        use crate::action::Action;
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::MultiBlockDefenderId(Some("def".into())));
        let mut game = make_game();
        add_player(&mut game, "def");
        game.acting_player.player_id = Some("att".into());
        let mut rng = GameRng::new(0);
        let waiting = step.start(&mut game, &mut rng);
        assert!(matches!(waiting.prompt,
            Some(ffb_model::prompts::AgentPrompt::BlockTarget { multi_block_defender_id: Some(ref d), .. }) if d == "def"));
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut rng);
        assert!(matches!(out.action, StepAction::GotoLabel));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn sets_acting_player_strength_from_player_stats() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::BlockDefenderId("def".into()));
        let mut game = make_game();
        add_player(&mut game, "def");
        // Acting player points to "att" with strength 4
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 4, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.acting_player.player_id = Some("att".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert_eq!(game.acting_player.strength, 4);
    }

    #[test]
    fn publishes_old_defender_state() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::BlockDefenderId("def".into()));
        let mut game = make_game();
        add_player(&mut game, "def");
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        let has_old_state = outcome.published.iter().any(|p| matches!(p, StepParameter::OldDefenderState(_)));
        assert!(has_old_state);
    }

    #[test]
    fn blitz_move_becomes_blitz() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::BlockDefenderId("def".into()));
        let mut game = make_game();
        add_player(&mut game, "def");
        add_player(&mut game, "att");
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Blitz));
        assert_eq!(game.acting_player.player_id.as_deref(), Some("att"), "same acting player");
    }

    #[test]
    fn block_action_sets_defender_and_executes() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        add_player(&mut game, "def");
        let mut rng = GameRng::new(0);
        let outcome = step.handle_command(&Action::Block { defender_id: "def".into() }, &mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
        assert_eq!(game.defender_id.as_deref(), Some("def"));
    }

    /// Regression test: Java's `executeStep()` never calls `setNextAction` when there's no
    /// defender yet (player picked "Block" but hasn't clicked a target) — the step keeps
    /// `StepResult`'s default CONTINUE action and waits for `CLIENT_BLOCK`. A previous version
    /// of this file incorrectly returned `NextStep`, which would have skipped the whole block
    /// sequence (BoneHead/ReallyStupid/TakeRoot/etc.) without ever letting the player choose a
    /// target. The sibling BB2020/BB2025 translations already get this right.
    #[test]
    fn no_defender_waits_continue_not_next_step() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::Continue);
    }

    #[test]
    fn unknown_defender_id_waits_continue_not_next_step() {
        let mut step = StepInitBlocking::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::BlockDefenderId("nonexistent".into()));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::Continue);
    }

    /// Java's bb2016 `StepInitBlocking` with no `blockDefenderId` falls through `executeStep`
    /// without calling `setNextAction`, keeping CONTINUE while it waits for a `CLIENT_BLOCK` — and
    /// the client supplies one. Rust picks its block target at ACTIVATION time, so a sequence the
    /// ENGINE pushes (`StepEndBlocking`'s `isSufferingBloodLust() && !hasBlocked()` branch re-pushes
    /// a Block with NO defender) had nobody to ask: a bare `cont()` left the driver with
    /// `waiting_for_command = true` and `pending_prompt = None`, and the game stalled — vampire
    /// bb2016 seed 1 produced 101 Rust steps against Java's 187.
    #[test]
    fn no_defender_asks_the_agent_for_a_block_target_instead_of_stalling() {
        use ffb_model::prompts::AgentPrompt;

        let mut game = make_game();
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepInitBlocking::new();
        // No block_defender_id — exactly the re-pushed-sequence case.
        assert!(step.block_defender_id.is_none());
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::Continue, "Java keeps CONTINUE here");
        assert!(
            matches!(out.prompt, Some(AgentPrompt::BlockTarget { ref attacker_id, .. }) if attacker_id == "attacker"),
            "a CONTINUE with no prompt is a stall — the agent must be asked for a target"
        );
    }
}
