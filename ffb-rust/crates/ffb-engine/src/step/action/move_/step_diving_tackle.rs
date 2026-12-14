/// 1:1 translation of com.fumbbl.ffb.server.step.action.move.StepDivingTackle (COMMON rules).
///
/// Needs GOTO_LABEL_ON_SUCCESS; expects COORDINATE_FROM, COORDINATE_TO, DODGE_ROLL. The step holds
/// the state and calls the skill hooks; the decision and its resolution are the edition's
/// DivingTackleBehaviour (`skill_behaviour::{bb2016,bb2020,bb2025}::diving_tackle_behaviour`,
/// the shared helpers and tail as methods of `StepDivingTackleState` in the bb2025 file).
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

#[derive(Debug, Clone, Default)]
pub struct StepDivingTackleState {
    /// Java: state.goToLabelOnSuccess — GOTO_LABEL_ON_SUCCESS init parameter.
    pub goto_label_on_success: String,
    /// Java: state.coordinateFrom — set by COORDINATE_FROM parameter.
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: state.coordinateTo — set by COORDINATE_TO parameter.
    pub coordinate_to: Option<FieldCoordinate>,
    /// Java: state.dodgeRoll — set by DODGE_ROLL parameter.
    pub dodge_roll: i32,
    /// Java: state.usingDivingTackle — None = waiting for coach decision,
    /// Some(false) = not using, Some(true) = using.
    pub using_diving_tackle: Option<bool>,
    /// Java: state.usingBreakTackle
    pub using_break_tackle: bool,
    /// Java: state.usingModifyingSkill
    pub using_modifying_skill: Option<bool>,
    /// Upstream `state.selectedModifierSkills` (after 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS;
    /// 1121 StepDivingTackle.java:96-101): the dodge modifier skills StepMoveDodge selected.
    pub selected_modifier_skills: Vec<ffb_model::enums::SkillId>,
}

/// Java `StepDivingTackle`: the state, read and written by the edition's DivingTackleBehaviour.
pub struct StepDivingTackle {
    pub state: StepDivingTackleState,
}

impl std::ops::Deref for StepDivingTackle {
    type Target = StepDivingTackleState;
    fn deref(&self) -> &StepDivingTackleState { &self.state }
}

