/// 1:1 translation of `com.fumbbl.ffb.server.ReplayState`.
use std::collections::HashSet;

pub struct ReplayState {
    name: String,
    command_nr: i32,
    speed: i32,
    running: bool,
    forward: bool,
    coaches_prevented_from_sketching: HashSet<String>,
}

impl ReplayState {
    pub fn new(name: &str) -> Self {
        ReplayState {
            name: name.to_string(),
            command_nr: 0,
            speed: 0,
            running: false,
            forward: false,
            coaches_prevented_from_sketching: HashSet::new(),
        }
    }

    /// Java: `handleCommand(ReceivedCommand)` — only CLIENT_REPLAY_STATUS changes the state
    /// (commandNr, speed, running, forward; skip is not kept).
    pub fn handle_command(&mut self, command: &ffb_protocol::commands::any_client_command::AnyClientCommand) {
        if let ffb_protocol::commands::any_client_command::AnyClientCommand::ClientReplayStatus(status) = command {
            self.command_nr = status.get_command_nr();
            self.speed = status.get_speed();
            self.running = status.is_running();
            self.forward = status.is_forward();
        }
    }

    pub fn get_name(&self) -> &str {
        &self.name
    }

    pub fn get_command_nr(&self) -> i32 {
        self.command_nr
    }

    pub fn get_speed(&self) -> i32 {
        self.speed
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn is_forward(&self) -> bool {
        self.forward
    }

    pub fn prevent_coach_from_sketching(&mut self, coach: &str) {
        self.coaches_prevented_from_sketching.insert(coach.to_string());
    }

    pub fn allow_coach_to_sketch(&mut self, coach: &str) {
        self.coaches_prevented_from_sketching.remove(coach);
    }

    pub fn is_coach_prevented_from_sketching(&self, coach: &str) -> bool {
        self.coaches_prevented_from_sketching.contains(coach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_stores_name_and_defaults() {
        let rs = ReplayState::new("my-replay");
        assert_eq!(rs.get_name(), "my-replay");
        assert_eq!(rs.get_command_nr(), 0);
        assert_eq!(rs.get_speed(), 0);
        assert!(!rs.is_running());
        assert!(!rs.is_forward());
    }

    #[test]
    fn prevent_and_allow_coach_sketching() {
        let mut rs = ReplayState::new("r");
        rs.prevent_coach_from_sketching("coachA");
        assert!(rs.is_coach_prevented_from_sketching("coachA"));
        assert!(!rs.is_coach_prevented_from_sketching("coachB"));
        rs.allow_coach_to_sketch("coachA");
        assert!(!rs.is_coach_prevented_from_sketching("coachA"));
    }

    #[test]
    fn multiple_coaches_tracked_independently() {
        let mut rs = ReplayState::new("r");
        rs.prevent_coach_from_sketching("c1");
        rs.prevent_coach_from_sketching("c2");
        rs.allow_coach_to_sketch("c1");
        assert!(!rs.is_coach_prevented_from_sketching("c1"));
        assert!(rs.is_coach_prevented_from_sketching("c2"));
    }

    #[test]
    fn allow_not_prevented_coach_is_noop() {
        let mut rs = ReplayState::new("r");
        // Allowing a coach that was never prevented should not panic.
        rs.allow_coach_to_sketch("ghost");
        assert!(!rs.is_coach_prevented_from_sketching("ghost"));
    }

    #[test]
    fn prevent_same_coach_twice_is_idempotent() {
        let mut rs = ReplayState::new("r");
        rs.prevent_coach_from_sketching("dup");
        rs.prevent_coach_from_sketching("dup");
        assert!(rs.is_coach_prevented_from_sketching("dup"));
        // Allow once should remove.
        rs.allow_coach_to_sketch("dup");
        assert!(!rs.is_coach_prevented_from_sketching("dup"));
    }

    #[test]
    fn unknown_coach_is_not_prevented() {
        let rs = ReplayState::new("r");
        assert!(!rs.is_coach_prevented_from_sketching("nobody"));
    }

    /// ReplayState.java handleCommand: CLIENT_REPLAY_STATUS copies commandNr, speed, running,
    /// forward; any other command changes nothing.
    #[test]
    fn replay_status_updates_the_state() {
        use ffb_protocol::commands::any_client_command::AnyClientCommand;
        use ffb_protocol::commands::client_command_replay_status::ClientCommandReplayStatus;
        let mut rs = ReplayState::new("r");
        rs.handle_command(&AnyClientCommand::ClientReplayStatus(ClientCommandReplayStatus::with_params(12, 3, true, true, true)));
        assert_eq!((rs.get_command_nr(), rs.get_speed(), rs.is_running(), rs.is_forward()), (12, 3, true, true));
        rs.handle_command(&AnyClientCommand::ClientPing(Default::default()));
        assert_eq!(rs.get_command_nr(), 12);
    }

    #[test]
    fn name_preserved_exactly() {
        let name = "test-replay-2025";
        let rs = ReplayState::new(name);
        assert_eq!(rs.get_name(), name);
    }
}
