/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.end.StepPenaltyShootout`.
///
/// Step in the end-game sequence to handle the penalty shootout.
/// If the game is past half 2 and scores are tied, runs a best-of-5 shootout
/// until one team wins (each round: rollPenaltyShootout for each team; winner
/// of the round gets +1 penalty score; highest after 5 rounds wins).
///
/// Java: `SHOOTOUT_LIMIT = 5`. `rollPenaltyShootout()` = `rollDice(6)`.
/// Java serialisation fields: `homeConfirmed`, `awayConfirmed` — not needed in
/// headless Rust (no client dialogs), kept as struct fields for completeness.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_penalty_shootout::ReportPenaltyShootout;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepPenaltyShootout` (mixed/end, BB2020 + BB2025).
pub struct StepPenaltyShootout {
    /// Java: homeConfirmed
    pub home_confirmed: bool,
    /// Java: awayConfirmed
    pub away_confirmed: bool,
}

impl StepPenaltyShootout {
    pub fn new() -> Self {
        Self { home_confirmed: false, away_confirmed: false }
    }

    /// Java: `toOrdinal(int number)`
    fn to_ordinal(n: i32) -> String {
        match n {
            1 => "1st".into(),
            2 => "2nd".into(),
            3 => "3rd".into(),
            _ => format!("{}th", n),
        }
    }

    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let home_score = game.game_result.home.score;
        let away_score = game.game_result.away.score;

        if game.half > 2 && home_score == away_score {
            const SHOOTOUT_LIMIT: i32 = 5;
            let mut penalty_score_home = 0i32;
            let mut penalty_score_away = 0i32;
            // Java: DialogPenaltyShootoutParameter parameter = new DialogPenaltyShootoutParameter();
            let mut parameter = ffb_model::dialog::dialog_penalty_shootout_parameter::DialogPenaltyShootoutParameter::default();

            while penalty_score_home + penalty_score_away < SHOOTOUT_LIMIT {
                // Java: int currentPenalty = penaltyScoreAway + penaltyScoreHome + 1 (1-indexed round)
                let current_penalty = penalty_score_home + penalty_score_away + 1;

                // Java: DiceRoller.rollPenaltyShootout() = rollDice(6) = D6
                let roll_home = rng.d6();
                let roll_away = rng.d6();

                let home_team_won_penalty: Option<bool>;
                if roll_away > roll_home {
                    home_team_won_penalty = Some(false);
                    penalty_score_away += 1;
                } else if roll_away < roll_home {
                    home_team_won_penalty = Some(true);
                    penalty_score_home += 1;
                } else {
                    home_team_won_penalty = None; // tied roll → nobody scores this round
                }

                // Java: if (penaltyScoreHome + penaltyScoreAway == SHOOTOUT_LIMIT) { set penalty scores + teamId }
                let winning_team = if penalty_score_home + penalty_score_away == SHOOTOUT_LIMIT {
                    game.game_result.home.penalty_score = penalty_score_home;
                    game.game_result.away.penalty_score = penalty_score_away;
                    if penalty_score_home > penalty_score_away {
                        Some(game.team_home.id.clone())
                    } else {
                        Some(game.team_away.id.clone())
                    }
                } else {
                    None
                };

                let round_str = Self::to_ordinal(current_penalty);

                // Java: if (homeTeamWonPenalty != null) parameter.addShootout(rollHome, rollAway, homeTeamWonPenalty, round)
                if let Some(home_won) = home_team_won_penalty {
                    parameter.add_shootout(roll_home, roll_away, home_won, round_str.clone());
                }

                // Java: getResult().addReport(new ReportPenaltyShootout(rollHome, penaltyScoreHome, rollAway, penaltyScoreAway, homeTeamWonPenalty, round, teamId))
                game.report_list.add(ReportPenaltyShootout::new(
                    roll_home,
                    penalty_score_home,
                    roll_away,
                    penalty_score_away,
                    home_team_won_penalty,
                    Some(round_str),
                    winning_team,
                ));
            }

            // Java: parameter.setAwayScore/setHomeScore/setWinningSound(SPEC_CLAP)/setLosingSound(SPEC_AAH)/
            //       setHomeTeamWins(home > away); UtilServerDialog.showDialog(getGameState(), parameter, false)
            parameter.away_score = penalty_score_away;
            parameter.home_score = penalty_score_home;
            parameter.winning_sound = Some(ffb_model::model::SoundId::SPEC_CLAP);
            parameter.losing_sound = Some(ffb_model::model::SoundId::SPEC_AAH);
            parameter.home_team_wins = penalty_score_home > penalty_score_away;
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PenaltyShootout(parameter),
                false,
            );

