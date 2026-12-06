/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.end.StepWinnings`.
///
/// Step in end game sequence to roll winnings (BB2016), an `AbstractStepWithReRoll`:
/// - Rolls D6 for both teams; adds fame and +1 if tied/winning.
/// - With a winner, shows `DialogWinningsReRollParameter` to the winning coach and waits for
///   CLIENT_USE_RE_ROLL(WINNINGS, source): with a source only the winner's roll is redone.
/// - Admin mode: if the winning team's roll is under 3, the roll is redone automatically and the
///   dialog is hidden again.
/// - If a team conceded illegally: its winnings go to the opposing team (second report).
use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::dialog::dialog_winnings_re_roll_parameter::DialogWinningsReRollParameter;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::report::bb2016::report_winnings_roll::ReportWinningsRoll;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::util::util_server_dialog::UtilServerDialog;

/// Java: `StepWinnings` (bb2016/end).
#[derive(Default)]
pub struct StepWinnings {
    /// Java `getReRolledAction() == ReRolledActions.WINNINGS` (the only re-roll this step takes).
    re_rolled: bool,
    /// Java `getReRollSource() != null` (ReRollSources.WINNINGS).
    re_roll_source: bool,
}

impl StepWinnings {
    pub fn new() -> Self { Self::default() }

    /// Java: `rollWinnings()`. On a re-roll only the winner rolls; the first roll shows the winner
    /// the re-roll dialog.
    fn roll_winnings(&self, game: &mut Game, rng: &mut GameRng) -> ReportWinningsRoll {
        let score_diff_home = game.game_result.home.score - game.game_result.away.score;
        let mut roll_home = 0;
        if !self.re_rolled || score_diff_home > 0 {
            roll_home = rng.d6();
            let mut winnings_home = roll_home + game.game_result.home.fame;
            if score_diff_home >= 0 {
                winnings_home += 1;
            }
            game.game_result.home.winnings = winnings_home * 10_000;
        }
        let mut roll_away = 0;
        if !self.re_rolled || score_diff_home < 0 {
            roll_away = rng.d6();
            let mut winnings_away = roll_away + game.game_result.away.fame;
            if score_diff_home <= 0 {
                winnings_away += 1;
            }
            game.game_result.away.winnings = winnings_away * 10_000;
        }
        if !self.re_rolled {
            if score_diff_home > 0 {
                let team_id = game.team_home.id.clone();
                UtilServerDialog::show_dialog(game, DialogParameter::WinningsReRoll(
                    DialogWinningsReRollParameter { team_id: Some(team_id), old_roll: roll_home }), false);
            }
            if score_diff_home < 0 {
                let team_id = game.team_away.id.clone();
                UtilServerDialog::show_dialog(game, DialogParameter::WinningsReRoll(
                    DialogWinningsReRollParameter { team_id: Some(team_id), old_roll: roll_away }), false);
            }
        }
        ReportWinningsRoll::new(roll_home, game.game_result.home.winnings, roll_away, game.game_result.away.winnings)
    }

    /// Java: `concedeWinnings()` — an illegal concession hands the conceding team's winnings over.
    fn concede_winnings(game: &mut Game) -> Option<ReportWinningsRoll> {
        let mut report = None;
        if game.game_result.home.conceded && !game.conceded_legally {
            game.game_result.away.winnings += game.game_result.home.winnings;
            game.game_result.home.winnings = 0;
            report = Some(ReportWinningsRoll::new(0, game.game_result.home.winnings, 0, game.game_result.away.winnings));
        }
        if game.game_result.away.conceded && !game.conceded_legally {
            game.game_result.home.winnings += game.game_result.away.winnings;
            game.game_result.away.winnings = 0;
            report = Some(ReportWinningsRoll::new(0, game.game_result.home.winnings, 0, game.game_result.away.winnings));
        }
        report
    }

    /// Java: `if (game.isAdminMode()) { if (((scoreDiffHome > 0) && (rollHome < 3))
    ///           || ((scoreDiffHome < 0) && (rollAway < 3))) { reportWinnings = rollWinnings(); } }`
    fn admin_mode_should_reroll(admin_mode: bool, score_diff_home: i32, roll_home: i32, roll_away: i32) -> bool {
        admin_mode
            && ((score_diff_home > 0 && roll_home < 3) || (score_diff_home < 0 && roll_away < 3))
    }

    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        UtilServerDialog::hide_dialog(game);
        let mut events = Vec::new();
        if !self.re_rolled || self.re_roll_source {
            let mut report = self.roll_winnings(game, rng);
            if game.admin_mode {
                // roll winnings, reroll on a 1 or 2 -->
                let score_diff_home = game.game_result.home.score - game.game_result.away.score;
                if Self::admin_mode_should_reroll(true, score_diff_home, report.winnings_roll_home, report.winnings_roll_away) {
                    report = self.roll_winnings(game, rng);
                }
                // <--
                UtilServerDialog::hide_dialog(game);
            }
            events.push(GameEvent::WinningsRoll {
                team_id: game.team_home.id.clone(), base: game.game_result.home.fame,
                roll: report.winnings_roll_home, total: game.game_result.home.winnings,
            });
            events.push(GameEvent::WinningsRoll {
                team_id: game.team_away.id.clone(), base: game.game_result.away.fame,
                roll: report.winnings_roll_away, total: game.game_result.away.winnings,
            });
            game.report_list.add(report);
        }
        let mut out = match &game.dialog_parameter {
            None => {
                if let Some(report) = Self::concede_winnings(game) {
                    game.report_list.add(report);
                }
                StepOutcome::next()
            }
            Some(DialogParameter::WinningsReRoll(p)) => StepOutcome::cont().with_prompt(AgentPrompt::WinningsReRoll {
                team_id: p.team_id.clone().unwrap_or_default(),
                old_roll: p.old_roll,
            }),
            Some(_) => StepOutcome::cont(),
        };
        for e in events {
            out = out.with_event(e);
        }
        out
    }
}

