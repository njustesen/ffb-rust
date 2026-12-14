/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepFoulAppearance` (BB2020 + BB2025).
///
/// Handles the Foul Appearance skill in the block/attack sequence.
/// Needs `GOTO_LABEL_ON_FAILURE` initialisation parameter.
///
/// Java flow (via FoulAppearanceBehaviour.handleExecuteStepHook, BB2020 edition):
/// 1. Resolve defender from TargetSelectionState (if set) or game.defender_id.
/// 2. If defender has FoulAppearance AND attacker lacks forceRollBeforeBeingBlocked cancel:
///    a. If re-rolling: consume re-roll or → handleFailure (hasBlocked=true, turnStarted=true → goto)
///    b. Roll 1d6 (rollSkill); success = roll >= minimumRollResistingFoulAppearance (= 2)
///    c. On success: commitTargetSelection + NEXT_STEP
///    d. On failure: ask for re-roll, or → handleFailure
/// 3. Else: NEXT_STEP immediately
///
/// Java: `StepFoulAppearance extends AbstractStepWithReRoll` (mixed, BB2020 + BB2025).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::ReRollState;

/// Java `StepFoulAppearance.StepState` and the re-roll fields, as the hooks see them.
#[derive(Debug, Default)]
pub struct StepFoulAppearanceHookState {
    pub goto_label_on_failure: String,
    pub re_roll_state: ReRollState,
    pub roll: i32,
    pub outcome: Option<StepOutcome>,
}

/// Java: `StepFoulAppearance` (mixed, BB2020 + BB2025).
pub struct StepFoulAppearance {
    /// Java: `state.goToLabelOnFailure` (mandatory init param GOTO_LABEL_ON_FAILURE).
    pub goto_label_on_failure: String,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// Roll value (0 = not yet rolled)
    pub roll: i32,
}

impl StepFoulAppearance {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self {
            goto_label_on_failure: goto_label_on_failure.into(),
            re_roll_state: ReRollState::new(),
            roll: 0,
        }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`; the edition's FoulAppearanceBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepFoulAppearanceHookState {
            goto_label_on_failure: self.goto_label_on_failure.clone(),
            re_roll_state: std::mem::take(&mut self.re_roll_state),
            roll: self.roll,
            outcome: None,
        };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::FoulAppearance, &mut hs);
        self.re_roll_state = hs.re_roll_state;
        self.roll = hs.roll;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepFoulAppearance {
    fn default() -> Self { Self::new("") }
}

impl Step for StepFoulAppearance {
    fn id(&self) -> StepId { StepId::FoulAppearance }

