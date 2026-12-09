/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerSetPreventSketching.
use std::sync::{Arc, Mutex};
use ffb_engine::replay_cache::ReplayCache;
use ffb_model::enums::NetCommandId;
use ffb_protocol::commands::client_command_set_prevent_sketching::ClientCommandSetPreventSketching;
use ffb_protocol::commands::server_command_set_prevent_sketching::ServerCommandSetPreventSketching;
use crate::model::received_command::SessionId;
use crate::net::replay_session_manager::ReplaySessionManager;

/// Java: `ServerCommandHandlerSetPreventSketching extends ServerCommandHandler`.
pub struct ServerCommandHandlerSetPreventSketching {
    replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    /// Java: `getServer().getReplayCache()`, the server's one cache.
    replay_cache: Arc<Mutex<ReplayCache>>,
}

impl ServerCommandHandlerSetPreventSketching {
    /// Java: `protected ServerCommandHandlerSetPreventSketching(FantasyFootballServer pServer)`
    pub fn new(replay_session_manager: Arc<Mutex<ReplaySessionManager>>, replay_cache: Arc<Mutex<ReplayCache>>) -> Self {
        Self { replay_session_manager, replay_cache }
    }

    /// Java: `getId()` — returns `NetCommandId.CLIENT_SET_PREVENT_SKETCHING`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientSetPreventSketching
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    pub fn handle_command(&self, session_id: SessionId, command: &ClientCommandSetPreventSketching) -> bool {
        let rsm = self.replay_session_manager.lock().unwrap();
        if rsm.has(session_id) && rsm.has_control(session_id) {
            let coach = command.get_coach().unwrap_or("");
            {
                // Java: `synchronized (replayState)`; the cache's mutex serialises it here.
                let mut cache = self.replay_cache.lock().unwrap();
                match cache.replay_state_mut(&rsm.replay_for_session(session_id)) {
                    Some(replay_state) => {
                        if command.is_prevent_sketching() {
                            replay_state.prevent_coach_from_sketching(coach);
                        } else {
                            replay_state.allow_coach_to_sketch(coach);
                        }
                    }
                    // Java :37 `synchronized (null)` throws: nothing is sent, and
                    // ServerCommunication.shutdown finds no ReplayState to shut down (:203-209,
                    // shutdownReplay's null check).
                    None => return true,
                }
            }
            // Java: the session and `otherSessions(session)`, each `sendToReplaySession`.
            let mut sessions: Vec<SessionId> = vec![session_id];
            sessions.extend(rsm.other_sessions(session_id));
            let json = ServerCommandSetPreventSketching::new(coach, command.is_prevent_sketching()).to_json_value().to_string();
            for s in sessions {
                rsm.send_to(s, &json);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_engine::replay_state::ReplayState;
    use tokio::sync::mpsc;

    type Rx = mpsc::UnboundedReceiver<String>;

    fn setup() -> (Arc<Mutex<ReplaySessionManager>>, Arc<Mutex<ReplayCache>>, Rx, Rx) {
        let rsm = Arc::new(Mutex::new(ReplaySessionManager::new()));
        let (tx1, rx1) = mpsc::unbounded_channel();
        let (tx2, rx2) = mpsc::unbounded_channel();
        {
            let mut r = rsm.lock().unwrap();
            r.add_session(1, "replay1".into(), "coach1".into());
            r.add_session(2, "replay1".into(), "coach2".into());
            r.register_sender(1, tx1);
            r.register_sender(2, tx2);
        }
        let cache = Arc::new(Mutex::new(ReplayCache::new()));
        cache.lock().unwrap().add(ReplayState::new("replay1"));
        (rsm, cache, rx1, rx2)
    }

    #[test]
    fn non_replay_session_is_a_noop() {
        let (rsm, cache, mut rx1, _rx2) = setup();
        let handler = ServerCommandHandlerSetPreventSketching::new(rsm, cache);
        assert!(handler.handle_command(9, &ClientCommandSetPreventSketching::with_fields("coach1", true)));
        assert!(rx1.try_recv().is_err());
    }

    /// Java :37 dereferences a missing ReplayState (NPE): nothing is sent.
    #[test]
    fn without_a_replay_state_nothing_is_sent() {
        let (rsm, _cache, mut rx1, _rx2) = setup();
        let handler = ServerCommandHandlerSetPreventSketching::new(rsm, Arc::new(Mutex::new(ReplayCache::new())));
        assert!(handler.handle_command(1, &ClientCommandSetPreventSketching::with_fields("coach2", true)));
        assert!(rx1.try_recv().is_err());
    }

    #[test]
    fn session_without_control_is_a_noop() {
        let (rsm, cache, mut rx1, _rx2) = setup();
        let handler = ServerCommandHandlerSetPreventSketching::new(rsm, cache.clone());
        assert!(handler.handle_command(2, &ClientCommandSetPreventSketching::with_fields("coach1", true)));
        assert!(!cache.lock().unwrap().replay_state("replay1").unwrap().is_coach_prevented_from_sketching("coach1"));
        assert!(rx1.try_recv().is_err());
    }

    /// The state in the server's ReplayCache changes and every replay session gets
    /// serverSetPreventSketching with the coach.
    #[test]
    fn controlling_session_prevents_sketching_and_tells_the_replay() {
        let (rsm, cache, mut rx1, mut rx2) = setup();
        let handler = ServerCommandHandlerSetPreventSketching::new(rsm, cache.clone());
        assert!(handler.handle_command(1, &ClientCommandSetPreventSketching::with_fields("coach2", true)));
        assert!(cache.lock().unwrap().replay_state("replay1").unwrap().is_coach_prevented_from_sketching("coach2"));
        let msg: serde_json::Value = serde_json::from_str(&rx1.try_recv().unwrap()).unwrap();
        assert_eq!(msg, serde_json::json!({"netCommandId": "serverSetPreventSketching", "coach": "coach2", "prevent": true}));
        assert_eq!(rx2.try_recv().unwrap(), msg.to_string());
    }

    #[test]
    fn allow_sketching_clears_prevention() {
        let (rsm, cache, _rx1, _rx2) = setup();
        cache.lock().unwrap().replay_state_mut("replay1").unwrap().prevent_coach_from_sketching("coach1");
        let handler = ServerCommandHandlerSetPreventSketching::new(rsm, cache.clone());
        handler.handle_command(1, &ClientCommandSetPreventSketching::with_fields("coach1", false));
        assert!(!cache.lock().unwrap().replay_state("replay1").unwrap().is_coach_prevented_from_sketching("coach1"));
    }
}
