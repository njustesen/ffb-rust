/// BB2016 class (`com.fumbbl.ffb.server.step.bb2016.StepFoulAppearance` + the bb2016
/// FoulAppearanceBehaviour). The step class itself is the same code as the mixed one; the
/// behaviour's failure path is bb2016's own (hasBlocked + turnStarted + goto, nothing else).
/// Rebuilt from the mixed port with its bb2016 branches (FINISH_BACKLOG §R4.2). The description
/// below is the mixed file's:
/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepFoulAppearance` (BB2020 + BB2025).
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.mixed.StepFoulAppearance` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
///
/// Handles the Foul Appearance skill in the block/attack sequence.
/// Needs `GOTO_LABEL_ON_FAILURE` initialisation parameter.
///
/// Java flow (via FoulAppearanceBehaviour.handleExecuteStepHook, BB2020 edition):
/// 1. Resolve defender from TargetSelectionState (if set) or game.defender_id.
/// 2. If defender has FoulAppearance AND attacker lacks forceRollBeforeBeingBlocked cancel:
///    a. If re-rolling: consume re-roll or → handleFailure (hasBlocked=true, turnStarted=true → goto)
///    b. Roll 1d6 (rollSkill); success = roll >= minimumRollResistingFoulAppearance (= 2)
///    c. On success: commitTargetSelection + NEXT_STEP
///    d. On failure: ask for re-roll, or → handleFailure
/// 3. Else: NEXT_STEP immediately
///
/// Java: `StepFoulAppearance extends AbstractStepWithReRoll` (mixed, BB2020 + BB2025).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::ReRollState;

/// Java: `StepFoulAppearance` (mixed, BB2020 + BB2025).
pub struct StepFoulAppearanceState {
    /// Java: `state.goToLabelOnFailure` (mandatory init param GOTO_LABEL_ON_FAILURE).
    pub goto_label_on_failure: String,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// Roll value (0 = not yet rolled)
    pub roll: i32,
}

impl StepFoulAppearanceState {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self {
            goto_label_on_failure: goto_label_on_failure.into(),
            re_roll_state: ReRollState::new(),
            roll: 0,
        }
    }
}

impl Default for StepFoulAppearanceState {
    fn default() -> Self { Self::new(String::new()) }
}

/// Java `StepFoulAppearance` (bb2016): holds the state, read and written by the bb2016 FoulAppearanceBehaviour.
pub struct StepFoulAppearance {
    pub state: StepFoulAppearanceState,
}

impl std::ops::Deref for StepFoulAppearance {
    type Target = StepFoulAppearanceState;
    fn deref(&self) -> &StepFoulAppearanceState { &self.state }
}

impl std::ops::DerefMut for StepFoulAppearance {
    fn deref_mut(&mut self) -> &mut StepFoulAppearanceState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepFoulAppearanceHookState {
    pub state: StepFoulAppearanceState,
    pub outcome: Option<StepOutcome>,
}

impl StepFoulAppearance {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self { state: StepFoulAppearanceState::new(goto_label_on_failure) }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepFoulAppearanceHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::FoulAppearance, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepFoulAppearance {
    fn default() -> Self { Self::new("") }
}

impl Step for StepFoulAppearance {
    fn id(&self) -> StepId { StepId::FoulAppearance }

    /// Java bb2016 `StepFoulAppearance.toJsonValue` (:84-88) after AbstractStepWithReRoll's keys.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.state.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.state.goto_label_on_failure));
    }

    /// Java bb2016 `StepFoulAppearance.initFrom` (:91-...): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.state.re_roll_state.init_json(obj);
        self.state.goto_label_on_failure = crate::step::step_json::JsonIn(obj).label("gotoLabelOnFailure");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: true } => self.execute_step(game, rng),
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, SkillId, PlayerType, PlayerGender, PlayerState};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player(game: &mut Game, id: &str, skills: Vec<SkillId>) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.iter().map(|&s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
    }

    #[test]
    fn no_defender_returns_next_step() {
        let mut step = StepFoulAppearance::new("fail");
        let mut game = make_game();
        game.defender_id = None;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn defender_without_foul_appearance_returns_next() {
        let mut game = make_game();
        add_player(&mut game, "def", vec![]);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn successful_roll_returns_next_step() {
        let mut game = make_game();
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Block);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        step.roll = 2; // success (>= 2)
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2016 FoulAppearanceBehaviour failure: `actingPlayer.setHasBlocked(true);
    /// turnData.setTurnStarted(true);` and GOTO_LABEL goToLabelOnFailure. Nothing else: a
    /// stood-up blocker stays Standing, no END_PLAYER_ACTION, the defender is kept, no blitz
    /// is spent.
    #[test]
    fn failure_only_sets_has_blocked_and_turn_started() {
        for action in [ffb_model::enums::PlayerAction::Block, ffb_model::enums::PlayerAction::Blitz] {
            let mut game = make_game();
            add_player(&mut game, "atk", vec![]);
            add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
            game.field_model.set_player_state("atk",
                PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
            game.acting_player.player_id = Some("atk".into());
            game.acting_player.player_action = Some(action);
            game.acting_player.standing_up = true;
            game.defender_id = Some("def".into());
            let mut step = StepFoulAppearance::new("fail");
            let out = step.fail_fa(&mut game);
            assert_eq!(out.action, StepAction::GotoLabel);
            assert_eq!(out.goto_label.as_deref(), Some("fail"));
            assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(_))));
            assert_eq!(game.field_model.player_state("atk").map(|s| s.base()), Some(ffb_model::enums::PS_STANDING));
            assert_eq!(game.defender_id.as_deref(), Some("def"));
            assert!(game.acting_player.has_blocked && game.turn_data().turn_started);
            assert!(!game.turn_data().blitz_used, "{action:?}: bb2016 spends no blitz here");
        }
    }
}
