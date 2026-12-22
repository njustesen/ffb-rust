/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.start.StepPettyCash`.
///
/// Step in start game sequence to handle petty cash (BB2016).
/// - Always updates team_value in TeamResult to max(stored, current).
/// - If PETTY_CASH option disabled: NEXT_STEP immediately.
/// - If FORCE_TREASURY_TO_PETTY_CASH: auto-fill both teams' petty_cash_transferred.
/// - If treasury < 50,000 or opponent TV advantage > treasury: auto-select that team.
/// - Shows dialog for each team still deciding.
/// - On CLIENT_PETTY_CASH: record amount (clamped to 0..treasury).
/// - If PETTY_CASH_AFFECTS_TV: add petty_cash_transferred to team_value.
/// - Reports ReportPettyCash once per team.
///
/// DialogPettyCashParameter → `AgentPrompt::PettyCash` (answered with `Action::PettyCash`).
use ffb_model::events::GameEvent;
use ffb_model::prompts::AgentPrompt;
use ffb_model::model::game::Game;
use ffb_model::option::game_option_id::{PETTY_CASH, FORCE_TREASURY_TO_PETTY_CASH, PETTY_CASH_AFFECTS_TV};
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::report::report_petty_cash::ReportPettyCash;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepPettyCash` (bb2016/start).
pub struct StepPettyCash {
    /// Java: `fPettyCashSelectedHome`
    petty_cash_selected_home: bool,
    /// Java: `fPettyCashSelectedAway`
    petty_cash_selected_away: bool,
    /// Java: `fReportedHome`
    reported_home: bool,
    /// Java: `fReportedAway`
    reported_away: bool,
}

impl StepPettyCash {
    pub fn new() -> Self {
        Self {
            petty_cash_selected_home: false,
            petty_cash_selected_away: false,
            reported_home: false,
            reported_away: false,
        }
    }

