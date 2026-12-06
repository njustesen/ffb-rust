/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepThrowTeamMate`.
///
/// Step in TTM sequence to perform the actual throw roll. Logic is inlined from
/// `ThrowTeamMateBehaviour.handleExecuteStepHook()` (Java hook dispatch).
///
/// Init param: GOTO_LABEL_ON_FAILURE (mandatory).
/// Consumed params: THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL.
use ffb_model::enums::{PassingDistance, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepThrowTeamMate` inner `StepState` — fields promoted to struct level.
pub struct StepThrowTeamMateState {
    /// Java: `state.goToLabelOnFailure` — mandatory init param.
    pub goto_label_on_failure: String,
    /// Java: `state.thrownPlayerId`
    pub thrown_player_id: Option<String>,
    /// Java: `state.thrownPlayerState`
    pub thrown_player_state: Option<PlayerState>,
    /// Java: `state.thrownPlayerHasBall`
    pub thrown_player_has_ball: bool,
    /// Java: `fReRolledAction` — set when a re-roll is in progress ("THROW_TEAM_MATE")
    pub re_rolled_action: Option<String>,
    /// Java: `fReRollSource`
    pub re_roll_source: Option<String>,
    /// Java: stored minimumRoll for re-roll prompt
    pub minimum_roll: i32,
}

impl StepThrowTeamMateState {
    pub fn new() -> Self {
        Self {
            goto_label_on_failure: String::new(),
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_has_ball: false,
            re_rolled_action: None,
            re_roll_source: None,
            minimum_roll: 0,
        }
    }
}

impl Default for StepThrowTeamMateState {
    fn default() -> Self { Self::new() }
}

/// Java `StepThrowTeamMate`: holds the state, read and written by the edition's ThrowTeamMateBehaviour.
pub struct StepThrowTeamMate {
    pub state: StepThrowTeamMateState,
}

impl std::ops::Deref for StepThrowTeamMate {
    type Target = StepThrowTeamMateState;
    fn deref(&self) -> &StepThrowTeamMateState { &self.state }
}

impl std::ops::DerefMut for StepThrowTeamMate {
    fn deref_mut(&mut self) -> &mut StepThrowTeamMateState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepThrowTeamMateHookState {
    pub state: StepThrowTeamMateState,
    pub outcome: Option<StepOutcome>,
}

impl StepThrowTeamMate {
    pub fn new() -> Self {
        Self { state: StepThrowTeamMateState::new() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepThrowTeamMateHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::ThrowTeamMate, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

/// Java: `DiceInterpreter.isPassFumble(roll, passingDistance, passModifiers)` for TTM.
/// Roll 1 → fumble. Roll 6 → not fumble.
/// Otherwise: (roll + distance_modifier2016 - modifierTotal) <= 1.
pub(crate) fn is_ttm_fumble(roll: i32, distance: PassingDistance, modifier_total: i32) -> bool {
    if roll == 1 { return true; }
    if roll == 6 { return false; }
    (roll + distance.modifier_2016() - modifier_total) <= 1
}

impl Default for StepThrowTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepThrowTeamMate {
    fn id(&self) -> StepId { StepId::ThrowTeamMate }

    /// Java `bb2016.ttm.StepThrowTeamMate.toJsonValue` (:117-124): AbstractStepWithReRoll's keys,
    /// then GOTO_LABEL_ON_FAILURE, THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
    /// (`state`). `minimum_roll` is Rust-only and not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.state.re_rolled_action.as_deref(),
            self.state.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.state.goto_label_on_failure));
        obj.insert("thrownPlayerId".into(), self.state.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.state.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.state.thrown_player_has_ball.into());
    }

