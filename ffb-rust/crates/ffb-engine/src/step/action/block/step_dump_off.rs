/// 1:1 translation of com.fumbbl.ffb.server.step.action.block.StepDumpOff (COMMON rules).
///
/// Dump-Off lets a ball-carrying defender make a quick pass before he is blocked. The step holds
/// the state (DEFENDER_POSITION from a preceding step); the answer and the action are the
/// edition's DumpOffBehaviour (`skill_behaviour::{bb2016,bb2020,bb2025}::dump_off_behaviour`).
use ffb_model::enums::{SkillId, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java `StepDumpOff.StepState` as the hooks see it, and the outcome they decide.
#[derive(Debug, Default)]
pub struct StepDumpOffHookState {
    pub using_dump_off: Option<bool>,
    pub defender_position: Option<FieldCoordinate>,
    pub old_turn_mode: Option<TurnMode>,
    pub outcome: Option<StepOutcome>,
}

pub struct StepDumpOff {
    /// Java: state.usingDumpOff — None = not asked, Some = decided.
    pub using_dump_off: Option<bool>,
    /// Java: state.defenderPosition — set by DEFENDER_POSITION parameter.
    pub defender_position: Option<FieldCoordinate>,
    /// Java: state.oldTurnMode — saved when DumpOff pass is initiated, restored when done.
    pub old_turn_mode: Option<TurnMode>,
}

impl StepDumpOff {
    pub fn new() -> Self {
        Self {
            using_dump_off: None,
            defender_position: None,
            old_turn_mode: None,
        }
    }
}

impl Default for StepDumpOff {
    fn default() -> Self { Self::new() }
}

impl Step for StepDumpOff {
    fn id(&self) -> StepId { StepId::DumpOff }

    /// Java `toJsonValue` (:86-92): USING_DUMP_OFF (Boolean, absent while null),
    /// DEFENDER_POSITION, OLD_TURN_MODE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(using) = self.using_dump_off {
            obj.insert("usingDumpOff".into(), using.into());
        }
        obj.insert("defenderPosition".into(), crate::step::step_json::coordinate(self.defender_position));
        obj.insert("oldTurnMode".into(), self.old_turn_mode.map(|m| m.name()).into());
    }

    /// Java `initFrom` (:94-101): USING_DUMP_OFF, DEFENDER_POSITION, OLD_TURN_MODE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.using_dump_off = j.opt_bool("usingDumpOff");
        self.defender_position = j.coordinate("defenderPosition");
        self.old_turn_mode = j.opt_str("oldTurnMode").and_then(|m| TurnMode::for_name_loaded(&m));
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java AbstractStep: CLIENT_USE_SKILL goes to DumpOffBehaviour's handleCommandHook.
        if let Action::UseSkill { use_skill, .. } = action {
            let mut hs = self.hook_state();
            dispatch::handle_skill_command(game, StepId::DumpOff, &mut hs, SkillId::DumpOff, *use_skill);
            self.take_back(&hs);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::DefenderPosition(v) => { self.defender_position = Some(*v); true }
            _ => false,
        }
    }
}

impl StepDumpOff {
    fn hook_state(&self) -> StepDumpOffHookState {
        StepDumpOffHookState {
            using_dump_off: self.using_dump_off,
            defender_position: self.defender_position,
            old_turn_mode: self.old_turn_mode,
            outcome: None,
        }
    }

