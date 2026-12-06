/// 1:1 translation of com.fumbbl.ffb.server.step.action.block.StepHorns (COMMON rules).
///
/// Horns gives the attacker +1 ST during a Blitz action. The actual ST bonus is applied
/// in the block-dice calculation (ServerUtilBlock#getAttackerStrength); this step just
/// marks the skill used and emits the event so the UI can show it.
///
/// Java: StepHorns.executeStep() → GameState.executeStepHooks(this, state)
/// Rust: StepHorns.execute_step() → dispatch::execute_step_hooks(game, Horns, &mut hook_state)
///
/// All modifier logic lives in HornsBehaviour::HornsStepModifier (common/horns_behaviour.rs).
/// This file defines the hook state struct shared with that modifier.
use ffb_model::enums::SkillId;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::skill_behaviour::dispatch;

// ── Hook state ────────────────────────────────────────────────────────────────

/// Java: StepHorns.StepState — local mutable state passed through executeStepHooks.
/// Exported so HornsBehaviour's HornsStepModifier can downcast to it.
#[derive(Debug, Default)]
pub struct StepHornsHookState {
    /// Java: state.usingHorns
    pub using_horns: Option<bool>,
}

// ── Step ──────────────────────────────────────────────────────────────────────

pub struct StepHorns {
    /// Persisted after hook execution — readable by tests and callers.
    pub using_horns: bool,
    /// Java `state.usingHorns` as the hook left it (a `Boolean`, null until the step has run):
    /// kept only for the step JSON (USING_HORNS).
    pub state_using_horns: Option<bool>,
}

impl StepHorns {
    pub fn new() -> Self { Self { using_horns: false, state_using_horns: None } }
}

impl Default for StepHorns {
    fn default() -> Self { Self::new() }
}

impl Step for StepHorns {
    fn id(&self) -> StepId { StepId::Horns }

    /// Java `StepHorns.toJsonValue` (:51-55): USING_HORNS, a `Boolean` that `addTo` leaves out
    /// while null (before the hook has run).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(v) = self.state_using_horns {
            obj.insert("usingHorns".into(), v.into());
        }
    }

    /// Java `StepHorns.initFrom` (:58-63): USING_HORNS.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.state_using_horns = j.opt_bool("usingHorns");
        self.using_horns = self.state_using_horns.unwrap_or(false);
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

impl StepHorns {
    /// Java: StepHorns.executeStep() — calls executeStepHooks, then sets NEXT_STEP.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: getGameState().executeStepHooks(this, state)
        let mut hook_state = StepHornsHookState::default();
        dispatch::execute_step_hooks(game, rng, StepId::Horns, &mut hook_state);
        self.state_using_horns = hook_state.using_horns;
        self.using_horns = hook_state.using_horns.unwrap_or(false);

        // Java: step.getResult().setNextAction(StepAction.NEXT_STEP) (set inside modifier)
        // When the modifier set using_horns=true it also wrote the ReportSkillUse; the driver
        // bridges that report to the SkillUse event (FINISH_BACKLOG R2.2b: no hand-built twin).
        StepOutcome::next()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerAction, PlayerState, Rules, PS_STANDING};
    use ffb_model::model::game::Game;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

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

    fn make_game(skills: Vec<SkillId>, action: PlayerAction) -> (Game, String) {
        let pid = "att".to_string();
        let mut home = test_team("home", 0);
        add_player(&mut home, &pid, 1, skills);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(action);
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        (game, pid)
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut home = test_team("home", 0);
        add_player(&mut home, "att", 1, vec![SkillId::Horns]);
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2025);
        game.acting_player.player_id = None;
        let outcome = StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn no_horns_skill_returns_next_no_event() {
        let (mut game, _) = make_game(vec![], PlayerAction::Blitz);
        let outcome = StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn horns_with_block_action_skips() {
        let (mut game, _) = make_game(vec![SkillId::Horns], PlayerAction::Block);
        let outcome = StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    /// Java HornsModifier writes ReportSkillUse(Horns, used); the SkillUse event is the driver's
    /// bridge of that report, the step raises none of its own (FINISH_BACKLOG R2.2b).
    #[test]
    fn horns_with_blitz_reports_the_skill_use() {
        let (mut game, _) = make_game(vec![SkillId::Horns], PlayerAction::Blitz);
        let outcome = StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
        assert!(!outcome.events.iter().any(|e| matches!(e, GameEvent::SkillUse { .. })));
    }

    #[test]
    fn horns_with_blitz_marks_skill_used() {
        let (mut game, pid) = make_game(vec![SkillId::Horns], PlayerAction::Blitz);
        StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.used_skills.contains(&SkillId::Horns));
    }

    #[test]
    fn horns_with_blitz_adds_skill_use_report() {
        let (mut game, _) = make_game(vec![SkillId::Horns], PlayerAction::Blitz);
        StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE),
            "Horns during Blitz should add ReportSkillUse"
        );
    }

    #[test]
    fn horns_without_blitz_no_report_added() {
        let (mut game, _) = make_game(vec![SkillId::Horns], PlayerAction::Block);
        StepHorns::new().start(&mut game, &mut GameRng::new(0));
        assert!(
            !game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE),
            "Horns without Blitz should not add any report"
        );
    }

    /// Java StepHorns.toJsonValue :51-55 (USING_HORNS absent while null) and initFrom :58-63.
    #[test]
    fn json_round_trip() {
        let mut obj = serde_json::Map::new();
        StepHorns::new().json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("usingHorns"));
        let mut step = StepHorns::new();
        step.state_using_horns = Some(true);
        step.using_horns = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj.get("usingHorns"), Some(&serde_json::Value::Bool(true)));
        let mut back = StepHorns::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.state_using_horns, Some(true));
        assert!(back.using_horns);
    }

    #[test]
    fn horns_with_blitz_sets_using_horns_true() {
        let (mut game, _) = make_game(vec![SkillId::Horns], PlayerAction::Blitz);
        let mut step = StepHorns::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(step.using_horns);
    }
}
