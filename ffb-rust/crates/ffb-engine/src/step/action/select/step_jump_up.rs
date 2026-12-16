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
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS (n241 b8da8b8b3, n245 9c8c8060c; 1121 bb2025
    /// `action/select/StepJumpUp.java:44-51` StepState): the 1121 flow ran; its JSON keys are
    /// written only then.
    pub rework: bool,
    /// 1121 `state.roll` (the kept die).
    pub roll: i32,
    /// 1121 `state.awaitingRescue`.
    pub awaiting_rescue: bool,
    /// 1121 `state.reRollUsed`.
    pub re_roll_used: bool,
    /// 1121 `state.endPlayerAction`.
    pub end_player_action: bool,
    /// 1121 `state.selectedModifierSkills`.
    pub selected_modifier_skills: Vec<ffb_model::enums::SkillId>,
    /// Rust bridge: the re-roll skill the open rescue dialog offered without a team re-roll.
    pub offered_re_roll_skill: Option<ffb_model::enums::SkillId>,
}

impl StepJumpUpState {
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS: the 1121 bb2025 StepJumpUp / JumpUpBehaviour (n241 + n245,
    /// both on master 10-23 in one merge; 241's intermediate state without re-rolls reaches no
    /// oracle point). bb2016 / bb2020 keep the 3.2.0 classes (1121 moved them to `mixed`).
    pub fn rework_on(game: &Game) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
    }

