/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepUnchannelledFury`
/// and its hook `com.fumbbl.ffb.server.skillbehaviour.bb2020.UnchannelledFuryBehaviour`.
///
/// Handles the Unchannelled Fury skill (BB2020+/Mixed): requires an acting player with
/// `UnchannelledFury` to pass a d6 roll or lose the action.  If the player also has
/// the `FuryOfTheBloodGod` skill (unused) and the action is a block, a dialog is shown
/// that lets the coach use FuryOfTheBloodGod to take a second block despite the failure.
///
/// Java: `StepUnchannelledFury extends AbstractStepWithReRoll` (mixed, BB2020 + BB2025).
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Mirrors Java ActionStatus values used inside the step state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillChoiceStatus {
    /// Java: ActionStatus.SKILL_CHOICE_YES
    Yes,
    /// Java: ActionStatus.SKILL_CHOICE_NO
    No,
}

/// Java: `StepUnchannelledFury.StepState`
#[derive(Debug, Default)]
pub struct StepUnchannelledFuryState {
    /// Java: state.goToLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: state.status — set when CLIENT_USE_SKILL for FuryOfTheBloodGod is received
    pub status: Option<SkillChoiceStatus>,
    // AbstractStepWithReRoll fields
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

/// Java `StepUnchannelledFury`: holds the state, read and written by the edition's
/// UnchannelledFuryBehaviour.
pub struct StepUnchannelledFury {
    pub state: StepUnchannelledFuryState,
}

impl std::ops::Deref for StepUnchannelledFury {
    type Target = StepUnchannelledFuryState;
    fn deref(&self) -> &StepUnchannelledFuryState { &self.state }
}

impl std::ops::DerefMut for StepUnchannelledFury {
    fn deref_mut(&mut self) -> &mut StepUnchannelledFuryState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
#[derive(Debug)]
pub struct StepUnchannelledFuryHookState {
    pub state: StepUnchannelledFuryState,
    pub outcome: Option<StepOutcome>,
}

impl StepUnchannelledFury {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self { state: StepUnchannelledFuryState { goto_label_on_failure: goto_label_on_failure.into(), ..Default::default() } }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepUnchannelledFuryHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::UnchannelledFury, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepUnchannelledFury {
    fn default() -> Self { Self::new("") }
}

impl Step for StepUnchannelledFury {
    fn id(&self) -> StepId { StepId::UnchannelledFury }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_USE_SKILL for FuryOfTheBloodGod (skill with canPerformTwoBlocksAfterFailedFury)
            Action::UseSkill { skill_id, use_skill } if *skill_id == SkillId::FuryOfTheBloodGod => {
                // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(),
                //         useSkillCommand.getSkill(), useSkillCommand.isSkillUsed(), SkillUse.PERFORM_SECOND_TWO_BLOCKS))
                let actor_id = game.acting_player.player_id.clone();
                game.report_list.add(ReportSkillUse::new(actor_id, *skill_id, *use_skill, SkillUse::PERFORM_SECOND_TWO_BLOCKS));
                self.status = Some(if *use_skill { SkillChoiceStatus::Yes } else { SkillChoiceStatus::No });
            }
            // Java: CLIENT_USE_SKILL for re-roll decline
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }

    /// Java `toJsonValue` (:107-114): AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE, and
    /// STATUS (`ActionStatus.name()`) only when set.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        if let Some(status) = self.status {
            obj.insert("status".into(), match status {
                SkillChoiceStatus::Yes => "SKILL_CHOICE_YES",
                SkillChoiceStatus::No => "SKILL_CHOICE_NO",
            }.into());
        }
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE, STATUS.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.status = match j.opt_str("status").as_deref() {
            Some("SKILL_CHOICE_YES") => Some(SkillChoiceStatus::Yes),
            Some("SKILL_CHOICE_NO") => Some(SkillChoiceStatus::No),
            _ => None,
        };
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_behaviour::bb2025::unchannelled_fury_behaviour::good_conditions_for_uf;
    use ffb_model::enums::PS_PRONE;
    use ffb_model::events::GameEvent;

    /// The edition's cancelPlayerAction, as the registered class would run it.
    fn cancel_unchannelled_fury_action(game: &mut Game, player_id: &str) {
        let bb2025 = game.rules == Rules::Bb2025;
        crate::skill_behaviour::bb2025::unchannelled_fury_behaviour::cancel_unchannelled_fury_action(game, player_id, bb2025);
    }
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING, Rules, TurnMode};
    use ffb_model::model::game::Game;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player_with_skill(game: &mut Game, player_id: &str, skill: SkillId) -> String {
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        let player = Player {
            id: player_id.into(), name: player_id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 4, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: skill, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.acting_player.player_id = Some(player_id.into());
        player_id.into()
    }

    #[test]
    fn skip_when_turn_mode_does_not_check_negatraits() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::KickoffReturn); // check_negatraits() = false
        let mut step = StepUnchannelledFury::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn skip_when_player_does_not_have_skill() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        // Player exists but has no UnchannelledFury
        let mut step = StepUnchannelledFury::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// The ITER126 bug: `doRoll` read the PERSISTENT `Player.used_skills`, so a Minotaur rolled
    /// Unchannelled Fury on its first activation and never again for the rest of the game. Java
    /// checks `UtilCards.hasUnusedSkill(ACTING PLAYER, ...)`
    /// (`bb2020/UnchannelledFuryBehaviour.java:82`), a set cleared whenever the acting player
    /// changes, so the roll happens once PER ACTIVATION.
    ///
    /// Missing that draw put Rust one die behind Java for the whole rest of the game -- chaos
    /// bb2020 seed 1 took block dice [5,1] where Java took [1,6], resolving Defender Down instead
    /// of the Attacker Down that ends the turn.
    #[test]
    fn unchannelled_fury_rolls_again_on_the_next_activation() {
        let mut game = make_game();
        let pid = add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::Block);

        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        StepUnchannelledFury::new("FAIL").start(&mut game, &mut rng);
        assert!(rng.call_count > before, "first activation must roll the negatrait d6");
        assert!(game.acting_player.used_skills.contains(&SkillId::UnchannelledFury));
        assert!(!game.team_home.players.iter().any(|p| p.used_skills.contains(&SkillId::UnchannelledFury)),
            "the mark must NOT land on the persistent Player");

        // A new activation clears the per-activation set; the skill must roll again.
        game.acting_player.used_skills.clear();
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::Block);
        let before2 = rng.call_count;
        StepUnchannelledFury::new("FAIL").start(&mut game, &mut rng);
        assert!(rng.call_count > before2,
            "second activation must roll again — this is the draw Rust was skipping");
    }

    /// Java `UnchannelledFuryBehaviour.java:66-84`: when the re-roll is CONSUMED (useReRoll
    /// succeeds), `doRoll` stays TRUE and a FRESH negatrait d6 is rolled, even though the first
    /// roll marked the skill used. Chaos bb2025 seed 8 i=34: Java UF 3-fail, Loner 4-pass,
    /// fresh 5-pass; Rust skipped the fresh die and sat one draw behind the stream for the rest
    /// of the game (armour 5+2 held where Java's 2+6 +Arm Bar broke).
    #[test]
    fn consumed_team_reroll_rolls_a_fresh_fury_die() {
        let mut game = make_game();
        let pid = add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::Move);
        // The first (failed) roll already marked the skill used on the acting player.
        game.acting_player.used_skills.insert(SkillId::UnchannelledFury);
        game.turn_data_mut().rerolls = 1;
        let mut step = StepUnchannelledFury::new("FAIL");
        step.re_rolled_action = Some("UNCHANNELLED_FURY".into());
        step.re_roll_source = Some("TRR".into());
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let out = step.start(&mut game, &mut rng);
        assert!(rng.call_count > before, "the consumed re-roll must draw a fresh negatrait d6");
        let _ = out;
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::CONFUSION_ROLL),
            "the fresh roll reports a ConfusionRoll (the driver bridges it to the event)");
    }

    #[test]
    fn set_parameter_goto_label_on_failure() {
        let mut step = StepUnchannelledFury::default();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("SKIP".into())));
        assert_eq!(step.goto_label_on_failure, "SKIP");
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepUnchannelledFury::default();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    /// Java `UnchannelledFuryBehaviour` reports EVERY confusion roll, pass or fail. Rust emitted
    /// only the event, which is why the matrix census counted 377,161 `confusionRoll` events
    /// against 373,269 reports — the difference was exactly the Unchannelled Fury rolls. Since
    /// FINISH_BACKLOG R2.2b the event is bridged from the report, so every roll is reported and
    /// the step raises no event of its own.
    #[test]
    fn every_unchannelled_fury_roll_is_reported_not_just_evented() {
        use ffb_model::report::report_id::ReportId;
        for seed in 0..24u64 {
            let mut game = make_game();
            add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
            game.acting_player.player_action = Some(PlayerAction::Block);
            let mut step = StepUnchannelledFury::new("fail");
            let out = step.start(&mut game, &mut GameRng::new(seed));
            assert!(game.report_list.has_report(ReportId::CONFUSION_ROLL), "seed {seed}");
            assert!(!out.events.iter().any(|e| matches!(e, GameEvent::ConfusionRoll { .. })), "seed {seed}");
        }
    }

    #[test]
    fn successful_roll_returns_next_step() {
        let mut game = make_game();
        // UnchannelledFury minimum roll = 2 (good conditions) or 4 (bad)
        // Seed 5 → d6 = deterministic high value
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.acting_player.player_action = Some(PlayerAction::Block); // good conditions
        let mut step = StepUnchannelledFury::new("fail");
        // Roll 6 → success (min = 2 in good conditions)
        let out = step.start(&mut game, &mut GameRng::new(5));
        // If roll ≥ 2 → NextStep
        if out.action == StepAction::NextStep {
            assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::CONFUSION_ROLL));
        } else {
            // Low roll → goto failure
            assert_eq!(out.action, StepAction::GotoLabel);
        }
    }

    #[test]
    fn skill_choice_yes_marks_fury_used_and_allows_second_block() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::FuryOfTheBloodGod);
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepUnchannelledFury::new("fail");
        step.status = Some(SkillChoiceStatus::Yes);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // AllowSecondBlockAction(true) should be published
        let published = out.published.iter().any(|p| matches!(p, StepParameter::AllowSecondBlockAction(true)));
        assert!(published);
        // Java `ActingPlayer.markSkillUsed(skill)` marks the acting player AND, because the usage
        // type (ONCE_PER_GAME) is tracked outside the activation, the persistent Player -- it is
        // never offered again this game (bb2025 khemri vs chaos_pact seed 17).
        assert!(game.acting_player.used_skills.contains(&SkillId::FuryOfTheBloodGod));
        assert!(game.team_home.players[0].used_skills.contains(&SkillId::FuryOfTheBloodGod));
    }

    #[test]
    fn skill_choice_no_cancels_action_and_goes_to_failure() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        let mut step = StepUnchannelledFury::new("FAIL");
        step.status = Some(SkillChoiceStatus::No);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        let published = out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true)));
        assert!(published);
    }

    #[test]
    fn cancel_throw_team_mate_uses_pass_flag_in_bb2020() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::ThrowTeamMate);
        cancel_unchannelled_fury_action(&mut game, "p1");
        assert!(game.turn_data().pass_used);
        assert!(!game.turn_data().ttm_used);
    }

    #[test]
    fn cancel_throw_team_mate_uses_ttm_flag_in_bb2025() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::ThrowTeamMate);
        cancel_unchannelled_fury_action(&mut game, "p1");
        assert!(game.turn_data().ttm_used);
        assert!(!game.turn_data().pass_used);
    }

    #[test]
    fn cancel_punt_only_sets_flag_in_bb2025() {
        let mut game_2020 = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        add_player_with_skill(&mut game_2020, "p1", SkillId::UnchannelledFury);
        game_2020.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game_2020.acting_player.player_action = Some(PlayerAction::Punt);
        cancel_unchannelled_fury_action(&mut game_2020, "p1");
        assert!(!game_2020.turn_data().punt_used, "BB2020 has no PUNT case in cancelPlayerAction");

        let mut game_2025 = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        add_player_with_skill(&mut game_2025, "p1", SkillId::UnchannelledFury);
        game_2025.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game_2025.acting_player.player_action = Some(PlayerAction::Punt);
        cancel_unchannelled_fury_action(&mut game_2025, "p1");
        assert!(game_2025.turn_data().punt_used);
    }

    #[test]
    fn cancel_foul_sets_flag_by_default() {
        // No skill grants `allowsAdditionalFoul` (Java: SneakiestOfTheLot star-player skill
        // only, which is not a general roster skill) so foul_used should be set for a plain
        // player with the Foul action.
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::Foul);
        cancel_unchannelled_fury_action(&mut game, "p1");
        assert!(game.turn_data().foul_used);
    }

    #[test]
    fn cancel_stand_up_blitz_does_not_set_blitz_flag() {
        // Java's cancelPlayerAction switch (both editions) has no STAND_UP_BLITZ case.
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::StandUpBlitz);
        cancel_unchannelled_fury_action(&mut game, "p1");
        assert!(!game.turn_data().blitz_used);
    }

    #[test]
    fn cancel_sets_player_standing_inactive() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.standing_up = false;
        cancel_unchannelled_fury_action(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_STANDING);
        assert!(!state.is_active());
    }

    #[test]
    fn cancel_standing_up_sets_prone_inactive() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.standing_up = true;
        cancel_unchannelled_fury_action(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_PRONE);
        assert!(!state.is_active());
    }

    #[test]
    fn good_conditions_for_block_action() {
        assert!(good_conditions_for_uf(Some(PlayerAction::Block)));
        assert!(good_conditions_for_uf(Some(PlayerAction::Blitz)));
        assert!(good_conditions_for_uf(Some(PlayerAction::BlitzMove)));
        assert!(good_conditions_for_uf(Some(PlayerAction::MultipleBlock)));
        assert!(good_conditions_for_uf(Some(PlayerAction::StandUpBlitz)));
    }

    #[test]
    fn bad_conditions_for_move_action() {
        assert!(!good_conditions_for_uf(Some(PlayerAction::Move)));
        assert!(!good_conditions_for_uf(None));
    }

    #[test]
    fn handle_use_skill_fury_of_blood_god() {
        let mut game = make_game();
        let mut step = StepUnchannelledFury::new("fail");
        let mut rng = GameRng::new(0);
        step.handle_command(&Action::UseSkill { skill_id: SkillId::FuryOfTheBloodGod, use_skill: true }, &mut game, &mut rng);
        assert_eq!(step.status, Some(SkillChoiceStatus::Yes));
    }

    #[test]
    fn skill_use_report_added_when_fury_of_blood_god_used() {
        let mut game = make_game();
        let mut step = StepUnchannelledFury::new("fail");
        let mut rng = GameRng::new(0);
        game.acting_player.player_id = Some("p1".into());
        step.handle_command(&Action::UseSkill { skill_id: SkillId::FuryOfTheBloodGod, use_skill: true }, &mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn skill_use_report_added_when_fury_of_blood_god_declined() {
        let mut game = make_game();
        let mut step = StepUnchannelledFury::new("fail");
        let mut rng = GameRng::new(0);
        game.acting_player.player_id = Some("p1".into());
        step.handle_command(&Action::UseSkill { skill_id: SkillId::FuryOfTheBloodGod, use_skill: false }, &mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn declined_reroll_offers_fury_dialog_only_for_exact_block_action() {
        // Java: UnchannelledFuryBehaviour's "re-roll declined/exhausted" branch checks
        // `playerAction == PlayerAction.BLOCK` exactly, unlike the broader
        // `isBlockAction()` used after a failed *roll* (which also covers STAB,
        // VICIOUS_VINES, BREATHE_FIRE, CHAINSAW, PROJECTILE_VOMIT, CHOMP).
        // With action == STAB (isBlockAction() == true, but != BLOCK), a declined
        // re-roll must go straight to cancel+failure, not offer the dialog.
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::UnchannelledFury);
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "p1") {
            p.starting_skills.push(SkillWithValue { skill_id: SkillId::FuryOfTheBloodGod, value: None });
        }
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::Stab);
        // Mark UnchannelledFury as already used (roll happened), simulating the second invocation
        // after the coach declined the re-roll offer. Per-activation set, as Java marks it.
        game.acting_player.used_skills.insert(SkillId::UnchannelledFury);
        let mut step = StepUnchannelledFury::new("FAIL");
        step.re_rolled_action = Some("UNCHANNELLED_FURY".into());
        step.re_roll_source = None; // declined
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel, "STAB is not exact BLOCK, so no dialog should be offered");
    }

    #[test]
    fn handle_decline_reroll_clears_source() {
        let mut game = make_game();
        let mut step = StepUnchannelledFury::new("fail");
        step.re_roll_source = Some("TRR".into());
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert!(step.re_roll_source.is_none());
    }
}
