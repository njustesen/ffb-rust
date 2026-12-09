use crate::request::fumbbl::util_fumbbl_request::{HttpClient, UtilFumbblRequest};
use crate::util::server_url_property::ServerUrlProperty;
use std::collections::HashMap;

/// 1:1 translation of com.fumbbl.ffb.server.admin.GameStateConnector: the command-line tool for
/// a server's `/gamestate` servlet (behaviours, get, set, result, reset). `main` (:38-117) is
/// [`GameStateConnector::run`] plus the `ffb-gamestate` binary (`src/bin/game_state_connector.rs`).
pub struct GameStateConnector;

/// Java `_USAGE` (:26-34), the bracketed help lines included.
pub const USAGE: &str = concat!(
    "java com.fumbbl.ffb.server.admin.GameStateConnector behaviours <gameId>\n",
    "java com.fumbbl.ffb.server.admin.GameStateConnector get <gameId> <fromDb> <includeLog>\n",
    "  [fromDb being true, false or auto, where auto tries in memory first and falls back to db if needed]\n",
    "  [includeLog being true, false or a positive integer, where an integer limits the log the last n entries, 0 has the same effect as true]\n",
    "java com.fumbbl.ffb.server.admin.GameStateConnector result <gameId>\n",
    "  [fromDb being true, false or auto, where auto tries in memory first and falls back to db if needed]\n",
    "java com.fumbbl.ffb.server.admin.GameStateConnector reset <gameId>\n",
    "java com.fumbbl.ffb.server.admin.GameStateConnector set <file>\n",
    "  [file being an unzipped json file containing the new gameState]\n",
);

impl GameStateConnector {
    pub fn new() -> Self {
        Self
    }

    /// Java `main` after the properties are loaded (:45-115): without a command the usage;
    /// else the GAMESTATE_URL_CHALLENGE page, the response `createResponse(challenge,
    /// fromHexString(ADMIN_PASSWORD))`, then the command's URL fetched (`set` posts the file
    /// `args[1]`). Returns the lines Java prints. `Err` where Java throws (a missing argument, a
    /// failed request).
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
        let challenge_url = ServerUrlProperty::GAMESTATE_URL_CHALLENGE.url(properties);
        printed.push(challenge_url.clone());
        let challenge_xml = client.fetch_page(&challenge_url)?;
        printed.push(challenge_xml.clone());
        let challenge = UtilFumbblRequest::extract_xml_tag_first(&challenge_xml, "challenge").unwrap_or_default();
        let password = properties.get(ffb_engine::i_server_property::IServerProperty::ADMIN_PASSWORD).cloned().unwrap_or_default();
        let response = super::admin_response(&challenge, &password).unwrap_or_default();

        let arg = |i: usize| args.get(i).cloned().ok_or_else(|| format!("{}: argument {i} missing", args[0]));
        use ServerUrlProperty as U;
        let (property, values): (ServerUrlProperty, Vec<String>) = match args[0].as_str() {
            "behaviours" => (U::GAMESTATE_URL_BEHAVIORS, vec![arg(1)?]),
            "get" => (U::GAMESTATE_URL_GET, vec![arg(1)?, arg(2)?, arg(3)?]),
            "set" => (U::GAMESTATE_URL_SET, vec![]),
            "result" => (U::GAMESTATE_URL_RESULT, vec![arg(1)?]),
            "reset" => (U::GAMESTATE_URL_RESET, vec![arg(1)?]),
            // Java: no command matches -- only the challenge was asked for.
            _ => return Ok(printed),
        };
        let mut bind: Vec<&str> = vec![response.as_str()];
        bind.extend(values.iter().map(String::as_str));
        let url = UtilFumbblRequest::bind(&property.url(properties), &bind);
        printed.push(url.clone());
        let answer = if args[0] == "set" {
            // Java :99: `UtilServerHttpClient.post(url, new File(args[1]))`.
            client.post_file(&url, std::path::Path::new(&arg(1)?))?
        } else {
            client.fetch_page(&url)?
        };
        printed.push(answer);
        Ok(printed)
    }
}

impl Default for GameStateConnector {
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

        fn load_file(&self, _url: &str) -> Result<String, String> {
            unimplemented!("not exercised by GameStateConnector")
        }

        fn post_multipart_xml(&self, _url: &str, _challenge_response: &str, _result_xml: &str) -> Result<String, String> {
            unimplemented!("not exercised by GameStateConnector")
        }

        fn post_authorized_form(&self, _url: &str, _challenge_response: &str, _key: &str, _payload: &str) -> Result<String, String> {
            unimplemented!("not exercised by GameStateConnector")
        }

        fn post_file(&self, url: &str, file_path: &std::path::Path) -> Result<String, String> {
            self.urls.borrow_mut().push(url.to_string());
            self.urls.borrow_mut().push(file_path.display().to_string());
            Ok(self.result_response.clone())
        }
    }

    fn properties() -> HashMap<String, String> {
        [
            ("admin.password", "5ebe2294ecd0e0f08eab7690d2a6ee69"),
            ("gamestate.url.challenge", "http://x/challenge"),
            ("gamestate.url.get", "http://x/get/$1/$2/$3/$4"),
            ("gamestate.url.set", "http://x/set/$1"),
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
        let c = client("");
        let printed = GameStateConnector::new().run(&[], &c, &properties()).unwrap();
        assert!(printed[0].contains("GameStateConnector"));
        assert!(c.urls.borrow().is_empty());
    }

    /// Java :62-93: the challenge, then GAMESTATE_URL_GET with (response, gameId, fromDb,
    /// includeLog); every URL and answer printed.
    #[test]
    fn run_get_binds_the_response_and_three_arguments() {
        let c = client("{\"half\":1}");
        let printed = GameStateConnector::new().run(&args(&["get", "42", "false", "true"]), &c, &properties()).unwrap();
        assert_eq!(printed, vec![
            "http://x/challenge".to_string(),
            "<challenge>0a1b2c3d4e5f</challenge>".to_string(),
            "http://x/get/cc7a424f69dd990404bd529958f3d465/42/false/true".to_string(),
            "{\"half\":1}".to_string(),
        ]);
        assert!(GameStateConnector::new().run(&args(&["get", "42"]), &client(""), &properties()).is_err());
    }

    /// Java :95-100: SET binds only the response and posts the file.
    #[test]
    fn run_set_binds_only_response_and_posts_the_file() {
        let c = client("{\"stored\":true}");
        let printed = GameStateConnector::new().run(&args(&["set", "/tmp/state.json"]), &c, &properties()).unwrap();
        assert_eq!(printed.last().unwrap(), "{\"stored\":true}");
        let urls = c.urls.borrow();
        assert_eq!(urls[1], "http://x/set/cc7a424f69dd990404bd529958f3d465");
        assert_eq!(urls[2], "/tmp/state.json");
    }
}
