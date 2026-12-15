use ffb_model::enums::{PassOutcome, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java: `ReRolledActions.PASS` — the re-rolled-action key this step registers itself under.
pub(crate) const REROLLED_ACTION_PASS: &str = "PASS";

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.pass.StepHailMaryPass, with the
/// bb2020 PassBehaviour hook inlined as in the serving port. Differs from the BB2025 class: no
/// `usingSafePass` (no Safe Pass question on a Hail Mary), a WILDLY_INACCURATE result takes
/// the fumble re-roll cascade, and the result is handed to StepMissedPass.
///
/// (Text below is the BB2025 port's, with every edition gate resolved to BB2020.)
///
/// Resolves a Hail Mary Pass skill roll.  Flow:
///  1. Roll d6 (or re-use cached `roll` if re-entering after re-roll).
///  2. Apply modifiers (PassMechanic -- headless, Phase ZT).
///  3. Offer "use modifying skill" dialog (canAddStrengthToPass -- headless, Phase ZT).
///  4. Offer Safe Pass dialog (dontDropFumbles -- headless, Phase ZT).
///  5. Java line 149: convert ACCURATE -> INACCURATE (Hail Mary always deviates).
///  6. Publish PassFumble.
///  7. FUMBLE/SAVED_FUMBLE -> GOTO_LABEL; INACCURATE -> NEXT_STEP.
///
/// Needs init param: `GotoLabelOnFailure`.
/// Publishes: `PassFumble`.
pub struct StepHailMaryPassState {
    /// Java: state.goToLabelOnFailure (init param, mandatory)
    pub goto_label_on_failure: String,
    /// Java: state.result (PassOutcome)
    pub result: Option<PassOutcome>,
    /// Java: state.passSkillUsed -- whether the pass skill re-roll was already consumed
    pub pass_skill_used: bool,
    /// The re-roll source named in the outstanding pass-skill offer, so an ACCEPT can spend
    /// the right skill (mirrors StepPass.pass_skill_source).
    pub pass_skill_source: Option<String>,
    /// Java: state.usingModifyingSkill (Boolean tristate)
    pub using_modifying_skill: Option<bool>,
    /// Java: state.minimumRoll
    pub minimum_roll: i32,
    /// Java: state.roll
    pub roll: i32,
    // AbstractStepWithReRoll fields
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    /// True when the fumble was saved by Safe Pass (SAVED_FUMBLE in Java mechanics PassOutcome).
    pub saved_fumble: bool,
}

impl StepHailMaryPassState {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            result: None,
            pass_skill_used: false,
            pass_skill_source: None,
            using_modifying_skill: None,
            minimum_roll: 0,
            roll: 0,
            re_rolled_action: None,
            re_roll_source: None,
            saved_fumble: false,
        }
    }
}

