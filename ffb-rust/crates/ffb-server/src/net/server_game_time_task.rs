/// 1:1 translation of com.fumbbl.ffb.server.net.ServerGameTimeTask.
///
/// Java: a `TimerTask` run every second (`FantasyFootballServer.start()`:
/// `scheduleAtFixedRate(new ServerGameTimeTask(this), 0, 1000)`) that syncs
/// each game's clock, broadcasts the current time, and re-syncs the game
/// model if the timeout-possible flag flipped.
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use ffb_engine::util::util_server_timer::UtilServerTimer;
use crate::game_cache::GameCache;
use crate::net::session_manager::SessionManager;

pub struct ServerGameTimeTask {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
}

impl ServerGameTimeTask {
    /// Java: `ServerGameTimeTask(FantasyFootballServer server)`.
    pub fn new(game_cache: Arc<Mutex<GameCache>>, session_manager: Arc<Mutex<SessionManager>>) -> Self {
        Self { game_cache, session_manager }
    }

    /// Java:
    /// ```java
    /// public void run() {
    ///     try {
    ///         long currentTimeMillis = System.currentTimeMillis();
    ///         for (GameState gameState : fServer.getGameCache().allGameStates()) {
    ///             Game game = gameState.getGame();
    ///             boolean timeoutPossible = game.isTimeoutPossible();
    ///             UtilServerTimer.syncTime(gameState, currentTimeMillis);
    ///             fServer.getCommunication().sendGameTime(gameState);
    ///             if (timeoutPossible != game.isTimeoutPossible()) {
    ///                 UtilServerGame.syncGameModel(gameState, null, null, SoundId.WHISTLE);
    ///             }
    ///         }
    ///     } catch (Exception anyException) {
    ///         getServer().getDebugLog().logWithOutGameId(anyException);
    ///         System.exit(99);
    ///     }
    /// }
    /// ```
    pub fn run(&self) {
        let now = current_time_millis();
        Self::tick(&self.game_cache, &self.session_manager, now);
    }

    /// Per-tick logic extracted out of `run()` so it's testable without a
    /// `tokio::time::interval` loop, per project convention for TimerTask ports.
    fn tick(game_cache: &Arc<Mutex<GameCache>>, session_manager: &Arc<Mutex<SessionManager>>, now: i64) {
        let game_ids = { game_cache.lock().unwrap().all_game_ids() };
        for game_id in game_ids {
            let timeout_possible_before = {
                let gc = game_cache.lock().unwrap();
                gc.get_game_state_by_id(game_id)
                    .and_then(|gs| gs.get_game())
                    .map(|g| g.timeout_possible)
            };

            // Java: `UtilServerTimer.syncTime(gameState, currentTimeMillis)`.
            {
                let mut gc = game_cache.lock().unwrap();
                if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
                    if let Some(game) = gs.get_game_mut() {
                        UtilServerTimer::sync_time(game, now);
                    }
                    record_timeout_possible(gs, timeout_possible_before);
                }
            }

            // Java: `fServer.getCommunication().sendGameTime(gameState)` — broadcasts
            // `ServerCommandGameTime(game.getGameTime(), game.getTurnTime())` to every
            // session in the game.
            let times = {
                let gc = game_cache.lock().unwrap();
                gc.get_game_state_by_id(game_id)
                    .and_then(|gs| gs.get_game())
                    .map(|g| (g.game_time, g.turn_time))
                    .unwrap_or((0, 0))
            };
            let message = ffb_protocol::commands::server_command_game_time::ServerCommandGameTime::new(times.0, times.1)
                .to_json_value()
                .to_string();
            session_manager.lock().unwrap().send_all(game_id, &message);

            let timeout_possible_after = {
                let gc = game_cache.lock().unwrap();
                gc.get_game_state_by_id(game_id)
                    .and_then(|gs| gs.get_game())
                    .map(|g| g.timeout_possible)
            };

            if timeout_possible_before != timeout_possible_after {
                // Java :34 `UtilServerGame.syncGameModel(gameState, null, null, SoundId.WHISTLE)`:
                // the sync carries the whistle (the model sync's `sound`).
                let mut gc = game_cache.lock().unwrap();
                if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
                    if let Some(game) = gs.get_game_mut() {
                        game.step_sound = Some(ffb_model::model::SoundId::WHISTLE);
                    }
                    crate::util::server_game_sync::sync_game(gs, session_manager);
                }
            }
        }
    }
}

/// Harness (tape, R6.1a): the timer made a timeout possible -- a change to the game no client
/// command makes, so the tape carries it as an event line (`TapeRecorder::record_event`) with
/// the state before it. syncTime changes nothing else the state hash covers (UtilServerTimer
/// :36-38), so that state is the present one with the flag still down.
fn record_timeout_possible(gs: &mut crate::game_state::GameState, before: Option<bool>) {
    if gs.tape.is_none() || before != Some(false) {
        return;
    }
    let Some(game) = gs.get_game_mut() else { return };
    if !game.timeout_possible {
        return;
    }
    game.timeout_possible = false;
    let hash = ffb_model::util::state_hash::state_hash(game);
    game.timeout_possible = true;
    let dice = gs.driver.as_ref().map_or(0, |d| d.rng.call_count);
    if let Some(tape) = gs.tape.as_mut() {
        tape.record_event("timeoutPossible", &hash, dice);
    }
}