    /// Java `toJsonValue` (:79-83) after AbstractStepWithReRoll's keys: GOTO_LABEL_ON_FAILURE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = crate::step::step_json::JsonIn(obj).label("gotoLabelOnFailure");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: true } => self.execute_step(game, rng),
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, SkillId, PlayerType, PlayerGender, TurnMode, PlayerState};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, id: &str, skills: Vec<SkillId>) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.iter().map(|&s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
    }

    #[test]
    fn no_defender_returns_next_step() {
        let mut step = StepFoulAppearance::new("fail");
        let mut game = make_game();
        game.defender_id = None;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn defender_without_foul_appearance_returns_next() {
        let mut game = make_game();
        add_player(&mut game, "def", vec![]);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Regression (necromantic bb2025 seed 6, i=20): Java only ever SETS `game.defenderId` for an
    /// action that can block — StepInitBlocking, StepInitFouling, or StepEndMoving's blitz defender.
    /// A PASS_MOVE leaves it null, so Java's `getDefender()` is null here and it rolls nothing.
    /// Rust reuses `block_defender_id` as a generic target channel, so a pass RECEIVER lands in
    /// `game.defender_id`; without this guard the step rolled a Foul Appearance check against our
    /// OWN receiver, spending a d6 Java never spends and putting the whole dice stream one ahead.
    #[test]
    fn pass_move_does_not_roll_foul_appearance_against_its_receiver() {
        let mut game = make_game();
        add_player(&mut game, "thrower", vec![]);
        add_player(&mut game, "receiver", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("thrower".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::PassMove);
        // The receiver arrives through the same channel a block defender would.
        game.defender_id = Some("receiver".into());

        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let out = StepFoulAppearance::new("fail").start(&mut game, &mut rng);

        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(
            rng.call_count, before,
            "a PassMove must spend NO dice on Foul Appearance — Java's defenderId is null here"
        );
    }

    /// bb2025 AnimalSavageryBehaviour.lashOut :225 makes the lashed team-mate the defender, and
    /// FoulAppearanceBehaviour :47-56 reads `game.getDefender()` whatever the action, so a MOVE
    /// whose lash-out hit a Foul-Appearance team-mate rolls the d6 (FUMBBL 1965329 tape command
    /// 887: Java spent 5 dice, Rust 4).
    #[test]
    fn move_rolls_foul_appearance_against_a_lashed_out_team_mate() {
        let mut game = make_game();
        add_player(&mut game, "savage", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, "victim", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("savage".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        game.defender_id = Some("victim".into());

        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        StepFoulAppearance::new("fail").start(&mut game, &mut rng);

        assert_eq!(rng.call_count, before + 1, "Java rolls one d6 against the lashed team-mate");
    }

    #[test]
    fn successful_roll_returns_next_step() {
        let mut game = make_game();
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        // Java only ever sets `defenderId` for a block/blitz/foul, so the roll is only reachable
        // under such an action; give the acting player one rather than relying on the old
        // action-blind behaviour.
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Block);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        step.roll = 2; // success (>= 2)
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    // (Java's bb2016 class and its failure path are tested in `bb2016/step_foul_appearance.rs`.)

    #[test]
    fn failed_roll_no_reroll_goes_to_label() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        // Java only ever sets `defenderId` for a block/blitz/foul, so the roll is only reachable
        // under such an action; give the acting player one rather than relying on the old
        // action-blind behaviour.
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Block);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fa_fail");
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fa_fail"));
        assert!(game.acting_player.has_blocked);
        assert!(game.turn_data().turn_started);
    }

    #[test]
    fn failed_roll_with_trr_offers_reroll() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        // Java only ever sets `defenderId` for a block/blitz/foul, so the roll is only reachable
        // under such an action; give the acting player one rather than relying on the old
        // action-blind behaviour.
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Block);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    /// Java edition split: bb2020's handleFailure publishes END_PLAYER_ACTION only for
    /// GAZE/block actions — a failed BLITZ Foul Appearance keeps the activation alive (the
    /// blitz move continues); bb2025 also ends blitzes.
    #[test]
    fn failed_blitz_fa_ends_action_only_in_bb2025() {
        use crate::skill_behaviour::bb2025::foul_appearance_behaviour::{fail_fa, FoulAppearanceEdition};
        for (rules, ed, expect_end) in [(ffb_model::enums::Rules::Bb2020, FoulAppearanceEdition::BB2020, false),
                                        (ffb_model::enums::Rules::Bb2025, FoulAppearanceEdition::BB2025, true)] {
            let mut game = make_game();
            game.rules = rules;
            game.home_playing = true;
            game.acting_player.player_id = Some("atk".into());
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Blitz);
            let mut hs = StepFoulAppearanceHookState { goto_label_on_failure: "END_BLOCKING".into(), ..Default::default() };
            let out = fail_fa(&mut game, &mut hs, ed);
            let ended = out.published.iter().any(|p| matches!(
                p, crate::step::framework::StepParameter::EndPlayerAction(true)));
            assert_eq!(ended, expect_end, "{rules:?}");
        }
    }

    #[test]
    fn set_parameter_goto_label_on_failure() {
        let mut step = StepFoulAppearance::new("old_label");
        let accepted = step.set_parameter(&StepParameter::GotoLabelOnFailure("new_label".into()));
        assert!(accepted);
        assert_eq!(step.goto_label_on_failure, "new_label");
    }

    #[test]
    fn set_parameter_rejects_unknown() {
        let mut step = StepFoulAppearance::new("fail");
        let rejected = !step.set_parameter(&StepParameter::EndTurn(true));
        assert!(rejected);
    }

    #[test]
    fn failed_with_standing_up_blitz_move_sets_player_prone() {
        use ffb_model::enums::{PlayerAction, PS_PRONE, PS_STANDING};
        let mut game = make_game();
        // 3.2.0 behaviour (JUMP_UP_BEFORE_FOUL_APPEARANCE removes the bb2025 revert at 0909).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.acting_player.standing_up = true;
        game.acting_player.has_blocked = false;
        game.field_model.set_player_state("atk", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fa_fail");
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        // Player should be set to PRONE + inactive
        let state = game.field_model.player_state("atk").unwrap();
        assert_eq!(state.base(), PS_PRONE);
        assert!(!state.is_active());
    }

    /// BB2020 bridge: a failed Foul Appearance must leave a BB2020 blitzer PRONE. Java never needs
    /// `BLITZ` in the revert list because it resolves Foul Appearance in `SelectBlitzTarget`, before
    /// the stand-up; Rust's single-command blitz has no abort point there, so it reverts instead.
    /// BB2025/BB2016 must keep Java's list exactly — a `Blitz` action does NOT revert there.
    #[test]
    fn bb2020_failed_foul_appearance_reverts_a_blitzer_to_prone() {
        use ffb_model::enums::{PlayerAction, PS_PRONE, PS_STANDING, Rules};
        let run = |rules: Rules| {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.set_turn_mode(TurnMode::Regular);
            game.home_playing = true;
            game.turn_data_home.rerolls = 0;
            add_player(&mut game, "atk", vec![]);
            add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
            game.acting_player.player_id = Some("atk".into());
            game.acting_player.player_action = Some(PlayerAction::Blitz);
            game.acting_player.standing_up = true;
            game.field_model.set_player_state("atk", PlayerState::new(PS_STANDING));
            game.defender_id = Some("def".into());
            let mut step = StepFoulAppearance::new("fa_fail");
            step.roll = 1; // guaranteed failure (minimum is 2)
            step.start(&mut game, &mut GameRng::new(0));
            game.field_model.player_state("atk").unwrap().base()
        };
        assert_eq!(run(Rules::Bb2020), PS_PRONE,
            "a BB2020 blitzer that fails Foul Appearance must end up prone, as it does in Java");
        assert_eq!(run(Rules::Bb2025), PS_STANDING,
            "BB2025 keeps Java's revert list exactly — BLITZ is not in it");
    }

    /// Frenzy forces a second block, which re-runs this step. By then the FIRST Foul Appearance
    /// roll has succeeded and Java has committed the stand-up, so a failure on the second roll must
    /// leave the blitzer Standing. necromantic seed 37 step 182: FA 4 (pass), block 4 (push),
    /// Frenzy FA 1 (fail) — Java h01 Standing, Rust was reverting it to Prone.
    #[test]
    fn bb2020_blitzer_that_has_already_blocked_is_not_reverted_to_prone() {
        use ffb_model::enums::{PlayerAction, PS_STANDING, Rules};
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        game.acting_player.standing_up = true;
        game.acting_player.has_blocked = true; // the Frenzy re-entry
        game.field_model.set_player_state("atk", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fa_fail");
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_state("atk").unwrap().base(), PS_STANDING);
    }

    #[test]
    fn failed_with_blitzing_action_sets_blitz_used_and_target_selection_failed() {
        use ffb_model::enums::PlayerAction;
        use ffb_model::model::target_selection_state::{TargetSelectionState, TargetSelectionStatus};
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        game.defender_id = Some("def".into());
        let ts = TargetSelectionState::new("def");
        game.field_model.target_selection_state = Some(ts);
        let mut step = StepFoulAppearance::new("fa_fail");
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().blitz_used);
        assert_eq!(
            game.field_model.target_selection_state.as_ref().map(|ts| ts.status),
            Some(TargetSelectionStatus::FAILED)
        );
        assert!(game.defender_id.is_none());
    }

    #[test]
    fn failed_with_blitz_action_publishes_end_player_action() {
        // bb2025 FoulAppearanceBehaviour.handleFailure adds `isBlitzing()` to the
        // END_PLAYER_ACTION condition (bb2020 does not) — this crate targets bb2025.
        use ffb_model::enums::PlayerAction;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fa_fail");
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(
            out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "blitzing action should publish EndPlayerAction(true) on failure (bb2025)"
        );
    }

    #[test]
    fn failed_with_block_action_publishes_end_player_action() {
        use ffb_model::enums::PlayerAction;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fa_fail");
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }
}