    /// Java `initFrom` (:127-135), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.state.re_rolled_action = action;
        self.state.re_roll_source = source;
        self.state.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.state.thrown_player_id = j.opt_str("thrownPlayerId");
        self.state.thrown_player_state = j.player_state("thrownPlayerState");
        self.state.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Declining the re-roll must KEEP re_rolled_action set (only clear the source) so
            // execute_step's `re_rolled_action == THROW_TEAM_MATE && re_roll_source == None` branch
            // takes the goto-failure path (fumble stands). Clearing re_rolled_action too made
            // execute_step re-enter as a FRESH throw and roll the accuracy die AGAIN — an extra d6
            // (often flipping the fumble to a spurious success + 3× scatter). The parity harness
            // ALWAYS declines team re-rolls (ParityRunner sendUseReRoll(action, null)), so a fumbled
            // bb2016 TTM must stay fumbled: renegades seed6 i=130 (home_04 Troll TTM accuracy 1).
            // Java PassBehaviour (bb2016) StepThrowTeamMate modifier: CLIENT_USE_SKILL(Pass) →
            // setReRolledAction(THROW_TEAM_MATE); setReRollSource(isSkillUsed ? PASS : null).
            // Java bb2016 StepThrowTeamMate: CLIENT_USE_SKILL -> handleSkillCommand(command, state), the
            // skill's command hook (Pass: the re-roll).
            Action::UseSkill { skill_id: skill_id @ ffb_model::enums::SkillId::Pass, use_skill } => {
                let mut hs = crate::model::step_modifier::RerollHookState {
                    re_rolled_action: self.re_rolled_action.clone(),
                    re_roll_source: self.re_roll_source.clone(),
                    kicked: false,
                };
                let status = crate::skill_behaviour::dispatch::handle_skill_command(
                    game, StepId::ThrowTeamMate, &mut hs, *skill_id, *use_skill);
                if status == crate::step::framework::StepCommandStatus::ExecuteStep {
                    self.re_rolled_action = hs.re_rolled_action;
                    self.re_roll_source = hs.re_roll_source;
                }
            }
            Action::UseSkill { use_skill: false, .. } => {
                self.re_roll_source = None;
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(s) => { self.goto_label_on_failure = s.clone(); true }
            StepParameter::ThrownPlayerId(v)     => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerState(v)  => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrownPlayerHasBall(v)=> { self.thrown_player_has_ball = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};

    /// Java bb2016 StepThrowTeamMate.toJsonValue :117-124 (after AbstractStepWithReRoll's keys),
    /// initFrom :127-135.
    #[test]
    fn json_round_trip() {
        let mut step = StepThrowTeamMate::new();
        step.state.re_rolled_action = Some("THROW_TEAM_MATE".into());
        step.state.goto_label_on_failure = "END_THROW_TEAM_MATE".into();
        step.state.thrown_player_id = Some("t".into());
        step.state.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.state.thrown_player_has_ball = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert!(obj.contains_key("reRolledAction"));
        assert_eq!(obj["gotoLabelOnFailure"], serde_json::json!("endThrowTeamMate"));
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["thrownPlayerState"], serde_json::json!(PS_STANDING));
        assert_eq!(obj["thrownPlayerHasBall"], serde_json::json!(true));
        let mut back = StepThrowTeamMate::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.state.re_rolled_action.as_deref(), Some("THROW_TEAM_MATE"));
        assert_eq!(back.state.goto_label_on_failure, "END_THROW_TEAM_MATE");
        assert_eq!(back.state.thrown_player_id.as_deref(), Some("t"));
        assert_eq!(back.state.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert!(back.state.thrown_player_has_ball);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home { game.team_home.players.push(player); }
        else { game.team_away.players.push(player); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn set_parameter_goto_label_on_failure() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("fail".into())));
        assert_eq!(step.goto_label_on_failure, "fail");
    }

