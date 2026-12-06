/// 1:1 translation of com.fumbbl.ffb.server.step.action.select.StepJumpUp (COMMON rules)
/// and its BB2020/BB2025 hook com.fumbbl.ffb.server.skillbehaviour.mixed.JumpUpBehaviour.
///
/// Resolves the Jump Up skill roll for a standing-up block action.
/// Needs GOTO_LABEL_ON_FAILURE init parameter.
///
/// If the player is standing up, hasn't moved, has unused JumpUp, and is performing
/// a block action: rolls agility. On success → NEXT_STEP (proceed). On failure →
/// player is set prone, END_PLAYER_ACTION published, GOTO_LABEL_ON_FAILURE.
/// For non-block actions or players not standing up: NEXT_STEP.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java `StepJumpUp.StepState` plus the re-roll fields.
#[derive(Debug, Default)]
pub struct StepJumpUpState {
    /// Java: state.goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
    // AbstractStepWithReRoll stubs (TODO: translate full re-roll infrastructure)
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

/// Java `StepJumpUp`: holds the state, read and written by the edition's JumpUpBehaviour.
pub struct StepJumpUp {
    pub state: StepJumpUpState,
}

impl std::ops::Deref for StepJumpUp {
    type Target = StepJumpUpState;
    fn deref(&self) -> &StepJumpUpState { &self.state }
}

impl std::ops::DerefMut for StepJumpUp {
    fn deref_mut(&mut self) -> &mut StepJumpUpState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
#[derive(Debug)]
pub struct StepJumpUpHookState {
    pub state: StepJumpUpState,
    pub outcome: Option<StepOutcome>,
}

impl StepJumpUp {
    pub fn new() -> Self {
        Self { state: StepJumpUpState::default() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepJumpUpHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::JumpUp, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepJumpUp {
    fn default() -> Self { Self::new() }
}

impl Step for StepJumpUp {
    fn id(&self) -> StepId { StepId::JumpUp }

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

    /// Java `toJsonValue` (:91-95): AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;
    use crate::step::framework::{StepAction, StepParameter};
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, PlayerState, Rules, SkillId, TurnMode, PS_PRONE, PS_STANDING};
    use ffb_model::events::GameEvent;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn add_player(team: &mut ffb_model::model::team::Team, id: &str, nr: i32, skills: Vec<SkillId>, agility: i32) {
        team.players.push(ffb_model::model::player::Player {
            id: id.into(),
            name: id.into(),
            nr,
            position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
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
    }

    fn make_game_block_standing_up(skills: Vec<SkillId>, agility: i32) -> (Game, String) {
        let pid = "p1".to_string();
        let mut home = test_team("home", 0);
        add_player(&mut home, &pid, 1, skills, agility);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.acting_player.standing_up = true;
        game.acting_player.has_moved = false;
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(5, 7));
        (game, pid)
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    /// §Q3.9 Java bb2016 JumpUpBehaviour: a standing-up Jump Up player marks the skill used and
    /// hasMoved for ANY action (no roll for a move); the mixed (bb2025) hook leaves both alone.
    #[test]
    fn bb2016_marks_jump_up_used_for_a_non_block_action() {
        for (rules, expect) in [(Rules::Bb2016, true), (Rules::Bb2025, false)] {
            let (mut game, pid) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
            game.rules = rules;
            game.acting_player.player_action = Some(PlayerAction::Move);
            let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
            assert_eq!(outcome.action, StepAction::NextStep);
            assert_eq!(game.acting_player.has_moved, expect, "{rules:?}");
            let used = game.acting_player.used_skills.contains(&SkillId::JumpUp)
                || game.player(&pid).is_some_and(|p| p.used_skills.contains(&SkillId::JumpUp));
            assert_eq!(used, expect, "{rules:?}");
        }
    }

    #[test]
    fn no_acting_player_skips() {
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.acting_player.player_id = None;
        let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn not_standing_up_skips() {
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.acting_player.standing_up = false;
        let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn already_moved_skips() {
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.acting_player.has_moved = true;
        let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn no_jump_up_skill_skips() {
        let (mut game, _) = make_game_block_standing_up(vec![], 3);
        let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn skill_already_used_skips() {
        let (mut game, pid) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.team_home.player_mut(&pid).unwrap().used_skills.insert(SkillId::JumpUp);
        let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn non_block_action_skips() {
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.acting_player.player_action = Some(PlayerAction::Move);
        let outcome = StepJumpUp::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn multiple_block_triggers_roll() {
        let seed = seed_for_d6(3); // ag=3 → min_roll=3 → success
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.acting_player.player_action = Some(PlayerAction::MultipleBlock);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn successful_roll_clears_standing_up() {
        let seed = seed_for_d6(3); // ag=3 → min_roll=3 → success
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(!game.acting_player.standing_up, "standing_up cleared on success");
        assert!(game.acting_player.has_moved, "has_moved set on success");
    }

    #[test]
    fn successful_roll_emits_event() {
        let seed = seed_for_d6(4);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.iter().any(|e| matches!(
            e, GameEvent::JumpUpRoll { success: true, .. }
        )));
    }

    #[test]
    fn failed_roll_goes_to_label_and_makes_prone() {
        let seed = seed_for_d6(1); // 1 < 3 → failure for ag=3
        let (mut game, pid) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "JUMP_FAIL".into();
        let outcome = step.start(&mut game, &mut GameRng::new(seed));

        assert_eq!(outcome.action, StepAction::GotoLabel);
        assert_eq!(outcome.goto_label.as_deref(), Some("JUMP_FAIL"));
        assert!(matches!(outcome.published.first(), Some(StepParameter::EndPlayerAction(true))));

        let state = game.field_model.player_state(&pid).unwrap();
        assert_eq!(state.base(), PS_PRONE);
        assert!(!state.is_active());
    }

    #[test]
    fn failed_roll_emits_event() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert!(outcome.events.iter().any(|e| matches!(
            e, GameEvent::JumpUpRoll { success: false, .. }
        )));
    }

    #[test]
    fn jump_up_marked_used_after_roll() {
        let seed = seed_for_d6(4);
        let (mut game, pid) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        StepJumpUp::new().start(&mut game, &mut GameRng::new(seed));
        // Java actingPlayer.markSkillUsed: the activation's set; Jump Up is not tracked outside
        // the activation, so the client-visible Player.usedSkills stays empty.
        assert!(game.acting_player.used_skills.contains(&SkillId::JumpUp));
        assert!(!game.team_home.player(&pid).unwrap().used_skills.contains(&SkillId::JumpUp));
    }

    #[test]
    fn set_parameter_stores_goto_label() {
        let mut step = StepJumpUp::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("X".into())));
        assert_eq!(step.goto_label_on_failure, "X");
    }

    #[test]
    fn failed_roll_with_trr_offers_reroll_prompt() {
        let seed = seed_for_d6(1); // 1 < 3 → failure
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        game.turn_data_home.rerolls = 1;
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "TRR available → should offer re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("JUMP_UP"));
    }

    #[test]
    fn successful_roll_adds_jump_up_roll_report() {
        let seed = seed_for_d6(4);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::JUMP_UP_ROLL),
            "successful roll should add ReportJumpUpRoll"
        );
    }

    #[test]
    fn failed_roll_adds_jump_up_roll_report() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::JUMP_UP_ROLL),
            "failed roll should add ReportJumpUpRoll"
        );
    }

    /// Java bb2016 AgilityMechanic.minimumRollJumpUp: max(2, (7 - min(AG, 6)) + modifiers). An AG4
    /// Jump Up player (star tier: bb2016 Roxanna Darknail) needs a 2+, not the target-number 3+.
    #[test]
    fn bb2016_jump_up_minimum_uses_the_stat_formula() {
        let seed = seed_for_d6(2);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 4);
        game.rules = Rules::Bb2016;
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step.start(&mut game, &mut GameRng::new(seed));
        let json: Vec<String> = game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json()).map(|v| v.to_string()).collect();
        assert!(json.iter().any(|j| j.contains("\"jumpUpRoll\"") && j.contains("\"minimumRoll\":2")
            && j.contains("\"successful\":true")), "{json:?}");
    }