    fn take_back(&mut self, hs: &StepDumpOffHookState) {
        self.using_dump_off = hs.using_dump_off;
        self.old_turn_mode = hs.old_turn_mode;
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = self.hook_state();
        dispatch::execute_step_hooks(game, rng, StepId::DumpOff, &mut hs);
        self.take_back(&hs);
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{PlayerAction, Rules, PS_STANDING};
    use ffb_model::events::GameEvent;
    use ffb_model::prompts::agent_prompt::AgentPrompt;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::enums::PlayerState;

    fn add_player(
        team: &mut ffb_model::model::team::Team,
        id: &str,
        nr: i32,
        skills: Vec<SkillId>,
    ) {
        team.players.push(ffb_model::model::player::Player {
            id: id.into(),
            name: id.into(),
            nr,
            position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills
                .into_iter()
                .map(|s| SkillWithValue { skill_id: s, value: None })
                .collect(),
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

    fn make_game(defender_skills: Vec<SkillId>) -> Game {
        let mut home = test_team("home", 0);
        let mut away = test_team("away", 0);
        add_player(&mut home, "att", 1, vec![]);
        add_player(&mut away, "def", 2, defender_skills);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game
    }

    #[test]
    fn no_dump_off_skill_returns_next_no_event() {
        let mut game = make_game(vec![]);
        let outcome = StepDumpOff::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn defender_has_skill_but_no_ball_returns_next_with_declined_event() {
        let mut game = make_game(vec![SkillId::DumpOff]);
        // Ball not at defender's position
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(3, 3));
        let mut step = StepDumpOff::new();
        step.defender_position = Some(FieldCoordinate::new(6, 5)); // defender is at (6,5), ball at (3,3)
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        // Java: conditions not met → `usingDumpOff = false; NEXT_STEP` with NO report/event.
        assert!(outcome.events.is_empty());
        assert!(!game.report_list.has_report(ReportId::SKILL_USE));
    }

    #[test]
    fn ball_at_defender_with_skill_prompts_skill_use() {
        // Java: showDialog → CONTINUE when the defender can use DumpOff.
        let mut game = make_game(vec![SkillId::DumpOff]);
        let def_pos = FieldCoordinate::new(6, 5);
        game.field_model.ball_coordinate = Some(def_pos);
        let mut step = StepDumpOff::new();
        step.defender_position = Some(def_pos);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue);
        assert!(matches!(outcome.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn using_dump_off_true_sets_turn_mode_and_thrower() {
        let mut game = make_game(vec![SkillId::DumpOff]);
        let mut step = StepDumpOff::new();
        step.using_dump_off = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::DumpOff);
        assert_eq!(game.thrower_id.as_deref(), Some("def"));
    }

    #[test]
    fn using_dump_off_true_sets_thrower_action_not_acting_player_action() {
        // Java: game.setThrowerAction(PlayerAction.DUMP_OFF) — game.thrower_action, not
        // actingPlayer's own player_action. StepDispatchPassing (the step that follows in the
        // pushed Pass sequence) routes purely on game.thrower_action; leaving it unset would
        // make the Pass sequence immediately bail out via its "end" goto label.
        let mut game = make_game(vec![SkillId::DumpOff]);
        let mut step = StepDumpOff::new();
        step.using_dump_off = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.thrower_action, Some(PlayerAction::DumpOff));
        assert_eq!(game.defender_action, Some(PlayerAction::DumpOff));
    }

    /// Java StepDumpOff (bb2025 behaviour): the accepted branch writes no ReportSkillUse, so there
    /// is no SkillUse event either (FINISH_BACKLOG R2.2b: Rust emitted one, an event with no Java
    /// report behind it -- dark elf bb2020 seed 4).
    #[test]
    fn using_dump_off_true_raises_no_skill_use_event() {
        let mut game = make_game(vec![SkillId::DumpOff]);
        let mut step = StepDumpOff::new();
        step.using_dump_off = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert!(!outcome.events.iter().any(|e| matches!(e, GameEvent::SkillUse { .. })));
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn dump_off_turn_mode_restores_old_mode() {
        let mut game = make_game(vec![]);
        game.set_turn_mode(TurnMode::DumpOff);
        let mut step = StepDumpOff::new();
        step.old_turn_mode = Some(TurnMode::Regular);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
        assert!(game.thrower_id.is_none());
    }

    #[test]
    fn set_parameter_stores_defender_position() {
        let mut step = StepDumpOff::new();
        let pos = FieldCoordinate::new(7, 4);
        assert!(step.set_parameter(&StepParameter::DefenderPosition(pos)));
        assert_eq!(step.defender_position, Some(pos));
        assert!(!step.set_parameter(&StepParameter::EndPlayerAction(true)));
    }

    #[test]
    fn defender_has_skill_but_declines_adds_skill_use_report() {
        // Java: a DECLINED dialog (`usingDumpOff == false` from the command) writes
        // ReportSkillUse(defenderId, skill, false, null).
        let mut game = make_game(vec![SkillId::DumpOff]);
        let mut step = StepDumpOff::new();
        step.using_dump_off = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::SKILL_USE),
            "SKILL_USE report must be added when defender has DumpOff but does not use it"
        );
    }

    /// Java: pushCurrentStepOnStack() + the per-ruleset Pass sequence (InitPassing first, so the
    /// DUMP_OFF park can be answered), and the step re-runs afterwards to restore the turn mode.
    #[test]
    fn using_dump_off_pushes_itself_and_the_real_pass_sequence() {
        let mut game = make_game(vec![SkillId::DumpOff]);
        let mut step = StepDumpOff::new();
        step.using_dump_off = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert!(outcome.push_self, "Java pushCurrentStepOnStack()");
        let first = outcome.pushes.first().and_then(|s| s.first()).map(|s| s.step_id);
        assert_eq!(first, Some(StepId::InitPassing));
    }

    /// Java bb2025: a missing DEFENDER_POSITION parameter falls back to the defender's square.
    #[test]
    fn bb2025_missing_defender_position_falls_back_to_the_field() {
        let mut game = make_game(vec![SkillId::DumpOff]);
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(6, 5));
        let outcome = StepDumpOff::new().start(&mut game, &mut GameRng::new(0));
        assert!(matches!(outcome.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn bb2016_missing_defender_position_never_offers() {
        let mut game = make_game(vec![SkillId::DumpOff]);
        game.rules = Rules::Bb2016;
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(6, 5));
        let outcome = StepDumpOff::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn defender_without_skill_does_not_add_skill_use_report() {
        let mut game = make_game(vec![]);
        let outcome = StepDumpOff::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, crate::step::framework::StepAction::NextStep);
        assert!(
            !game.report_list.has_report(ReportId::SKILL_USE),
            "SKILL_USE report must NOT be added when defender has no DumpOff skill"
        );
    }
}
