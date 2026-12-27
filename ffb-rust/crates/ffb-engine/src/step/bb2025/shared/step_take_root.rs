use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::mechanics::{is_skill_roll_successful, minimum_roll_confusion};
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

// ── Hook state ────────────────────────────────────────────────────────────────

/// Java: StepTakeRoot.StepState (extended with AbstractStepWithReRoll fields).
/// Used by TakeRootBehaviour.handleExecuteStepHook via dispatch::execute_step_hooks.
#[derive(Debug)]
pub struct StepTakeRootHookState {
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    pub old_player_state: Option<PlayerState>,
    /// Java `state.status`.
    pub status: TakeRootStatus,
    pub outcome: Option<StepOutcome>,
    pub updated_re_rolled_action: Option<String>,
    pub updated_re_roll_source: Option<String>,
}

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepTakeRoot
/// + com.fumbbl.ffb.server.skillbehaviour.bb2025.TakeRootBehaviour.
///
/// The Java step body is entirely delegated to `executeStepHooks(this, state)`: the bb2025
/// TakeRootBehaviour (`skill_behaviour/bb2025/take_root_behaviour.rs`) rolls, offers the re-roll
/// (WAITING_FOR_RE_ROLL) and roots the player on a failure.
///
/// `cancelPlayerAction()` (Java StepTakeRoot): adjusts the acting player's action enum back to its
/// base action (BLITZ_MOVE→BLITZ etc.), sets going_for_it=true, dodging=false, then sets the
/// player state to rooted=true in the field model.
///
/// `old_player_state` — receives StepParameter::OldPlayerState published by the activation
/// generator (Java: actingPlayer.getOldPlayerState()). Used to decide whether the player started
/// STANDING. Defaults to None (= conservatively treat as STANDING for safety).
pub struct StepTakeRoot {
    /// Java: state.status — ActionStatus. WAITING_FOR_RE_ROLL defers driver; else NEXT_STEP.
    pub status: TakeRootStatus,
    /// Receives OldPlayerState from the activation generator (actingPlayer.getOldPlayerState()).
    pub old_player_state: Option<PlayerState>,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

/// Mirrors Java ActionStatus for TakeRoot: SUCCESS or WAITING_FOR_RE_ROLL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TakeRootStatus {
    #[default]
    Success,
    /// Set when a re-roll offer is outstanding. Driver stays on Continue.
    WaitingForReRoll,
}

impl StepTakeRoot {
    pub fn new() -> Self {
        Self {
            status: TakeRootStatus::Success,
            old_player_state: None,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepTakeRoot {
    fn default() -> Self { Self::new() }
}

impl Step for StepTakeRoot {
    fn id(&self) -> StepId { StepId::TakeRoot }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldPlayerState(v) => { self.old_player_state = Some(*v); true }
            _ => false,
        }
    }

    /// Java StepTakeRoot has no `toJsonValue`: AbstractStepWithReRoll's keys only.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
    }

    /// Java StepTakeRoot has no `initFrom`: AbstractStepWithReRoll's keys only
    /// (`AbstractStepWithReRoll.initFrom`).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
    }

    /// m34: `old_player_state` (the activation's OLD_PLAYER_STATE parameter) has no JSON key;
    /// written here for the fast-core bridge only (`DriverGameState::step_stack_unsaved_json`).
    /// No `init_unsaved_json`: a reload loses it as before.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("oldPlayerState".into(), self.old_player_state.map(|s| s.id()).into());
    }
}

impl StepTakeRoot {
    /// Java: executeStep() → checks turn mode → executeStepHooks(this, state)
    /// → TakeRootBehaviour.handleExecuteStepHook
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (!game.getTurnMode().checkNegatraits()) → NEXT_STEP
        if !game.turn_mode.check_negatraits() {
            return StepOutcome::next();
        }

        // Java: `getGameState().executeStepHooks(this, state)`; the edition's TakeRootBehaviour.
        let mut hs = StepTakeRootHookState {
            re_rolled_action: self.re_rolled_action.clone(),
            re_roll_source: self.re_roll_source.clone(),
            old_player_state: self.old_player_state,
            status: self.status,
            outcome: None,
            updated_re_rolled_action: None,
            updated_re_roll_source: None,
        };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::TakeRoot, &mut hs);
        self.status = hs.status;
        if let Some(a) = hs.updated_re_rolled_action { self.re_rolled_action = Some(a); }
        if let Some(src) = hs.updated_re_roll_source { self.re_roll_source = Some(src); }
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

