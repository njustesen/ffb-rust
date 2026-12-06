/// 1:1 translation of com.fumbbl.ffb.server.step.phase.kickoff.StepCoinChoice.
///
/// Waits for CLIENT_COIN_CHOICE (Action::CoinChoice), then flips the coin.
/// Publishes StepParameter::ChoosingTeamId for all subsequent steps on the stack.
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::report_coin_throw::ReportCoinThrow;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepId, StepOutcome, StepParameter};

pub struct StepCoinChoice {
    /// Java: fCoinChoiceHeads — home coach's guess; None until CLIENT_COIN_CHOICE received.
    coin_choice_heads: Option<bool>,
}

impl StepCoinChoice {
    pub fn new() -> Self {
        Self { coin_choice_heads: None }
    }
}

impl Default for StepCoinChoice {
    fn default() -> Self { Self::new() }
}

impl Step for StepCoinChoice {
    fn id(&self) -> StepId { StepId::CoinChoice }

    /// Java `toJsonValue` (StepCoinChoice.java:94-98): COIN_CHOICE_HEADS, a `Boolean` that
    /// JsonBooleanOption skips while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(v) = self.coin_choice_heads {
            obj.insert("coinChoiceHeads".into(), v.into());
        }
    }

    /// Java `initFrom` (StepCoinChoice.java:101-106): COIN_CHOICE_HEADS.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.coin_choice_heads = j.opt_bool("coinChoiceHeads");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::CoinChoice { heads } = action {
            self.coin_choice_heads = Some(*heads);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

impl StepCoinChoice {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.coin_choice_heads.is_none() {
            // Java: UtilServerDialog.showDialog(getGameState(), new DialogCoinChoiceParameter(), false)
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::CoinChoice(Default::default()),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::CoinChoice { is_home: game.home_playing });
        }
        let coin_choice_heads = self.coin_choice_heads.unwrap();
        // Java: getGameState().getDiceRoller().throwCoin() → rollDice(2) == 1 → rng.bool()
        let coin_throw_heads = rng.bool();
        // Java: Team choosingTeam = game.isHomePlaying() ? teamHome : teamAway
        let choosing_coach = if game.home_playing {
            game.team_home.coach.clone()
        } else {
            game.team_away.coach.clone()
        };
        // Java: getResult().addReport(new ReportCoinThrow(coinThrowHeads, choosingTeam.getCoach(), fCoinChoiceHeads))
        game.report_list.add(ReportCoinThrow::new(coin_throw_heads, choosing_coach, coin_choice_heads));
        // Java: the coach who is "home playing" makes the call
        // home wins the toss iff their guess matched the coin (when home is playing),
        // or their guess did NOT match the coin (when away is playing).
        let choosing_team_id = if (game.home_playing && (coin_throw_heads != coin_choice_heads))
            || (!game.home_playing && (coin_throw_heads == coin_choice_heads))
        {
            game.team_away.id.clone()
        } else {
            game.team_home.id.clone()
        };
        // Java: UtilServerDialog.showDialog(getGameState(), new DialogReceiveChoiceParameter(choosingTeam.getId()), false)
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReceiveChoice(
                ffb_model::dialog::dialog_receive_choice_parameter::DialogReceiveChoiceParameter {
                    choosing_team_id: Some(choosing_team_id.clone()),
                },
            ),
            false,
        );
        StepOutcome::next().publish(StepParameter::ChoosingTeamId(Some(choosing_team_id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn start_without_choice_returns_cont() {
        let mut game = make_game();
        let mut step = StepCoinChoice::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn coin_choice_command_triggers_execute() {
        let mut game = make_game();
        let mut step = StepCoinChoice::new();
        let out = step.handle_command(&Action::CoinChoice { heads: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn publishes_choosing_team_id() {
        let mut game = make_game();
        let mut step = StepCoinChoice::new();
        let out = step.handle_command(&Action::CoinChoice { heads: true }, &mut game, &mut GameRng::new(0));
        let has_param = out.published.iter().any(|p| matches!(p, StepParameter::ChoosingTeamId(_)));
        assert!(has_param, "should publish ChoosingTeamId");
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepCoinChoice::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    #[test]
    fn non_coin_choice_action_still_returns_cont() {
        let mut game = make_game();
        let mut step = StepCoinChoice::new();
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn coin_choice_adds_coin_throw_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepCoinChoice::new();
        step.handle_command(&Action::CoinChoice { heads: true }, &mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::COIN_THROW));
    }

    #[test]
    fn coin_choice_report_present_regardless_of_guess() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepCoinChoice::new();
        step.handle_command(&Action::CoinChoice { heads: false }, &mut game, &mut GameRng::new(42));
        assert!(game.report_list.has_report(ReportId::COIN_THROW));
    }

    #[test]
    fn json_round_trip_coin_choice_heads() {
        // Java StepCoinChoice.toJsonValue :96: COIN_CHOICE_HEADS, skipped while null.
        let mut obj = serde_json::Map::new();
        StepCoinChoice::new().json_fields(Rules::Bb2025, &mut obj);
        assert!(obj.is_empty());
        let mut step = StepCoinChoice::new();
        step.coin_choice_heads = Some(false);
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["coinChoiceHeads"], serde_json::Value::from(false));
        // Java initFrom :104.
        let mut back = StepCoinChoice::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.coin_choice_heads, Some(false));
    }
}