    fn normalize_petty_cash(entered: i32, max_treasury: i32) -> i32 {
        entered.max(0).min(max_treasury)
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        let mut pending_events: Vec<GameEvent> = vec![];
        // Update team values.
        let home_tv = game.team_home.team_value;
        let away_tv = game.team_away.team_value;
        game.game_result.home.team_value = game.game_result.home.team_value.max(home_tv);
        game.game_result.away.team_value = game.game_result.away.team_value.max(away_tv);

        // Java: if (!UtilGameOption.isOptionEnabled(game, GameOptionId.PETTY_CASH)) return NEXT_STEP
        if !is_option_enabled(game, PETTY_CASH) {
            return StepOutcome::next();
        }

        let home_treasury = game.team_home.treasury;
        let away_treasury = game.team_away.treasury;

        // Java: FORCE_TREASURY_TO_PETTY_CASH — auto-fill both teams with treasury + TV deficit
        if is_option_enabled(game, FORCE_TREASURY_TO_PETTY_CASH) {
            let home_tv = game.team_home.team_value;
            let away_tv = game.team_away.team_value;
            game.game_result.home.petty_cash_transferred =
                home_treasury + (away_tv - home_tv).max(0);
            game.game_result.away.petty_cash_transferred =
                away_treasury + (home_tv - away_tv).max(0);
            self.petty_cash_selected_home = true;
            self.petty_cash_selected_away = true;
        }

        // Java: auto-select teams with treasury < 50,000 or TV disadvantage > treasury
        let home_tv = game.team_home.team_value;
        let away_tv = game.team_away.team_value;
        if !self.petty_cash_selected_home
            && (home_treasury < 50_000
                || (self.petty_cash_selected_away && (away_tv - home_tv) > home_treasury))
        {
            self.petty_cash_selected_home = true;
        }
        if !self.petty_cash_selected_away
            && (away_treasury < 50_000
                || (self.petty_cash_selected_home && (home_tv - away_tv) > away_treasury))
        {
            self.petty_cash_selected_away = true;
        }

        // Java: report + PETTY_CASH_AFFECTS_TV for each newly selected team
        if self.petty_cash_selected_home && !self.reported_home {
            if is_option_enabled(game, PETTY_CASH_AFFECTS_TV) {
                let transfer = game.game_result.home.petty_cash_transferred;
                game.game_result.home.team_value += transfer;
            }
            // Java: getResult().addReport(new ReportPettyCash(game.getTeamHome().getId(), ...))
            game.report_list.add(ReportPettyCash::new(
                game.team_home.id.clone(),
                game.game_result.home.petty_cash_transferred,
            ));
            pending_events.push(GameEvent::PettyCash {
                team_id: game.team_home.id.clone(),
                amount: game.game_result.home.petty_cash_transferred,
            });
            self.reported_home = true;
        }
        if self.petty_cash_selected_away && !self.reported_away {
            if is_option_enabled(game, PETTY_CASH_AFFECTS_TV) {
                let transfer = game.game_result.away.petty_cash_transferred;
                game.game_result.away.team_value += transfer;
            }
            // Java: getResult().addReport(new ReportPettyCash(game.getTeamAway().getId(), ...))
            game.report_list.add(ReportPettyCash::new(
                game.team_away.id.clone(),
                game.game_result.away.petty_cash_transferred,
            ));
            pending_events.push(GameEvent::PettyCash {
                team_id: game.team_away.id.clone(),
                amount: game.game_result.away.petty_cash_transferred,
            });
            self.reported_away = true;
        }

        // Java: the DialogPettyCashParameter branch. When neither team has decided, the
        // higher-TV team is asked first (home on a tie: the second test is a strict `>`); once one
        // has answered, the other is asked against the stored TeamResult values. The dialog is a
        // prompt here; the parity agents answer 0, as ParityRunner's PETTY_CASH case does.
        // Java :137-157: `UtilServerDialog.showDialog(gameState, new DialogPettyCashParameter(
        // teamId, teamValue, treasury, opponentTeamValue), false)`. The first question (:138-147)
        // carries the TEAMS' values, the second (:148-157) the TeamResult values. The dialog on
        // the game is what the server sends the Java client and what the decision log reads.
        let ask = |home: bool, from_result: bool, game: &mut Game| {
            let (team, other) = if home { (&game.team_home, &game.team_away) } else { (&game.team_away, &game.team_home) };
            let (result, other_result) = if home {
                (&game.game_result.home, &game.game_result.away)
            } else {
                (&game.game_result.away, &game.game_result.home)
            };
            let (team_value, opponent_team_value) = if from_result {
                (result.team_value, other_result.team_value)
            } else {
                (team.team_value, other.team_value)
            };
            let team_id = team.id.clone();
            let treasury = team.treasury;
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PettyCash(
                    ffb_model::dialog::dialog_petty_cash_parameter::DialogPettyCashParameter {
                        team_id: Some(team_id.clone()),
                        treasury,
                        team_value,
                        opponent_team_value,
                    },
                ),
                false,
            );
            StepOutcome::cont().with_prompt(AgentPrompt::PettyCash { team_id, amount: treasury })
        };
        let mut out = if !self.petty_cash_selected_home && !self.petty_cash_selected_away {
            let home = game.team_home.team_value >= game.team_away.team_value;
            ask(home, false, game)
        } else if !self.petty_cash_selected_home {
            ask(true, true, game)
        } else if !self.petty_cash_selected_away {
            ask(false, true, game)
        } else {
            StepOutcome::next()
        };
        for ev in pending_events { out = out.with_event(ev); }
        out
    }
}

impl Default for StepPettyCash {
    fn default() -> Self { Self::new() }
}

impl Step for StepPettyCash {
    fn id(&self) -> StepId { StepId::PettyCash }

