use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepBloodLust` (BB2016).
///
/// The Java class is `bb2025.shared.StepBloodLust` without the action-change dialog: init
/// GOTO_LABEL_ON_FAILURE, `executeStep` calls the skill hooks, and there is no
/// CLIENT_BLOODLUST_ACTION case and no `bloodlustAction` in its state. The roll itself is
/// `bb2016.BloodLustBehaviour` (`skill_behaviour::bb2016::blood_lust_behaviour`), reached through
/// the shared body's `dispatch::execute_step_hooks` and the BB2016 registry.
///
/// So this class carries the BB2025 struct and forwards to it, except for the command Java's
/// BB2016 class does not take.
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

    /// Java bb2016 `StepBloodLust.toJsonValue` (:86-90): AbstractStepWithReRoll's three keys and
    /// `gotoLabelOnFailure` only (no status / bloodlustAction, unlike bb2025).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.0.re_rolled_action.as_deref(),
            self.0.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::opt_label(self.0.goto_label_on_failure.as_deref()));
    }

    /// Java bb2016 `StepBloodLust.initFrom` (:93-...): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE. R5.4c gap: the step keeps no playerIdSingleUseReRoll (written as
    /// null).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.0.re_rolled_action = action;
        self.0.re_roll_source = source;
        self.0.goto_label_on_failure = j.opt_label("gotoLabelOnFailure");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.0.start(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2016 `handleCommand` is `super.handleCommand` only: CLIENT_BLOODLUST_ACTION is
        // an unhandled command and nothing is executed.
        if let Action::BloodlustAction { .. } = action {
            return StepOutcome::cont();
        }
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

    fn make_game(action: PlayerAction) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: "vamp".into(), name: "vamp".into(), nr: 1,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::BloodLust, value: None }],
            ..Default::default()
        });
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2016);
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
            let mut step = crate::step::driver::make_step_for(StepId::BloodLust, Rules::Bb2016);
            step.init_parameter(&StepParameter::GotoLabelOnFailure("fail".into()));
            let out = step.start(&mut game, &mut GameRng::new(seed));
            if game.acting_player.suffering_blood_lust {
                return (out, game);
            }
        }
        panic!("no failing seed");
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepBloodLust`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::BloodLust, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_blood_lust::"));
    }

    /// Java `bb2016.BloodLustBehaviour` has no action-change dialog: a failed roll goes to the
    /// failure label whatever the declared action (bb2020 and bb2025 ask on a BLITZ_MOVE / PASS).
    #[test]
    fn a_failed_roll_never_opens_the_action_dialog() {
        for action in [PlayerAction::Move, PlayerAction::BlitzMove, PlayerAction::Pass, PlayerAction::Foul] {
            let (out, _) = failing_start(action);
            assert_eq!(out.action, StepAction::GotoLabel, "{action:?}");
            assert_eq!(out.goto_label.as_deref(), Some("fail"));
            assert!(out.prompt.is_none(), "{action:?}");
        }
    }

    /// Java bb2016 has no CLIENT_BLOODLUST_ACTION case: the command executes nothing.
    #[test]
    fn the_bloodlust_action_command_is_not_taken() {
        let mut game = make_game(PlayerAction::Pass);
        let mut step = StepBloodLust::new("fail");
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::BloodlustAction { change: true }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(rng.call_count, 0, "no roll");
        assert!(!game.acting_player.suffering_blood_lust);
    }
}
