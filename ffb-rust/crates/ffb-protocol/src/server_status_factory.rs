use crate::server_status::ServerStatus;

/// 1:1 translation of com.fumbbl.ffb.factory.ServerStatusFactory (beside `ServerStatus`, an
/// ffb-protocol type here).
pub struct ServerStatusFactory;

impl Default for ServerStatusFactory {
    fn default() -> Self { Self }
}

const ALL: [ServerStatus; 8] = [
    ServerStatus::ErrorUnknownCoach,
    ServerStatus::ErrorWrongPassword,
    ServerStatus::ErrorGameInUse,
    ServerStatus::ErrorNotYourTeam,
    ServerStatus::ErrorUnknownGameId,
    ServerStatus::ErrorSameTeam,
    ServerStatus::FumbblError,
    ServerStatus::ReplayUnavailable,
];

impl ServerStatusFactory {
    /// Java `forName` (:18-25): the status whose `getName()` equals the name, ignoring case.
    pub fn for_name(&self, name: &str) -> Option<ServerStatus> {
        ALL.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name))
    }

    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ServerStatusFactory.forName :18-25.
    #[test]
    fn for_name_ignores_case() {
        assert_eq!(ServerStatusFactory.for_name("wrong password"), Some(ServerStatus::ErrorWrongPassword));
        assert_eq!(ServerStatusFactory.for_name("Replay Unavailable"), Some(ServerStatus::ReplayUnavailable));
        assert_eq!(ServerStatusFactory.for_name("nope"), None);
    }
}
