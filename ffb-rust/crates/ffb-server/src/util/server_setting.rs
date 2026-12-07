//! FINISH_BACKLOG R5.6e: one place that answers Java's `getProperty(IServerProperty.X)` for the
//! settings the Rust server used to take only from `FFB_*` environment variables.
//!
//! Java reads every server setting from the properties `main` loaded (the ini file, then the
//! `-override` file; `FantasyFootballServer.main` :296-324) and nothing else. The Rust server
//! reads the same keys from the same files (`main.rs`). Its `FFB_*` variables stay as a
//! further override on top, set by the test scripts: a non-empty variable wins over the file,
//! in the way Java's `-override` file wins over the ini.

use std::collections::HashMap;

/// The setting for Java key `java_key`: the environment variable `env_key` when it is set and
/// not empty, else the property loaded from the ini / override file, else `None`.
pub fn setting(properties: &HashMap<String, String>, java_key: &str, env_key: &str) -> Option<String> {
    setting_with(properties, java_key, std::env::var(env_key).ok())
}

/// `setting` with the environment value passed in (testable without touching the process
/// environment).
pub fn setting_with(properties: &HashMap<String, String>, java_key: &str, env_value: Option<String>) -> Option<String> {
    env_value.filter(|v| !v.is_empty()).or_else(|| properties.get(java_key).cloned())
}

/// A millisecond setting: Java parses the property as a number (`Long.parseLong` /
/// `Integer.parseInt`) and schedules its timer only when it is above 0.
pub fn period_ms(properties: &HashMap<String, String>, java_key: &str, env_key: &str) -> Option<u64> {
    setting(properties, java_key, env_key).and_then(|v| v.trim().parse::<u64>().ok()).filter(|&v| v > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> HashMap<String, String> {
        let mut p = HashMap::new();
        p.insert("db.url".to_string(), "jdbc:mysql://127.0.0.1:3306/ffblive".to_string());
        p.insert("timer.dbKeepAlive".to_string(), "60000".to_string());
        p.insert("timer.networkEntropy".to_string(), "0".to_string());
        p
    }

    /// Java `getProperty(IServerProperty.DB_URL)` (FantasyFootballServer.start :162-165): the
    /// value of the loaded server.ini; an `FFB_*` variable overrides it, an empty one does not.
    #[test]
    fn the_ini_value_answers_unless_an_environment_override_is_set() {
        let p = props();
        assert_eq!(setting_with(&p, "db.url", None).as_deref(), Some("jdbc:mysql://127.0.0.1:3306/ffblive"));
        assert_eq!(setting_with(&p, "db.url", Some("jdbc:mysql://other/db".into())).as_deref(), Some("jdbc:mysql://other/db"));
        assert_eq!(setting_with(&p, "db.url", Some(String::new())).as_deref(), Some("jdbc:mysql://127.0.0.1:3306/ffblive"));
        assert_eq!(setting_with(&p, "db.user", None), None);
    }

    /// Java start (:221-235): a timer is scheduled only for a period above 0.
    #[test]
    fn a_timer_period_counts_only_above_zero() {
        let p = props();
        assert_eq!(period_ms(&p, "timer.dbKeepAlive", "FFB_TEST_UNSET_KEEP_ALIVE_R56E"), Some(60000));
        assert_eq!(period_ms(&p, "timer.networkEntropy", "FFB_TEST_UNSET_ENTROPY_R56E"), None);
        assert_eq!(period_ms(&p, "timer.sessionTimeoutSchedule", "FFB_TEST_UNSET_SCHEDULE_R56E"), None);
    }
}
