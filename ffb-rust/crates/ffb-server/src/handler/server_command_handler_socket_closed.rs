/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerSocketClosed.
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ffb_engine::replay_cache::ReplayCache;
use ffb_engine::server_sketch_manager::ServerSketchManager;
use ffb_engine::util::util_server_timer::UtilServerTimer;
use ffb_model::enums::{GameStatus, NetCommandId};
use ffb_model::model::ClientMode;
use ffb_protocol::commands::server_command_leave::ServerCommandLeave;
use ffb_protocol::commands::server_command_remove_sketches::ServerCommandRemoveSketches;

use crate::game_cache::GameCache;
use crate::handler::server_command_handler_transfer_control::{send_replay_control_change, send_replay_prevent_sketching};
use crate::model::received_command::SessionId;
use crate::net::replay_session_manager::ReplaySessionManager;
use crate::net::session_manager::SessionManager;

/// What Java's handler does through the server that this handler does not hold: the caller
/// (`ServerCommandHandlerFactory`) carries them out, in this order.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SocketClosedEffects {
    /// Java `gameCache.queueDbUpdate(gameState, true)` after the game was set PAUSED.
    pub queue_db_update: Option<i64>,
    /// Java `getServer().getGameCache().closeGame(gameState.getId())`.
    pub close_game: Option<i64>,
}

/// Java: `ServerCommandHandlerSocketClosed`.
pub struct ServerCommandHandlerSocketClosed {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    sketch_manager: Arc<Mutex<ServerSketchManager>>,
    /// Java: `getServer().getReplayCache()`, the server's one cache.
    replay_cache: Arc<Mutex<ReplayCache>>,
}

impl ServerCommandHandlerSocketClosed {
    /// Java: `protected ServerCommandHandlerSocketClosed(FantasyFootballServer pServer)`.
    pub fn new(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
        sketch_manager: Arc<Mutex<ServerSketchManager>>,
        replay_cache: Arc<Mutex<ReplayCache>>,
    ) -> Self {
        Self { game_cache, session_manager, replay_session_manager, sketch_manager, replay_cache }
    }

