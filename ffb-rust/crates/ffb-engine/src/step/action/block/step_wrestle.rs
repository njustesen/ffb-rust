/// 1:1 translation of com.fumbbl.ffb.server.step.action.block.StepWrestle (COMMON rules).
///
/// Wrestle lets the attacker or defender turn a Both Down into both players going prone; the
/// attacker is asked first, then the defender. Java's step only holds the state: the answers go
/// to `handleCommandHook`, everything else to `handleExecuteStepHook` of the edition's
/// WrestleBehaviour (`skill_behaviour::{bb2016,bb2020,bb2025}::wrestle_behaviour`), which is where
/// the three editions differ. Expects OLD_DEFENDER_STATE from a preceding step.
use ffb_model::enums::{PlayerState, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java `StepWrestle.StepState` as the hooks see it, and the outcome they decide.
#[derive(Debug, Default)]
pub struct StepWrestleHookState {
    pub using_wrestle_attacker: Option<bool>,
    pub using_wrestle_defender: Option<bool>,
    pub old_defender_state: Option<PlayerState>,
    pub outcome: Option<StepOutcome>,
}

pub struct StepWrestle {
    /// Java: state.usingWrestleAttacker — None = not asked, Some = answered.
    pub using_wrestle_attacker: Option<bool>,
    /// Java: state.usingWrestleDefender — None = not asked, Some = answered.
    pub using_wrestle_defender: Option<bool>,
    /// Java: state.oldDefenderState — defender state before the block result was applied.
    pub old_defender_state: Option<PlayerState>,
}

impl StepWrestle {
    pub fn new() -> Self {
        Self {
            using_wrestle_attacker: None,
            using_wrestle_defender: None,
            old_defender_state: None,
        }
    }
}

impl Default for StepWrestle {
    fn default() -> Self { Self::new() }
}

impl Step for StepWrestle {
    fn id(&self) -> StepId { StepId::Wrestle }

    /// Java constructor `super(pGameState, StepAction.NEXT_STEP)` (:48).
    fn default_next_action(&self) -> &'static str { "nextStep" }

    /// Java `toJsonValue` (:69-75): USING_WRESTLE_ATTACKER / _DEFENDER (Booleans, absent while
    /// null), PLAYER_STATE_OLD.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(using) = self.using_wrestle_attacker {
            obj.insert("usingWrestleAttacker".into(), using.into());
        }
        if let Some(using) = self.using_wrestle_defender {
            obj.insert("usingWrestleDefender".into(), using.into());
        }
        obj.insert("playerStateOld".into(), crate::step::step_json::player_state(self.old_defender_state));
    }

    /// Java `initFrom` (:77-84): USING_WRESTLE_ATTACKER / _DEFENDER, PLAYER_STATE_OLD.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.using_wrestle_attacker = j.opt_bool("usingWrestleAttacker");
        self.using_wrestle_defender = j.opt_bool("usingWrestleDefender");
        self.old_defender_state = j.player_state("playerStateOld");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java AbstractStep: CLIENT_USE_SKILL goes to the skill's `handleCommandHook`
        // (WrestleBehaviour: the attacker's answer first, then the defender's).
        if let Action::UseSkill { use_skill, .. } = action {
            let mut hs = self.hook_state();
            dispatch::handle_skill_command(game, StepId::Wrestle, &mut hs, SkillId::Wrestle, *use_skill);
            self.take_back(&hs);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            _ => false,
        }
    }
}

impl StepWrestle {
    fn hook_state(&self) -> StepWrestleHookState {
        StepWrestleHookState {
            using_wrestle_attacker: self.using_wrestle_attacker,
            using_wrestle_defender: self.using_wrestle_defender,
            old_defender_state: self.old_defender_state,
            outcome: None,
        }
    }

