//! 1:1 translation of `com.fumbbl.ffb.server.util.UtilServerTimer`.
//!
//! Java's `GameState.fTurnTimeStarted` is `Game::turn_time_started` here (see that field). The
//! callers pass `System.currentTimeMillis()`, as in Java ([`now_millis`]).

use ffb_model::model::game::Game;
use ffb_model::option::util_game_option::get_int_option;

pub struct UtilServerTimer;

/// Java `System.currentTimeMillis()`.
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl UtilServerTimer {
    /// Java: `startTurnTimer(GameState, long currentTimeMillis)` (UtilServerTimer.java:14-19).
    pub fn start_turn_timer(game: &mut Game, current_time_millis: i64) {
        if game.turn_time_started == 0 && game.is_turn_time_enabled() {
            game.turn_time_started = current_time_millis - game.turn_time;
        }
    }

    /// Java: `stopTurnTimer(GameState, long currentTimeMillis)` (UtilServerTimer.java:21-27).
    pub fn stop_turn_timer(game: &mut Game, current_time_millis: i64) {
        if game.turn_time_started > 0 && game.is_turn_time_enabled() {
            game.turn_time = current_time_millis - game.turn_time_started;
        }
        game.turn_time_started = 0;
    }

    /// Java: `syncTime(GameState, long currentTimeMillis)` (UtilServerTimer.java:29-45).
    pub fn sync_time(game: &mut Game, current_time_millis: i64) {
        let Some(started) = game.started.as_deref().and_then(ffb_model::util::java_json::parse_date_millis) else {
            return;
        };
        match game.finished.as_deref() {
            None => {
                game.game_time = current_time_millis - started;
                if game.turn_time_started > 0 && game.is_turn_time_enabled() {
                    game.turn_time = current_time_millis - game.turn_time_started;
                    let turn_time_option = get_int_option(game, "turntime");
                    // Upstream c095b1f71 + 4ad6592c1 (§U1.5 n20 / n21, u14head UtilServerTimer.java:34-40):
                    // the TIMEOUT_ALLOWED option (default true) gates only `timeoutPossible`.
                    if !game.timeout_possible
                        && turn_time_option > 0
                        && game.turn_time >= i64::from(turn_time_option) * 1000
                        && ffb_model::option::util_game_option::is_option_enabled(
                            game, ffb_model::option::game_option_id::TIMEOUT_ALLOWED)
                    {
                        game.timeout_possible = true;
                    }
                }
            }
            Some(finished) => {
                if let Some(finished) = ffb_model::util::java_json::parse_date_millis(finished) {
                    game.game_time = finished - started;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, TurnMode};
    use ffb_model::model::team::Team;
    use ffb_model::util::java_json::format_date_millis;

    fn game(started_at: Option<i64>, turn_mode: TurnMode) -> Game {
        let mut g = Game::new(Team::default(), Team::default(), Rules::Bb2025);
        g.started = started_at.map(format_date_millis);
        g.turn_mode = turn_mode;
        g
    }

    /// UtilServerTimer.java:14-19: started once, back-dated by the turn time already spent; not
    /// in a kick-off or before the game starts (Game.isTurnTimeEnabled, Game.java:491-494).
    #[test]
    fn start_turn_timer_back_dates_by_the_turn_time() {
        let mut g = game(Some(1_000), TurnMode::Regular);
        g.turn_time = 300;
        UtilServerTimer::start_turn_timer(&mut g, 10_000);
        assert_eq!(g.turn_time_started, 9_700);
        UtilServerTimer::start_turn_timer(&mut g, 20_000);
        assert_eq!(g.turn_time_started, 9_700, "already running");

        let mut kickoff = game(Some(1_000), TurnMode::Kickoff);
        UtilServerTimer::start_turn_timer(&mut kickoff, 10_000);
        assert_eq!(kickoff.turn_time_started, 0);
        let mut not_started = game(None, TurnMode::Regular);
        UtilServerTimer::start_turn_timer(&mut not_started, 10_000);
        assert_eq!(not_started.turn_time_started, 0);
    }

    /// UtilServerTimer.java:21-27: the elapsed time is kept and the timer always reset.
    #[test]
    fn stop_turn_timer_keeps_the_elapsed_time() {
        let mut g = game(Some(1_000), TurnMode::Blitz);
        g.turn_time_started = 9_000;
        UtilServerTimer::stop_turn_timer(&mut g, 12_500);
        assert_eq!((g.turn_time, g.turn_time_started), (3_500, 0));

        let mut kickoff = game(Some(1_000), TurnMode::Kickoff);
        kickoff.turn_time_started = 9_000;
        UtilServerTimer::stop_turn_timer(&mut kickoff, 12_500);
        assert_eq!((kickoff.turn_time, kickoff.turn_time_started), (0, 0));
    }

    /// UtilServerTimer.java:29-45: game time from the start (or to the finish), turn time from
    /// the timer, and a timeout becomes possible once the TURNTIME option's seconds are spent.
    #[test]
    fn sync_time_sets_the_clocks_and_the_timeout() {
        let mut g = game(Some(1_000), TurnMode::Regular);
        g.options.set("turntime", "4");
        g.turn_time_started = 5_000;
        UtilServerTimer::sync_time(&mut g, 8_000);
        assert_eq!((g.game_time, g.turn_time, g.timeout_possible), (7_000, 3_000, false));
        UtilServerTimer::sync_time(&mut g, 9_000);
        assert_eq!((g.turn_time, g.timeout_possible), (4_000, true));

        g.finished = Some(format_date_millis(61_000));
        UtilServerTimer::sync_time(&mut g, 99_000);
        assert_eq!(g.game_time, 60_000);

        let mut not_started = game(None, TurnMode::Regular);
        UtilServerTimer::sync_time(&mut not_started, 99_000);
        assert_eq!(not_started.game_time, 0);
    }

    /// §U1.5 option TIMEOUT_ALLOWED (upstream c095b1f71 / 4ad6592c1, u14head
    /// UtilServerTimer.java:34-40): set false, the turn timer still runs but no timeout becomes
    /// possible.
    #[test]
    fn timeouts_not_allowed_keep_the_timer_but_no_timeout() {
        let mut g = game(Some(1_000), TurnMode::Regular);
        g.options.set("turntime", "4");
        g.options.set("timeoutAllowed", "false");
        g.turn_time_started = 5_000;
        UtilServerTimer::sync_time(&mut g, 9_000);
        assert_eq!((g.turn_time, g.timeout_possible), (4_000, false));
    }
}