    /// Java: `getId()` — returns `NetCommandId.INTERNAL_SERVER_SOCKET_CLOSED`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerSocketClosed
    }

    /// Java: `handleCommand(ReceivedCommand)` (returns true); the server-side effects are left
    /// to the caller, see `handle`.
    pub fn handle_command(&self, session_id: SessionId) -> bool {
        let _ = self.handle(session_id);
        true
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    pub fn handle(&self, session_id: SessionId) -> SocketClosedEffects {
        self.sketch_manager.lock().unwrap().remove_session(&session_id.to_string());
        let is_replay = self.replay_session_manager.lock().unwrap().has(session_id);
        if is_replay {
            self.close_replay_session(session_id);
            SocketClosedEffects::default()
        } else {
            self.close_game_session(session_id)
        }
    }

    /// Java: `closeGameSession(ReceivedCommand)`.
    pub fn close_game_session(&self, session_id: SessionId) -> SocketClosedEffects {
        let mut effects = SocketClosedEffects::default();
        // Java takes the game cache's game state after the session manager; the Rust server
        // locks the game cache first everywhere (the time task), so it is taken here first too.
        let mut gc = self.game_cache.lock().unwrap();
        let mut sm = self.session_manager.lock().unwrap();
        let coach = sm.get_coach_for_session(session_id).map(str::to_string);
        let mode = sm.get_mode_for_session(session_id);
        let game_id = sm.get_game_id_for_session(session_id);
        let is_admin = sm.is_session_admin(session_id);
        sm.remove_session(session_id);

        let sessions = sm.get_sessions_for_game_id(game_id);

        let Some(game_state) = gc.get_game_state_by_id_mut(game_id) else { return effects };

        let mut spectators = Vec::new();
        for &s in &sessions {
            if sm.get_mode_for_session(s) == Some(ClientMode::SPECTATOR) && !sm.is_session_admin(s) {
                if let Some(c) = sm.get_coach_for_session(s) {
                    spectators.push(c.to_string());
                }
            }
        }

        // Java: "stop timer whenever a player drops out".
        if mode == Some(ClientMode::PLAYER) {
            let now = current_time_millis();
            if let Some(game) = game_state.get_game_mut() {
                UtilServerTimer::sync_time(game, now);
                UtilServerTimer::stop_turn_timer(game, now);
            }
        }

        let home_session = sm.get_session_of_home_coach(game_id);
        let away_session = sm.get_session_of_away_coach(game_id);

        if game_state.get_status() == Some(GameStatus::Active) && (home_session.is_none() || away_session.is_none()) {
            game_state.set_status(GameStatus::Paused);
            effects.queue_db_update = Some(game_id);
            // Java `gameState.fetchChanges()` empties the queue of model changes waiting for
            // the DB; the Rust GameState keeps no such queue (it diffs against `synced`).
        }

        if !sessions.is_empty() {
            let hide_leave_command = mode == Some(ClientMode::SPECTATOR) && is_admin;
            if !hide_leave_command {
                // Java `ServerCommunication.sendLeave(sessions, coach, mode, spectators)`,
                // not logged in the game log.
                if let Some(mode) = mode {
                    let leave = ServerCommandLeave::new(coach.unwrap_or_default(), mode, spectators);
                    let text = leave.to_json_value().to_string();
                    // send(sessions, command, true): the DebugLog line, then the sends.
                    crate::util::server_game_sync::send_sessions_logged(game_state.debug_log.as_deref(), &sm, &sessions, &text);
                }
            }
        } else {
            effects.close_game = Some(game_state.get_id());
        }
        effects
    }

    /// Java: `closeReplaySession(ReceivedCommand)`.
    pub fn close_replay_session(&self, closing_session: SessionId) -> bool {
        let mut rsm = self.replay_session_manager.lock().unwrap();
        let mut replay_cache = self.replay_cache.lock().unwrap();
        let mut sketch_manager = self.sketch_manager.lock().unwrap();

        let replay_name = rsm.replay_name_for_session(closing_session);
        let sessions = rsm.other_sessions(closing_session);

        if replay_cache.replay_state(&replay_name).is_some() {
            if sessions.is_empty() {
                replay_cache.close_replay(&replay_name);
            } else {
                let closing_coach = rsm.coach(closing_session).unwrap_or_default();
                let sketch_ids: Vec<String> =
                    sketch_manager.get_sketches(&closing_session.to_string()).iter().map(|s| s.get_id().to_string()).collect();
                let mut joined_coaches = Vec::new();
                let remove = ServerCommandRemoveSketches::new(closing_coach.clone(), sketch_ids).to_json_value().to_string();
                for &session in &sessions {
                    joined_coaches.push(rsm.coach(session).unwrap_or_default());
                    rsm.send_to(session, &remove);
                }

                // Java `sendReplayLeave(sessions, coach, ClientMode.REPLAY, joinedCoaches)`.
                let leave = ServerCommandLeave::new(closing_coach, ClientMode::REPLAY, joined_coaches).to_json_value().to_string();
                for &session in &sessions {
                    rsm.send_to(session, &leave);
                }

                let replay_state = replay_cache.replay_state(&replay_name).expect("checked above");
                let future_controlling_coach = sessions
                    .iter()
                    .filter_map(|&s| rsm.coach(s))
                    .find(|c| !replay_state.is_coach_prevented_from_sketching(c))
                    .unwrap_or_else(|| rsm.coach(sessions[0]).unwrap_or_default());

                if rsm.transfer_control(closing_session, &future_controlling_coach) {
                    send_replay_control_change(&rsm, &replay_name, &future_controlling_coach);
                    if replay_state.is_coach_prevented_from_sketching(&future_controlling_coach) {
                        send_replay_prevent_sketching(&rsm, &replay_name, &future_controlling_coach, false);
                    }
                }
            }
            sketch_manager.remove_session(&closing_session.to_string());
        }

        rsm.remove_session(closing_session);
        true
    }
}

