/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.pass.StepHailMaryPass`.
///
/// Step in the pass sequence to handle skill HAIL_MARY_PASS.
/// The roll logic is inlined from `PassBehaviour.handleExecuteStepHook` (BB2016).
///
/// Always results in FUMBLE (roll=1) or INACCURATE (roll>1).
/// On FUMBLE:
///   - Sets ball/bomb to thrower position.
///   - Offers Pass skill re-roll (if available and not used), then TRR.
///   - On no re-roll or declined re-roll: publishes PASS_FUMBLE=true, ScatterBall, goto failure.
/// On INACCURATE:
///   - Sets ball to pass_coordinate (or bomb to thrower for HAIL_MARY_BOMB).
///   - Publishes PASS_FUMBLE=false, NEXT_STEP.
///
/// Init parameter: GOTO_LABEL_ON_FAILURE (mandatory).
/// Sets stepParameter PASS_FUMBLE and CATCH_SCATTER_THROW_IN_MODE for all steps on the stack.
use ffb_model::enums::{PassOutcome, PlayerAction, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::prompts::AgentPrompt;
use crate::action::Action;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepOutcome, StepId, StepParameter};

/// Java: `StepHailMaryPass` (bb2016/pass).
pub struct StepHailMaryPassState {
    /// Java: `state.goToLabelOnFailure` — mandatory init param.
    pub goto_label_on_failure: String,
    /// Java: `state.result` — FUMBLE or INACCURATE, persisted across re-roll wait.
    pub result: Option<PassOutcome>,
    /// Java: `state.passSkillUsed` — true after Pass skill dialog was shown.
    pub pass_skill_used: bool,
    /// Java: AbstractStepWithReRoll.reRolledAction — "PASS" when re-roll is pending.
    pub re_rolled_action: Option<String>,
    /// Java: AbstractStepWithReRoll.reRollSource — "Pass" (skill) or "TRR" or None (declined).
    pub re_roll_source: Option<String>,
}

impl StepHailMaryPassState {
    pub fn new() -> Self {
        Self {
            goto_label_on_failure: String::new(),
            result: None,
            pass_skill_used: false,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepHailMaryPassState {
    fn default() -> Self { Self::new() }
}

/// Java `StepHailMaryPass`: holds the state, read and written by the edition's PassBehaviour.
pub struct StepHailMaryPass {
    pub state: StepHailMaryPassState,
}

impl std::ops::Deref for StepHailMaryPass {
    type Target = StepHailMaryPassState;
    fn deref(&self) -> &StepHailMaryPassState { &self.state }
}

impl std::ops::DerefMut for StepHailMaryPass {
    fn deref_mut(&mut self) -> &mut StepHailMaryPassState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepHailMaryPassHookState {
    pub state: StepHailMaryPassState,
    pub outcome: Option<StepOutcome>,
}

impl StepHailMaryPass {
    pub fn new() -> Self {
        Self { state: StepHailMaryPassState::new() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepHailMaryPassHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::HailMaryPass, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepHailMaryPass {
    fn default() -> Self { Self::new() }
}

impl Step for StepHailMaryPass {
    fn id(&self) -> StepId { StepId::HailMaryPass }

    /// Java bb2016 `StepHailMaryPass.toJsonValue` (:92-98) after AbstractStepWithReRoll's keys.
    /// The bb2016 result is FUMBLE or INACCURATE only (no saved fumble).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let s = &self.state;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, s.re_rolled_action.as_deref(),
            s.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&s.goto_label_on_failure));
        obj.insert("passResult".into(), crate::step::step_json::pass_result(s.result, false));
        obj.insert("passSkillUsed".into(), s.pass_skill_used.into());
    }

    /// Java bb2016 `StepHailMaryPass.initFrom` (:101-...): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE, PASS_RESULT, PASS_SKILL_USED. R5.4c gap: the step keeps no
    /// playerIdSingleUseReRoll (written as null).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        let s = &mut self.state;
        s.re_rolled_action = action;
        s.re_roll_source = source;
        s.goto_label_on_failure = j.label("gotoLabelOnFailure");
        s.result = crate::step::bb2016::json_pass_result(obj, "passResult").0;
        s.pass_skill_used = j.bool("passSkillUsed");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: handleCommandHook sets reRolledAction=PASS and reRollSource=PASS or null.
        // Java: AbstractStepWithReRoll.handleCommand sets reRollSource=null on "decline".
        match action {
            // Java bb2016 StepHailMaryPass: CLIENT_USE_SKILL -> handleSkillCommand(command, state), the
            // skill's command hook (Pass: the re-roll).
            Action::UseSkill { skill_id, use_skill } => {
                let mut hs = crate::model::step_modifier::RerollHookState {
                    re_rolled_action: self.re_rolled_action.clone(),
                    re_roll_source: self.re_roll_source.clone(),
                    kicked: false,
                };
                let status = crate::skill_behaviour::dispatch::handle_skill_command(
                    game, StepId::HailMaryPass, &mut hs, *skill_id, *use_skill);
                if status == crate::step::framework::StepCommandStatus::ExecuteStep {
                    self.re_rolled_action = hs.re_rolled_action;
                    self.re_roll_source = hs.re_roll_source;
                }
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None; // declined TRR
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(s) => { self.goto_label_on_failure = s.clone(); true }
            StepParameter::PassResultParam(r)    => { self.result = Some(*r); true }
            _ => false,
        }
    }
}


// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PassOutcome, PlayerType, PlayerGender, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;
    use std::collections::HashSet;

    fn make_thrower_game(thrower_action: PlayerAction, skills: Vec<SkillId>) -> (Game, String) {
        let tid = "t1".to_string();
        let mut home = test_team("home", 0);
        home.players.push(Player {
            id: tid.clone(), name: "T".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 4, passing: 3, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2016);
        game.home_playing = true;
        game.thrower_id = Some(tid.clone());
        game.thrower_action = Some(thrower_action);
        game.field_model.set_player_coordinate(&tid, FieldCoordinate::new(5, 5));
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        (game, tid)
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn no_thrower_returns_next() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        let out = StepHailMaryPass::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_goto_label_on_failure() {
        let mut step = StepHailMaryPass::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("fail".into())));
        assert_eq!(step.goto_label_on_failure, "fail");
    }

    #[test]
    fn set_parameter_pass_result() {
        let mut step = StepHailMaryPass::new();
        assert!(step.set_parameter(&StepParameter::PassResultParam(PassOutcome::Fumble)));
        assert_eq!(step.result, Some(PassOutcome::Fumble));
    }

    /// Java bb2016 PassBehaviour (StepHailMaryPass hook) adds ReportPassRoll(thrower, roll,
    /// reRolled, bomb, result): minimumRoll 2, hailMaryPass, successful = INACCURATE.
    #[test]
    fn hail_mary_roll_writes_pass_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        StepHailMaryPass::new().start(&mut game, &mut GameRng::new(seed_for_d6(6)));
        let json = game.report_list.get_reports().iter()
            .find(|r| r.get_id() == ReportId::PASS_ROLL)
            .and_then(|r| r.to_json()).expect("passRoll report");
        assert_eq!(json["roll"], 6);
        assert_eq!(json["minimumRoll"], 2);
        assert_eq!(json["successful"], true);
        assert_eq!(json["hailMaryPass"], true);
        assert_eq!(json["passResult"], "INACCURATE");
    }

    #[test]
    fn roll_2_to_6_is_inaccurate_next_step() {
        let seed = seed_for_d6(3);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.result, Some(PassOutcome::Inaccurate));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(false))));
    }

    #[test]
    fn inaccurate_sets_ball_to_pass_coordinate() {
        let seed = seed_for_d6(3);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        let pass_coord = FieldCoordinate::new(10, 5);
        game.pass_coordinate = Some(pass_coord);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(game.field_model.ball_coordinate, Some(pass_coord));
    }

    #[test]
    fn inaccurate_sets_ball_moving() {
        let seed = seed_for_d6(3);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn roll_1_is_fumble_goto_failure() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fumble_label".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fumble_label"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
    }

    #[test]
    fn fumble_sets_ball_to_thrower_coord() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        let thrower_coord = FieldCoordinate::new(5, 5);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(game.field_model.ball_coordinate, Some(thrower_coord));
    }

    #[test]
    fn fumble_without_pass_skill_without_trr_goto_immediately() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn fumble_with_pass_skill_offers_skill_dialog() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![SkillId::Pass]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::SkillUse { .. })));
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
    }

    /// Java bb2016 PassBehaviour.java:109-115 (StepHailMaryPass hook): the Pass offer is
    /// `showDialog(new DialogSkillUseParameter(throwerId, skill, 2), actingTeam.hasPlayer(thrower))`
    /// (cert25 star dwarf_vs_vampire bb2016 seed 1203890: Java asked skillUse Pass, minimumRoll 2).
    #[test]
    fn fumble_with_pass_skill_shows_the_skill_use_dialog() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let seed = seed_for_d6(1);
        let (mut game, tid) = make_thrower_game(PlayerAction::HailMaryPass, vec![SkillId::Pass]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed));
        match &game.dialog_parameter {
            Some(DialogParameter::SkillUse(p)) => {
                assert_eq!(p.player_id.as_deref(), Some(tid.as_str()));
                assert_eq!(p.skill, Some(SkillId::Pass));
                assert_eq!(p.minimum_roll, 2);
                assert!(!p.show_never_use);
            }
            other => panic!("expected DialogSkillUseParameter, got {other:?}"),
        }
    }

    #[test]
    fn fumble_decline_pass_skill_goto_failure() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![SkillId::Pass]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed)); // triggers skill dialog
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Pass, use_skill: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn fumble_accept_pass_skill_re_rolls() {
        let seed = seed_for_d6(1);
        let reroll_seed = seed_for_d6(4); // success on re-roll
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![SkillId::Pass]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed)); // triggers skill dialog
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Pass, use_skill: true },
            &mut game,
            &mut GameRng::new(reroll_seed),
        );
        // Re-roll succeeds → INACCURATE → NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.result, Some(PassOutcome::Inaccurate));
    }

    #[test]
    fn fumble_with_trr_offers_reroll_prompt() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        game.turn_data_home.rerolls = 1;
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
        assert_eq!(step.re_roll_source.as_deref(), Some("TRR"));
    }

    #[test]
    fn fumble_decline_trr_goto_failure() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![]);
        game.turn_data_home.rerolls = 1;
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed)); // offers TRR
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn hail_mary_bomb_does_not_set_ball_moving() {
        let seed = seed_for_d6(3); // inaccurate
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryBomb, vec![]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(!game.field_model.ball_moving);
    }

    #[test]
    fn hail_mary_bomb_inaccurate_sets_bomb_coord_and_clears_moving() {
        let seed = seed_for_d6(3); // inaccurate
        let (mut game, tid) = make_thrower_game(PlayerAction::HailMaryBomb, vec![]);
        let thrower_coord = FieldCoordinate::new(5, 5);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(game.field_model.bomb_coordinate, Some(thrower_coord));
        assert!(!game.field_model.bomb_moving);
        let _ = tid;
    }

    #[test]
    fn hail_mary_bomb_fumble_no_scatter_ball_published() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryBomb, vec![]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        // For bomb, no ScatterBall published
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
    }

    /// Java: `UtilCards.hasSkill(game.getThrower(), skill) && !state.passSkillUsed` only
    /// checks the local `passSkillUsed` step flag, not the player's turn-level
    /// `used_skills` set. A prior Rust translation also required the skill to be
    /// absent from `used_skills`, which would wrongly skip the Pass-skill dialog
    /// if the skill had already been marked used elsewhere this turn.
    #[test]
    fn pass_skill_offered_even_if_already_in_used_skills_set() {
        let seed = seed_for_d6(1);
        let (mut game, tid) = make_thrower_game(PlayerAction::HailMaryPass, vec![SkillId::Pass]);
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == tid) {
            p.used_skills.insert(SkillId::Pass);
        }
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn pass_skill_not_offered_when_already_used() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_thrower_game(PlayerAction::HailMaryPass, vec![SkillId::Pass]);
        let mut step = StepHailMaryPass::new();
        step.goto_label_on_failure = "fail".into();
        step.pass_skill_used = true; // already used
        let out = step.start(&mut game, &mut GameRng::new(seed));
        // No Pass skill dialog, should go straight to failure (no TRR either)
        assert_eq!(out.action, StepAction::GotoLabel);
    }
}
