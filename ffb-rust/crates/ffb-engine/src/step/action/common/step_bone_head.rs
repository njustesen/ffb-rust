/// 1:1 translation of com.fumbbl.ffb.server.step.action.common.StepBoneHead.
///
/// Resolves the Bone Head negatrait roll. Needs GOTO_LABEL_ON_FAILURE init parameter.
/// On failure: publishes END_PLAYER_ACTION, cancels the current player action,
/// and jumps to goToLabelOnFailure.
///
/// Logic lives in BoneHeadBehaviour.handleExecuteStepHook via dispatch::execute_step_hooks.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::skill_behaviour::dispatch;

// ── Hook state ────────────────────────────────────────────────────────────────

/// Java: StepBoneHead.StepState { ActionStatus status; String goToLabelOnFailure }
/// Extended with AbstractStepWithReRoll fields passed as inputs.
#[derive(Debug)]
pub struct StepBoneHeadHookState {
    /// Input: Java state.goToLabelOnFailure
    pub goto_label_on_failure: String,
    /// Input: Java step.getReRolledAction()
    pub re_rolled_action: Option<String>,
    /// Input: Java step.getReRollSource()
    pub re_roll_source: Option<String>,
    /// Output: set by hook to control step flow (mirrors step.getResult().setNextAction)
    pub outcome: Option<StepOutcome>,
    /// Output: hook may update re-roll state (written back to step after dispatch)
    pub updated_re_rolled_action: Option<String>,
    pub updated_re_roll_source: Option<String>,
}

pub struct StepBoneHead {
    /// Java: state.goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
    // AbstractStepWithReRoll stubs (TODO: translate full re-roll infrastructure)
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepBoneHead {
    pub fn new() -> Self {
        Self {
            goto_label_on_failure: String::new(),
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepBoneHead {
    fn default() -> Self { Self::new() }
}

impl Step for StepBoneHead {
    fn id(&self) -> StepId { StepId::BoneHead }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }

    /// Java `toJsonValue` (:91-95) after AbstractStepWithReRoll's keys: GOTO_LABEL_ON_FAILURE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
    }

    /// Java `initFrom` (:97-103): AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
    }
}

impl StepBoneHead {
    /// Java: StepBoneHead.executeStep() → calls executeStepHooks(this, state).
    /// Logic lives in BoneHeadBehaviour.handleExecuteStepHook (via dispatch).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hook_state = StepBoneHeadHookState {
            goto_label_on_failure: self.goto_label_on_failure.clone(),
            re_rolled_action: self.re_rolled_action.clone(),
            re_roll_source: self.re_roll_source.clone(),
            outcome: None,
            updated_re_rolled_action: None,
            updated_re_roll_source: None,
        };
        dispatch::execute_step_hooks(game, rng, StepId::BoneHead, &mut hook_state);
        if let Some(rra) = hook_state.updated_re_rolled_action {
            self.re_rolled_action = Some(rra);
        }
        if let Some(rrs) = hook_state.updated_re_roll_source {
            self.re_roll_source = Some(rrs);
        }
        hook_state.outcome.unwrap_or_else(StepOutcome::next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, TurnMode, PlayerAction, PS_STANDING, PS_PRONE, SkillId};
    use ffb_model::enums::PlayerState;
    use ffb_model::events::GameEvent;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::FieldCoordinate;
    use crate::action::Action;
    use crate::step::framework::{StepAction, StepParameter};
    use crate::step::framework::test_team;

