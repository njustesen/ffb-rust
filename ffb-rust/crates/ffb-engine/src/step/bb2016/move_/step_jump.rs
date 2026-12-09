use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_id::ReportId;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::ReRollState;
use ffb_mechanics::jump_mechanic::JumpMechanic as JumpMechanicTrait;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.move.StepJump.
///
/// BB2016 StepJump holds a single `StepState { goToLabelOnFailure }` and delegates
/// all logic to `executeStepHooks(this, state)` in Java.
///
/// The hook is the bb2016 LeapBehaviour (`skill_behaviour/bb2016/leap_behaviour.rs`).
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory).
///
/// Logic:
/// - If !actingPlayer.isJumping() → NEXT_STEP
/// - Roll 1d6 vs minimum_roll_base_bb2016(agility, jump modifiers)
/// - Success → clear jumping, NEXT_STEP + JUMPED(true)
/// - Failure → TRR offer if available, else fail_jump: GOTO_LABEL + COORDINATE_FROM
///
/// BB2016's JumpModifierCollection is empty, but `super.findModifiers` still supplies the
/// player's own registered modifiers -- `bb2016.VeryLongLegs` registers a REGULAR -1.
/// BB2016 agility_with_modifiers() == agility (no stat-injury pipeline yet).
/// The only bb2016 behaviour hooked into StepJump is `skillbehaviour/bb2016/LeapBehaviour`, which
/// this step inlines; bb2016's DivingTackleBehaviour hooks StepDivingTackle only, so there is no
/// Diving Tackle on a leap in bb2016 (§Q3.5: the old "skipped in headless" note was stale).
/// canStillJump: wired via BB2016 JumpMechanic.
pub struct StepJumpState {
    /// Java: StepState.goToLabelOnFailure
    pub goto_label_on_failure: String,
    /// Internal roll (not a Java field — it's local in executeStepHooks)
    pub roll: i32,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
}

impl StepJumpState {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            roll: 0,
            re_roll_state: ReRollState::new(),
        }
    }
}

impl Default for StepJumpState {
    fn default() -> Self { Self::new(String::new()) }
}

/// Java `StepJump` (bb2016): holds the state, read and written by the bb2016 LeapBehaviour.
pub struct StepJump {
    pub state: StepJumpState,
}

impl std::ops::Deref for StepJump {
    type Target = StepJumpState;
    fn deref(&self) -> &StepJumpState { &self.state }
}

impl std::ops::DerefMut for StepJump {
    fn deref_mut(&mut self) -> &mut StepJumpState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepJumpHookState {
    pub state: StepJumpState,
    pub outcome: Option<StepOutcome>,
}

impl StepJump {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self { state: StepJumpState::new(goto_label_on_failure) }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepJumpHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::Jump, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepJump {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepJump {
    fn id(&self) -> StepId { StepId::Jump }

    /// Java bb2016 `StepJump.toJsonValue` (:88-92) after AbstractStepWithReRoll's keys.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.state.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.state.goto_label_on_failure));
    }