    fn take_back(&mut self, hs: &StepWrestleHookState) {
        self.using_wrestle_attacker = hs.using_wrestle_attacker;
        self.using_wrestle_defender = hs.using_wrestle_defender;
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = self.hook_state();
        dispatch::execute_step_hooks(game, rng, StepId::Wrestle, &mut hs);
        self.take_back(&hs);
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{PlayerAction, Rules, PS_PRONE, PS_STANDING};
    use ffb_model::events::GameEvent;
    use ffb_model::prompts::agent_prompt::AgentPrompt;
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

    fn make_game(attacker_skills: Vec<SkillId>, defender_skills: Vec<SkillId>) -> Game {
        let mut home = test_team("home", 0);
        let mut away = test_team("away", 0);
        add_player(&mut home, "att", 1, attacker_skills);
        add_player(&mut away, "def", 2, defender_skills);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut game = make_game(vec![], vec![]);
        game.acting_player.player_id = None;
        let outcome = StepWrestle::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn neither_has_wrestle_returns_next_no_events() {
        let mut game = make_game(vec![], vec![]);
        let outcome = StepWrestle::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn attacker_has_wrestle_prompts_skill_use() {
        // Java: askAttackerForWrestleUse → CONTINUE with a dialog when attacker can use Wrestle.
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        let outcome = StepWrestle::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue);
        assert!(matches!(outcome.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn defender_has_wrestle_prompts_skill_use_after_attacker_declines() {
        // Attacker already declined; defender has Wrestle and (bb2025) oldDefenderState still has
        // tacklezones → prompt defender. Rules::Bb2025 uses oldDefenderState.hasTacklezones(),
        // not the defender's current live state, so OLD_DEFENDER_STATE must be set (as a
        // preceding step would set it in the real sequence).
        let mut game = make_game(vec![], vec![SkillId::Wrestle]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(false);
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue);
        assert!(matches!(outcome.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn bb2020_2025_defender_gate_uses_old_defender_state_not_live_state() {
        // Real bug: the defender gate for bb2020/bb2025 must read `oldDefenderState`
        // (state.oldDefenderState.hasTacklezones()), not the defender's current live
        // field-model state. Here the defender's *current* state has no tacklezones (stunned),
        // but their *old* state (before the block result was applied) did — so the dialog
        // must still be offered, matching Java's `state.oldDefenderState.hasTacklezones()`.
        use ffb_model::enums::PS_STUNNED;
        let mut game = make_game(vec![], vec![SkillId::Wrestle]);
        game.field_model.set_player_state("def", PlayerState::new(PS_STUNNED));
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(false);
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue, "must gate on oldDefenderState, not live state");
        assert!(matches!(outcome.prompt, Some(AgentPrompt::SkillUse { .. })));
    }

    #[test]
    fn bb2016_attacker_gate_has_no_rooted_check_regression_guard() {
        // bb2016's askAttackerForWrestleUse DOES check !isRooted (unlike bb2020/bb2025). This
        // guards against accidentally dropping bb2016's rooted check while fixing bb2020/2025.
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        game.rules = Rules::Bb2016;
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING).change_rooted(true));
        let outcome = StepWrestle::new().start(&mut game, &mut GameRng::new(0));
        // Rooted attacker in bb2016 cannot use Wrestle → falls through (declines) → NextStep
        // (no defender skill either in this fixture).
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn bb2025_attacker_gate_ignores_rooted_state() {
        // bb2020/bb2025's askAttackerForWrestleUse has NO rooted check (unlike bb2016) — a
        // rooted attacker with Wrestle must still be offered the dialog.
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING).change_rooted(true));
        let outcome = StepWrestle::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::Continue, "bb2025 has no rooted gate for the attacker");
    }

    #[test]
    fn neither_can_use_wrestle_after_decline_reports_the_decline() {
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(false);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        // The SkillUse event is the driver's bridge of the report (FINISH_BACKLOG R2.2b).
        assert!(!outcome.events.iter().any(|e| matches!(e, GameEvent::SkillUse { .. })));
        // Java: addReport(new ReportSkillUse(null, skill, false, null)) — no player, null use.
        let json = game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json())
            .find(|j| j["reportId"] == "skillUse").expect("a Wrestle skillUse report");
        assert!(json["playerId"].is_null());
        assert!(json["skillUse"].is_null());
        assert_eq!(json["used"], false);
    }

    #[test]
    fn attacker_uses_wrestle_drops_both_prone() {
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(true);
        step.using_wrestle_defender = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_state("att").unwrap().base(), PS_PRONE);
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_PRONE);
    }