impl Default for StepHailMaryPassState {
    fn default() -> Self { Self::new(String::new()) }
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
    pub fn new(goto_label_on_failure: String) -> Self {
        Self { state: StepHailMaryPassState::new(goto_label_on_failure) }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepHailMaryPassHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::HailMaryPass, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Step for StepHailMaryPass {
    fn id(&self) -> StepId { StepId::HailMaryPass }

    /// Java bb2020.pass.StepHailMaryPass `toJsonValue` (:91-100) after AbstractStepWithReRoll's
    /// keys. PASS_RESULT is `mechanics.PassResult` (Rust's `PassOutcome` plus the saved-fumble
    /// flag); USING_MODIFYING_SKILL is a Boolean, absent while null. No USING_SAFE_PASS in bb2020.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let s = &self.state;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, s.re_rolled_action.as_deref(),
            s.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&s.goto_label_on_failure));
        obj.insert("passResult".into(), crate::step::step_json::pass_result(s.result, s.saved_fumble));
        obj.insert("passSkillUsed".into(), s.pass_skill_used.into());
        if let Some(v) = s.using_modifying_skill {
            obj.insert("usingModifyingSkill".into(), v.into());
        }
        obj.insert("minimumRoll".into(), s.minimum_roll.into());
        obj.insert("roll".into(), s.roll.into());
    }

    /// Java bb2020.pass.StepHailMaryPass `initFrom` (:105-116): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE, PASS_RESULT (inverse of `step_json::pass_result`), PASS_SKILL_USED,
    /// USING_MODIFYING_SKILL, MINIMUM_ROLL, ROLL.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        let s = &mut self.state;
        s.re_rolled_action = action;
        s.re_roll_source = source;
        s.goto_label_on_failure = j.label("gotoLabelOnFailure");
        let (result, saved) = match j.opt_str("passResult").as_deref() {
            Some("SAVED_FUMBLE") => (Some(PassOutcome::Fumble), true),
            Some("FUMBLE") => (Some(PassOutcome::Fumble), false),
            Some("WILDLY_INACCURATE") => (Some(PassOutcome::WildlyInaccurate), false),
            Some("INACCURATE") => (Some(PassOutcome::Inaccurate), false),
            Some("ACCURATE") => (Some(PassOutcome::Complete), false),
            Some(other) => (PassOutcome::from_name(other), false),
            None => (None, false),
        };
        s.result = result;
        s.saved_fumble = saved;
        s.pass_skill_used = j.bool("passSkillUsed");
        s.using_modifying_skill = j.opt_bool("usingModifyingSkill");
        s.minimum_roll = j.i32("minimumRoll");
        s.roll = j.i32("roll");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL -> canAddStrengthToPass -> usingModifyingSkill = isSkillUsed()
        // (bb2020 has no dontDropFumbles arm: the class has no usingSafePass.)
        // Java: otherwise -> handleSkillCommand(cmd, state)  [pass skill re-roll, e.g. TheBallista]
        match action {
            // Java bb2020 :71-79: CLIENT_USE_SKILL -> a canAddStrengthToPass skill sets
            // usingModifyingSkill, any other skill goes to handleSkillCommand: its StepHailMaryPass
            // modifier's command hook (Pass, The Ballista) sets the re-roll.
            Action::UseSkill { skill_id, use_skill } => {
                use ffb_model::model::property::named_properties::NamedProperties;
                if skill_id.properties().contains(&NamedProperties::CAN_ADD_STRENGTH_TO_PASS) {
                    self.using_modifying_skill = Some(*use_skill);
                } else {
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
                    self.pass_skill_source = None;
                }
            }
            // Java: the declined RE_ROLL dialog clears the re-roll source
            // (AbstractStepWithReRoll), so the re-entry's `if source == null` path stands on the
            // original roll. Rust had NO UseReRoll arm — a decline fell through with the source
            // still set from the offer, so the re-entry SPENT the team re-roll and rolled a fresh
            // HMP d6 anyway (chaos_dwarf bb2025 seed 99 i=60: Rust r2→r1 + 3 extra dice on a
            // NoReRoll; Java spends nothing).
            Action::UseReRoll { use_reroll } => {
                if !use_reroll {
                    self.re_roll_source = None;
                }
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::UsingModifyingSkill(v) => { self.using_modifying_skill = Some(*v); true }
            StepParameter::PassResultParam(v) => { self.result = Some(*v); true }
            _ => false,
        }
    }
}


