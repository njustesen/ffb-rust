//! 1:1 translation of com.fumbbl.ffb.server.ServerUrlProperty: a server URL is a path key, read
//! with its base and port keys from the server properties (`url(Properties)`).

use std::collections::HashMap;

use ffb_engine::i_server_property::IServerProperty;

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerUrlProperty {
    ADMIN_URL_BACKUP,
    ADMIN_URL_BLOCK,
    ADMIN_URL_CACHE,
    ADMIN_URL_CHALLENGE,
    ADMIN_URL_CLOSE,
    ADMIN_URL_CONCEDE,
    ADMIN_URL_DELETE,
    ADMIN_URL_FORCELOG,
    ADMIN_URL_LIST_ID,
    ADMIN_URL_LIST_STATUS,
    ADMIN_URL_LOGLEVEL,
    ADMIN_URL_LOGFILE,
    ADMIN_URL_MESSAGE,
    ADMIN_URL_REFRESH,
    ADMIN_URL_SCHEDULE,
    ADMIN_URL_SHUTDOWN,
    ADMIN_URL_STATS,
    ADMIN_URL_UNBLOCK,
    ADMIN_URL_UPLOAD,
    ADMIN_URL_PORTRAIT,
    ADMIN_URL_PURGE_TEST,
    ADMIN_URL_REDEPLOY,
    GAMESTATE_URL_CHALLENGE,
    GAMESTATE_URL_BEHAVIORS,
    GAMESTATE_URL_GET,
    GAMESTATE_URL_RESET,
    GAMESTATE_URL_RESULT,
    GAMESTATE_URL_SET,
    BACKUP_URL_CHALLENGE,
    BACKUP_URL_LOAD,
    BACKUP_URL_SAVE,
    FUMBBL_AUTH_CHALLENGE,
    FUMBBL_AUTH_RESPONSE,
    FUMBBL_TEAMS,
    FUMBBL_TEAM,
    FUMBBL_ROSTER,
    FUMBBL_ROSTER_TEAM,
    FUMBBL_GAMESTATE_CHECK,
    FUMBBL_GAMESTATE_CREATE,
    FUMBBL_GAMESTATE_RESUME,
    FUMBBL_GAMESTATE_UPDATE,
    FUMBBL_GAMESTATE_REMOVE,
    FUMBBL_GAMESTATE_OPTIONS,
    FUMBBL_RESULT,
    FUMBBL_TALK,
    FUMBBL_NAMEGENERATOR_BASE,
    FUMBBL_PLAYER_MARKINGS,
}

