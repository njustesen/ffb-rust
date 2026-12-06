/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.block.StepBlockDodge`.
///
/// Step in block sequence to handle skill DODGE.
///
/// Expects stepParameter OLD_DEFENDER_STATE to be set by a preceding step.
///
/// Java: executeStep() calls executeStepHooks(this, state), which dispatches to the bb2016
/// DodgeBehaviour (`skill_behaviour/bb2016/dodge_behaviour.rs`).
use ffb_model::enums::{PlayerState, PS_FALLING};
use ffb_model::model::game::Game;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepBlockDodge.StepState` — inner class holding hook-visible state.
#[derive(Debug, Clone, Default)]
pub struct StepState {
    /// Java: `usingDodge` (Boolean — tristate: null/true/false)
    pub using_dodge: Option<bool>,
    /// Java: `oldDefenderState`
    pub old_defender_state: Option<PlayerState>,
}

/// Java: `StepBlockDodge` (bb2016/block).
pub struct StepBlockDodge {
    pub state: StepState,
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepBlockDodgeHookState {
    pub state: StepState,
    pub outcome: Option<StepOutcome>,
}

impl StepBlockDodge {
    pub fn new() -> Self {
        Self {
            state: StepState::default(),
        }
    }

    /// Java: `getGameState().executeStepHooks(this, state)` -- bb2016 DodgeBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepBlockDodgeHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::BlockDodge, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}
impl Default for StepBlockDodge {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlockDodge {
    fn id(&self) -> StepId { StepId::BlockDodge }

    /// Java bb2016 `StepBlockDodge.toJsonValue` (:85-90); `usingDodge` is a Java `Boolean`
    /// (absent while null).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(v) = self.state.using_dodge {
            obj.insert("usingDodge".into(), v.into());
        }
        obj.insert("oldDefenderState".into(), crate::step::step_json::player_state(self.state.old_defender_state));
    }

    /// Java bb2016 `StepBlockDodge.initFrom` (:93-...): USING_DODGE (Boolean), OLD_DEFENDER_STATE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.state.using_dodge = j.opt_bool("usingDodge");
        self.state.old_defender_state = j.player_state("oldDefenderState");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL -> handleSkillCommand: DodgeBehaviour sets state.usingDodge.
        if let Action::UseSkill { skill_id, use_skill } = action {
            let mut hs = StepBlockDodgeHookState { state: std::mem::take(&mut self.state), outcome: None };
            crate::skill_behaviour::dispatch::handle_skill_command(
                game, StepId::BlockDodge, &mut hs, *skill_id, *use_skill);
            self.state = hs.state;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldDefenderState(s) => { self.state.old_defender_state = Some(*s); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, PS_PRONE, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    /// Java `findDodgeChoice` scans `findPushbackSquares(game, start, REGULAR)`, and that list is
    /// already filtered to the FREE squares whenever any candidate is free. So an occupied
    /// neighbour cannot make `chainPush` true while a free square exists, and Java decides
    /// `usingDodge = true` without asking the coach.
    ///
    /// Rust scanned the RAW three candidates, found the occupant, declared a chain-push risk and
    /// raised a `SkillUse` prompt Java never raises — two sampler draws that put the two agents'
    /// RNG streams permanently out of step (amazon bb2016 seed 1, activation 33).
    #[test]
    fn an_occupied_neighbour_is_not_a_chain_push_while_a_free_square_exists() {
        let mut game = make_game();
        // Attacker at (13,9) shoving the defender at (14,9) -- direction EAST, so the three
        // candidates are (15,8), (15,9), (15,10). Occupy (15,9) only.
        add_player(&mut game, false, "att", FieldCoordinate::new(13, 9), PS_STANDING);
        add_player(&mut game, true, "def", FieldCoordinate::new(14, 9), PS_STANDING);
        add_player(&mut game, true, "blocker", FieldCoordinate::new(15, 9), PS_STANDING);
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());

        assert_eq!(
            StepState::find_dodge_choice(&game),
            Some(true),
            "a free square exists, so Java decides without asking"
        );

        // Fill the other two: now nothing is free, the crowd-push branch keeps all three, and the
        // occupants make it a genuine chain push -- which Java DOES ask about.
        add_player(&mut game, true, "b2", FieldCoordinate::new(15, 8), PS_STANDING);
        add_player(&mut game, true, "b3", FieldCoordinate::new(15, 10), PS_STANDING);
        assert_eq!(
            StepState::find_dodge_choice(&game),
            None,
            "with no free square the chain-push risk is real and the coach is asked"
        );
    }

    fn add_player(game: &mut Game, team_home: bool, id: &str, coord: FieldCoordinate, state_base: u32) {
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
        if team_home { game.team_home.players.push(player); }
        else { game.team_away.players.push(player); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(state_base));
    }

    #[test]
    fn no_risk_auto_uses_dodge_restores_old_state() {
        // No chain push, no sideline risk → auto-dodge = true → defender restored to old state
        let mut step = StepBlockDodge::new();
        let old_state = PlayerState::new(PS_STANDING);
        step.state.old_defender_state = Some(old_state);

        let mut game = make_game();
        game.home_playing = true;
        // Attacker at (10,5), defender at (10,6) — push south, open squares
        add_player(&mut game, true, "att", FieldCoordinate::new(10, 5), PS_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(10, 6), PS_PRONE);
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());

        step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_STANDING, "No-risk auto-dodge should restore old state");
    }