    /// 1121 `failJumpUp` (:152-162): prone and inactive, END_PLAYER_ACTION, GOTO_LABEL_ON_FAILURE.
    pub fn fail_jump_up(&mut self, game: &mut Game) -> StepOutcome {
        self.awaiting_rescue = false;
        self.end_player_action = true;
        game.dialog_parameter = None;
        if let Some(pid) = game.acting_player.player_id.clone() {
            if let Some(ps) = game.field_model.player_state(&pid) {
                game.field_model.set_player_state(&pid,
                    ps.change_base(ffb_model::enums::PS_PRONE).change_active(false));
            }
        }
        StepOutcome::goto(&self.goto_label_on_failure).publish(StepParameter::EndPlayerAction(true))
    }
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
        if StepJumpUpState::rework_on(game) {
            // 1121 executeStep (:164-191). The reconnect guard for a source's player-choice dialog
            // (:170-175) has no headless counterpart: Rust has no single-use re-roll dialog here.
            self.rework = true;
            if self.end_player_action {
                return self.state.fail_jump_up(game);
            }
            if self.awaiting_rescue && self.selected_modifier_skills.is_empty()
                && self.re_rolled_action.as_deref() == Some("JUMP_UP")
                && (!self.re_roll_used || self.re_roll_source.is_none())
            {
                self.awaiting_rescue = false;
                let pid = game.acting_player.player_id.clone().unwrap_or_default();
                let used = match self.re_roll_source.clone() {
                    Some(s) => crate::step::util_server_re_roll::use_reroll(
                        game, &ffb_model::enums::ReRollSource::new(s), &pid, rng),
                    None => false,
                };
                if !used {
                    return self.state.fail_jump_up(game);
                }
                self.re_roll_used = true;
                self.roll = 0;
            }
            game.dialog_parameter = None;
        }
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
        if StepJumpUpState::rework_on(game) {
            match action {
                // 1121 handleCommand CLIENT_RE_ROLL_MODIFIER_CHOICE (:101-120; the accepted-answer
                // checks :104-110 are command validation).
                Action::ReRollModifierChoice { skills, .. } => {
                    let pid = game.acting_player.player_id.clone().unwrap_or_default();
                    for skill in skills {
                        if !self.selected_modifier_skills.contains(skill) {
                            self.selected_modifier_skills.push(*skill);
                            crate::step::util_server_steps::mark_skill_used(game, &pid, *skill);
                            game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                                Some(pid.clone()), *skill, true, ffb_model::model::skill_use::SkillUse::ADD_AGILITY_MODIFIER));
                        }
                    }
                    self.awaiting_rescue = false;
                    return self.execute_step(game, rng);
                }
                // AbstractStepWithReRoll CLIENT_USE_RE_ROLL (and the offered re-roll skill, :86-90):
                // the named source, a bare accept the offered team re-roll, else the offered skill.
                Action::UseReRoll { use_reroll } => {
                    self.re_roll_source = if *use_reroll {
                        Some(game.command_re_roll_source.clone().map(|s| s.name).unwrap_or_else(|| {
                            match self.offered_re_roll_skill.take() {
                                Some(skill) => format!("{:?}", skill),
                                None => "TRR".to_string(),
                            }
                        }))
                    } else {
                        None
                    };
                    return self.execute_step(game, rng);
                }
                _ => {}
            }
        }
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
        // 1121 toJsonValue (:194-205).
        if self.rework {
            obj.insert("jumpUpRoll".into(), self.roll.into());
            obj.insert("awaitingRescue".into(), self.awaiting_rescue.into());
            obj.insert("reRollUsed".into(), self.re_roll_used.into());
            obj.insert("endPlayerAction".into(), self.end_player_action.into());
            obj.insert("selectedAgilityModifierSkills".into(), serde_json::Value::Array(
                self.selected_modifier_skills.iter().map(|s| serde_json::Value::from(s.category_and_name_for(_rules).1)).collect()));
        }
    }

    /// Java `initFrom` (:97-103): AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        // 1121 initFrom (:208-224).
        if obj.contains_key("jumpUpRoll") || obj.contains_key("awaitingRescue") {
            self.rework = true;
            self.roll = obj.get("jumpUpRoll").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            self.awaiting_rescue = j.bool("awaitingRescue");
            self.re_roll_used = j.bool("reRollUsed");
            self.end_player_action = j.bool("endPlayerAction");
            self.selected_modifier_skills = obj.get("selectedAgilityModifierSkills").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str())
                    .filter_map(|n| ffb_model::factory::skill_factory::SkillFactory::for_name_in(_rules, n)).collect())
                .unwrap_or_default();
        }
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
        // the 3.2.0 flow; the 1121 one is tested in `optional_jump_up_modifiers`
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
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

    /// Java mixed JumpUpBehaviour :79-81 asks for the re-roll BEFORE `markSkillUsed` (:90), so the
    /// standing-up player has not acted (`hasActedIgnoringNegativeTraits` false) and bb2025
    /// SkillMechanic.eligibleForPro (:35) refuses Pro: with no team re-roll a Pro player's failed
    /// Jump Up is not offered anything and fails at once (cert34 BC s1322062, command 778). The
    /// skill is still marked used on the way out.
    #[test]
    fn a_failed_jump_up_offers_no_pro_re_roll_to_a_player_standing_up() {
        let seed = seed_for_d6(1);
        let (mut game, _) = make_game_block_standing_up(vec![SkillId::JumpUp, SkillId::Pro], 3);
        game.turn_data_home.rerolls = 0;
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert!(out.prompt.is_none(), "no Pro offer for a player standing up: {:?}", out.prompt);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("FAIL"));
        assert!(game.acting_player.used_skills.contains(&SkillId::JumpUp));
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


/// §U1.5 OPTIONAL_DODGE_MODIFIERS (n241 b8da8b8b3 + n245 9c8c8060c; 1121 bb2025
/// `skillbehaviour/bb2025/JumpUpBehaviour.java:43-91`, `action/select/StepJumpUp.java:101-191`).
#[cfg(test)]
mod optional_jump_up_modifiers {
    use super::*;
    use crate::action::Action;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::{PlayerAction, PlayerState, Rules, SkillId, TurnMode, PS_PRONE, PS_STANDING};
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::FieldCoordinate;