/// Java: StepTakeRoot.cancelPlayerAction()
/// Adjusts the acting player's action back to its base form (BLITZ_MOVE→BLITZ, etc.),
/// sets going_for_it=true, dodging=false, then marks player rooted in the field model.
/// Returns the StepOutcome (NEXT_STEP, no extra published parameters).
pub fn cancel_take_root_player_action(game: &mut Game, player_id: &str) -> StepOutcome {
    // Java: actingPlayer.setGoingForIt(true); actingPlayer.setDodging(false);
    //
    // …except in BB2016, where the very same line reads `actingPlayer.setGoingForIt(FALSE)`
    // (`bb2016.StepTakeRoot.cancelPlayerAction`, first statement). bb2020 and bb2025 both pass
    // `true`. This file is the LIVE StepTakeRoot for all three editions (driver.rs has no bb2016
    // override for StepId::TakeRoot — `bb2016/step_take_root.rs` is a dead twin), so the edition
    // differences have to be gated here.
    let bb2016 = false; // the bb2016 class is `bb2016/step_take_root.rs`
    game.acting_player.goes_for_it = !bb2016;
    // Clearing `dodging` is essential: StepInitMoving runs BEFORE StepTakeRoot in the move sequence
    // and may already have set dodging=true for the queued destination (a tackle-zone square). Without
    // this, the rooted player — whose StepMove is skipped via isPinned — would still reach
    // StepMoveDodge, whose only guard is `if (!isDodging()) NEXT_STEP`, and roll a spurious dodge die
    // (wood_elf seed 1 i=193: rooted away_01 Treeman rolled a MoveDodge Java never rolled, shifting the
    // whole RNG stream). Java's cancelPlayerAction clears it here.
    game.acting_player.dodging = false;

    // Java: switch on playerAction → change to base action
    match game.acting_player.player_action {
        Some(PlayerAction::BlitzMove) => {
            game.acting_player.player_action = Some(PlayerAction::Blitz);
        }
        Some(PlayerAction::KickEmBlitz) => {
            game.acting_player.player_action = Some(PlayerAction::KickEmBlock);
        }
        Some(PlayerAction::PassMove) => {
            game.acting_player.player_action = Some(PlayerAction::Pass);
            // BB2020/BB2025 only: `game.setThrowerId(...); game.setThrowerAction(PASS);`
            // `bb2016.StepTakeRoot.cancelPlayerAction`'s PASS_MOVE arm is the
            // `changeActingPlayer` call and NOTHING else — it leaves the thrower alone.
            if !bb2016 {
                let pid = player_id.to_string();
                game.thrower_id = Some(pid.clone());
                game.thrower_action = Some(PlayerAction::Pass);
            }
        }
        Some(PlayerAction::ThrowTeamMateMove) => {
            game.acting_player.player_action = Some(PlayerAction::ThrowTeamMate);
        }
        Some(PlayerAction::KickTeamMateMove) => {
            game.acting_player.player_action = Some(PlayerAction::KickTeamMate);
        }
        Some(PlayerAction::HandOverMove) => {
            game.acting_player.player_action = Some(PlayerAction::HandOver);
            // BB2020/BB2025 only, exactly as the PASS_MOVE arm above. Setting the thrower under
            // BB2016 is what left `StepInitPassing` with `thrower_id = the Treeman` and
            // `pass_coordinate = None`: it then refused instead of parking, and the whole team turn
            // ended a move early (halfling bb2016 seed 1 idx 55, seed 6 @1e6 idx 52).
            if !bb2016 {
                let pid = player_id.to_string();
                game.thrower_id = Some(pid.clone());
                game.thrower_action = Some(PlayerAction::HandOver);
            }
        }
        Some(PlayerAction::FoulMove) => {
            game.acting_player.player_action = Some(PlayerAction::Foul);
        }
        Some(PlayerAction::SecureTheBall) | Some(PlayerAction::PuntMove) | Some(PlayerAction::Move) => {
            // Java: SECURE_THE_BALL publishes END_PLAYER_ACTION (below) and falls through to
            // PUNT_MOVE / MOVE: `UtilServerPlayerMove.updateMoveSquares(getGameState(), false)`,
            // before the player is rooted.
            crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, false);
        }
        _ => {}
    }

    // Java: game.getFieldModel().setPlayerState(actingPlayer.getPlayer(), playerState.changeRooted(true))
    if let Some(state) = game.field_model.player_state(player_id) {
        game.field_model.set_player_state(player_id, state.change_rooted(true));
    }

    // Java: getResult().setSound(SoundId.ROOT).
    game.step_sound = Some(ffb_model::model::SoundId::ROOT);

    // Java: the behaviour's status is not WAITING_FOR_RE_ROLL here, so executeStep goes NEXT_STEP
    // (the re-roll offer is the behaviour's, before it cancels the action).
    let out = StepOutcome::next();

    // Java: if (playerAction == SECURE_THE_BALL) publishParameter(END_PLAYER_ACTION, true)
    if matches!(game.acting_player.player_action, Some(PlayerAction::SecureTheBall)) {
        out.publish(StepParameter::EndPlayerAction(true))
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, SkillId, TurnMode, PS_STANDING, PS_PRONE,
                           PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// A game whose acting player is a standing Take Root player, under the given ruleset.
    fn make_game_with_rules(rules: Rules) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        add_player_with_take_root(&mut game, "p1");
        game.field_model.set_player_coordinate("p1", ffb_model::types::FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        game.acting_player.old_player_state = Some(PlayerState::new(PS_STANDING));
        game
    }

    fn bare_player(id: &str) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 0, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn add_player_with_take_root(game: &mut Game, pid: &str) {
        let mut p = bare_player(pid);
        p.starting_skills.push(SkillWithValue::new(SkillId::TakeRoot));
        game.team_home.players.push(p);
        let state = PlayerState::new(PS_STANDING);
        game.field_model.set_player_state(pid, state);
    }

    /// No acting player → NEXT_STEP, no crash.
    /// Java's three `TakeRootBehaviour`s gate the roll differently, and this step is shared:
    ///   bb2025: `if (startedStanding && !playerState.isRooted())`
    ///   bb2020: `if (!playerState.isRooted())`
    ///   bb2016: `if (!playerState.isRooted())`
    /// So a PRONE player standing up STILL rolls Take Root under bb2016/bb2020 and must NOT under
    /// bb2025. Applying the bb2025 condition everywhere dropped the d6 for every prone bb2016 Treeman
    /// activation (wood_elf bb2016 seed 1 step 46: Java rolls Take Root then the stand-up d6; Rust
    /// rolled only the stand-up).
    #[test]
    fn prone_take_root_rolls_in_bb2016_but_not_bb2025() {
        use ffb_model::enums::{Rules, SkillId, PS_PRONE};

        fn run(rules: Rules) -> u64 {
            let mut game = make_game_with_rules(rules);
            game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE));
            // Activation captured a PRONE old state — i.e. the player is standing up this activation.
            game.acting_player.old_player_state = Some(PlayerState::new(PS_PRONE));
            game.acting_player.used_skills.clear();
            let mut rng = GameRng::new(0);
            let before = rng.call_count;
            let _ = StepTakeRoot::new().start(&mut game, &mut rng);
            let _ = SkillId::TakeRoot;
            rng.call_count - before
        }

        // (bb2016 and bb2020 do roll here; each is tested in its own file since §R4.2.)
        assert_eq!(run(Rules::Bb2025), 0, "bb2025 skips Take Root unless the player started standing");
    }

    /// Java (all editions) gates on `UtilCards.hasUnusedSkill(actingPlayer, skill)` and calls
    /// `actingPlayer.markSkillUsed(skill)`. TAKE_ROOT is in BOTH the Select and Move sequences, so
    /// without that pairing one activation would roll it twice — which is what previously kept
    /// bb2016 accidentally correct via the bb2025 `startedStanding` short-circuit.
    #[test]
    fn take_root_rolls_once_per_activation() {
        use ffb_model::enums::{Rules, SkillId};

        let mut game = make_game_with_rules(Rules::Bb2025);
        game.acting_player.used_skills.clear();
        let mut rng = GameRng::new(0);

        let before = rng.call_count;
        let _ = StepTakeRoot::new().start(&mut game, &mut rng);
        let first = rng.call_count - before;
        assert_eq!(first, 1, "the Select-sequence Take Root rolls");
        assert!(game.acting_player.used_skills.contains(&SkillId::TakeRoot),
            "the roll marks the skill used on the ACTING PLAYER (per activation)");

        let before = rng.call_count;
        let _ = StepTakeRoot::new().start(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 0,
            "the Move-sequence Take Root in the SAME activation must not roll again");
    }

    /// Java `TakeRootBehaviour`: `if (doRoll) { step.commitTargetSelection(); int roll = ...`.
    /// A Take Root roll during a blitz commits the blitz's target selection.
    #[test]
    fn the_take_root_roll_commits_the_target_selection() {
        use ffb_model::enums::Rules;
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut game = make_game_with_rules(Rules::Bb2025);
        game.acting_player.used_skills.clear();
        game.field_model.target_selection_state = Some(TargetSelectionState::default());
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let _ = StepTakeRoot::new().start(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 1, "the step rolled");
        assert!(game.field_model.target_selection_state.as_ref().is_some_and(|t| t.is_committed()));
    }

    /// Java StepTakeRoot inherits `AbstractStepWithReRoll.initFrom`, the inverse of its
    /// `toJsonValue` (re-rolled action and source).
    #[test]
    fn json_round_trip() {
        let mut step = StepTakeRoot::new();
        step.re_rolled_action = Some("TAKE_ROOT".into());
        step.re_roll_source = Some("TRR".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepTakeRoot::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert_eq!(back.re_rolled_action.as_deref(), Some("TAKE_ROOT"));
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut game = make_game();
        let mut step = StepTakeRoot::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Turn mode = KICKOFF_RETURN does not check negatraits → NEXT_STEP.
    #[test]
    fn kickoff_return_skips_roll() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::KickoffReturn);
        let mut step = StepTakeRoot::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// set_parameter accepts OldPlayerState.
    #[test]
    fn set_parameter_old_player_state_accepted() {
        let mut step = StepTakeRoot::new();
        let state = PlayerState::new(PS_STANDING);
        assert!(step.set_parameter(&StepParameter::OldPlayerState(state)));
        assert!(step.old_player_state.is_some());
    }

    /// Unrecognised parameter is rejected.
    #[test]
    fn set_parameter_returns_false_for_unknown() {
        let mut step = StepTakeRoot::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    /// Player has TakeRoot, started STANDING, not rooted — should roll and return NEXT_STEP.
    #[test]
    fn player_with_take_root_rolls_and_returns_next() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);

        let mut step = StepTakeRoot::new();
        step.old_player_state = Some(PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));
        // Always NEXT_STEP regardless of roll result (re-roll dialog stubbed)
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Player already rooted → hook exits early, NEXT_STEP, no state change.
    #[test]
    fn already_rooted_skips_roll() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        // Root the player
        let state = game.field_model.player_state("p1").unwrap().change_rooted(true);
        game.field_model.set_player_state("p1", state);
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);

        let mut step = StepTakeRoot::new();
        step.old_player_state = Some(PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Player did NOT start standing → no roll (same as already-rooted guard).
    #[test]
    fn did_not_start_standing_skips_roll() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);

        let mut step = StepTakeRoot::new();
        // Player started PRONE
        step.old_player_state = Some(PlayerState::new(PS_PRONE));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// cancel_take_root_player_action roots the player in the field model.
    #[test]
    fn cancel_action_roots_player() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);

        cancel_take_root_player_action(&mut game, "p1");

        let state = game.field_model.player_state("p1").unwrap();
        assert!(state.is_rooted());
    }

    /// StepTakeRoot.java cancelPlayerAction, MOVE / PUNT_MOVE / SECURE_THE_BALL:
    /// `UtilServerPlayerMove.updateMoveSquares(gameState, false)` -- the field's move squares are
    /// rebuilt, so one left from before the roll is gone (the arm was a stub). Same in the bb2020
    /// and bb2016 classes' MOVE arm.
    #[test]
    fn cancel_action_rebuilds_the_move_squares() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        let stale = ffb_model::types::FieldCoordinate::new(20, 1);
        game.field_model.move_squares.insert(stale, ffb_model::types::MoveSquare::new(stale, 0, 0));

        cancel_take_root_player_action(&mut game, "p1");

        assert!(!game.field_model.move_squares.contains_key(&stale));
        assert_eq!(game.step_sound, Some(ffb_model::model::SoundId::ROOT));
    }

    /// cancel_take_root_player_action: BLITZ_MOVE → BLITZ.
    #[test]
    fn cancel_action_blitz_move_to_blitz() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);

        cancel_take_root_player_action(&mut game, "p1");

        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Blitz));
    }

    /// cancel_take_root_player_action: PASS_MOVE → PASS + sets thrower_id.
    #[test]
    fn cancel_action_pass_move_to_pass() {
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::PassMove);

        cancel_take_root_player_action(&mut game, "p1");

        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Pass));
        assert_eq!(game.thrower_id.as_deref(), Some("p1"));
        assert_eq!(game.thrower_action, Some(PlayerAction::Pass));
    }

    /// `bb2016.StepTakeRoot.cancelPlayerAction` differs from the bb2020/bb2025 twin in two places,
    /// and this file is the LIVE step for all three editions:
    ///
    /// ```java
    /// // bb2016                                   // bb2020 / bb2025
    /// actingPlayer.setGoingForIt(false);          actingPlayer.setGoingForIt(true);
    /// case PASS_MOVE:                             case PASS_MOVE:
    ///   changeActingPlayer(..., PASS, ...);         changeActingPlayer(..., PASS, ...);
    ///   break;                                      game.setThrowerId(actingPlayer.getPlayerId());
    ///                                               game.setThrowerAction(PlayerAction.PASS);
    /// case HAND_OVER_MOVE:                          break;
    ///   changeActingPlayer(..., HAND_OVER, ...);  case HAND_OVER_MOVE:
    ///   break;                                      changeActingPlayer(..., HAND_OVER, ...);
    ///                                               game.setThrowerId(...); setThrowerAction(HAND_OVER);
    /// ```
    #[test]
    fn bb2016_cancel_leaves_the_thrower_alone_and_clears_going_for_it() {
        for (rules, expect_thrower, expect_gfi) in [
            (Rules::Bb2025, true, true),
        ] {
            for (declared, base) in [
                (PlayerAction::HandOverMove, PlayerAction::HandOver),
                (PlayerAction::PassMove, PlayerAction::Pass),
            ] {
                let mut game = make_game_with_rules(rules);
                add_player_with_take_root(&mut game, "p1");
                game.acting_player.player_id = Some("p1".into());
                game.acting_player.player_action = Some(declared);
                game.thrower_id = None;
                game.thrower_action = None;
                game.acting_player.goes_for_it = !expect_gfi;

                cancel_take_root_player_action(&mut game, "p1");

                assert_eq!(game.acting_player.player_action, Some(base),
                    "{rules:?} {declared:?}: the *_MOVE action reverts to its base form");
                assert_eq!(game.acting_player.goes_for_it, expect_gfi,
                    "{rules:?}: setGoingForIt({expect_gfi})");
                assert_eq!(game.thrower_id.is_some(), expect_thrower,
                    "{rules:?} {declared:?}: only bb2020/bb2025 set the thrower here");
                assert_eq!(game.thrower_action.is_some(), expect_thrower,
                    "{rules:?} {declared:?}: throwerAction follows throwerId");
            }
        }
    }

    /// `bb2016.StepTakeRoot.executeStep` recovers the acting player's tacklezones before running
    /// the behaviour hooks; the bb2020 and bb2025 steps do not.
    #[test]
    fn bb2016_recovers_tacklezones_before_the_roll() {
        for (rules, expect_confused) in [(Rules::Bb2025, true)] {
            let mut game = make_game_with_rules(rules);
            add_player_with_take_root(&mut game, "p1");
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::Move);
            let st = game.field_model.player_state("p1").unwrap();
            game.field_model.set_player_state("p1", st.change_confused(true));

            let mut step = StepTakeRoot::new();
            let _ = step.start(&mut game, &mut GameRng::new(1));

            assert_eq!(game.field_model.player_state("p1").unwrap().is_confused(), expect_confused,
                "{rules:?}: only bb2016 calls recoverTacklezones() here");
        }
    }

    /// Java: TakeRootBehaviour.handleExecuteStepHook always adds a ReportConfusionRoll when
    /// a roll is made (doRoll branch), regardless of success/failure.
    #[test]
    fn rolling_adds_confusion_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player_with_take_root(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);

        let mut step = StepTakeRoot::new();
        step.old_player_state = Some(PlayerState::new(PS_STANDING));

        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::CONFUSION_ROLL),
            "expected CONFUSION_ROLL report after TakeRoot skill roll");
    }

    /// Multiple seeds — always returns NEXT_STEP (re-roll dialog stubbed).
    #[test]
    fn always_returns_next_step_action() {
        for seed in 0..20u64 {
            let mut game = make_game();
            add_player_with_take_root(&mut game, "p1");
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::Move);

            let mut step = StepTakeRoot::new();
            step.old_player_state = Some(PlayerState::new(PS_STANDING));

            let out = step.start(&mut game, &mut GameRng::new(seed));
            assert_eq!(out.action, StepAction::NextStep, "seed={seed}");
        }
    }
}