    #[test]
    fn defender_uses_wrestle_drops_both_prone() {
        let mut game = make_game(vec![], vec![SkillId::Wrestle]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(false);
        step.using_wrestle_defender = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_state("att").unwrap().base(), PS_PRONE);
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_PRONE);
    }

    #[test]
    fn attacker_uses_wrestle_raises_no_hand_built_skill_use_event() {
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(true);
        step.using_wrestle_defender = Some(false);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        // Bridged from the ReportSkillUse by the driver (FINISH_BACKLOG R2.2b).
        assert!(!outcome.events.iter().any(|e| matches!(e, GameEvent::SkillUse { .. })));
    }

    #[test]
    fn attacker_uses_wrestle_adds_skill_use_report() {
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(true);
        step.using_wrestle_defender = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE),
            "attacker using Wrestle should add ReportSkillUse"
        );
    }

    #[test]
    fn defender_uses_wrestle_adds_skill_use_report() {
        let mut game = make_game(vec![], vec![SkillId::Wrestle]);
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(false);
        step.using_wrestle_defender = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE),
            "defender using Wrestle should add ReportSkillUse"
        );
    }

    #[test]
    fn seed72_both_down_carrier_ball_bounce() {
        // high_elf seed 72: the acting player (a White Lion carrying the ball) blitzes into a
        // Both-Down and uses Wrestle to bring both players down. Java's performWrestle calls
        // UtilServerInjury.dropPlayer for the attacker, who is STANDING ON THE BALL — dropPlayer
        // sets ballMoving and publishes CATCH_SCATTER_THROW_IN_MODE=SCATTER_BALL (the d8 bounce)
        // plus END_TURN (the carrier is on the acting/home team). The old "simplified drop stub"
        // set both PRONE but skipped the scatter → the d8 was never rolled → the Rust stream ran
        // one die behind Java and the turnover timing diverged. This asserts the scatter + end-turn
        // + revert-end-turn params are now published when the ball carrier uses Wrestle.
        let mut game = make_game(vec![SkillId::Wrestle], vec![]);
        // Put the ball under the acting attacker → they are the carrier.
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 5));
        game.field_model.ball_in_play = true;
        let mut step = StepWrestle::new();
        step.using_wrestle_attacker = Some(true);
        step.using_wrestle_defender = Some(false);
        let outcome = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(game.field_model.player_state("att").unwrap().base(), PS_PRONE);
        assert!(game.field_model.ball_moving, "dropping the ball carrier sets the ball moving");
        assert!(
            outcome.published.iter().any(|p| matches!(
                p,
                StepParameter::CatchScatterThrowInMode(crate::step::framework::CatchScatterThrowInMode::ScatterBall)
            )),
            "dropping the ball carrier must publish SCATTER_BALL (the d8 bounce)"
        );
        assert!(
            outcome.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "carrier on the acting team going down is a turnover → END_TURN"
        );
        assert!(
            outcome.published.iter().any(|p| matches!(p, StepParameter::RevertEndTurn(true))),
            "bb2025 publishes REVERT_END_TURN when the acting player carries the ball"
        );
    }

    #[test]
    fn set_parameter_stores_old_defender_state() {
        let mut step = StepWrestle::new();
        assert!(step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING))));
        assert!(step.old_defender_state.is_some());
        assert!(!step.set_parameter(&StepParameter::EndPlayerAction(true)));
    }
}
