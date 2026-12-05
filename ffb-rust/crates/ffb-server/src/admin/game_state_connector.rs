use crate::request::fumbbl::util_fumbbl_request::{HttpClient, UtilFumbblRequest};

/// 1:1 translation of com.fumbbl.ffb.server.admin.GameStateConnector.
/// Command-line tool for gamestate operations (behaviours, get, result, reset, set).
///
/// Java reads server properties from an ini file to resolve `ServerUrlProperty` URL templates;
/// no property-file loader exists here, so [`Self::run`] takes the resolved challenge URL /
/// per-subcommand URL template / admin password as parameters. The response is Java's
/// (`PasswordChallenge.createResponse`, [`super::admin_response`]).
pub struct GameStateConnector;

pub const USAGE: &str = "java com.fumbbl.ffb.server.admin.GameStateConnector behaviours <gameId>\n\
java com.fumbbl.ffb.server.admin.GameStateConnector get <gameId> <fromDb> <includeLog>\n\
java com.fumbbl.ffb.server.admin.GameStateConnector result <gameId>\n\
java com.fumbbl.ffb.server.admin.GameStateConnector reset <gameId>\n\
java com.fumbbl.ffb.server.admin.GameStateConnector set <file>\n";

impl GameStateConnector {
    pub fn new() -> Self {
        Self
    }

    /// Java :79-81: `createResponse(challenge, fromHexString(ADMIN_PASSWORD))`.
    fn create_response(challenge: &str, admin_password: &str) -> String {
        super::admin_response(challenge, admin_password).unwrap_or_default()
    }

    /// `args[0]` is the subcommand (`behaviours`/`get`/`set`/`result`/`reset`); the rest are its
    /// parameters. `url_template` is the resolved `ServerUrlProperty` template for that
    /// subcommand (`$1` = challenge response, `$2..` = the subcommand's own args).
    pub fn run(
        &self,
        args: &[String],
        client: &dyn HttpClient,
        challenge_url: &str,
        admin_password: &str,
        url_template: &str,
    ) -> Result<String, String> {
        if args.is_empty() || args[0].is_empty() {
            return Ok(USAGE.to_string());
        }

        let challenge_xml = client.fetch_page(challenge_url)?;
        let challenge = UtilFumbblRequest::extract_xml_tag_first(&challenge_xml, "challenge").unwrap_or_default();
        let response = Self::create_response(&challenge, admin_password);

        if args[0] == "set" {
            // Java's SET binds only the challenge response into the URL (`args[1]` is a local
            // file path, not a URL parameter) and posts the file's raw bytes.
            let url = UtilFumbblRequest::bind(url_template, &[response.as_str()]);
            let file_path = args.get(1).map(String::as_str).unwrap_or_default();
            return client.post_file(&url, std::path::Path::new(file_path));
        }

        let mut bind_params: Vec<&str> = vec![response.as_str()];
        bind_params.extend(args[1..].iter().map(|s| s.as_str()));
        let url = UtilFumbblRequest::bind(url_template, &bind_params);

        client.fetch_page(&url)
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

    #[test]
    fn run_with_no_args_returns_usage() {
        let client = RecordingClient {
            urls: RefCell::new(Vec::new()),
            challenge_response: String::new(),
            result_response: String::new(),
        };
        let result = GameStateConnector::new()
            .run(&[], &client, "http://x/challenge", "5ebe2294ecd0e0f08eab7690d2a6ee69", "http://x/get/$1/$2")
            .unwrap();
        assert!(result.contains("GameStateConnector"));
        assert!(client.urls.borrow().is_empty());
    }

    #[test]
    fn run_fetches_challenge_then_binds_response_into_command_url() {
        let client = RecordingClient {
            urls: RefCell::new(Vec::new()),
            challenge_response: "<challenge>0a1b2c3d4e5f</challenge>".to_string(),
            result_response: "{\"half\":1}".to_string(),
        };
        let args = vec!["get".to_string(), "42".to_string()];
        let result = GameStateConnector::new()
            .run(&args, &client, "http://x/challenge", "5ebe2294ecd0e0f08eab7690d2a6ee69", "http://x/get/$1/$2")
            .unwrap();
        assert_eq!(result, "{\"half\":1}");
        let urls = client.urls.borrow();
        assert_eq!(urls[0], "http://x/challenge");
        assert_eq!(urls[1], "http://x/get/cc7a424f69dd990404bd529958f3d465/42");
    }

    #[test]
    fn run_set_binds_only_response_and_posts_the_file() {
        let client = RecordingClient {
            urls: RefCell::new(Vec::new()),
            challenge_response: "<challenge>0a1b2c3d4e5f</challenge>".to_string(),
            result_response: "{\"stored\":true}".to_string(),
        };
        let args = vec!["set".to_string(), "/tmp/state.json".to_string()];
        let result = GameStateConnector::new()
            .run(&args, &client, "http://x/challenge", "5ebe2294ecd0e0f08eab7690d2a6ee69", "http://x/set/$1")
            .unwrap();
        assert_eq!(result, "{\"stored\":true}");
        let urls = client.urls.borrow();
        assert_eq!(urls[0], "http://x/challenge");
        assert_eq!(urls[1], "http://x/set/cc7a424f69dd990404bd529958f3d465");
        assert_eq!(urls[2], "/tmp/state.json");
    }
}
