/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerTransferControl.
use std::sync::{Arc, Mutex};
use ffb_engine::replay_cache::ReplayCache;
use ffb_model::enums::NetCommandId;
use ffb_protocol::commands::client_command_transfer_replay_control::ClientCommandTransferReplayControl;
use ffb_protocol::commands::server_command_replay_control::ServerCommandReplayControl;
use ffb_protocol::commands::server_command_set_prevent_sketching::ServerCommandSetPreventSketching;
use crate::model::received_command::SessionId;
use crate::net::replay_session_manager::ReplaySessionManager;

/// Java: `ServerCommandHandlerTransferControl extends ServerCommandHandler`.
pub struct ServerCommandHandlerTransferControl {
    replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    /// Java: `getServer().getReplayCache()`, the server's one cache.
    replay_cache: Arc<Mutex<ReplayCache>>,
}

impl ServerCommandHandlerTransferControl {
    /// Java: `protected ServerCommandHandlerTransferControl(FantasyFootballServer pServer)`
    pub fn new(replay_session_manager: Arc<Mutex<ReplaySessionManager>>, replay_cache: Arc<Mutex<ReplayCache>>) -> Self {
        Self { replay_session_manager, replay_cache }
    }

    /// Java: `getId()` — returns `NetCommandId.CLIENT_TRANSFER_REPLAY_CONTROL`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientTransferReplayControl
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    pub fn handle_command(&self, session_id: SessionId, command: &ClientCommandTransferReplayControl) -> bool {
        // Java: `StringTool.isProvided(command.getCoach())`.
        let Some(coach) = command.get_coach().filter(|c| !c.is_empty()) else { return true };
        let mut rsm = self.replay_session_manager.lock().unwrap();
        if rsm.transfer_control(session_id, coach) {
            let replay_name = rsm.replay_name_for_session(session_id);
            let cache = self.replay_cache.lock().unwrap();
            // Java dereferences the state unchecked (an NPE without one).
            if let Some(replay_state) = cache.replay_state(&replay_name) {
                send_replay_control_change(&rsm, replay_state.get_name(), coach);
                if replay_state.is_coach_prevented_from_sketching(coach) {
                    send_replay_prevent_sketching(&rsm, replay_state.get_name(), coach, false);
                }
            }
        }
        true
    }
}

/// Java `ServerCommunication.sendReplayControlChange(replayState, coach)`.
pub fn send_replay_control_change(rsm: &ReplaySessionManager, replay_name: &str, coach: &str) {
    rsm.send_all_sessions(replay_name, &ServerCommandReplayControl::new(coach).to_json_value().to_string());
}

/// Java `ServerCommunication.sendReplayPreventSketching(replayState, coach, preventSketching)`.
pub fn send_replay_prevent_sketching(rsm: &ReplaySessionManager, replay_name: &str, coach: &str, prevent_sketching: bool) {
    let command = ServerCommandSetPreventSketching::new(coach, prevent_sketching);
    rsm.send_all_sessions(replay_name, &command.to_json_value().to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_engine::replay_state::ReplayState;
    use tokio::sync::mpsc;

    type Rx = mpsc::UnboundedReceiver<String>;

    /// Two coaches in "replay1", session 1 (joined first) in control.
    fn setup(state: Option<ReplayState>) -> (Arc<Mutex<ReplaySessionManager>>, Arc<Mutex<ReplayCache>>, Rx, Rx) {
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
        if let Some(state) = state {
            cache.lock().unwrap().add(state);
        }
        (rsm, cache, rx1, rx2)
    }

    #[test]
    fn missing_coach_is_a_noop() {
        let (rsm, cache, mut rx1, _rx2) = setup(Some(ReplayState::new("replay1")));
        let handler = ServerCommandHandlerTransferControl::new(rsm, cache);
        assert!(handler.handle_command(1, &ClientCommandTransferReplayControl::new()));
        assert!(rx1.try_recv().is_err());
    }

    /// sendReplayControlChange goes to every session of the replay (sendAllSessions(ReplayState)).
    #[test]
    fn successful_transfer_broadcasts_control_change_to_the_replay_sessions() {
        let (rsm, cache, mut rx1, mut rx2) = setup(Some(ReplayState::new("replay1")));
        let handler = ServerCommandHandlerTransferControl::new(rsm.clone(), cache);
        assert!(handler.handle_command(1, &ClientCommandTransferReplayControl::with_coach("coach2")));
        assert!(rsm.lock().unwrap().has_control(2));
        let expected = r#"{"netCommandId":"serverReplayControl","coach":"coach2"}"#;
        let msg1: serde_json::Value = serde_json::from_str(&rx1.try_recv().unwrap()).unwrap();
        assert_eq!(msg1, serde_json::from_str::<serde_json::Value>(expected).unwrap());
        assert_eq!(rx2.try_recv().unwrap(), msg1.to_string());
    }

    #[test]
    fn transfer_to_prevented_coach_also_allows_sketching() {
        let mut state = ReplayState::new("replay1");
        state.prevent_coach_from_sketching("coach2");
        let (rsm, cache, mut rx1, _rx2) = setup(Some(state));
        let handler = ServerCommandHandlerTransferControl::new(rsm, cache);
        handler.handle_command(1, &ClientCommandTransferReplayControl::with_coach("coach2"));
        let _control = rx1.try_recv().unwrap();
        let sketch: serde_json::Value = serde_json::from_str(&rx1.try_recv().unwrap()).unwrap();
        assert_eq!(sketch["netCommandId"], "serverSetPreventSketching");
        assert_eq!(sketch["coach"], "coach2");
        assert_eq!(sketch["prevent"], false);
    }

    #[test]
    fn transfer_failure_sends_nothing() {
        let (rsm, cache, mut rx1, _rx2) = setup(Some(ReplayState::new("replay1")));
        let handler = ServerCommandHandlerTransferControl::new(rsm, cache);
        assert!(handler.handle_command(1, &ClientCommandTransferReplayControl::with_coach("nobody")));
        assert!(rx1.try_recv().is_err());
    }
}
