/// 1:1 translation of com.fumbbl.ffb.server.SessionMode.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionMode {
    HOME,
    AWAY,
    SPEC,
    ADMIN,
    DEV,
}

impl SessionMode {
    /// Java `name()`.
    pub fn name(self) -> &'static str {
        match self {
            SessionMode::HOME => "HOME",
            SessionMode::AWAY => "AWAY",
            SessionMode::SPEC => "SPEC",
            SessionMode::ADMIN => "ADMIN",
            SessionMode::DEV => "DEV",
        }
    }

    /// Java `valueOf(String)`.
    pub fn value_of(name: &str) -> Option<Self> {
        [SessionMode::HOME, SessionMode::AWAY, SessionMode::SPEC, SessionMode::ADMIN, SessionMode::DEV]
            .into_iter()
            .find(|m| m.name() == name)
    }
}