impl ServerUrlProperty {
    /// Java `getPathKey()` (the constructor's path key, :11-60).
    pub fn get_path_key(self) -> &'static str {
        use ServerUrlProperty::*;
        match self {
            ADMIN_URL_BACKUP => "admin.url.backup",
            ADMIN_URL_BLOCK => "admin.url.block",
            ADMIN_URL_CACHE => "admin.url.cache",
            ADMIN_URL_CHALLENGE => "admin.url.challenge",
            ADMIN_URL_CLOSE => "admin.url.close",
            ADMIN_URL_CONCEDE => "admin.url.concede",
            ADMIN_URL_DELETE => "admin.url.delete",
            ADMIN_URL_FORCELOG => "admin.url.forcelog",
            ADMIN_URL_LIST_ID => "admin.url.list.id",
            ADMIN_URL_LIST_STATUS => "admin.url.list.status",
            ADMIN_URL_LOGLEVEL => "admin.url.loglevel",
            ADMIN_URL_LOGFILE => "admin.url.logfile",
            ADMIN_URL_MESSAGE => "admin.url.message",
            ADMIN_URL_REFRESH => "admin.url.refresh",
            ADMIN_URL_SCHEDULE => "admin.url.schedule",
            ADMIN_URL_SHUTDOWN => "admin.url.shutdown",
            ADMIN_URL_STATS => "admin.url.stats",
            ADMIN_URL_UNBLOCK => "admin.url.unblock",
            ADMIN_URL_UPLOAD => "admin.url.upload",
            ADMIN_URL_PORTRAIT => "admin.url.portrait",
            ADMIN_URL_PURGE_TEST => "admin.url.purgetest",
            ADMIN_URL_REDEPLOY => "admin.url.redeploy",
            GAMESTATE_URL_CHALLENGE => "gamestate.url.challenge",
            GAMESTATE_URL_BEHAVIORS => "gamestate.url.behaviours",
            GAMESTATE_URL_GET => "gamestate.url.get",
            GAMESTATE_URL_RESET => "gamestate.url.reset",
            GAMESTATE_URL_RESULT => "gamestate.url.result",
            GAMESTATE_URL_SET => "gamestate.url.set",
            BACKUP_URL_CHALLENGE => "backup.url.challenge",
            BACKUP_URL_LOAD => "backup.url.load",
            BACKUP_URL_SAVE => "backup.url.save",
            FUMBBL_AUTH_CHALLENGE => "fumbbl.auth.challenge",
            FUMBBL_AUTH_RESPONSE => "fumbbl.auth.response",
            FUMBBL_TEAMS => "fumbbl.teams",
            FUMBBL_TEAM => "fumbbl.team",
            FUMBBL_ROSTER => "fumbbl.roster",
            FUMBBL_ROSTER_TEAM => "fumbbl.roster.team",
            FUMBBL_GAMESTATE_CHECK => "fumbbl.gamestate.check",
            FUMBBL_GAMESTATE_CREATE => "fumbbl.gamestate.create",
            FUMBBL_GAMESTATE_RESUME => "fumbbl.gamestate.resume",
            FUMBBL_GAMESTATE_UPDATE => "fumbbl.gamestate.update",
            FUMBBL_GAMESTATE_REMOVE => "fumbbl.gamestate.remove",
            FUMBBL_GAMESTATE_OPTIONS => "fumbbl.gamestate.options",
            FUMBBL_RESULT => "fumbbl.result",
            FUMBBL_TALK => "fumbbl.talk",
            FUMBBL_NAMEGENERATOR_BASE => "fumbbl.namegenerator.base",
            FUMBBL_PLAYER_MARKINGS => "fumbbl.playermarkings",
        }
    }

    fn is_fumbbl(self) -> bool {
        use ServerUrlProperty::*;
        matches!(self, FUMBBL_AUTH_CHALLENGE | FUMBBL_AUTH_RESPONSE | FUMBBL_TEAMS | FUMBBL_TEAM
            | FUMBBL_ROSTER | FUMBBL_ROSTER_TEAM | FUMBBL_GAMESTATE_CHECK | FUMBBL_GAMESTATE_CREATE
            | FUMBBL_GAMESTATE_RESUME | FUMBBL_GAMESTATE_UPDATE | FUMBBL_GAMESTATE_REMOVE
            | FUMBBL_GAMESTATE_OPTIONS | FUMBBL_RESULT | FUMBBL_TALK | FUMBBL_NAMEGENERATOR_BASE
            | FUMBBL_PLAYER_MARKINGS)
    }

    /// Java `getBaseKey()`: SERVER_BASE for the one-argument constructor, FUMBBL_BASE else.
    pub fn get_base_key(self) -> &'static str {
        if self.is_fumbbl() { IServerProperty::FUMBBL_BASE } else { IServerProperty::SERVER_BASE }
    }

    /// Java `getPortKey()`: SERVER_PORT / FUMBBL_PORT likewise.
    pub fn get_port_key(self) -> &'static str {
        if self.is_fumbbl() { IServerProperty::FUMBBL_PORT } else { IServerProperty::SERVER_PORT }
    }

    /// Java `url(Properties)` (:76-100): a path starting with "http" is the URL; else the base
    /// (trailing slashes stripped), `:port` when the base has fewer than two colons and a port
    /// is given, then `/path` (leading slashes stripped) when the path is not empty.
    pub fn url(self, properties: &HashMap<String, String>) -> String {
        let path = get(properties, self.get_path_key());
        if path.starts_with("http") {
            return path;
        }
        let path = strip_leading_slash(&path);
        let mut url = String::new();
        let base = strip_trailing_slashes(&get(properties, self.get_base_key()));
        url.push_str(&base);
        let port = get(properties, self.get_port_key());
        // Java `base.split(":").length < 3`: String.split drops trailing empty strings.
        let parts = java_split_len(&base, ':');
        if parts < 3 && !port.is_empty() {
            url.push(':');
            url.push_str(&port);
        }
        append_if_not_empty(&mut url, &path);
        url
    }
}

/// Java `String.split(regex).length` for a one-character literal: trailing empty strings are
/// removed (and "" splits to one empty string).
fn java_split_len(s: &str, sep: char) -> usize {
    let mut parts: Vec<&str> = s.split(sep).collect();
    while parts.len() > 1 && parts.last() == Some(&"") {
        parts.pop();
    }
    if parts.len() == 1 && parts[0].is_empty() && !s.is_empty() {
        return 0; // a string of only separators: Java returns an empty array
    }
    parts.len()
}

fn append_if_not_empty(url: &mut String, prefix: &str) {
    if !prefix.is_empty() {
        url.push('/');
        url.push_str(prefix);
    }
}

fn strip_trailing_slashes(input: &str) -> String {
    input.trim_end_matches('/').to_string()
}

fn strip_leading_slash(input: &str) -> String {
    input.trim_start_matches('/').to_string()
}

/// Java `get(Properties, key)` (:141-144): the value, or "" when it is not provided.
fn get(properties: &HashMap<String, String>, key: &str) -> String {
    properties.get(key).filter(|v| !v.is_empty()).cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// Java url() :76-100: base + port + path, slashes normalised.
    #[test]
    fn a_url_is_base_port_and_path() {
        let p = props(&[("fumbbl.base", "http://fumbbl.com/"), ("fumbbl.port", "8080"),
                        ("fumbbl.playermarkings", "/api/coach/markings/$1")]);
        // "http://fumbbl.com" splits on ':' into 2 parts, so the port is appended.
        assert_eq!(ServerUrlProperty::FUMBBL_PLAYER_MARKINGS.url(&p), "http://fumbbl.com:8080/api/coach/markings/$1");
    }

    /// A base that already carries a port (three ':' parts) gets no second one; a path that is
    /// itself a URL is returned as it is; server URLs use server.base / server.port.
    #[test]
    fn a_base_with_a_port_and_an_absolute_path() {
        let p = props(&[("server.base", "http://localhost:2224"), ("server.port", "22223"),
                        ("backup.url.load", "backup/load/$1"), ("fumbbl.result", "https://x/result")]);
        assert_eq!(ServerUrlProperty::BACKUP_URL_LOAD.url(&p), "http://localhost:2224/backup/load/$1");
        assert_eq!(ServerUrlProperty::FUMBBL_RESULT.url(&p), "https://x/result");
        assert_eq!(ServerUrlProperty::FUMBBL_TEAM.url(&HashMap::new()), "");
    }
}