    #[test]
    fn set_parameter_thrown_player_id() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_thrown_player_has_ball() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerHasBall(true)));
        assert!(step.thrown_player_has_ball);
    }

    #[test]
    fn set_parameter_unrecognised_returns_false() {
        let mut step = StepThrowTeamMate::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn no_thrower_returns_next_step() {
        let mut game = make_game();
        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail".into();
        // No acting player → returns next
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn successful_throw_or_fumble_returns_valid_outcome() {
        // Test that with a thrower and pass coord set, the step produces a valid outcome.
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "thrower", FieldCoordinate::new(10, 7));
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail".into();
        step.thrown_player_id = Some("tp1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(42));
        // Valid outcome: next (success with scatter), goto (failure), or cont (reroll prompt)
        assert!(
            matches!(out.action, StepAction::NextStep | StepAction::GotoLabel | StepAction::Continue),
            "throw should produce a valid outcome"
        );
    }

    /// Java ThrowTeamMateBehaviour (bb2016): a fumbled throw by a thrower with an unused Pass skill
    /// re-roll shows DialogSkillUseParameter(thrower, Pass, minimumRoll) before any team re-roll;
    /// PassBehaviour's answer sets the Pass source, and the re-roll then spends the skill.
    #[test]
    fn fumble_offers_the_pass_skill_re_roll_first() {
        use ffb_model::enums::{SkillId, TurnMode};
        use ffb_model::model::skill_def::SkillWithValue;
        let seed = (0..500u64).find(|s| GameRng::new(*s).d6() == 1).expect("a seed rolling 1");
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 2;
        add_player(&mut game, true, "thrower", FieldCoordinate::new(10, 7));
        game.team_home.player_mut("thrower").unwrap().starting_skills.push(SkillWithValue { skill_id: SkillId::Pass, value: None });
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail".into();
        step.thrown_player_id = Some("tp1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        let mut rng = GameRng::new(seed);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Pass"),
            "the Pass skill re-roll is offered, got {:?}", out.prompt);
        assert!(game.dialog_parameter.is_some());
        step.handle_command(&Action::UseSkill { skill_id: SkillId::Pass, use_skill: true }, &mut game, &mut rng);
        assert_eq!(game.turn_data_home.rerolls, 2, "no team re-roll spent");
        let thrower = game.team_home.player("thrower").unwrap();
        assert!(thrower.used_skills.contains(&SkillId::Pass) || game.acting_player.used_skills.contains(&SkillId::Pass),
            "the Pass skill is spent");
    }

    #[test]
    fn already_rerolled_with_null_source_goes_to_failure() {
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "thrower", FieldCoordinate::new(10, 7));
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail_label".into();
        step.thrown_player_id = Some("tp1".into());
        // Simulate: already rerolled, no reroll source
        step.re_rolled_action = Some("THROW_TEAM_MATE".into());
        step.re_roll_source = None;

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel, "no reroll source → goto failure");
    }

    #[test]
    fn is_ttm_fumble_roll_1() {
        assert!(is_ttm_fumble(1, PassingDistance::QuickPass, 0));
    }

    #[test]
    fn is_ttm_fumble_roll_6() {
        assert!(!is_ttm_fumble(6, PassingDistance::QuickPass, 0));
    }

    #[test]
    fn is_ttm_fumble_borderline() {
        // roll=2, QuickPass.modifier_2016 = 1, no modifiers → 2+1-0=3 > 1 → not fumble
        assert!(!is_ttm_fumble(2, PassingDistance::QuickPass, 0));
        // roll=2, LongBomb.modifier_2016 = -2, no modifiers → 2+(-2)-0=0 <= 1 → fumble
        assert!(is_ttm_fumble(2, PassingDistance::LongBomb, 0));
    }

    #[test]
    fn is_ttm_fumble_modifier_total_reduces_fumble_chance() {
        // Java: DiceInterpreter.isPassFumble subtracts the modifier total from the
        // roll-check: (roll + distance.modifier2016 - modifierTotal) <= 1.
        // roll=2, QuickPass (+1), modifierTotal=-1 (e.g. "Throw Team-Mate" penalty) →
        // 2 + 1 - (-1) = 4 > 1 → not fumble even though it would fumble with total=2:
        // 2 + 1 - 2 = 1 <= 1 → fumble.
        assert!(!is_ttm_fumble(2, PassingDistance::QuickPass, -1));
        assert!(is_ttm_fumble(2, PassingDistance::QuickPass, 2));
    }

    #[test]
    fn turn_data_pass_used_set_on_throw() {
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "thrower", FieldCoordinate::new(10, 7));
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail".into();
        step.start(&mut game, &mut GameRng::new(0));

        assert!(game.turn_data_home.pass_used);
        assert!(game.acting_player.has_passed);
    }

    #[test]
    fn throw_team_mate_skill_adds_plus_one_penalty_to_minimum_roll() {
        // Java: ThrowTeamMateBehaviour.handleExecuteStepHook computes
        // `passModifierFactory.findModifiers(new PassContext(game, thrower, distance, true))`
        // which — via GenerifiedModifierFactory's per-skill iteration — always includes the
        // thrower's own `skill.bb2016.ThrowTeamMate` modifier ("Throw Team-Mate", +1, REGULAR,
        // applies when isTtm()). That +1 must raise `minimumRoll` by 1 relative to a thrower
        // without the skill; previously the step hardcoded an empty modifier set so this
        // penalty (and tacklezone/disturbing-presence/other skill modifiers) never applied.
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId as ModelSkillId;

        fn add_player_with_skills(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, skills: Vec<ModelSkillId>) {
            let player = Player {
                id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
                starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
                extra_skills: vec![], temporary_skills: vec![],
                used_skills: Default::default(),
                niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
                is_big_guy: false,
                ..Default::default()
            };
            if home { game.team_home.players.push(player); }
            else { game.team_away.players.push(player); }
            game.field_model.set_player_coordinate(id, coord);
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
        }

        // delta_x=4, delta_y=0 → bb2016 throwing_range_table row0 col4 = 'S' (ShortPass,
        // modifier_2016 = 0), so the minimum-roll difference below is purely the skill's +1
        // penalty and isn't obscured by the distance modifier or the `max(2, ..)` floor.
        let coord = FieldCoordinate::new(10, 7);
        let pass_coord = FieldCoordinate::new(14, 7);

        let mut game_without_skill = make_game();
        game_without_skill.home_playing = true;
        add_player(&mut game_without_skill, true, "thrower", coord);
        game_without_skill.acting_player.player_id = Some("thrower".into());
        game_without_skill.pass_coordinate = Some(pass_coord);
        let mut step_without_skill = StepThrowTeamMate::new();
        step_without_skill.goto_label_on_failure = "fail".into();
        step_without_skill.start(&mut game_without_skill, &mut GameRng::new(0));

        let mut game_with_skill = make_game();
        game_with_skill.home_playing = true;
        add_player_with_skills(&mut game_with_skill, true, "thrower", coord, vec![ModelSkillId::ThrowTeamMate]);
        game_with_skill.acting_player.player_id = Some("thrower".into());
        game_with_skill.pass_coordinate = Some(pass_coord);
        let mut step_with_skill = StepThrowTeamMate::new();
        step_with_skill.goto_label_on_failure = "fail".into();
        step_with_skill.start(&mut game_with_skill, &mut GameRng::new(0));

        assert_eq!(
            step_with_skill.minimum_roll,
            step_without_skill.minimum_roll + 1,
            "the thrower's own ThrowTeamMate skill must add a +1 minimum-roll penalty"
        );
    }

    #[test]
    fn report_throw_team_mate_roll_added() {
        // Java: ThrowTeamMateBehaviour always calls
        // `step.getResult().addReport(new ReportThrowTeamMateRoll(...))` right after the roll,
        // regardless of success/failure. The Rust translation previously never added this report.
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "thrower", FieldCoordinate::new(10, 7));
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail".into();
        step.thrown_player_id = Some("tp1".into());
        step.start(&mut game, &mut GameRng::new(0));

        assert!(game.report_list.has_report(ReportId::THROW_TEAM_MATE_ROLL),
            "THROW_TEAM_MATE_ROLL report must be added after rolling");
    }

    #[test]
    fn declined_reroll_keeps_action_clears_source_and_gotos_failure() {
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "thrower", FieldCoordinate::new(10, 7));
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.goto_label_on_failure = "fail".into();
        step.re_rolled_action = Some("THROW_TEAM_MATE".into());
        step.re_roll_source = Some("TRR".into());

        // Declining the re-roll must KEEP re_rolled_action set (so execute_step's
        // `re_rolled_action == THROW_TEAM_MATE && re_roll_source == None` branch gotos the failure
        // label — the fumble stands, NO fresh accuracy roll) and clear only the source.
        use ffb_mechanics::skills::SkillId;
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::ThrowTeamMate, use_skill: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("THROW_TEAM_MATE"),
            "declined re-roll keeps re_rolled_action so execute_step routes to failure");
        assert!(step.re_roll_source.is_none(), "the re-roll source is cleared on decline");
        assert!(matches!(out.action, StepAction::GotoLabel),
            "a declined TTM re-roll gotos the failure label (fumble stands, no re-roll)");
    }
}
