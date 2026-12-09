use crate::request::fumbbl::util_fumbbl_request::{HttpClient, UtilFumbblRequest};
use crate::util::server_url_property::ServerUrlProperty;
use std::collections::HashMap;

/// 1:1 translation of com.fumbbl.ffb.server.admin.AdminConnector: the command-line admin tool
/// that drives a server's `/admin` servlet over HTTP. `main` (:58-281) is
/// [`AdminConnector::run`] plus the `ffb-admin` binary (`src/bin/admin_connector.rs`), which
/// filters `-inifile` / `-override` and loads the properties as Java does.
pub struct AdminConnector;

/// Java `_USAGE` (:28-52) as concatenated there, the bracketed help lines included (two of
/// them run into the next line without a newline, as in Java).
pub const USAGE: &str = concat!(
    "java com.fumbbl.ffb.server.admin.AdminConnector backup <gameId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector block\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector cache\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector stats\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector close <gameId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector concede <gameId> <teamId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector delete <gameId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector forcelog <gameId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector list <status>\n",
    "  [status being one of: scheduled, starting, active, paused, finished, uploaded or backuped]\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector list <gameId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector logfile <gameId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector loglevel <value>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector message <message>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector portrait <coach>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector purgetest <limit> <perform>\n",
    "  [limit has to be a positive number]",
    "  [if perform is set to \"true\" (case insensitive) games are deleted, all other values and default are considered false]",
    "java com.fumbbl.ffb.server.admin.AdminConnector redeploy <branch> <force>\n",
    "  [branch has to be a git branch]",
    "  [if force is set to \"true\" (case insensitive) is always triggered, otherwise only if no games are running]",
    "java com.fumbbl.ffb.server.admin.AdminConnector refresh\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector shutdown\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector schedule <teamHomeId> <teamAwayId>\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector unblock\n",
    "java com.fumbbl.ffb.server.admin.AdminConnector upload <gameId>",
);

impl AdminConnector {
    pub fn new() -> Self {
        Self
    }

