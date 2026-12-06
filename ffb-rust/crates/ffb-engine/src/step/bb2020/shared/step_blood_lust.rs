use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.shared.StepBloodLust` (BB2020).
///
/// The Java class is textually identical to `bb2025.shared.StepBloodLust` (the Java-to-Java diff
/// is one line break): init GOTO_LABEL_ON_FAILURE, CLIENT_BLOODLUST_ACTION sets the alternate
/// action, and `executeStep` calls the skill hooks. Everything edition-specific is in
/// `bb2020.BloodLustBehaviour` (the action lists of the action-change dialog),
/// `skill_behaviour::bb2020::blood_lust_behaviour`, reached through the hooks and the BB2020
/// registry.
///
/// So this class carries the BB2025 struct and forwards to it, as the two Java classes carry
/// the same code.
pub struct StepBloodLust(pub crate::step::bb2025::shared::step_blood_lust::StepBloodLust);

impl StepBloodLust {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self(crate::step::bb2025::shared::step_blood_lust::StepBloodLust::new(goto_label_on_failure))
    }
}

impl Default for StepBloodLust {
    fn default() -> Self { Self::new("") }
}

impl Step for StepBloodLust {
    fn id(&self) -> StepId { StepId::BloodLust }

    /// Java bb2020.shared.StepBloodLust `toJsonValue` (:112-122) is textually the bb2025 one:
    /// the wrapped struct writes the same keys.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.0.json_fields(rules, obj)
    }

    /// Java bb2020.shared.StepBloodLust `initFrom` (:127-...) is textually the bb2025 one: the
    /// wrapped struct reads the same keys.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.0.init_json_fields(rules, obj)
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.0.start(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.0.handle_command(action, game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        self.0.set_parameter(param)
    }

    fn init_parameter(&mut self, param: &StepParameter) -> bool {
        self.0.init_parameter(param)
    }

    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        self.0.consumes_parameter(param)
    }

    fn shared_injury_result_mut(&mut self) -> Option<&mut crate::injury::InjuryResult> {
        self.0.shared_injury_result_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerAction, PlayerState, Rules, SkillId, TurnMode, PS_STANDING};
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::prompts::agent_prompt::AgentPrompt;

    fn make_game(action: PlayerAction) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: "vamp".into(), name: "vamp".into(), nr: 1,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::BloodLust, value: None }],
            ..Default::default()
        });
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2020);
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.field_model.set_player_state("vamp", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.player_action = Some(action);
        game
    }

    /// The first seed whose d6 fails a Blood Lust roll (the team has no re-roll to offer).
    fn failing_start(action: PlayerAction) -> (StepOutcome, Game) {
        for seed in 0..200u64 {
            let mut game = make_game(action);
            let mut step = crate::step::driver::make_step_for(StepId::BloodLust, Rules::Bb2020);
            step.init_parameter(&StepParameter::GotoLabelOnFailure("fail".into()));
            let out = step.start(&mut game, &mut GameRng::new(seed));
            if game.acting_player.suffering_blood_lust {
                return (out, game);
            }
        }
        panic!("no failing seed");
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.shared.StepBloodLust`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::BloodLust, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::shared::step_blood_lust::"));
    }

    /// Java `bb2020.BloodLustBehaviour`: BLITZ_MOVE is in the list of actions that open the
    /// action-change dialog on a failed roll (the bb2025 list has SECURE_THE_BALL and PUNT in
    /// its place).
    #[test]
    fn a_failed_roll_on_a_blitz_move_opens_the_action_dialog() {
        let (out, _) = failing_start(PlayerAction::BlitzMove);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::BloodlustAction { .. })));
    }

    /// A plain MOVE is in neither list: straight to the failure label.
    #[test]
    fn a_failed_roll_on_a_move_goes_to_the_failure_label() {
        let (out, _) = failing_start(PlayerAction::Move);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }
}