fn current_time_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_engine::replay_state::ReplayState;
    use tokio::sync::mpsc;

    struct Fixture {
        h: ServerCommandHandlerSocketClosed,
        gc: Arc<Mutex<GameCache>>,
        sm: Arc<Mutex<SessionManager>>,
        rsm: Arc<Mutex<ReplaySessionManager>>,
        sk: Arc<Mutex<ServerSketchManager>>,
        cache: Arc<Mutex<ReplayCache>>,
    }

    fn fixture() -> Fixture {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let rsm = Arc::new(Mutex::new(ReplaySessionManager::new()));
        let sk = Arc::new(Mutex::new(ServerSketchManager::new()));
        let cache = Arc::new(Mutex::new(ReplayCache::new()));
        let h = ServerCommandHandlerSocketClosed::new(gc.clone(), sm.clone(), rsm.clone(), sk.clone(), cache.clone());
        Fixture { h, gc, sm, rsm, sk, cache }
    }

    /// closeGameSession: the others get ServerCommandLeave (coach, mode, the non-admin spectators).
    #[test]
    fn close_game_session_removes_session_and_sends_leave() {
        let f = fixture();
        let game_id = f.gc.lock().unwrap().create_game_state();
        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        let (tx3, _rx3) = mpsc::unbounded_channel();
        {
            let mut guard = f.sm.lock().unwrap();
            guard.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            guard.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
            guard.add_session(3, game_id, "Watcher".into(), ClientMode::SPECTATOR, false, vec![], tx3);
        }
        assert_eq!(f.h.handle(1), SocketClosedEffects::default());
        assert_eq!(f.sm.lock().unwrap().get_game_id_for_session(1), 0);
        let value: serde_json::Value = serde_json::from_str(&rx2.try_recv().expect("leave")).unwrap();
        let expected = ServerCommandLeave::new("Home", ClientMode::PLAYER, vec!["Watcher".to_string()]).to_json_value();
        assert_eq!(value, expected);
    }

    /// An ACTIVE game that loses a coach is PAUSED and its state queued for the DB.
    #[test]
    fn an_active_game_losing_a_coach_is_paused() {
        let f = fixture();
        let game_id = f.gc.lock().unwrap().create_game_state();
        f.gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().set_status(GameStatus::Active);
        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        {
            let mut guard = f.sm.lock().unwrap();
            guard.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            guard.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
        }
        let effects = f.h.handle(2);
        assert_eq!(effects, SocketClosedEffects { queue_db_update: Some(game_id), close_game: None });
        assert_eq!(f.gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_status(), Some(GameStatus::Paused));
    }

    /// The last session gone: Java closes the game.
    #[test]
    fn the_last_session_closes_the_game() {
        let f = fixture();
        let game_id = f.gc.lock().unwrap().create_game_state();
        let (tx, _rx) = mpsc::unbounded_channel();
        f.sm.lock().unwrap().add_session(1, game_id, "Solo".into(), ClientMode::PLAYER, true, vec![], tx);
        assert_eq!(f.h.handle(1), SocketClosedEffects { queue_db_update: None, close_game: Some(game_id) });
        assert!(f.sm.lock().unwrap().get_sessions_for_game_id(game_id).is_empty());
    }

    /// An admin spectator leaves without a leave command.
    #[test]
    fn an_admin_spectator_leaves_silently() {
        let f = fixture();
        let game_id = f.gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        {
            let mut guard = f.sm.lock().unwrap();
            guard.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            guard.add_session(2, game_id, "Admin".into(), ClientMode::SPECTATOR, false, vec!["ADMIN".into()], tx2);
        }
        f.h.handle(2);
        assert!(rx1.try_recv().is_err());
    }

    fn replay_fixture(prevented: Option<&str>) -> (Fixture, mpsc::UnboundedReceiver<String>, mpsc::UnboundedReceiver<String>) {
        let f = fixture();
        let (tx2, rx2) = mpsc::unbounded_channel();
        let (tx3, rx3) = mpsc::unbounded_channel();
        {
            let mut guard = f.rsm.lock().unwrap();
            guard.add_session(1, "replay1".into(), "Coach1".into());
            guard.add_session(2, "replay1".into(), "Coach2".into());
            guard.add_session(3, "replay1".into(), "Coach3".into());
            guard.register_sender(2, tx2);
            guard.register_sender(3, tx3);
        }
        let mut state = ReplayState::new("replay1");
        if let Some(coach) = prevented {
            state.prevent_coach_from_sketching(coach);
        }
        f.cache.lock().unwrap().add(state);
        f.sk.lock().unwrap().add_sketch("1", ffb_engine::server_sketch_manager::Sketch::new("s1"));
        (f, rx2, rx3)
    }

    fn drain(rx: &mut mpsc::UnboundedReceiver<String>) -> Vec<serde_json::Value> {
        std::iter::from_fn(|| rx.try_recv().ok()).map(|t| serde_json::from_str(&t).unwrap()).collect()
    }

    /// closeReplaySession: the others get the closing coach's sketches removed and a leave, and
    /// control goes to the first coach not prevented from sketching.
    #[test]
    fn close_replay_session_tells_the_others_and_hands_over_control() {
        let (f, mut rx2, mut rx3) = replay_fixture(None);
        f.h.handle(1);
        assert!(!f.rsm.lock().unwrap().has(1));
        let (two, three) = {
            let rsm = f.rsm.lock().unwrap();
            (rsm.has_control(2), rsm.has_control(3))
        };
        assert!(two ^ three);
        let controller = if two { "Coach2" } else { "Coach3" };
        let msgs = drain(&mut rx2);
        let ids: Vec<&str> = msgs.iter().map(|m| m["netCommandId"].as_str().unwrap()).collect();
        assert_eq!(ids, ["serverRemoveSketches", "serverLeave", "serverReplayControl"]);
        assert_eq!(msgs[0]["coach"], "Coach1");
        // Java's handleCommand removes the closing session's sketches before
        // closeReplaySession reads them, so the list is empty and `ids` left out.
        assert!(msgs[0].get("ids").is_none());
        assert_eq!(msgs[1]["coach"], "Coach1");
        assert_eq!(msgs[2]["coach"], controller);
        assert_eq!(drain(&mut rx3).len(), 3);
        assert_eq!(f.sk.lock().unwrap().get_sketches("1").len(), 0);
    }

    #[test]
    fn control_skips_a_coach_prevented_from_sketching() {
        let (f, mut rx2, _rx3) = replay_fixture(Some("Coach2"));
        f.h.handle(1);
        assert!(f.rsm.lock().unwrap().has_control(3));
        let msgs = drain(&mut rx2);
        assert_eq!(msgs.last().unwrap()["coach"], "Coach3");
    }

    /// The last replay session gone: the replay is closed in the cache.
    #[test]
    fn the_last_replay_session_closes_the_replay() {
        let f = fixture();
        f.rsm.lock().unwrap().add_session(1, "replay1".into(), "Coach1".into());
        f.cache.lock().unwrap().add(ReplayState::new("replay1"));
        f.h.handle(1);
        assert!(!f.rsm.lock().unwrap().has(1));
        assert!(f.cache.lock().unwrap().replay_state("replay1").is_none());
    }

    #[test]
    fn handle_removes_the_sketches_of_any_session() {
        let f = fixture();
        let game_id = f.gc.lock().unwrap().create_game_state();
        let (tx, _rx) = mpsc::unbounded_channel();
        f.sm.lock().unwrap().add_session(5, game_id, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        f.sk.lock().unwrap().add_sketch("5", ffb_engine::server_sketch_manager::Sketch::new("s"));
        f.h.handle(5);
        assert_eq!(f.sk.lock().unwrap().get_sketches("5").len(), 0);
    }
}