    /// Java bb2016 `StepJump.initFrom` (:95-...): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.state.re_roll_state.init_json(obj);
        self.state.goto_label_on_failure = crate::step::step_json::JsonIn(obj).label("gotoLabelOnFailure");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_state.re_roll_source = None;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }
}



#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, SkillId, TurnMode};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    fn add_player_ag3(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::Leap)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some(id.into());
    }

    #[test]
    fn not_jumping_returns_next_step() {
        let mut game = make_game();
        game.acting_player.jumping = false;
        let mut step = StepJump::new("fail".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn jumping_without_leap_skill_returns_next_step() {
        // canStillJump requires unused Leap skill — no skill → skip jump
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], // no Leap skill
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.jumping = true;
        let mut step = StepJump::new("fail".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    /// Java bb2016 LeapBehaviour :64-67: SUCCESS clears jumping, marks the skill used and goes to
    /// the next step; nothing is published (JUMPED exists only in bb2025 StepJump).
    fn jumping_success_clears_jumping_and_publishes_nothing() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        let mut step = StepJump::new("fail".into());
        step.roll = 4; // ag=3, min=3, 4>=3 → success
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.acting_player.jumping);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::Jumped(_))));
    }

    #[test]
    fn failure_goes_to_failure_label() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn failure_clears_jumping_flag() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.jumping);
    }

    #[test]
    fn failure_with_trr_offers_reroll_prompt() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    #[test]
    fn decline_reroll_goes_to_failure_label() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn decline_reroll_does_not_clear_jumping_flag() {
        // Java (LeapBehaviour.handleExecuteStepHook): the reRollSource==null||!useReRoll(...)
        // branch (declined re-roll) publishes INJURY_TYPE + GOTO_LABEL but does NOT call
        // actingPlayer.setJumping(false) — only the leap() FAILURE branch (no more re-rolls
        // available) does that. `jumping` must remain true after a declined re-roll.
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert!(game.acting_player.jumping,
            "declined re-roll must not clear the jumping flag (Java LeapBehaviour does not call setJumping(false) here)");
    }

    #[test]
    fn accept_reroll_with_success_returns_next_step() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        // Corrected FROM the Java. This used to set `step.roll = 5` by hand and assert success,
        // which only worked because the OFFER zeroed the roll — the very thing that made a
        // DECLINED offer reach `handleFailure` with `roll == 0`. Java keeps `roll` across the
        // offer and draws a fresh die only once `useReRoll` has consumed one, so what this can
        // pin is that a CONSUMED re-roll replaces the die at all.
        step.roll = 5;
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
        assert_ne!(step.roll, 5, "an accepted re-roll draws a FRESH die");
        assert!(matches!(out.action, StepAction::NextStep | StepAction::GotoLabel),
            "and resolves the jump on it, either way");
    }

    /// The other half, and the one that was wrong: a DECLINED offer must reach the failure path
    /// with the roll that was actually made. `bb2016.LeapBehaviour` takes the
    /// `reRollSource == null || !useReRoll(...)` branch there, which does NOT clear `jumping` and
    /// does not touch `roll`; BB2020/BB2025's `handleFailure` reads `roll > 1` to decide whether
    /// the faller lands on the target square or is put back at `moveStart`.
    #[test]
    fn a_declined_reroll_keeps_the_roll_that_was_made() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepJump::new("fail".into());
        step.roll = 2;
        let offer = step.start(&mut game, &mut GameRng::new(0));
        assert!(offer.prompt.is_some(), "a failed 2 against 4+ is offered a team re-roll");
        assert_eq!(step.roll, 2, "the offer must NOT clear the roll");
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.roll, 2, "and declining must not draw a die either");
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn set_parameter_goto_label_on_failure_accepted() {
        let mut step = StepJump::new("old".into());
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("new".into())));
        assert_eq!(step.goto_label_on_failure, "new");
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepJump::new("fail".into());
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn failure_publishes_steady_footing_context_drop_jump() {
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    #[test]
    fn success_adds_jump_roll_report() {
        // Java (LeapBehaviour): addReport(new ReportJumpRoll(...)) on success
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        let mut step = StepJump::new("fail".into());
        step.roll = 4; // ag=3, min=3, success
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::JUMP_ROLL),
            "JUMP_ROLL report should be added on a successful jump"
        );
    }

    #[test]
    fn failure_adds_jump_roll_report() {
        // Java (LeapBehaviour): addReport is called regardless of success/failure
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 1; // failure
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::JUMP_ROLL),
            "JUMP_ROLL report should be added on a failed jump"
        );
    }

    /// BACKLOG E12, written FROM `bb2016.LeapBehaviour`: both the SUCCESS and the FAILURE arm of
    /// `leap(step)` run `actingPlayer.markSkillUsed(skill)`. That mark is BB2016's whole
    /// once-per-activation rule, since `JumpMechanic.canStillJump` is
    /// `hasUnusedSkillWithProperty(actingPlayer, canLeap)`.
    #[test]
    fn a_bb2016_leap_is_spent_on_the_acting_player_win_or_lose() {
        for roll in [6, 1] {
            let mut game = make_game();
            add_player_ag3(&mut game, "p1");
            game.acting_player.jumping = true;
            game.home_playing = true;
            game.turn_data_home.rerolls = 0;
            let mut step = StepJump::new("fail".into());
            step.roll = roll;
            step.start(&mut game, &mut GameRng::new(0));
            assert!(game.acting_player.used_skills.contains(&SkillId::Leap),
                "roll {roll}: Leap must be marked used on the ACTING PLAYER");
            assert!(!ffb_mechanics::bb2016::jump_mechanic::JumpMechanic::new()
                .can_still_jump(&game, &game.acting_player.clone()),
                "roll {roll}: and that is what stops a second jump in the same activation");
        }
    }

    /// The BB2016 target itself, from `bb2016.AgilityMechanic.minimumRollJump`
    /// (`max(2, getAgilityRollBase(ag) + modifiers)`, the old `7 - AG` scale) plus
    /// `bb2016.VeryLongLegs`'s `JumpModifier("Very Long Legs", -1, REGULAR)`, which
    /// `LeapBehaviour`'s `modifierFactory.findModifiers(...)` picks up. An AG3 leaper needs a 4+
    /// bare and a 3+ with the mutation; the step used to compute BOTH from the BB2020 formula
    /// with no modifiers at all, which happened to give 3 for the AG3+mutation case and the
    /// wrong answer everywhere else.
    #[test]
    fn bb2016_jump_target_is_the_old_scale_and_honours_very_long_legs() {
        // Bare AG3 leaper: 7 - 3 = 4+, so a 3 FAILS.
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.acting_player.jumping = true;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 3;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel,
            "AG3 with no mutation needs 4+, so a 3 falls down");

        // The same 3 with Very Long Legs is a 3+ and SUCCEEDS.
        let mut game = make_game();
        add_player_ag3(&mut game, "p1");
        game.team_home.player_mut("p1").unwrap()
            .starting_skills.push(SkillWithValue::new(SkillId::VeryLongLegs));
        game.acting_player.jumping = true;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let mut step = StepJump::new("fail".into());
        step.roll = 3;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep,
            "Very Long Legs is a flat -1 on the BB2016 jump");
    }
}