    #[test]
    fn explicit_no_dodge_sets_defender_falling() {
        let mut step = StepBlockDodge::new();
        step.state.using_dodge = Some(false);

        let mut game = make_game();
        add_player(&mut game, false, "def", FieldCoordinate::new(5, 5), PS_STANDING);
        game.defender_id = Some("def".into());

        step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_FALLING);
    }

    #[test]
    fn explicit_use_dodge_restores_old_state() {
        let mut step = StepBlockDodge::new();
        step.state.using_dodge = Some(true);
        let old = PlayerState::new(PS_STANDING);
        step.state.old_defender_state = Some(old);

        let mut game = make_game();
        add_player(&mut game, false, "def", FieldCoordinate::new(5, 5), PS_PRONE);
        game.defender_id = Some("def".into());

        step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_STANDING);
    }

    #[test]
    fn set_parameter_old_defender_state() {
        let mut step = StepBlockDodge::new();
        let ps = PlayerState::new(PS_PRONE);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(ps)));
        assert_eq!(step.state.old_defender_state.unwrap().base(), PS_PRONE);
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepBlockDodge::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    #[test]
    fn use_skill_command_sets_using_dodge() {
        use ffb_mechanics::skills::SkillId;
        let mut step = StepBlockDodge::new();
        let mut game = make_game();
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Dodge, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.state.using_dodge, Some(true));
    }

    #[test]
    fn sideline_push_risk_emits_skill_use_prompt() {
        // Defender near sideline → Java leaves usingDodge null → showDialog.
        // Headless: emit AgentPrompt::SkillUse (agent answers use=true) — NOT auto-decide no-dodge.
        let mut step = StepBlockDodge::new();

        let mut game = make_game();
        game.home_playing = true;
        // Attacker at (10,2), defender at (10,1) → candidates include y=0 (sideline)
        add_player(&mut game, true, "att", FieldCoordinate::new(10, 2), PS_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(10, 1), PS_STANDING);
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            matches!(out.prompt, Some(AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Dodge"),
            "sideline-push risk should emit a Dodge SkillUse prompt, got {:?}", out.prompt
        );
        // usingDodge must stay undecided until the agent answers.
        assert_eq!(step.state.using_dodge, None);
    }

    #[test]
    fn chain_push_risk_emits_skill_use_prompt() {
        let mut step = StepBlockDodge::new();
        let mut game = make_game();
        game.home_playing = true;
        // Attacker at (10,7), defender at (10,8) -- direction SOUTH, candidates (11,9),(10,9),(9,9).
        // ALL THREE must be occupied for this to be a chain push: Java's REGULAR list keeps only the
        // FREE squares whenever any is free, so one blocker among three leaves nothing to chain into
        // and Java decides without asking. Filling one square used to be enough here, which asserted
        // a prompt Java never raises.
        add_player(&mut game, true, "att", FieldCoordinate::new(10, 7), PS_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(10, 8), PS_STANDING);
        add_player(&mut game, false, "blocker", FieldCoordinate::new(10, 9), PS_STANDING);
        add_player(&mut game, false, "blocker2", FieldCoordinate::new(11, 9), PS_STANDING);
        add_player(&mut game, false, "blocker3", FieldCoordinate::new(9, 9), PS_STANDING);
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            matches!(out.prompt, Some(AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Dodge"),
            "chain-push risk should emit a Dodge SkillUse prompt, got {:?}", out.prompt
        );
        assert_eq!(step.state.using_dodge, None);
    }

    #[test]
    fn chain_push_risk_then_agent_uses_dodge_restores_standing() {
        // Full risk path: prompt emitted, agent answers use_skill=true (as ParityRunner does)
        // → defender restored to its old (standing) state, not knocked down.
        use ffb_mechanics::skills::SkillId as MechSkillId;
        let mut step = StepBlockDodge::new();
        step.state.old_defender_state = Some(PlayerState::new(PS_STANDING));
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "att", FieldCoordinate::new(10, 7), PS_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(10, 8), PS_STANDING);
        add_player(&mut game, false, "blocker", FieldCoordinate::new(10, 9), PS_STANDING);
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());

        // Defender starts knocked-down (block result set FALLING before the dodge check).
        game.field_model.set_player_state("def", PlayerState::new(PS_FALLING));

        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &Action::UseSkill { skill_id: MechSkillId::Dodge, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(
            game.field_model.player_state("def").unwrap().base(),
            PS_STANDING,
            "agent-used Dodge on a risk push should restore the defender to standing"
        );
    }

    #[test]
    fn start_publishes_starting_pushback_square_when_actors_set() {
        let mut step = StepBlockDodge::new();
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "att", FieldCoordinate::new(10, 6), PS_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(10, 7), PS_STANDING);
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));

        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert!(
            out.published.iter().any(|p| matches!(p, StepParameter::StartingPushbackSquare(Some(_)))),
            "init_pushback should publish StartingPushbackSquare"
        );
    }
}