    /// An AG4 Jump Up blocker (3+ with the Jump Up -1) with Consummate Professional.
    fn game_at(rev: ServerRevision, rerolls: i32) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), agility: 4, movement: 6, strength: 3, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::JumpUp, value: None },
                SkillWithValue { skill_id: SkillId::ConsummateProfessional, value: None }],
            ..Default::default()
        });
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2025);
        game.server_revision = rev;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = rerolls;
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.acting_player.standing_up = true;
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 7));
        game
    }

    fn seed_for_d6(target: i32) -> u64 {
        (0u64..10_000).find(|s| GameRng::new(*s).d6() == target).expect("seed")
    }

    fn rolls(game: &Game) -> usize {
        game.report_list.get_reports().iter().filter(|r| r.get_id() == ReportId::JUMP_UP_ROLL).count()
    }

    fn step() -> StepJumpUp {
        let mut step = StepJumpUp::new();
        step.goto_label_on_failure = "FAIL".into();
        step
    }

    /// A 2 against 3+: at 1121 the die is kept and Consummate Professional is offered in the
    /// modifier-choice dialog; choosing it evaluates the kept die again (no new die, no new
    /// report) and the player stands up. The base offers no modifier choice.
    #[test]
    fn consummate_professional_rescues_the_kept_jump_up_die() {
        let seed = seed_for_d6(2);
        let mut game = game_at(ServerRevision::base(), 0);
        step().start(&mut game, &mut GameRng::new(seed));
        assert!(!matches!(game.dialog_parameter, Some(DialogParameter::ReRollModifierChoice(_))),
            "base: no modifier choice");

        let mut game = game_at(ServerRevision::at("1121").unwrap(), 0);
        let mut s = step();
        let out = s.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollModifierChoice(p)) =>
                assert_eq!(p.modifier_options[0].get_skills(), &[SkillId::ConsummateProfessional]),
            other => panic!("expected the modifier choice dialog, got {other:?}"),
        }
        let mut rng = GameRng::new(0);
        let out = s.handle_command(&Action::ReRollModifierChoice {
            player_id: Some("p1".into()), skills: vec![SkillId::ConsummateProfessional], re_rolled_action: None,
        }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count, 0);
        assert_eq!(rolls(&game), 1);
        assert!(game.acting_player.has_moved && !game.acting_player.standing_up);
    }

    /// n245: the team re-roll is offered with the options; accepting it rolls a fresh die
    /// reported as re-rolled, declining it fails the Jump Up (prone, END_PLAYER_ACTION).
    #[test]
    fn the_team_re_roll_is_offered_and_a_decline_fails() {
        let seed = seed_for_d6(1);
        let rev = ServerRevision::at("1121").unwrap();
        let mut game = game_at(rev, 1);
        let mut s = step();
        assert_eq!(s.start(&mut game, &mut GameRng::new(seed)).action, StepAction::Continue);
        assert!(s.awaiting_rescue);
        let out = s.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(matches!(out.published.first(), Some(StepParameter::EndPlayerAction(true))));
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), PS_PRONE);

        let mut game = game_at(rev, 1);
        let mut s = step();
        s.start(&mut game, &mut GameRng::new(seed));
        let six = seed_for_d6(6);
        let out = s.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(six));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(s.re_roll_used);
        assert_eq!(rolls(&game), 2);
        let json: Vec<String> = game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json()).map(|v| v.to_string()).collect();
        assert!(json.iter().any(|j| j.contains("jumpUpRoll") && j.contains("\"reRolled\":true")), "{json:?}");
    }

    /// No option and no re-roll: the Jump Up fails at once.
    #[test]
    fn nothing_to_offer_fails_at_once() {
        let mut game = game_at(ServerRevision::at("1121").unwrap(), 0);
        game.team_home.player_mut("p1").unwrap().used_skills.insert(SkillId::ConsummateProfessional);
        let out = step().start(&mut game, &mut GameRng::new(seed_for_d6(1)));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    /// 1121 toJsonValue / initFrom (:194-224); 3.2.0 writes none of the keys.
    #[test]
    fn the_rescue_state_round_trips_in_json() {
        let mut s = step();
        let mut obj = serde_json::Map::new();
        s.json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("jumpUpRoll"));
        s.rework = true;
        s.roll = 2;
        s.awaiting_rescue = true;
        s.re_roll_used = true;
        s.end_player_action = true;
        s.selected_modifier_skills = vec![SkillId::Catch];
        let mut obj = serde_json::Map::new();
        s.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepJumpUp::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.rework && back.awaiting_rescue && back.re_roll_used && back.end_player_action);
        assert_eq!(back.roll, 2);
        assert_eq!(back.selected_modifier_skills, vec![SkillId::Catch]);
    }
}