            // Java :119: getResult().setNextAction(StepAction.CONTINUE) -- the step waits for
            // CLIENT_CONFIRM from both coaches (handleCommand :50-61).
            return StepOutcome::cont().with_prompt(Self::prompt());
        }

        StepOutcome::next()
    }

    /// The confirm the dialog waits for (Java DialogPenaltyShootoutParameter, answered with
    /// CLIENT_CONFIRM; the agents answer an InformationOkay prompt with `Action::Acknowledge`).
    fn prompt() -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::InformationOkay { message: "Penalty shootout".into() }
    }
}

impl Default for StepPenaltyShootout {
    fn default() -> Self { Self::new() }
}

impl Step for StepPenaltyShootout {
    fn id(&self) -> StepId { StepId::PenaltyShootout }

    /// Java `toJsonValue` (StepPenaltyShootout.java:139-144): CONFIRMED (homeConfirmed),
    /// CONFIRMED_SECONDED (awayConfirmed).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("confirmed".into(), self.home_confirmed.into());
        obj.insert("confirmedSeconded".into(), self.away_confirmed.into());
    }

    /// Java `initFrom` (StepPenaltyShootout.java:147-153): CONFIRMED, CONFIRMED_SECONDED.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.home_confirmed = j.bool("confirmed");
        self.away_confirmed = j.bool("confirmedSeconded");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java `handleCommand` (:46-64): CLIENT_CONFIRM sets homeConfirmed or awayConfirmed by the
    /// sender (`checkCommandIsFromHomePlayer` / `...AwayPlayer`); only when both are set does
    /// the step go on (NEXT_STEP), otherwise it keeps waiting. Any other command is unhandled.
    /// The sender is `Game::command_from_home` on the server's path; the agents' path has no
    /// sender and confirms the first side still open (home, then away -- the order the Java
    /// harness injects them, ParityRunner PENALTY_SHOOTOUT arm).
    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if !matches!(action, Action::Acknowledge) {
            return StepOutcome::cont().with_prompt(Self::prompt());
        }
        let from_home = game.command_from_home.unwrap_or(!self.home_confirmed);
        if from_home {
            self.home_confirmed = true;
        } else {
            self.away_confirmed = true;
        }
        if self.home_confirmed && self.away_confirmed {
            return StepOutcome::next();
        }
        StepOutcome::cont().with_prompt(Self::prompt())
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::report::report_id::ReportId;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn penalty_shootout_reports_added() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 3;
        game.game_result.home.score = 1;
        game.game_result.away.score = 1;
        step.start(&mut game, &mut GameRng::new(42));
        assert!(
            game.report_list.has_report(ReportId::PENALTY_SHOOTOUT),
            "should add at least one ReportPenaltyShootout during shootout"
        );
    }

    #[test]
    fn no_penalty_shootout_reports_when_no_overtime() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 2; // not past half 2
        game.game_result.home.score = 1;
        game.game_result.away.score = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            !game.report_list.has_report(ReportId::PENALTY_SHOOTOUT),
            "should not add ReportPenaltyShootout when not in overtime"
        );
    }

    #[test]
    fn no_overtime_no_change() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 2;
        game.game_result.home.score = 1;
        game.game_result.away.score = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        assert_eq!(game.game_result.home.penalty_score, -1, "Java's initial penaltyScore, untouched");
        assert_eq!(game.game_result.away.penalty_score, -1, "Java's initial penaltyScore, untouched");
    }

    #[test]
    fn no_tie_no_shootout() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 3;
        game.game_result.home.score = 2;
        game.game_result.away.score = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        assert_eq!(game.game_result.home.penalty_score, -1, "Java's initial penaltyScore, untouched");
        assert_eq!(game.game_result.away.penalty_score, -1, "Java's initial penaltyScore, untouched");
    }

    #[test]
    fn overtime_tie_resolves_shootout_total_5() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 3;
        game.game_result.home.score = 1;
        game.game_result.away.score = 1;
        let out = step.start(&mut game, &mut GameRng::new(42));
        // Java :118-119: the dialog is shown and the step waits (CONTINUE).
        assert!(matches!(out.action, StepAction::Continue));
        let total = game.game_result.home.penalty_score + game.game_result.away.penalty_score;
        assert_eq!(total, 5);
    }

    /// Java StepPenaltyShootout.handleCommand :50-61: a CLIENT_CONFIRM from one coach marks only
    /// that coach (the step keeps waiting); the step goes on when both have confirmed, whatever the
    /// order. FUMBBL bb2020 1875110 cmd 1873 / 1875777 cmd 2195: Rust went on at start (no wait),
    /// so the MVP and winnings steps ran before the coaches' confirms.
    #[test]
    fn the_shootout_waits_for_a_confirm_from_each_coach() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 3;
        game.game_result.home.score = 1;
        game.game_result.away.score = 1;
        let mut rng = GameRng::new(42);
        assert!(matches!(step.start(&mut game, &mut rng).action, StepAction::Continue));
        // the away coach confirms first: still waiting for home
        game.command_from_home = Some(false);
        assert!(matches!(step.handle_command(&Action::Acknowledge, &mut game, &mut rng).action, StepAction::Continue));
        // the away coach again: still waiting
        assert!(matches!(step.handle_command(&Action::Acknowledge, &mut game, &mut rng).action, StepAction::Continue));
        assert!(step.away_confirmed && !step.home_confirmed);
        // the home coach: both confirmed, NEXT_STEP
        game.command_from_home = Some(true);
        assert!(matches!(step.handle_command(&Action::Acknowledge, &mut game, &mut rng).action, StepAction::NextStep));
    }

    /// The agents' path has no sender: two confirms (home, then away, as ParityRunner injects
    /// them) end the step. Any other command is not handled (Java :48 UNHANDLED_COMMAND).
    #[test]
    fn the_agents_two_confirms_end_the_shootout() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 3;
        let mut rng = GameRng::new(7);
        step.start(&mut game, &mut rng);
        assert!(matches!(step.handle_command(&Action::EndTurn, &mut game, &mut rng).action, StepAction::Continue));
        assert!(matches!(step.handle_command(&Action::Acknowledge, &mut game, &mut rng).action, StepAction::Continue));
        assert!(matches!(step.handle_command(&Action::Acknowledge, &mut game, &mut rng).action, StepAction::NextStep));
    }

    #[test]
    fn one_team_wins_penalty_shootout() {
        let mut step = StepPenaltyShootout::new();
        let mut game = make_game();
        game.half = 3;
        game.game_result.home.score = 0;
        game.game_result.away.score = 0;
        step.start(&mut game, &mut GameRng::new(0));
        let total = game.game_result.home.penalty_score + game.game_result.away.penalty_score;
        assert_eq!(total, 5);
        assert_ne!(game.game_result.home.penalty_score, game.game_result.away.penalty_score);
    }

    #[test]
    fn set_parameter_always_false() {
        let mut step = StepPenaltyShootout::new();
        assert!(!step.set_parameter(&StepParameter::EndPlayerAction(true)));
    }

    #[test]
    fn json_round_trip_confirmed_flags() {
        // Java StepPenaltyShootout.toJsonValue :141-142.
        let mut step = StepPenaltyShootout::new();
        step.home_confirmed = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["confirmed"], serde_json::Value::from(true));
        assert_eq!(obj["confirmedSeconded"], serde_json::Value::from(false));
        // Java initFrom :150-151.
        let mut back = StepPenaltyShootout::new();
        back.away_confirmed = true;
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.home_confirmed);
        assert!(!back.away_confirmed);
    }
}