    /// Java `bb2016.start.StepPettyCash.toJsonValue` (:166-173): PETTY_CASH_SELECTED_HOME,
    /// PETTY_CASH_SELECTED_AWAY, REPORTED_HOME, REPORTED_AWAY.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("pettyCashSelectedHome".into(), self.petty_cash_selected_home.into());
        obj.insert("pettyCashSelectedAway".into(), self.petty_cash_selected_away.into());
        obj.insert("reportedHome".into(), self.reported_home.into());
        obj.insert("reportedAway".into(), self.reported_away.into());
    }

    /// Java `initFrom` (:176-184), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.petty_cash_selected_home = j.bool("pettyCashSelectedHome");
        self.petty_cash_selected_away = j.bool("pettyCashSelectedAway");
        self.reported_home = j.bool("reportedHome");
        self.reported_away = j.bool("reportedAway");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if let Action::PettyCash { home, amount } = action {
            if *home {
                let capped = Self::normalize_petty_cash(*amount, game.team_home.treasury);
                game.game_result.home.petty_cash_transferred = capped;
                self.petty_cash_selected_home = true;
            } else {
                let capped = Self::normalize_petty_cash(*amount, game.team_away.treasury);
                game.game_result.away.petty_cash_transferred = capped;
                self.petty_cash_selected_away = true;
            }
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::option::game_option_id::{PETTY_CASH, FORCE_TREASURY_TO_PETTY_CASH, PETTY_CASH_AFFECTS_TV};

    /// Java bb2016 StepPettyCash.toJsonValue :166-173, initFrom :176-184.
    #[test]
    fn json_round_trip() {
        let mut step = StepPettyCash::new();
        step.petty_cash_selected_home = true;
        step.reported_away = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["pettyCashSelectedHome"], serde_json::json!(true));
        assert_eq!(obj["pettyCashSelectedAway"], serde_json::json!(false));
        assert_eq!(obj["reportedHome"], serde_json::json!(false));
        assert_eq!(obj["reportedAway"], serde_json::json!(true));
        let mut back = StepPettyCash::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert!(back.petty_cash_selected_home && !back.petty_cash_selected_away);
        assert!(!back.reported_home && back.reported_away);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn both_no_treasury_returns_next() {
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        // Both teams have treasury 0 → both auto-selected.
        let mut step = StepPettyCash::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn petty_cash_option_disabled_skips_immediately() {
        let mut game = make_game();
        // PETTY_CASH factory default is `true`, so disable it explicitly to exercise the skip path.
        game.options.set(PETTY_CASH, "false");
        game.team_home.treasury = 200_000;
        game.team_away.treasury = 200_000;
        let mut step = StepPettyCash::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        // No petty cash set
        assert_eq!(game.game_result.home.petty_cash_transferred, 0);
    }

    #[test]
    fn force_treasury_to_petty_cash_auto_fills_both_teams() {
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "true");
        game.team_home.treasury = 100_000;
        game.team_away.treasury = 80_000;
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 900_000;
        let mut step = StepPettyCash::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Home: treasury + max(0, away_tv - home_tv) = 100,000 + max(0, -100,000) = 100,000
        assert_eq!(game.game_result.home.petty_cash_transferred, 100_000);
        // Away: treasury + max(0, home_tv - away_tv) = 80,000 + 100,000 = 180,000
        assert_eq!(game.game_result.away.petty_cash_transferred, 180_000);
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn petty_cash_affects_tv_adds_transfer_to_team_value() {
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(PETTY_CASH_AFFECTS_TV, "true");
        // Both teams have treasury 0 → auto-selected with petty_cash_transferred=0
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_000_000;
        let mut step = StepPettyCash::new();
        step.start(&mut game, &mut GameRng::new(0));
        // team_value stored in result: max(result_tv, team_tv) + petty_cash_transferred(0)
        assert_eq!(game.game_result.home.team_value, 1_000_000);
    }

    #[test]
    fn petty_cash_affects_tv_adds_nonzero_transfer() {
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "true");
        game.options.set(PETTY_CASH_AFFECTS_TV, "true");
        game.team_home.treasury = 50_000;
        game.team_away.treasury = 50_000;
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_000_000;
        let mut step = StepPettyCash::new();
        step.start(&mut game, &mut GameRng::new(0));
        // team_value = 1_000_000 (stored) + 50_000 (transfer)
        assert_eq!(game.game_result.home.team_value, 1_050_000);
        assert_eq!(game.game_result.away.team_value, 1_050_000);
    }

    #[test]
    fn normalize_petty_cash_clamps_negative() {
        assert_eq!(StepPettyCash::normalize_petty_cash(-100, 50_000), 0);
    }

    #[test]
    fn normalize_petty_cash_clamps_above_max() {
        assert_eq!(StepPettyCash::normalize_petty_cash(200_000, 50_000), 50_000);
    }

    #[test]
    fn normalize_petty_cash_exact_in_range() {
        assert_eq!(StepPettyCash::normalize_petty_cash(30_000, 50_000), 30_000);
    }

    #[test]
    fn petty_cash_command_home_sets_transferred() {
        let mut game = make_game();
        // FORCE_TREASURY_TO_PETTY_CASH factory default is `true`, which would auto-fill petty cash
        // from treasury and overwrite the manual command; disable it to exercise the command path.
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.team_home.treasury = 100_000;
        let mut step = StepPettyCash::new();
        step.handle_command(
            &Action::PettyCash { home: true, amount: 40_000 },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.game_result.home.petty_cash_transferred, 40_000);
    }

    #[test]
    fn petty_cash_command_away_sets_transferred() {
        let mut game = make_game();
        // FORCE_TREASURY_TO_PETTY_CASH factory default is `true`, which would auto-fill petty cash
        // from treasury and overwrite the manual command; disable it to exercise the command path.
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.team_away.treasury = 80_000;
        let mut step = StepPettyCash::new();
        step.handle_command(
            &Action::PettyCash { home: false, amount: 60_000 },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.game_result.away.petty_cash_transferred, 60_000);
    }

    #[test]
    fn report_petty_cash_added_for_both_teams_when_auto_selected() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        // Both teams have 0 treasury → both auto-selected
        let mut step = StepPettyCash::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.report_list.size(), 2, "expect one report per team");
        assert!(game.report_list.has_report(ReportId::PETTY_CASH));
    }

    #[test]
    fn report_petty_cash_not_added_when_option_disabled() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        // PETTY_CASH factory default is `true`, so disable it explicitly: expect NEXT_STEP, no report.
        game.options.set(PETTY_CASH, "false");
        let mut step = StepPettyCash::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PETTY_CASH));
    }

    /// NEVER_REACHED bb2016 dialog pettyCash. Java bb2016/start/StepPettyCash.java: with
    /// FORCE_TREASURY_TO_PETTY_CASH off (:95) and both treasuries at 50,000 or more (:109-118)
    /// nobody is selected, so :137-142 show `DialogPettyCashParameter` to the team with the
    /// higher (or equal) team value and the step waits (no next action, no report). The answer
    /// CLIENT_PETTY_CASH (:57-68) stores the normalised amount (:80-82) and runs the step again:
    /// :119-127 report the home transfer, :153-157 ask the away team; its answer reports the away
    /// transfer (:128-136) and :159 NEXT_STEP.
    #[test]
    fn both_teams_with_treasury_are_asked_in_turn_and_their_answers_are_reported() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.options.set(PETTY_CASH_AFFECTS_TV, "true");
        game.team_home.treasury = 100_000;
        game.team_away.treasury = 70_000;
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_000_000;
        let mut step = crate::step::driver::make_step_for(StepId::PettyCash, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::start::step_petty_cash::"));

        // :137-142 home first on equal team values
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(AgentPrompt::PettyCash { team_id: "home".into(), amount: 100_000 }));
        assert!(!game.report_list.has_report(ReportId::PETTY_CASH));
        assert_eq!(game.game_result.home.team_value, 1_000_000);

        // :61-63 the home answer (above the treasury: normalised, :80-82), then :119-127, :153-157
        let out = step.handle_command(&Action::PettyCash { home: true, amount: 150_000 }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.game_result.home.petty_cash_transferred, 100_000);
        assert_eq!(game.game_result.home.team_value, 1_100_000, ":120-123 PETTY_CASH_AFFECTS_TV");
        assert_eq!(game.report_list.size(), 1);
        assert_eq!(out.events, vec![GameEvent::PettyCash { team_id: "home".into(), amount: 100_000 }]);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(AgentPrompt::PettyCash { team_id: "away".into(), amount: 70_000 }));

        // :64-66 the away answer, :128-136, :159
        let out = step.handle_command(&Action::PettyCash { home: false, amount: 20_000 }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.game_result.away.petty_cash_transferred, 20_000);
        assert_eq!(game.game_result.away.team_value, 1_020_000);
        assert_eq!(game.game_result.home.team_value, 1_100_000, "reported once (:119 fReportedHome)");
        assert_eq!(game.report_list.size(), 2);
        assert_eq!(out.events, vec![GameEvent::PettyCash { team_id: "away".into(), amount: 20_000 }]);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.prompt.is_none());
    }

    /// Java bb2016/start/StepPettyCash.java:143-147: the away team is asked first when its team
    /// value is higher. Its answer selects it; the home team is then selected without a dialog
    /// when the team value gap exceeds its treasury (:109-113), and both are reported.
    #[test]
    fn the_higher_valued_away_team_is_asked_first() {
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.options.set(PETTY_CASH_AFFECTS_TV, "false");
        game.team_home.treasury = 60_000;
        game.team_away.treasury = 90_000;
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_100_000;
        let mut step = StepPettyCash::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(AgentPrompt::PettyCash { team_id: "away".into(), amount: 90_000 }));

        let out = step.handle_command(&Action::PettyCash { home: false, amount: -5 }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.game_result.away.petty_cash_transferred, 0, ":80-82 negative amounts are 0");
        // :109-111 away selected and 100,000 gap > home treasury 60,000: home selected, no dialog
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.prompt.is_none());
        assert_eq!(game.game_result.home.petty_cash_transferred, 0);
        assert_eq!(out.events, vec![
            GameEvent::PettyCash { team_id: "home".into(), amount: 0 },
            GameEvent::PettyCash { team_id: "away".into(), amount: 0 },
        ]);
        assert_eq!(game.game_result.home.team_value, 1_000_000, "PETTY_CASH_AFFECTS_TV off");
    }

    fn petty_cash_dialog(game: &Game) -> (Option<String>, i32, i32, i32) {
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::PettyCash(p)) =>
                (p.team_id.clone(), p.team_value, p.treasury, p.opponent_team_value),
            other => panic!("no pettyCash dialog: {other:?}"),
        }
    }

    /// Java bb2016/start/StepPettyCash.java puts the question on the game with
    /// `UtilServerDialog.showDialog(gameState, new DialogPettyCashParameter(teamId, teamValue,
    /// treasury, opponentTeamValue), false)` (constructor order DialogPettyCashParameter.java:25):
    /// nobody selected and home's team value not lower, :138-141 the home team with the TEAMS'
    /// values; once home has answered, :153-157 the away team with the TeamResult values (which
    /// hold home's transfer under PETTY_CASH_AFFECTS_TV, :120-123).
    #[test]
    fn the_petty_cash_dialog_is_on_the_game_for_each_team_asked() {
        use ffb_model::dialog::dialog_id::DialogId;
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.options.set(PETTY_CASH_AFFECTS_TV, "true");
        game.team_home.treasury = 100_000;
        game.team_away.treasury = 70_000;
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_000_000;
        let mut step = StepPettyCash::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.dialog_id, Some(DialogId::PETTY_CASH));
        assert_eq!(petty_cash_dialog(&game), (Some("home".into()), 1_000_000, 100_000, 1_000_000), ":139-141");
        let shown = game.dialog_set_count;

        step.handle_command(&Action::PettyCash { home: true, amount: 100_000 }, &mut game, &mut GameRng::new(0));
        assert_eq!(petty_cash_dialog(&game), (Some("away".into()), 1_000_000, 70_000, 1_100_000), ":154-157");
        assert_eq!(game.dialog_set_count, shown + 1, "one showDialog per executeStep");

        // :159 both selected: NEXT_STEP, no further showDialog (the step never hides the dialog)
        let out = step.handle_command(&Action::PettyCash { home: false, amount: 0 }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.dialog_set_count, shown + 1);
    }

    /// Java bb2016/start/StepPettyCash.java:143-147: the away team is asked first when its team
    /// value is higher, with the teams' values; :148-152 the home team is then asked with the
    /// TeamResult values when the gap does not exceed its treasury (:109-111).
    #[test]
    fn the_petty_cash_dialog_for_the_away_team_first_and_the_home_team_second() {
        let mut game = make_game();
        game.options.set(PETTY_CASH, "true");
        game.options.set(FORCE_TREASURY_TO_PETTY_CASH, "false");
        game.options.set(PETTY_CASH_AFFECTS_TV, "true");
        game.team_home.treasury = 200_000;
        game.team_away.treasury = 90_000;
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_100_000;
        let mut step = StepPettyCash::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(petty_cash_dialog(&game), (Some("away".into()), 1_100_000, 90_000, 1_000_000), ":144-146");

        let out = step.handle_command(&Action::PettyCash { home: false, amount: 50_000 }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(AgentPrompt::PettyCash { team_id: "home".into(), amount: 200_000 }));
        assert_eq!(petty_cash_dialog(&game), (Some("home".into()), 1_000_000, 200_000, 1_150_000), ":149-152");
    }

    #[test]
    fn petty_cash_command_clamps_to_treasury() {
        let mut game = make_game();
        game.team_home.treasury = 30_000;
        let mut step = StepPettyCash::new();
        step.handle_command(
            &Action::PettyCash { home: true, amount: 999_999 },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.game_result.home.petty_cash_transferred, 30_000);
    }
}