#[cfg(test)]
mod tests {
    /// Java: declining the HMP re-roll dialog clears the re-roll source — the original roll
    /// stands, no team re-roll is spent, no fresh die is drawn (chaos_dwarf bb2025 seed 99 i=60).
    #[test]
    fn declined_reroll_spends_nothing_and_keeps_the_roll() {
        let mut game = make_game_with_thrower(3);
        game.turn_data_mut().rerolls = 2;
        let mut step = StepHailMaryPass::new("fail".into());
        step.re_rolled_action = Some(REROLLED_ACTION_PASS.into());
        step.re_roll_source = Some("TRR".into());
        step.roll = 1; // the fumbled original roll
        step.minimum_roll = 4;
        let mut rng = ffb_model::util::rng::GameRng::new(0);
        let before = rng.call_count;
        let _ = step.handle_command(&crate::action::Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert_eq!(rng.call_count, before, "a declined re-roll draws no dice");
        assert_eq!(game.turn_data_mut().rerolls, 2, "a declined re-roll spends no team re-roll");
        assert_eq!(step.roll, 1, "the original roll stands");
    }

    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.pass.StepHailMaryPass`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::HailMaryPass, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::pass::step_hail_mary_pass::"));
    }

    fn make_game_with_thrower(passing: i32) -> Game {
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "thrower".into(), name: "thrower".into(), nr: 1, position_id: "thrower".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.thrower_id = Some("thrower".into());
        game
    }

    #[test]
    fn roll_5_or_higher_routes_to_next_step_for_pa2_thrower() {
        // Java PassBehaviour :146-149 evaluates through the mechanic: PA2+ thrower, Long Bomb
        // (modifier_2020 = 3): roll r → modified r-3; ACCURATE (→Inaccurate) needs r-3 >= 2 or
        // a natural 6. Rolls 5 and 6 route to NextStep.
        for roll in [5, 6] {
            let mut game = make_game_with_thrower(2);
            let mut step = StepHailMaryPass::new("fail".into());
            step.roll = roll;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep, "roll {} should route to NextStep", roll);
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(false))));
        }
    }

    #[test]
    fn modified_result_of_one_or_less_is_wildly_inaccurate() {
        // Java bb2020 PassMechanic.evaluatePass: a die that is not a 1 with a modified result
        // <= 1 is WILDLY_INACCURATE (bb2025 calls it a FUMBLE). PA2 Long Bomb: rolls 2-4. The
        // step goes on to StepMissedPass with that result.
        for roll in [2, 3, 4] {
            let mut game = make_game_with_thrower(2);
            let mut step = StepHailMaryPass::new("fail".into());
            step.roll = roll;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep, "roll {roll}");
            assert_eq!(step.result, Some(PassOutcome::WildlyInaccurate), "roll {roll}");
            assert!(out.published.iter().any(|p| matches!(p,
                StepParameter::PassResultParam(PassOutcome::WildlyInaccurate))), "roll {roll}");
        }
    }

    #[test]
    fn roll_1_fumble_goto_failure_publishes_pass_fumble_true() {
        let mut game = make_game_with_thrower(2);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(true))),
            "expected PassFumble(true) for natural 1");
    }

    /// `skillbehaviour/bb2020/PassBehaviour.java:162-205`, a SAVED_FUMBLE (Safe Pass) read
    /// literally: the SAVED_FUMBLE arm sets GOTO, but `doNextStep` is still true, so the final
    /// block runs too and its "not a FUMBLE" arm puts the ball on the pass coordinate and sets
    /// NEXT_STEP. No team re-roll is offered.
    #[test]
    fn a_saved_hail_mary_fumble_goes_on_like_a_missed_pass() {
        use ffb_model::enums::{PlayerAction, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let run = |bomb: bool| {
            let mut game = make_game_with_thrower(2);
            game.team_home.players[0].starting_skills.push(SkillWithValue::new(SkillId::SafePass));
            game.field_model.set_player_coordinate("thrower", FieldCoordinate::new(3, 7));
            game.pass_coordinate = Some(FieldCoordinate::new(20, 7));
            game.acting_player.set_player("thrower".into(), PlayerAction::HailMaryPass);
            game.thrower_action = Some(if bomb { PlayerAction::HailMaryBomb } else { PlayerAction::HailMaryPass });
            game.turn_data_mut().rerolls = 3;
            let mut step = StepHailMaryPass::new("fail".into());
            step.roll = 1;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert!(step.saved_fumble, "Safe Pass turns the natural 1 into a SAVED_FUMBLE");
            assert_eq!(out.action, StepAction::NextStep, "bomb={bomb}");
            assert!(out.prompt.is_none(), "no team re-roll offer for a saved fumble");
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(false))));
            (game, out)
        };
        let (game, out) = run(false);
        assert_eq!(game.field_model.ball_coordinate, Some(FieldCoordinate::new(20, 7)));
        assert!(!game.field_model.ball_moving);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DontDropFumble(_))));
        let (game, out) = run(true);
        assert_eq!(game.field_model.bomb_coordinate, Some(FieldCoordinate::new(3, 7)));
        assert!(!game.field_model.bomb_moving);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DontDropFumble(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(None))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInModeCleared)));
    }

    #[test]
    fn accurate_roll_result_stored_as_inaccurate() {
        // Java line 149: ACCURATE -> INACCURATE conversion
        let mut game = make_game_with_thrower(2);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 5;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.result, Some(PassOutcome::Inaccurate),
            "ACCURATE roll should be stored as Inaccurate per Java line 149");
    }

    fn fumbled_hmp_with_pass_thrower() -> (Game, StepHailMaryPass) {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game_with_thrower(2);
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "thrower") {
            p.starting_skills = vec![SkillWithValue::new(SkillId::Pass)];
        }
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        game.acting_player.player_id = Some("thrower".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::HailMaryPass);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 2; // modified 2-3 <= 1 → WILDLY_INACCURATE for the PA2 thrower (re-roll cascade)
        (game, step)
    }

    /// Java writes the first roll's ReportPassRoll BEFORE the Pass-skill dialog, and the
    /// re-rolled one after `useReRoll`, each with LONG_BOMB and its result. The bb2020
    /// behaviour does not clear the re-roll source after using it (bb2025 does), so the second
    /// report carries reRolled=true.
    #[test]
    fn a_rerolled_hmp_fumble_reports_both_rolls() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = fumbled_hmp_with_pass_thrower();
        let mut rng = GameRng::new(7);
        step.start(&mut game, &mut rng);
        step.handle_command(&crate::action::Action::UseSkill {
            skill_id: SkillId::Pass, use_skill: true,
        }, &mut game, &mut rng);
        let reports: Vec<serde_json::Value> = game.report_list.get_reports().iter()
            .filter(|r| matches!(r.get_id(), ReportId::PASS_ROLL | ReportId::RE_ROLL))
            .filter_map(|r| r.to_json()).collect();
        let ids: Vec<&str> = reports.iter().map(|j| j["reportId"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["passRoll", "reRoll", "passRoll"]);
        for j in [&reports[0], &reports[2]] {
            assert_eq!(j["passingDistance"], "Long Bomb");
            assert!(j["passResult"].is_string());
        }
        assert_eq!(reports[0]["reRolled"], false);
        assert_eq!(reports[2]["reRolled"], true);
    }

    /// Java PassBehaviour shows a DialogSkillUseParameter for the fumbled HMP's Pass-skill
    /// re-roll — the coach may DECLINE. The old auto-use matched only the RANDOM contract;
    /// the heuristic scores the dialog (w=0.50, two draws) and Java declined it on elf
    /// bb2025 seed 51 while Rust silently re-rolled. The step must PROMPT.
    #[test]
    fn fumbled_hmp_prompts_for_the_pass_skill_reroll() {
        let (mut game, mut step) = fumbled_hmp_with_pass_thrower();
        let out = step.start(&mut game, &mut GameRng::new(7));
        assert_eq!(out.action, StepAction::Continue, "the step waits on the SkillUse dialog");
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::SkillUse { ref skill_name, .. }) =>
                assert_eq!(skill_name, "Pass"),
            other => panic!("expected a Pass SkillUse prompt, got {other:?}"),
        }
        assert!(step.pass_skill_used, "offered once per step");
        assert_eq!(step.roll, 2, "no re-roll before the coach answers");
    }

    /// `skillbehaviour/bb2020/PassBehaviour.java:84-93`: every execution sets the ball moving (a
    /// Hail Mary bomb: the bomb, and the original bombardier when none is set) before the roll,
    /// so it is moving while the Pass-skill dialog waits (FUMBBL bb2020 1875810 command 657).
    #[test]
    fn a_hail_mary_sets_the_ball_or_the_bomb_moving() {
        let (mut game, mut step) = fumbled_hmp_with_pass_thrower();
        let out = step.start(&mut game, &mut GameRng::new(7));
        assert_eq!(out.action, StepAction::Continue);
        assert!(game.field_model.ball_moving, "the ball moves while the Pass dialog waits");
        assert!(!game.field_model.bomb_moving);
        let (mut game, mut step) = fumbled_hmp_with_pass_thrower();
        game.thrower_action = Some(ffb_model::enums::PlayerAction::HailMaryBomb);
        step.start(&mut game, &mut GameRng::new(7));
        assert!(game.field_model.bomb_moving);
        assert!(!game.field_model.ball_moving);
        assert_eq!(game.original_bombardier.as_deref(), Some("thrower"));
    }

    /// ACCEPT: Java handleCommandHook sets reRolledAction=PASS + the source; the re-entry's
    /// retry-consumption branch rolls a fresh die.
    #[test]
    fn accepted_pass_skill_reroll_rolls_again() {
        let (mut game, mut step) = fumbled_hmp_with_pass_thrower();
        let _ = step.start(&mut game, &mut GameRng::new(7));
        let _ = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Pass, use_skill: true },
            &mut game, &mut GameRng::new(7),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
        assert_ne!(step.roll, 2, "the accepted skill reroll must produce a fresh roll");
    }

    /// DECLINE: reRolledAction=PASS with a null source — the fumble stands, no fresh die,
    /// and the team re-roll is NOT offered afterwards (Java skips the cascade on re-entry).
    #[test]
    fn declined_pass_skill_reroll_stands_on_the_fumble() {
        let (mut game, mut step) = fumbled_hmp_with_pass_thrower();
        let _ = step.start(&mut game, &mut GameRng::new(7));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Pass, use_skill: false },
            &mut game, &mut GameRng::new(7),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
        assert!(step.re_roll_source.is_none(), "a decline clears the source");
        assert_eq!(step.roll, 2, "no fresh die on a decline");
        assert!(out.prompt.is_none(), "no team re-roll offer after the declined skill dialog");
        assert_eq!(step.result, Some(PassOutcome::WildlyInaccurate));
    }

    #[test]
    fn set_parameter_goto_label_accepted() {
        let mut step = StepHailMaryPass::new("old".into());
        step.set_parameter(&StepParameter::GotoLabelOnFailure("new".into()));
        assert_eq!(step.goto_label_on_failure.as_str(), "new");
    }

    #[test]
    fn roll_cached_not_re_rolled() {
        let mut game = make_game_with_thrower(2);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 6;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.roll, 6);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn minimum_roll_set_to_4_on_first_execute() {
        let mut game = make_game();
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 4;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.minimum_roll, 4);
    }

    #[test]
    fn minimum_roll_is_computed_from_thrower_passing_stat_as_a_long_bomb() {
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        // Bb2025PassMechanic::minimum_roll = passing + LongBomb's modifier_2020 (+3), floor 2.
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "thrower".into(), name: "thrower".into(), nr: 1, position_id: "thrower".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 2, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.thrower_id = Some("thrower".into());
        let mut step = StepHailMaryPass::new("fail".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.minimum_roll, 5);
    }

    #[test]
    fn accurate_roll_emits_pass_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_thrower(2);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 5;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PASS_ROLL));
    }

    #[test]
    fn fumble_roll_emits_pass_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_thrower(2);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PASS_ROLL));
    }

    #[test]
    fn pass_fumble_false_for_inaccurate_roll() {
        let mut game = make_game_with_thrower(2);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 5;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassFumble(false))));
    }

    #[test]
    fn the_ballista_use_skill_true_sets_pass_rerolled_action_and_source() {
        let mut game = make_game();
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 3; // avoid re-executing into an unrelated branch
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::TheBallista, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
        assert_eq!(step.re_roll_source.as_deref(), Some("TheBallista"));
    }

    #[test]
    fn the_ballista_use_skill_false_clears_source() {
        let mut game = make_game();
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 3;
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::TheBallista, use_skill: false },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
        assert!(step.re_roll_source.is_none());
    }

    #[test]
    fn the_ballista_reroll_actually_consumes_the_skill_and_forces_a_second_roll() {
        // Phase AAZ: previously, presetting re_rolled_action/re_roll_source alone never
        // triggered a real second roll — execute_step never checked those fields at all.
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game_with_thrower(4);
        game.team_home.player_mut("thrower").unwrap().extra_skills
            .push(SkillWithValue::new(SkillId::TheBallista));

        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 1; // stale/fumble roll from before the reroll was granted
        step.re_rolled_action = Some("PASS".into());
        step.re_roll_source = Some("TheBallista".into());
        step.start(&mut game, &mut GameRng::new(0));

        assert!(
            game.player("thrower").unwrap().used_skills.contains(&SkillId::TheBallista),
            "TheBallista should be marked used once its re-roll is actually consumed"
        );
    }

    #[test]
    fn fumbled_roll_offers_a_team_reroll_when_available() {
        let mut game = make_game_with_thrower(2);
        game.home_playing = true;
        game.turn_data_mut().rerolls = 1;

        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 1; // fumble

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "a reroll should be offered, not an immediate miss");
        assert_eq!(step.re_rolled_action.as_deref(), Some("PASS"));
        assert_eq!(step.re_roll_source.as_deref(), Some("TRR"));
        assert_eq!(game.turn_data().rerolls, 1, "the reroll must only be offered, not yet consumed");
    }

    #[test]
    fn accepting_the_offered_reroll_consumes_it_and_forces_a_second_roll() {
        let mut game = make_game_with_thrower(2);
        game.home_playing = true;
        game.turn_data_mut().rerolls = 1;

        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data().rerolls, 1, "sanity: not yet consumed");

        step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(1));
        assert_eq!(game.turn_data().rerolls, 0, "accepting the offer should consume the team re-roll");
        // BB2020/BB2025 do not latch `reroll_used` -- Java sets it only in
        // `bb2016/RollMechanic`, so those editions allow more than one team re-roll per
        // turn. The consumption that matters is the BANK, asserted above.
        assert!(!game.turn_data().reroll_used);
    }

    #[test]
    fn no_reroll_available_falls_through_to_goto_failure_unchanged() {
        // Regression guard: without an available re-roll, behavior matches the pre-AAZ stub.
        let mut game = make_game_with_thrower(2);
        game.home_playing = true;
        game.turn_data_mut().rerolls = 0;

        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        // The bb2020 behaviour sets reRolledAction only when a re-roll is offered (bb2025 sets
        // it on entering the cascade).
        assert!(step.re_rolled_action.is_none());
        assert!(step.re_roll_source.is_none());
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DontDropFumble(_))),
            "this edition's class has no Safe Pass question and publishes no DONT_DROP_FUMBLE");
    }

    #[test]
    fn modifying_skill_use_unaffected_by_ballista_wiring() {
        // Java StepHailMaryPass.handleCommand: a canAddStrengthToPass skill (Strong Passing Game)
        // sets usingModifyingSkill; any other skill goes to handleSkillCommand, and one without a
        // StepHailMaryPass modifier (Dauntless) changes nothing.
        let mut game = make_game();
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 3;
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Dauntless, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.using_modifying_skill, None, "Dauntless has no hook on this step");
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 3;
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::StrongPassingGame, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.using_modifying_skill, Some(true));
        // A modifying skill must not arm a re-roll (the fumble cascade may still mark the
        // action PASS, as Java does, but with no source).
        assert!(step.re_roll_source.is_none());
    }

    /// Java PassBehaviour(bb2020) :121-133: with usingModifyingSkill the stored die is kept,
    /// ReportSkillUse(ADD_STRENGTH_TO_ROLL) is written, the pass is evaluated with Strong Passing
    /// Game's ST and the skill is marked used; the re-roll block (:104) is skipped.
    #[test]
    fn strong_passing_game_adds_strength_to_a_hail_mary_roll() {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game_with_thrower(4);
        game.team_home.players[0].starting_skills.push(SkillWithValue::new(SkillId::StrongPassingGame));
        game.acting_player.player_id = Some("thrower".into());
        game.thrower_action = Some(ffb_model::enums::PlayerAction::HailMaryPass);
        let mut step = StepHailMaryPass::new("fail".into());
        step.roll = 2;
        step.minimum_roll = 6;
        step.re_rolled_action = Some("PASS".into());
        step.using_modifying_skill = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.roll, 2, "the die is kept (:126-128)");
        let reports = game.report_list.to_json_value().to_string();
        assert!(reports.contains("addStrengthToRoll") || reports.contains("ADD_STRENGTH_TO_ROLL"), "{reports}");
        assert!(game.acting_player.used_skills.contains(&SkillId::StrongPassingGame)
            || game.team_home.players[0].used_skills.contains(&SkillId::StrongPassingGame));
        assert_ne!(out.action, StepAction::GotoLabel, "the modified roll is not a fumble: {:?}", out.published);
    }
}