    /// Java `main` after the properties are loaded (:64-279): without a command the usage;
    /// else the ADMIN_URL_CHALLENGE page, the response `createResponse(challenge,
    /// fromHexString(ADMIN_PASSWORD))`, then the command's URL (its ServerUrlProperty bound with
    /// the response and the command's arguments) fetched -- `logfile` downloaded with
    /// `loadFile`. Returns the lines Java prints (each URL, then what it answered). `Err` where
    /// Java throws (a missing argument, a failed request).
    pub fn run(
        &self,
        args: &[String],
        client: &dyn HttpClient,
        properties: &HashMap<String, String>,
    ) -> Result<Vec<String>, String> {
        if args.is_empty() || args[0].is_empty() {
            return Ok(vec![USAGE.to_string()]);
        }
        let mut printed = Vec::new();
        let challenge_url = ServerUrlProperty::ADMIN_URL_CHALLENGE.url(properties);
        printed.push(challenge_url.clone());
        let challenge_xml = client.fetch_page(&challenge_url)?;
        printed.push(challenge_xml.clone());
        let challenge = UtilFumbblRequest::extract_xml_tag_first(&challenge_xml, "challenge").unwrap_or_default();
        let password = properties.get(ffb_engine::i_server_property::IServerProperty::ADMIN_PASSWORD).cloned().unwrap_or_default();
        let response = super::admin_response(&challenge, &password).unwrap_or_default();

        let arg = |i: usize| args.get(i).cloned().ok_or_else(|| format!("{}: argument {i} missing", args[0]));
        let or_false = |i: usize| args.get(i).cloned().unwrap_or_else(|| "false".to_string());
        use ServerUrlProperty as U;
        let (property, values): (ServerUrlProperty, Vec<String>) = match args[0].as_str() {
            "shutdown" => (U::ADMIN_URL_SHUTDOWN, vec![]),
            "refresh" => (U::ADMIN_URL_REFRESH, vec![]),
            "block" => (U::ADMIN_URL_BLOCK, vec![]),
            "unblock" => (U::ADMIN_URL_UNBLOCK, vec![]),
            "loglevel" => (U::ADMIN_URL_LOGLEVEL, vec![arg(1)?]),
            "logfile" => (U::ADMIN_URL_LOGFILE, vec![arg(1)?]),
            "list" => {
                // Java :149-160: a positive game id lists by id, anything else by status.
                let list_by = arg(1)?;
                // `Long.parseLong(args[1])`, untrimmed (" 5" is a status there).
                let property = if list_by.parse::<i64>().is_ok_and(|id| id > 0) {
                    U::ADMIN_URL_LIST_ID
                } else {
                    U::ADMIN_URL_LIST_STATUS
                };
                (property, vec![list_by])
            }
            "cache" => (U::ADMIN_URL_CACHE, vec![]),
            "stats" => (U::ADMIN_URL_STATS, vec![arg(1)?]),
            "close" => (U::ADMIN_URL_CLOSE, vec![arg(1)?]),
            "forcelog" => (U::ADMIN_URL_FORCELOG, vec![arg(1)?]),
            "concede" => (U::ADMIN_URL_CONCEDE, vec![arg(1)?, arg(2)?]),
            "upload" => (U::ADMIN_URL_UPLOAD, vec![arg(1)?]),
            "backup" => (U::ADMIN_URL_BACKUP, vec![arg(1)?]),
            "delete" => (U::ADMIN_URL_DELETE, vec![arg(1)?]),
            // Java :232: the message URL-encoded.
            "message" => (U::ADMIN_URL_MESSAGE, vec![UtilFumbblRequest::url_encode(&arg(1)?)]),
            "schedule" => (U::ADMIN_URL_SCHEDULE, vec![arg(1)?, arg(2)?]),
            "portrait" => (U::ADMIN_URL_PORTRAIT, vec![arg(1)?]),
            "purgetest" => (U::ADMIN_URL_PURGE_TEST, vec![arg(1)?, or_false(2)]),
            "redeploy" => (U::ADMIN_URL_REDEPLOY, vec![arg(1)?, or_false(2)]),
            // Java: no command matches -- only the challenge was asked for.
            _ => return Ok(printed),
        };
        let mut bind: Vec<&str> = vec![response.as_str()];
        bind.extend(values.iter().map(String::as_str));
        let url = UtilFumbblRequest::bind(&property.url(properties), &bind);
        printed.push(url.clone());
        let answer = if args[0] == "logfile" { client.load_file(&url)? } else { client.fetch_page(&url)? };
        printed.push(answer);
        Ok(printed)
    }
}