impl std::ops::DerefMut for StepDivingTackle {
    fn deref_mut(&mut self) -> &mut StepDivingTackleState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
#[derive(Debug)]
pub struct StepDivingTackleHookState {
    pub state: StepDivingTackleState,
    pub outcome: Option<StepOutcome>,
}

impl StepDivingTackle {
    pub fn new() -> Self {
        Self { state: StepDivingTackleState::default() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`; the edition's DivingTackleBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepDivingTackleHookState { state: self.state.clone(), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::DivingTackle, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepDivingTackle {
    fn default() -> Self { Self::new() }
}

impl Step for StepDivingTackle {
    fn id(&self) -> StepId { StepId::DivingTackle }

    /// Java `toJsonValue` (:123-133): GOTO_LABEL_ON_SUCCESS, COORDINATE_FROM, COORDINATE_TO,
    /// DODGE_ROLL, USING_DIVING_TACKLE and USING_MODIFYING_SKILL (Booleans, absent while null),
    /// USING_BREAK_TACKLE.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        let s = &self.state;
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&s.goto_label_on_success));
        obj.insert("coordinateFrom".into(), step_json::coordinate(s.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(s.coordinate_to));
        obj.insert("dodgeRoll".into(), s.dodge_roll.into());
        if let Some(v) = s.using_diving_tackle {
            obj.insert("usingDivingTackle".into(), v.into());
        }
        obj.insert("usingBreakTackle".into(), s.using_break_tackle.into());
        if let Some(v) = s.using_modifying_skill {
            obj.insert("usingModifyingSkill".into(), v.into());
        }
        // 1121 StepDivingTackle.java:149-151; absent at 3.2.0, written only when set.
        if !s.selected_modifier_skills.is_empty() {
            obj.insert("selectedDodgeModifierSkills".into(), serde_json::Value::Array(
                s.selected_modifier_skills.iter()
                    .filter_map(|k| ffb_model::factory::skill_factory::SkillFactory::to_json_value_in(rules, Some(*k)).ok())
                    .collect()));
        }
    }

    /// Java `initFrom`: the inverse of `json_fields` (GOTO_LABEL_ON_SUCCESS, COORDINATE_FROM,
    /// COORDINATE_TO, DODGE_ROLL, USING_DIVING_TACKLE, USING_BREAK_TACKLE, USING_MODIFYING_SKILL).
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let s = &mut self.state;
        s.goto_label_on_success = j.label("gotoLabelOnSuccess");
        s.coordinate_from = j.coordinate("coordinateFrom");
        s.coordinate_to = j.coordinate("coordinateTo");
        s.dodge_roll = j.i32("dodgeRoll");
        s.using_diving_tackle = j.opt_bool("usingDivingTackle");
        s.using_break_tackle = j.bool("usingBreakTackle");
        s.using_modifying_skill = j.opt_bool("usingModifyingSkill");
        s.selected_modifier_skills = obj.get("selectedDodgeModifierSkills").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| ffb_model::factory::skill_factory::SkillFactory::from_json_value_in(rules, Some(v)).ok().flatten()).collect())
            .unwrap_or_default();
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: handleCommand receives CLIENT_PLAYER_CHOICE(DIVING_TACKLE) →
        //   usingDivingTackle = isProvided(playerId); game.setDefenderId(playerId); EXECUTE_STEP.
        match action {
            Action::PlayerChoice { player_id, mode, .. } if mode == "DIVING_TACKLE" => {
                self.using_diving_tackle = Some(player_id.is_some());
                game.defender_id = player_id.clone();
            }
            // The parity contract answers EVERY PlayerChoice prompt with `SelectPlayer` -- an empty
            // id is Java ParityRunner's `new Player[0]` decline (`random_agent.rs`, the generic
            // PlayerChoice arm; `step_shadowing.rs` takes the same shape). Before this arm the
            // decline fell through unhandled, `using_diving_tackle` stayed `None`, and the step
            // re-prompted forever: the "Rust log ends before Java's" of BACKLOG §H.60.
            Action::SelectPlayer { player_id } => {
                self.using_diving_tackle = Some(!player_id.is_empty());
                game.defender_id = if player_id.is_empty() { None } else { Some(player_id.clone()) };
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_success = v.clone(); true }
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v) => { self.coordinate_to = Some(*v); true }
            StepParameter::DodgeRoll(v) => { self.dodge_roll = *v; true }
            StepParameter::UsingBreakTackle(v) => { self.using_break_tackle = *v; true }
            StepParameter::UsingModifyingSkill(v) => { self.using_modifying_skill = Some(*v); true }
            StepParameter::UsingDivingTackle(v) => { self.using_diving_tackle = Some(*v); true }
            StepParameter::SelectedDodgeModifierSkills(v) => { self.selected_modifier_skills = v.clone(); true }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::SkillId;
    use ffb_model::option::game_option_id::DIVING_TACKLE_LEAVING_TZ_ONLY;
    use crate::step::framework::StepAction;
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender, Rules};
    use ffb_model::model::SkillWithValue;
    use crate::step::framework::test_team;
    use ffb_model::util::rng::GameRng;

    fn make_game(rules: Rules) -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), rules)
    }

    fn add_player(
        game: &mut Game,
        home: bool,
        id: &str,
        coord: FieldCoordinate,
        agility: i32,
        strength: i32,
        skills: &[SkillId],
    ) {
        let player = Player {
            id: id.to_string(),
            name: id.to_string(),
            nr: 1,
            position_id: "pos".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6,
            strength,
            agility,
            passing: 4,
            armour: 8,
            starting_skills: skills.iter().map(|&s| SkillWithValue::new(s)).collect(),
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
        };
        let team = if home { &mut game.team_home } else { &mut game.team_away };
        team.players.push(player);
        game.field_model.set_player_coordinate(id, coord);
        // 0x100 = BIT_ACTIVE (private in player.rs) — "standing and able to act", matching the
        // `ACTIVE_STANDING` convention used by util_player.rs's own tests.
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState(ffb_model::enums::PS_STANDING | 0x100));
    }

    fn seed_for_d6(target: i32, max_tries: u64) -> u64 {
        for seed in 0..max_tries {
            let mut rng = GameRng::new(seed);
            if rng.d6() == target {
                return seed;
            }
        }
        panic!("no seed found for target {target}");
    }

    #[test]
    fn parameters_stored_correctly() {
        let mut step = StepDivingTackle::new();
        let coord = FieldCoordinate::new(3, 5);
        assert!(step.set_parameter(&StepParameter::GotoLabelOnSuccess("S".into())));
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(coord))));
        assert!(step.set_parameter(&StepParameter::CoordinateTo(coord)));
        assert!(step.set_parameter(&StepParameter::DodgeRoll(3)));
        assert!(step.set_parameter(&StepParameter::UsingBreakTackle(true)));
        assert!(step.set_parameter(&StepParameter::UsingModifyingSkill(false)));
        assert!(step.set_parameter(&StepParameter::UsingDivingTackle(true)));
        assert_eq!(step.goto_label_on_success, "S");
        assert_eq!(step.dodge_roll, 3);
        assert!(step.using_break_tackle);
        assert_eq!(step.using_diving_tackle, Some(true));
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        assert!(!StepDivingTackle::new().set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn no_coordinate_from_returns_next_step() {
        let mut game = make_game(Rules::Bb2025);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(step.using_diving_tackle, Some(false));
    }

    #[test]
    fn no_eligible_tacklers_returns_next_step() {
        let mut game = make_game(Rules::Bb2025);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        step.dodge_roll = 4;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(step.using_diving_tackle, Some(false));
    }

    #[test]
    fn preset_using_diving_tackle_true_goes_to_label() {
        let mut game = make_game(Rules::Bb2025);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(5, 5), 3, 3, &[]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT_LABEL".into();
        step.using_diving_tackle = Some(true);
        step.dodge_roll = 2;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::GotoLabel);
        assert_eq!(outcome.goto_label.as_deref(), Some("DT_LABEL"));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn preset_using_diving_tackle_false_returns_next_step() {
        let mut game = make_game(Rules::Bb2025);
        let mut step = StepDivingTackle::new();
        step.using_diving_tackle = Some(false);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::UsingDivingTackle(false))));
    }

    #[test]
    fn bb2016_eligible_tackler_prompts_when_roll_would_fail() {
        let mut game = make_game(Rules::Bb2016);
        game.acting_player.player_id = Some("home1".into());
        // home1 has already vacated coordinate_from (5,5) — Java requires the source square empty.
        add_player(&mut game, true, "home1", FieldCoordinate::new(6, 6), 3, 3, &[]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        // agility 3, base = 6-3=3, +2 (DivingTackle) = 5 minimum → dodge_roll=3 fails.
        step.dodge_roll = 3;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue);
        assert!(outcome.prompt.is_some());
        assert_eq!(step.using_diving_tackle, None);
        // Java bb2016 DivingTackleBehaviour :83-86: the opposing (home-playing → away) team's
        // DialogPlayerChoiceParameter(teamId, DIVING_TACKLE, divingTacklers, null, 1).
        match game.dialog_parameter.as_ref() {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(p)) => {
                let expected_team = if game.home_playing { game.team_away.id.clone() } else { game.team_home.id.clone() };
                assert_eq!(p.team_id.as_deref(), Some(expected_team.as_str()));
                assert_eq!(p.player_ids, vec!["away1".to_string()]);
            }
            other => panic!("expected the Diving Tackle player choice, got {other:?}"),
        }
    }

    #[test]
    fn bb2016_would_not_help_reports_and_continues() {
        let mut game = make_game(Rules::Bb2016);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(6, 6), 6, 3, &[]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        // agility 6 → base = 6-6=0, +2 DT = 2 → any roll succeeds → WOULD_NOT_HELP, no prompt.
        step.dodge_roll = 6;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(step.using_diving_tackle, Some(false));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn handle_command_accepts_diving_tackle_choice() {
        let mut game = make_game(Rules::Bb2016);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(5, 5), 3, 3, &[]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT_LABEL".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        step.using_diving_tackle = None;
        let outcome = step.handle_command(
            &Action::PlayerChoice { player_id: Some("away1".into()), player_ids: vec![], mode: "DIVING_TACKLE".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.defender_id.as_deref(), Some("away1"));
        assert_eq!(outcome.action, StepAction::GotoLabel);
    }

    #[test]
    fn handle_command_declines_diving_tackle_choice() {
        let mut game = make_game(Rules::Bb2016);
        let mut step = StepDivingTackle::new();
        step.using_diving_tackle = None;
        let outcome = step.handle_command(
            &Action::PlayerChoice { player_id: None, player_ids: vec![], mode: "DIVING_TACKLE".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(step.using_diving_tackle, Some(false));
    }

    #[test]
    fn select_player_with_empty_id_is_the_harness_decline() {
        // Java ParityRunner answers PLAYER_CHOICE(DIVING_TACKLE) with `new Player[0]`;
        // `StepDivingTackle.handleCommand` then sets usingDivingTackle=false, defenderId=null and
        // the hook publishes USING_DIVING_TACKLE(false) + NEXT_STEP. The Rust contract sends that
        // decline as `SelectPlayer { player_id: "" }` (random_agent.rs, generic PlayerChoice arm);
        // without this arm the step re-prompted forever.
        let mut game = make_game(Rules::Bb2025);
        game.defender_id = Some("stale".into());
        let mut step = StepDivingTackle::new();
        step.using_diving_tackle = None;
        let outcome = step.handle_command(
            &Action::SelectPlayer { player_id: String::new() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(step.using_diving_tackle, Some(false));
        assert_eq!(game.defender_id, None);
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::UsingDivingTackle(false))));
    }

    /// Java bb2016 DivingTackleBehaviour: a dodge that Break Tackle carries even against Diving
    /// Tackle, but that fails on agility, still puts the question ("this will NOT trip the
    /// dodger, but will force the use of BREAK TACKLE").
    #[test]
    fn bb2016_diving_tackle_is_offered_to_force_break_tackle() {
        let mut game = make_game(Rules::Bb2016);
        game.home_playing = true;
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(6, 6), 2, 5, &[SkillId::BreakTackle]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(4, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        step.using_break_tackle = true;
        step.dodge_roll = 3;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert!(outcome.prompt.is_some(), "the Diving Tackle question is put");
        assert_eq!(step.using_diving_tackle, None);
    }

    #[test]
    fn select_player_with_an_id_accepts_diving_tackle() {
        let mut game = make_game(Rules::Bb2016);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(5, 5), 3, 3, &[]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT_LABEL".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        step.using_diving_tackle = None;
        let outcome = step.handle_command(
            &Action::SelectPlayer { player_id: "away1".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.defender_id.as_deref(), Some("away1"));
        assert_eq!(outcome.action, StepAction::GotoLabel);
    }

    fn bb2025_leaving_tz_only_scenario(leaving_tz_only: bool) -> StepOutcome {
        let mut game = make_game(Rules::Bb2025);
        game.acting_player.player_id = Some("home1".into());
        // DIVING_TACKLE_LEAVING_TZ_ONLY has factory default `true`, so the disabled
        // scenario must set it explicitly to "false" (matching a real game's option map).
        game.options.set(DIVING_TACKLE_LEAVING_TZ_ONLY, if leaving_tz_only { "true" } else { "false" });
        add_player(&mut game, true, "home1", FieldCoordinate::new(10, 10), 3, 3, &[]);
        // away1 is adjacent to both from(5,5) and to(5,6) — excluded only when leaving_tz_only.
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 6), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(5, 6));
        step.dodge_roll = 1;
        step.start(&mut game, &mut GameRng::new(0))
    }

    #[test]
    fn bb2025_without_leaving_tz_only_prompts_for_adjacent_tackler() {
        let outcome = bb2025_leaving_tz_only_scenario(false);
        assert_eq!(outcome.action, StepAction::Continue);
        assert!(outcome.prompt.is_some());
    }

    #[test]
    fn bb2025_leaving_tz_only_excludes_destination_adjacent_tackler() {
        let outcome = bb2025_leaving_tz_only_scenario(true);
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn bb2020_eligible_tackler_prompts_when_roll_would_fail() {
        let mut game = make_game(Rules::Bb2020);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(6, 6), 3, 3, &[]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        step.dodge_roll = 1;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue);
        assert!(outcome.prompt.is_some());
        assert_eq!(step.using_diving_tackle, None);
    }

    #[test]
    fn bb2016_break_tackle_marked_used_when_it_alone_secures_dodge() {
        let mut game = make_game(Rules::Bb2016);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(6, 6), 3, 5, &[SkillId::BreakTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT_LABEL".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        step.using_diving_tackle = Some(true);
        // bb2016 Break Tackle modifier value is 0 (hardcoded use-strength swap only) — with it,
        // minimum roll uses strength (5) instead of agility (3): 6 - min(5,6) = 1, floored at 2.
        step.dodge_roll = 2;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::GotoLabel);
        assert!(step.using_break_tackle);
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::UsingBreakTackle(true))));
        // Java actingPlayer.markSkillUsed: the activation's set (Break Tackle is Regular usage).
        assert!(game.acting_player.used_skills.contains(&SkillId::BreakTackle));
        assert!(!game.player("home1").unwrap().used_skills.contains(&SkillId::BreakTackle));
    }

    #[test]
    fn bb2020_stat_modifier_description_excludes_diving_tackle_bonus() {
        // Java bug-for-bug: in the "no current strength modifier" branch, `dodgeModifiersWithBT`
        // never receives the +2 Diving Tackle modifier (the Java `addAll` call targets the wrong
        // set), so `wouldSucceed`'s minimum-roll computation must NOT include it either.
        // agility=4, ST(Incorporeal)=1: correct (bug-faithful) minimum = 4 + 0 - 1 = 3 (roll 4 passes,
        // description IS pushed). If the Diving Tackle +2 were wrongly included, minimum = 5 (roll 4
        // fails, description would NOT be pushed) — this is exactly the pre-fix behaviour.
        let mut game = make_game(Rules::Bb2020);
        game.acting_player.player_id = Some("home1".into());
        add_player(&mut game, true, "home1", FieldCoordinate::new(6, 6), 4, 1, &[SkillId::Incorporeal]);
        add_player(&mut game, false, "away1", FieldCoordinate::new(6, 5), 3, 3, &[SkillId::DivingTackle]);
        let mut step = StepDivingTackle::new();
        step.goto_label_on_success = "DT".into();
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.coordinate_to = Some(FieldCoordinate::new(6, 6));
        step.using_modifying_skill = Some(false);
        // minimum_roll_with_current = agility(4) + DT(2) - stat(0, unused) = 6 → roll 4 fails, enters
        // the should_prompt branch; no strength modifier present (no Break Tackle skill) → else arm.
        step.dodge_roll = 4;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue);
        let prompt = outcome.prompt.expect("expected a player-choice prompt");
        match prompt {
            ffb_model::prompts::AgentPrompt::PlayerChoice { descriptions, .. } => {
                assert!(
                    descriptions.iter().any(|d| d.contains("Incorporeal")),
                    "expected an Incorporeal-related description, got {descriptions:?}"
                );
            }
            _ => panic!("expected PlayerChoice prompt"),
        }
    }

    #[test]
    fn seed_helper_finds_target() {
        let seed = seed_for_d6(4, 10_000);
        let mut rng = GameRng::new(seed);
        assert_eq!(rng.d6(), 4);
    }
}