    #[test]
    fn jump_up_modifier_lowers_minimum_roll() {
        // Agility 4 without any modifier needs a 4+; the real "Jump Up" -1 modifier (BB2025)
        // should shift this to a 3+, so a roll of exactly 3 succeeds.
        let seed = seed_for_d6(3);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp], 4);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert!(outcome.events.iter().any(|e| matches!(
            e, GameEvent::JumpUpRoll { success: true, target: 3, .. }
        )), "modifier should lower the target from 4 to 3");
        // §K: the report names the modifier (Java passes the factory's modifiers to the report).
        let json: Vec<String> = game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json()).map(|v| v.to_string()).collect();
        assert!(json.iter().any(|j| j.contains("jumpUpRoll") && j.contains("\"Jump Up\"")),
            "jumpUpRoll must list the Jump Up modifier: {json:?}");
    }

    #[test]
    fn decline_reroll_clears_source_and_fails() {
        let (mut game, pid) = make_game_block_standing_up(vec![SkillId::JumpUp], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step.re_rolled_action = Some("JUMP_UP".into());
        step.re_roll_source = Some("TRR".into());
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("FAIL"));
        let state = game.field_model.player_state(&pid).unwrap();
        assert_eq!(state.base(), PS_PRONE);
        // Java: this early `return false` in JumpUpBehaviour happens before the
        // `actingPlayer.markSkillUsed(skill)` call at the end of the method, so the
        // JumpUp skill must NOT be marked used when the re-roll is declined.
        assert!(
            !game.team_home.player(&pid).unwrap().used_skills.contains(&SkillId::JumpUp),
            "declined re-roll must not mark JumpUp used (Java has no markSkillUsed on this path)"
        );
    }

    #[test]
    fn failed_loner_reroll_fails_without_marking_skill_used() {
        // Java: if reRollSource is set but UtilServerReRoll.useReRoll(...) fails, the method
        // returns before reaching actingPlayer.markSkillUsed(skill) at the bottom. Since the
        // unconditional-spend port (chaos ITER6: Java never re-checks the bank), the only way
        // useReRoll FAILS is a failed Loner check — a natural 1 fails any minimum.
        let (mut game, pid) = make_game_block_standing_up(vec![SkillId::JumpUp, SkillId::Loner], 3);
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step.re_rolled_action = Some("JUMP_UP".into());
        step.re_roll_source = Some("TRR".into());
        game.turn_data_home.rerolls = 1;
        // Seed whose first d6 is a natural 1: the Loner check fails, the re-roll is lost.
        let mut seed = 0u64;
        loop {
            if GameRng::new(seed).d6() == 1 { break; }
            seed += 1;
        }
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("FAIL"));
        assert!(
            !game.team_home.player(&pid).unwrap().used_skills.contains(&SkillId::JumpUp),
            "exhausted re-roll token must not mark JumpUp used (Java has no markSkillUsed on this path)"
        );
    }
}