    fn make_game_with_bone_head_player() -> (Game, String) {
        let player_id = "p1".to_string();
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: player_id.clone(),
            name: "BoneHead".into(),
            nr: 1,
            position_id: "pos1".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::BoneHead, value: None }],
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.acting_player.player_id = Some(player_id.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state(&player_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&player_id, FieldCoordinate::new(5, 7));
        (game, player_id)
    }

    /// Find first seed that gives a specific d6 value.
    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn negatraits_disabled_skips_roll() {
        let (mut game, _) = make_game_with_bone_head_player();
        game.set_turn_mode(TurnMode::KickoffReturn); // check_negatraits() = false
        let mut step = StepBoneHead::new();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty(), "no roll should occur");
    }

    #[test]
    fn player_without_bone_head_skips_roll() {
        let (mut game, _) = make_game_with_bone_head_player();
        game.team_home.players[0].starting_skills.clear();
        let mut step = StepBoneHead::new();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    fn confusion_report(game: &Game) -> ffb_model::report::report_confusion_roll::ReportConfusionRoll {
        game.report_list.get_reports().iter()
            .find_map(|r| (r.as_ref() as &dyn std::any::Any)
                .downcast_ref::<ffb_model::report::report_confusion_roll::ReportConfusionRoll>().cloned())
            .expect("a ReportConfusionRoll")
    }

    #[test]
    fn successful_roll_returns_next_step_with_event() {
        let seed = seed_for_d6(4);
        let (mut game, _) = make_game_with_bone_head_player();
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
        // The ConfusionRoll event is the driver's bridge of this report (FINISH_BACKLOG R2.2b).
        let r = confusion_report(&game);
        assert!(r.base.successful, "roll >= 2 should not confuse");
        assert_eq!(r.base.roll, 4);
        assert!(!outcome.events.iter().any(|e| matches!(e, GameEvent::ConfusionRoll { .. })));
        assert!(outcome.published.is_empty());
    }

    #[test]
    fn failed_roll_goes_to_label_and_confuses_player() {
        let seed = seed_for_d6(1);
        let (mut game, player_id) = make_game_with_bone_head_player();
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL_LABEL".into();
        let mut rng = GameRng::new(seed);
        let outcome = step.start(&mut game, &mut rng);

        assert_eq!(outcome.action, StepAction::GotoLabel);
        assert_eq!(outcome.goto_label.as_deref(), Some("FAIL_LABEL"));
        assert!(!confusion_report(&game).base.successful);
        assert!(matches!(outcome.published.first(), Some(StepParameter::EndPlayerAction(true))));

        let state = game.field_model.player_state(&player_id).unwrap();
        assert!(state.is_confused(), "standing player should be confused");
        assert!(!state.is_active());
    }

    #[test]
    fn failed_roll_standing_up_makes_player_prone() {
        let seed = seed_for_d6(1);
        let (mut game, player_id) = make_game_with_bone_head_player();
        // 3.2.0 behaviour; STAND_UP_CONFUSION (0909) adds confused, see action::common tests.
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.acting_player.standing_up = true;
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);

        let state = game.field_model.player_state(&player_id).unwrap();
        assert_eq!(state.base(), PS_PRONE);
        assert!(!state.is_active());
        // Java bb2025 BoneHeadBehaviour.cancelPlayerAction: the standing-up branch is
        // `changeBase(PRONE).changeActive(false)` — no confused (no Java site combines PRONE
        // with confused; elf vs imperial_nobility bb2025 seed 1).
        assert!(!state.is_confused(), "bb2025 standing-up negatrait failure is Prone, not confused");
    }

    #[test]
    fn failed_roll_blitz_marks_blitz_used() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_with_bone_head_player();
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        assert!(game.turn_data_home.blitz_used);
    }

    #[test]
    fn failed_roll_move_does_not_mark_blitz_used() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_with_bone_head_player();
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        assert!(!game.turn_data_home.blitz_used);
    }

    #[test]
    fn failed_roll_clears_pass_coordinate() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_with_bone_head_player();
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        assert!(game.pass_coordinate.is_none());
    }

    #[test]
    fn bone_head_marked_used_after_roll() {
        let seed = seed_for_d6(4);
        let (mut game, player_id) = make_game_with_bone_head_player();
        let mut step = StepBoneHead::new();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        // Bone Head is marked used on the per-activation ActingPlayer (Java `fUsedSkills`),
        // not the persistent Player, so it rolls fresh on the player's next activation.
        let _ = player_id;
        assert!(game.acting_player.used_skills.contains(&SkillId::BoneHead));
    }

    #[test]
    fn set_parameter_stores_goto_label() {
        let mut step = StepBoneHead::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("X".into())));
        assert_eq!(step.goto_label_on_failure, "X");
    }

    #[test]
    fn set_parameter_ignores_other_keys() {
        let mut step = StepBoneHead::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn failed_roll_with_trr_offers_reroll_prompt() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_with_bone_head_player();
        game.turn_data_home.rerolls = 1; // TRR available
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "should offer re-roll and wait");
        assert!(out.prompt.is_some(), "should include re-roll prompt");
        assert_eq!(step.re_rolled_action.as_deref(), Some("BONE_HEAD"));
    }

    #[test]
    fn decline_reroll_clears_source_and_fails() {
        let (mut game, _) = make_game_with_bone_head_player();
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        step.re_rolled_action = Some("BONE_HEAD".into());
        step.re_roll_source = Some("TRR".into());
        // Simulate decline
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("FAIL"));
    }

    #[test]
    fn successful_roll_adds_confusion_roll_report() {
        let seed = seed_for_d6(4);
        let (mut game, _) = make_game_with_bone_head_player();
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        assert!(
            game.report_list.has_report(ReportId::CONFUSION_ROLL),
            "CONFUSION_ROLL report must be added after a successful roll"
        );
    }

    #[test]
    fn failed_roll_adds_confusion_roll_report() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_with_bone_head_player();
        let mut step = StepBoneHead::new();
        step.goto_label_on_failure = "FAIL".into();
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        assert!(
            game.report_list.has_report(ReportId::CONFUSION_ROLL),
            "CONFUSION_ROLL report must be added after a failed roll"
        );
    }
}