impl Default for AdminConnector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct RecordingClient {
        urls: RefCell<Vec<String>>,
        challenge_response: String,
        result_response: String,
    }

    impl HttpClient for RecordingClient {
        fn fetch_page(&self, url: &str) -> Result<String, String> {
            self.urls.borrow_mut().push(url.to_string());
            if url.contains("challenge") {
                Ok(self.challenge_response.clone())
            } else {
                Ok(self.result_response.clone())
            }
        }

        fn load_file(&self, url: &str) -> Result<String, String> {
            self.urls.borrow_mut().push(url.to_string());
            Ok(format!("Stored in: {}", self.result_response))
        }

        fn post_multipart_xml(&self, _url: &str, _challenge_response: &str, _result_xml: &str) -> Result<String, String> {
            unimplemented!("not exercised by AdminConnector")
        }

        fn post_authorized_form(&self, _url: &str, _challenge_response: &str, _key: &str, _payload: &str) -> Result<String, String> {
            unimplemented!("not exercised by AdminConnector")
        }

        fn post_file(&self, _url: &str, _file_path: &std::path::Path) -> Result<String, String> {
            unimplemented!("not exercised by AdminConnector")
        }
    }

    /// The admin URLs as a server.ini names them (ServerUrlProperty keys).
    fn properties() -> HashMap<String, String> {
        [
            ("admin.password", "5ebe2294ecd0e0f08eab7690d2a6ee69"),
            ("admin.url.challenge", "http://x/challenge"),
            ("admin.url.close", "http://x/close/$1/$2"),
            ("admin.url.list.id", "http://x/list/id/$1/$2"),
            ("admin.url.list.status", "http://x/list/status/$1/$2"),
            ("admin.url.purgetest", "http://x/purgetest/$1/$2/$3"),
            ("admin.url.shutdown", "http://x/shutdown/$1"),
            ("admin.url.logfile", "http://x/logfile/$1/$2"),
            ("admin.url.message", "http://x/message/$1/$2"),
        ].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn client(result: &str) -> RecordingClient {
        RecordingClient {
            urls: RefCell::new(Vec::new()),
            challenge_response: "<challenge>0a1b2c3d4e5f</challenge>".to_string(),
            result_response: result.to_string(),
        }
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn run_with_no_args_returns_usage() {
        let printed = AdminConnector::new().run(&[], &client(""), &properties()).unwrap();
        assert!(printed[0].contains("AdminConnector"));
    }

    /// Java :94-101 and :183-189: the challenge URL and page, then the command URL (the
    /// response and the game id bound in) and its answer, each printed.
    #[test]
    fn run_close_prints_the_challenge_and_the_command() {
        let c = client("<status>ok</status>");
        let printed = AdminConnector::new().run(&args(&["close", "42"]), &c, &properties()).unwrap();
        assert_eq!(printed, vec![
            "http://x/challenge".to_string(),
            "<challenge>0a1b2c3d4e5f</challenge>".to_string(),
            "http://x/close/cc7a424f69dd990404bd529958f3d465/42".to_string(),
            "<status>ok</status>".to_string(),
        ]);
    }

    #[test]
    fn run_list_with_positive_game_id_uses_list_by_id_template() {
        let c = client("");
        AdminConnector::new().run(&args(&["list", "7"]), &c, &properties()).unwrap();
        assert_eq!(c.urls.borrow()[1], "http://x/list/id/cc7a424f69dd990404bd529958f3d465/7");
    }

    #[test]
    fn run_list_with_status_uses_list_by_status_template() {
        let c = client("");
        AdminConnector::new().run(&args(&["list", "active"]), &c, &properties()).unwrap();
        assert_eq!(c.urls.borrow()[1], "http://x/list/status/cc7a424f69dd990404bd529958f3d465/active");
    }

    #[test]
    fn run_purgetest_defaults_perform_to_false() {
        let c = client("");
        AdminConnector::new().run(&args(&["purgetest", "10"]), &c, &properties()).unwrap();
        assert_eq!(c.urls.borrow()[1], "http://x/purgetest/cc7a424f69dd990404bd529958f3d465/10/false");
    }

    #[test]
    fn run_logfile_uses_load_file_not_fetch_page() {
        let c = client("app.log");
        let printed = AdminConnector::new().run(&args(&["logfile", "42"]), &c, &properties()).unwrap();
        assert_eq!(printed.last().unwrap(), "Stored in: app.log");
        assert_eq!(c.urls.borrow()[1], "http://x/logfile/cc7a424f69dd990404bd529958f3d465/42");
    }

    /// Java :231-238: the message URL-encoded into its URL.
    #[test]
    fn run_message_url_encodes_the_text() {
        let c = client("");
        AdminConnector::new().run(&args(&["message", "server going down"]), &c, &properties()).unwrap();
        assert_eq!(c.urls.borrow()[1], "http://x/message/cc7a424f69dd990404bd529958f3d465/server+going+down");
    }

    /// Java throws on a missing argument (`args[1]`); an unknown command asks only the challenge.
    #[test]
    fn run_missing_argument_errors_and_unknown_command_stops_after_the_challenge() {
        assert!(AdminConnector::new().run(&args(&["close"]), &client(""), &properties()).is_err());
        let c = client("");
        assert_eq!(AdminConnector::new().run(&args(&["nosuch"]), &c, &properties()).unwrap().len(), 2);
        assert_eq!(c.urls.borrow().len(), 1);
    }
}