fn current_time_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::team::Team;

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "coach".into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0,
            bloodweiser_kegs: 0,
            riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    #[test]
    fn run_with_no_games_does_not_panic() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let task = ServerGameTimeTask::new(gc, sm);
        task.run();
    }

    #[test]
    fn tick_broadcasts_game_time_to_all_sessions_in_game() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));

        let game_id = {
            let mut cache = gc.lock().unwrap();
            let id = cache.create_game_state();
            let gs = cache.get_game_state_by_id_mut(id).unwrap();
            gs.start_game(empty_team("home"), empty_team("away"), Rules::Bb2025, 1);
            id
        };

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(
            1,
            game_id,
            "Coach".into(),
            ffb_model::model::ClientMode::PLAYER,
            true,
            vec![],
            tx,
        );

        ServerGameTimeTask::tick(&gc, &sm, 1_000);

        let msg = rx.try_recv().expect("expected a serverGameTime broadcast");
        let value: serde_json::Value = serde_json::from_str(&msg).unwrap();
        assert_eq!(value["netCommandId"], "serverGameTime");
    }

    /// ServerGameTimeTask.run -> UtilServerTimer.syncTime -> sendGameTime: the broadcast
    /// carries the game time synced from the start date.
    #[test]
    fn tick_syncs_the_game_clock_before_broadcasting() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let game_id = {
            let mut cache = gc.lock().unwrap();
            let id = cache.create_game_state();
            let gs = cache.get_game_state_by_id_mut(id).unwrap();
            gs.start_game(empty_team("home"), empty_team("away"), Rules::Bb2025, 1);
            gs.get_game_mut().unwrap().started = Some(ffb_model::util::java_json::format_date_millis(1_000));
            id
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Coach".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], tx);

        ServerGameTimeTask::tick(&gc, &sm, 61_000);

        let value: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(value["gameTime"], 60_000);
    }

    /// ServerGameTimeTask.java:25-31: when syncTime makes a timeout possible, the game model is
    /// synced to the clients after the game time.
    #[test]
    fn tick_syncs_the_model_when_a_timeout_becomes_possible() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let game_id = {
            let mut cache = gc.lock().unwrap();
            let id = cache.create_game_state();
            let gs = cache.get_game_state_by_id_mut(id).unwrap();
            gs.start_game(empty_team("home"), empty_team("away"), Rules::Bb2025, 1);
            let g = gs.get_game_mut().unwrap();
            g.started = Some(ffb_model::util::java_json::format_date_millis(1_000));
            g.turn_mode = ffb_model::enums::TurnMode::Regular;
            g.options.set("turntime", "2");
            g.turn_time_started = 5_000;
            id
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Coach".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], tx);
        // The clients hold the game already (the first sync sends it whole).
        crate::util::server_game_sync::sync_game(gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap(), &sm);
        while rx.try_recv().is_ok() {}
        {
            // That sync ran the clock on the wall time; back to the test's clock.
            let mut cache = gc.lock().unwrap();
            let g = cache.get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap();
            g.timeout_possible = false;
            g.turn_time_started = 5_000;
        }

        ServerGameTimeTask::tick(&gc, &sm, 8_000);

        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_game().unwrap().timeout_possible);
        let first: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(first["netCommandId"], "serverGameTime");
        // Java ServerGameTimeTask :34: the sync carries SoundId.WHISTLE.
        let mut syncs = Vec::new();
        while let Ok(m) = rx.try_recv() { syncs.push(m); }
        assert!(!syncs.is_empty(), "a model sync follows the game time");
        assert!(syncs.iter().any(|m| m.contains("\"sound\":\"whistle\"")), "{syncs:?}");
    }

    /// ServerGameTimeTask :25-30 / UtilServerTimer.syncTime :36-38 on a taped game: the timer's
    /// timeoutPossible goes on the tape as an event line carrying the state before it, which both
    /// replays apply (tape.rs `apply_event`, TapeReplay.applyEvent). cert36 s1324157: the machine
    /// slept mid-turn, the live timer raised the flag, the tape did not say so and both replays
    /// stopped at the next command.
    #[test]
    fn a_timeout_made_possible_by_the_timer_goes_on_the_tape() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let dir = std::env::temp_dir().join(format!("ffb_tape_timer_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let game_id = {
            let mut cache = gc.lock().unwrap();
            let id = cache.create_game_state();
            let gs = cache.get_game_state_by_id_mut(id).unwrap();
            gs.start_game(empty_team("home"), empty_team("away"), Rules::Bb2025, 1);
            let g = gs.get_game_mut().unwrap();
            g.started = Some(ffb_model::util::java_json::format_date_millis(1_000));
            g.turn_mode = ffb_model::enums::TurnMode::Regular;
            g.options.set("turntime", "2");
            g.turn_time_started = 5_000;
            g.timeout_possible = false;
            let (recorder, _source) = crate::tape::TapeRecorder::start(dir.clone(), 1, None).unwrap();
            gs.tape = Some(recorder);
            id
        };
        let before = ffb_model::util::state_hash::state_hash(
            gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_game().unwrap());

        ServerGameTimeTask::tick(&gc, &sm, 8_000);
        // the flag is up now; a second tick records nothing more
        ServerGameTimeTask::tick(&gc, &sm, 9_000);

        drop(gc);
        let text = std::fs::read_to_string(dir.join("commands.jsonl")).unwrap();
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 1, "{text}");
        assert_eq!(lines[0]["event"], "timeoutPossible");
        assert_eq!(lines[0]["hash"], before.as_str());
        assert_eq!(lines[0]["n"], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tick_with_unstarted_game_does_not_panic() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        // create_game_state() alone leaves `driver` as None (game not started).
        gc.lock().unwrap().create_game_state();
        // Should not panic even though `get_game()` returns None for this slot.
        ServerGameTimeTask::tick(&gc, &sm, 1_000);
    }
}