impl Step for StepWinnings {
    fn id(&self) -> StepId { StepId::Winnings }

    /// Java bb2016 `StepWinnings` has no `toJsonValue` of its own: AbstractStepWithReRoll's three
    /// keys. Rust keeps them as flags: the only re-rolled action is WINNINGS, and the only source
    /// the client sends is ReRollSources.WINNINGS (DialogWinningsReRollHandler:50).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj,
            self.re_rolled.then_some("WINNINGS"), self.re_roll_source.then_some("WINNINGS"), None);
    }

    /// Java `AbstractStepWithReRoll.initFrom` (:144-152), bb2016 `StepWinnings` having none of
    /// its own: a re-rolled action (only ever WINNINGS) sets the flag, a re-roll source (only
    /// ever WINNINGS) sets the other. The single-use re-roll player id is never set here.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let (action, source, _single) = crate::step::step_json::JsonIn(obj).re_roll();
        self.re_rolled = action.is_some();
        self.re_roll_source = source.is_some();
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java `AbstractStepWithReRoll.handleCommand`: CLIENT_USE_RE_ROLL sets the re-rolled action
    /// and its source, then EXECUTE_STEP.
    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll } => {
                self.re_rolled = true;
                self.re_roll_source = *use_reroll;
                self.execute_step(game, rng)
            }
            _ => StepOutcome::cont(),
        }
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Java AbstractStepWithReRoll.initFrom (:144-152) reads back the three keys its
    /// toJsonValue (:135-141) writes; bb2016 StepWinnings adds none.
    #[test]
    fn json_round_trip_restores_the_re_roll_flags() {
        let rules = ffb_model::enums::Rules::Bb2016;
        let mut step = StepWinnings::new();
        step.re_rolled = true;
        step.re_roll_source = true;
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepWinnings::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert!(back.re_rolled && back.re_roll_source);
    }
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::prompts::AgentPrompt;
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::Rules;

    fn make_game(home_score: i32, away_score: i32) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.game_result.home.score = home_score;
        game.game_result.away.score = away_score;
        game
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game(0, 0);
        let out = StepWinnings::new().start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn winnings_set_after_roll() {
        let mut game = make_game(0, 0);
        StepWinnings::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.game_result.home.winnings > 0);
        assert!(game.game_result.away.winnings > 0);
    }

    #[test]
    fn home_illegal_concede_transfers_winnings() {
        let mut game = make_game(3, 1);
        game.game_result.home.conceded = true;
        game.conceded_legally = false;
        let mut step = StepWinnings::new();
        let mut rng = GameRng::new(42);
        step.start(&mut game, &mut rng);
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert_eq!(game.game_result.home.winnings, 0);
        assert!(game.game_result.away.winnings > 0);
    }

    #[test]
    fn away_illegal_concede_transfers_winnings() {
        let mut game = make_game(1, 3);
        game.game_result.away.conceded = true;
        game.conceded_legally = false;
        let mut step = StepWinnings::new();
        let mut rng = GameRng::new(42);
        step.start(&mut game, &mut rng);
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert_eq!(game.game_result.away.winnings, 0);
        assert!(game.game_result.home.winnings > 0);
    }

    #[test]
    fn winner_gets_extra_gold() {
        // home wins: score_diff_home > 0 → home_winnings += 1 extra
        let mut game = make_game(3, 0);
        game.game_result.home.fame = 0;
        game.game_result.away.fame = 0;
        StepWinnings::new().start(&mut game, &mut GameRng::new(1));
        // Minimum roll on D6 = 1; home gets 1+1 = 20000 minimum.
        assert!(game.game_result.home.winnings >= 20_000);
    }

    #[test]
    fn start_adds_winnings_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game(0, 0);
        StepWinnings::new().start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::WINNINGS_ROLL),
            "StepWinnings should add ReportWinningsRoll"
        );
    }

    #[test]
    fn admin_mode_should_reroll_matches_java_condition() {
        // Java: if (((scoreDiffHome > 0) && (rollHome < 3)) || ((scoreDiffHome < 0) && (rollAway < 3)))
        // Before the fix, StepWinnings never consulted `game.admin_mode` at all, so this
        // condition (and the corresponding re-roll) was never wired up.
        assert!(StepWinnings::admin_mode_should_reroll(true, 5, 1, 6)); // home winning, rolled low
        assert!(StepWinnings::admin_mode_should_reroll(true, -5, 6, 2)); // away winning, rolled low
        assert!(!StepWinnings::admin_mode_should_reroll(false, 5, 1, 6)); // not admin mode
        assert!(!StepWinnings::admin_mode_should_reroll(true, 5, 3, 6)); // home rolled 3+, no reroll
        assert!(!StepWinnings::admin_mode_should_reroll(true, 0, 1, 1)); // tie: no "winning" team
    }

    #[test]
    fn admin_mode_low_roll_gets_rerolled() {
        // Find a seed whose first D6 roll for the winning (home) team is < 3, then verify that
        // with admin_mode=true the final winnings reflect the *third* d6 call (i.e. a full
        // second `roll_winnings()` pass, consuming 2 extra RNG rolls), not the first.
        let mut seed_and_first_roll = None;
        for seed in 0u64..200 {
            let mut probe_rng = GameRng::new(seed);
            let first_roll = probe_rng.d6();
            if first_roll < 3 {
                seed_and_first_roll = Some((seed, first_roll));
                break;
            }
        }
        let (seed, first_roll) = seed_and_first_roll.expect("expected a seed with first roll < 3 within 200 tries");

        // Predict the rerolled home value: roll_winnings() consumes d6() for home then away;
        // a second full call consumes 2 more — the 3rd overall d6() call is the rerolled home roll.
        let mut predict_rng = GameRng::new(seed);
        let _first_home = predict_rng.d6();
        let _first_away = predict_rng.d6();
        let rerolled_home = predict_rng.d6();

        let mut game_admin = make_game(3, 0); // home winning
        game_admin.game_result.home.fame = 0;
        game_admin.game_result.away.fame = 0;
        game_admin.admin_mode = true;
        StepWinnings::new().start(&mut game_admin, &mut GameRng::new(seed));

        // fame=0, home winning (score_diff_home>0) → +1 bonus.
        assert_eq!(
            game_admin.game_result.home.winnings,
            (rerolled_home + 1) * 10_000,
            "admin mode should use the re-rolled home value ({}), not the original low roll ({})",
            rerolled_home, first_roll
        );
    }

    #[test]
    fn illegal_concede_adds_second_winnings_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game(3, 1);
        game.game_result.home.conceded = true;
        game.conceded_legally = false;
        let mut step = StepWinnings::new();
        let mut rng = GameRng::new(42);
        step.start(&mut game, &mut rng);
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        // Should have at least 2 WINNINGS_ROLL reports (initial + concede transfer)
        let count = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::WINNINGS_ROLL)
            .count();
        assert!(count >= 2, "illegal concede should add a second ReportWinningsRoll, got {}", count);
    }

    /// Java StepWinnings.rollWinnings:99-107: with a winner, the winning team is shown
    /// DialogWinningsReRollParameter and the step waits (no NEXT_STEP, no concession yet).
    #[test]
    fn a_winner_is_asked_to_keep_or_re_roll() {
        let mut game = make_game(2, 1);
        let out = StepWinnings::new().start(&mut game, &mut GameRng::new(3));
        assert!(matches!(out.action, StepAction::Continue));
        assert!(matches!(&out.prompt, Some(AgentPrompt::WinningsReRoll { team_id, .. }) if *team_id == game.team_home.id));
        assert!(matches!(game.dialog_parameter, Some(DialogParameter::WinningsReRoll(_))));
    }

    /// Java StepWinnings.executeStep:53-55 + rollWinnings:81-98: CLIENT_USE_RE_ROLL with a source
    /// rolls the winner again (one die) and leaves the loser's winnings as they were.
    #[test]
    fn a_re_roll_rolls_only_the_winner() {
        let mut game = make_game(1, 2);
        let mut step = StepWinnings::new();
        let mut rng = GameRng::new(5);
        step.start(&mut game, &mut rng);
        let home_before = game.game_result.home.winnings;
        let calls = rng.call_count;
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
        assert!(matches!(out.action, StepAction::NextStep));
        assert_eq!(rng.call_count, calls + 1, "one die, the winner's");
        assert_eq!(game.game_result.home.winnings, home_before);
        assert!(game.dialog_parameter.is_none());
    }

    /// Java: CLIENT_USE_RE_ROLL with no source keeps the roll: no die, NEXT_STEP.
    #[test]
    fn keeping_the_roll_rolls_nothing() {
        let mut game = make_game(2, 1);
        let mut step = StepWinnings::new();
        let mut rng = GameRng::new(5);
        step.start(&mut game, &mut rng);
        let before = (game.game_result.home.winnings, game.game_result.away.winnings, rng.call_count);
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert!(matches!(out.action, StepAction::NextStep));
        assert_eq!((game.game_result.home.winnings, game.game_result.away.winnings, rng.call_count), before);
    }
}
