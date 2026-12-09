/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.UtilFumbblRequest.
pub struct UtilFumbblRequest;

/// Minimal HTTP client abstraction so the URL-building / response-parsing logic in the
/// `request::fumbbl` module can be unit tested without an actual network round trip. Together
/// the 5 methods are the real equivalent of Java's `com.fumbbl.ffb.server.util.
/// UtilServerHttpClient` (`fetchPage`/`loadFile`/`postMultipartXml`/`postAuthorizedForm`/
/// `post(String, File)`).
pub trait HttpClient {
    fn fetch_page(&self, url: &str) -> Result<String, String>;

    /// Java `UtilServerHttpClient.loadFile`: GETs `url`, saves the response body to the
    /// filename from the response's `Content-Disposition` header, and returns
    /// `"Stored in: <filename>"`.
    fn load_file(&self, url: &str) -> Result<String, String>;

    /// Java `UtilServerHttpClient.postMultipartXml`: POSTs a multipart body with a `response`
    /// text field and an `f` field carrying `result_xml` as a `text/xml` part named
    /// `result.xml`.
    fn post_multipart_xml(&self, url: &str, challenge_response: &str, result_xml: &str) -> Result<String, String>;

    /// Java `UtilServerHttpClient.postAuthorizedForm`: POSTs a URL-encoded form with a
    /// `response` field and one caller-named field (`key`/`payload`).
    fn post_authorized_form(&self, url: &str, challenge_response: &str, key: &str, payload: &str) -> Result<String, String>;

    /// Java `UtilServerHttpClient.post(String, File)`: POSTs the raw bytes of the file at
    /// `file_path` as the request body.
    fn post_file(&self, url: &str, file_path: &std::path::Path) -> Result<String, String>;

    /// Java's `server.getDebugLog()` as the FUMBBL requests reach it through their `server`:
    /// the log their ` ->F` / ` F->` lines go to. `None` (tests, a bare client): no lines.
    fn debug_log(&self) -> Option<&crate::debug_log::DebugLog> {
        None
    }
}

/// The server's client: the HTTP calls of `inner`, and the server's debug log for the
/// requests' lines (Java hands every request the server, which has both).
pub struct ServerHttpClient {
    pub inner: std::sync::Arc<dyn HttpClient + Send + Sync>,
    pub log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
}

impl HttpClient for ServerHttpClient {
    fn fetch_page(&self, url: &str) -> Result<String, String> {
        self.inner.fetch_page(url)
    }

    fn load_file(&self, url: &str) -> Result<String, String> {
        self.inner.load_file(url)
    }

    fn post_multipart_xml(&self, url: &str, challenge_response: &str, result_xml: &str) -> Result<String, String> {
        self.inner.post_multipart_xml(url, challenge_response, result_xml)
    }

    fn post_authorized_form(&self, url: &str, challenge_response: &str, key: &str, payload: &str) -> Result<String, String> {
        self.inner.post_authorized_form(url, challenge_response, key, payload)
    }

    fn post_file(&self, url: &str, file_path: &std::path::Path) -> Result<String, String> {
        self.inner.post_file(url, file_path)
    }

    fn debug_log(&self) -> Option<&crate::debug_log::DebugLog> {
        self.log.as_deref()
    }
}

/// The live server's client: blocking reqwest calls made where the request runs, and the
/// server's debug log.
pub fn server_client(log: Option<std::sync::Arc<crate::debug_log::DebugLog>>) -> std::sync::Arc<dyn HttpClient + Send + Sync> {
    std::sync::Arc::new(ServerHttpClient { inner: std::sync::Arc::new(LazyReqwestHttpClient), log })
}

/// `logWithOutGameId(DEBUG, flag, text)` on the client's log, as the shared request code writes it.
fn log_without_game(client: &dyn HttpClient, flag: &str, text: &str) {
    if let Some(log) = client.debug_log() {
        log.log_with_out_game_id_flag(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, flag, text);
    }
}

/// 1:1-behavior translation of `com.fumbbl.ffb.server.util.UtilServerHttpClient.fetchPage`:
/// issues a blocking GET and returns the response body whatever its status, or an error message
/// on a transport failure. (Java also sends `Accept-Encoding: gzip`; reqwest is built without its
/// gzip feature here, so the answer arrives uncompressed -- the same text.) This is the runtime
/// `HttpClient` used by the server;
/// tests use `MockHttpClient` (below) instead so the test suite never makes a live network call.
pub struct ReqwestHttpClient {
    client: reqwest::blocking::Client,
}

/// Java `UrlEncodedFormEntity(params)` with its default charset ISO-8859-1 (HttpClient
/// `URLEncodedUtils.format`): each name and value in ISO-8859-1 (a character outside it becomes
/// `?`), the bytes form-encoded -- letters, digits and `-_.*` as they are, space as `+`, the
/// rest `%XX` -- joined `name=value&...`.
pub(crate) fn latin1_form_body(params: &[(&str, &str)]) -> String {
    fn encode(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            let b = if (c as u32) <= 0xFF { c as u32 as u8 } else { b'?' };
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(b as char),
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }
    params.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&")
}

impl ReqwestHttpClient {
    /// Java `UtilServerHttpClient.CONNECTION_TIMEOUT` (:30): 10 s to connect.
    pub const CONNECTION_TIMEOUT_MS: u64 = 10_000;

    /// Java `getHttpClientBuilder` (:126-133): a 10 s connect timeout, redirects followed.
    pub fn new() -> Self {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(std::time::Duration::from_millis(Self::CONNECTION_TIMEOUT_MS))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self { client }
    }
}

impl Default for ReqwestHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestHttpClient {
    /// Java `EntityUtils.toString(response.getEntity(), UTF-8)`: the body whatever the status
    /// (an error page is parsed like any answer; only a transport failure is an IOException).
    fn read_body(response: reqwest::blocking::Response, url: &str) -> Result<String, String> {
        response
            .text()
            .map_err(|e| format!("failed to read response body from {url}: {e}"))
    }
}

impl HttpClient for ReqwestHttpClient {
    fn fetch_page(&self, url: &str) -> Result<String, String> {
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|e| format!("failed to fetch {url}: {e}"))?;
        Self::read_body(response, url)
    }

    fn load_file(&self, url: &str) -> Result<String, String> {
        let response = self
            .client
            .get(url)
            .header("Accept-Encoding", "gzip")
            .send()
            .map_err(|e| format!("failed to fetch {url}: {e}"))?;
        let content_disposition = response
            .headers()
            .get("Content-Disposition")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| format!("missing Content-Disposition header from {url}"))?
            .to_string();
        let filename = content_disposition
            .split('=')
            .nth(1)
            .ok_or_else(|| format!("malformed Content-Disposition header from {url}"))?
            .to_string();
        let bytes = response
            .bytes()
            .map_err(|e| format!("failed to read response body from {url}: {e}"))?;
        std::fs::write(&filename, &bytes).map_err(|e| format!("failed to write {filename}: {e}"))?;
        Ok(format!("Stored in: {filename}"))
    }

    fn post_multipart_xml(&self, url: &str, challenge_response: &str, result_xml: &str) -> Result<String, String> {
        let part = reqwest::blocking::multipart::Part::bytes(result_xml.as_bytes().to_vec())
            .file_name("result.xml")
            .mime_str("text/xml")
            .map_err(|e| format!("failed to build multipart body for {url}: {e}"))?;
        let form = reqwest::blocking::multipart::Form::new()
            .text("response", challenge_response.to_string())
            .part("f", part);
        let response = self
            .client
            .post(url)
            .multipart(form)
            .send()
            .map_err(|e| format!("failed to post {url}: {e}"))?;
        Self::read_body(response, url)
    }

    fn post_authorized_form(&self, url: &str, challenge_response: &str, key: &str, payload: &str) -> Result<String, String> {
        // Java `new UrlEncodedFormEntity(params)` (UtilServerHttpClient :103): ISO-8859-1.
        let body = latin1_form_body(&[("response", challenge_response), (key, payload)]);
        let response = self
            .client
            .post(url)
            .header("Content-Type", "application/x-www-form-urlencoded; charset=ISO-8859-1")
            .body(body)
            .send()
            .map_err(|e| format!("failed to post {url}: {e}"))?;
        Self::read_body(response, url)
    }

    fn post_file(&self, url: &str, file_path: &std::path::Path) -> Result<String, String> {
        let bytes = std::fs::read(file_path)
            .map_err(|e| format!("failed to read {}: {e}", file_path.display()))?;
        let response = self
            .client
            .post(url)
            .body(bytes)
            .send()
            .map_err(|e| format!("failed to post {url}: {e}"))?;
        Self::read_body(response, url)
    }
}

/// Builds a fresh `ReqwestHttpClient` per call instead of holding one long-term.
///
/// Handlers like `ServerCommandHandlerUpdatePlayerMarkings`/`ServerCommandHandlerLoadAutomaticPlayerMarkings`
/// store their `Arc<dyn HttpClient + Send + Sync>` for the lifetime of the
/// `ServerCommandHandlerFactory`, which is frequently constructed and dropped from within a
/// live tokio async context (every `#[tokio::test]`). Building or dropping a real
/// `reqwest::blocking::Client` there panics ("Cannot drop a runtime in a context where
/// blocking is not allowed" — see `ServerCommandHandlerPasswordChallenge`'s own
/// `spawn_blocking` workaround for the same underlying issue). `fetch_page` here is only ever
/// actually invoked from `ServerRequestProcessor::run()`, a plain synchronous call off the
/// async dispatch path, so building (and immediately dropping) a transient client there is
/// safe — nothing reqwest-related is held across the factory's own async lifetime.
#[derive(Default)]
pub struct LazyReqwestHttpClient;

impl HttpClient for LazyReqwestHttpClient {
    fn fetch_page(&self, url: &str) -> Result<String, String> {
        ReqwestHttpClient::new().fetch_page(url)
    }

    fn load_file(&self, url: &str) -> Result<String, String> {
        ReqwestHttpClient::new().load_file(url)
    }

    fn post_multipart_xml(&self, url: &str, challenge_response: &str, result_xml: &str) -> Result<String, String> {
        ReqwestHttpClient::new().post_multipart_xml(url, challenge_response, result_xml)
    }

    fn post_authorized_form(&self, url: &str, challenge_response: &str, key: &str, payload: &str) -> Result<String, String> {
        ReqwestHttpClient::new().post_authorized_form(url, challenge_response, key, payload)
    }

    fn post_file(&self, url: &str, file_path: &std::path::Path) -> Result<String, String> {
        ReqwestHttpClient::new().post_file(url, file_path)
    }
}

impl UtilFumbblRequest {
    pub const CHARACTER_ENCODING: &'static str = "UTF-8";

    const UNKNOWN_FUMBBL_ERROR: &'static str = "Unknown problem accessing Fumbbl.";

    /// Java `URLEncoder.encode(value, CHARACTER_ENCODING)` (java.net.URLEncoder): ASCII letters,
    /// digits and `.-*_` stay, a space becomes `+`, every other UTF-8 byte `%XX` (upper hex).
    pub fn url_encode(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        for byte in value.bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => out.push(byte as char),
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }

    /// Port of `StringTool.bind(String, Object[])`: replaces `$1`, `$2`, ... (1-indexed)
    /// placeholders in `template` with the corresponding entry of `params`.
    pub fn bind(template: &str, params: &[&str]) -> String {
        let chars: Vec<char> = template.chars().collect();
        let mut result = String::new();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let digits: String = chars[i + 1..j].iter().collect();
                if let Ok(index) = digits.parse::<usize>() {
                    if index >= 1 && index <= params.len() {
                        result.push_str(params[index - 1]);
                    }
                }
                i = j;
            } else {
                result.push(chars[i]);
                i += 1;
            }
        }
        result
    }

    /// Port of the `Matcher.find()` loop used throughout the Java request classes: scans
    /// `response` line by line for the FIRST `<tag>value</tag>` occurrence and returns its value.
    pub fn extract_xml_tag_first(response: &str, tag: &str) -> Option<String> {
        Self::extract_xml_tag(response, tag, false)
    }

    /// Same scan as [`extract_xml_tag_first`] but keeps overwriting the result on every match,
    /// mirroring loops (e.g. in `FumbblRequestCheckAuthorization`) that keep the LAST match.
    pub fn extract_xml_tag_last(response: &str, tag: &str) -> Option<String> {
        Self::extract_xml_tag(response, tag, true)
    }

    /// Java's patterns are all `<tag>([^<]+)</tag>` with `Matcher.find()` per line: the value is
    /// non-empty and holds no '<', and a non-matching occurrence does not stop the scan of the
    /// line.
    fn extract_xml_tag(response: &str, tag: &str, keep_last: bool) -> Option<String> {
        let open = format!("<{}>", tag);
        let close = format!("</{}>", tag);
        let mut found = None;
        for line in response.lines() {
            let mut from = 0;
            while let Some(start) = line[from..].find(&open).map(|s| from + s) {
                let value_start = start + open.len();
                let after = &line[value_start..];
                let value_len = after.find('<').unwrap_or(after.len());
                if value_len > 0 && after[value_len..].starts_with(&close) {
                    found = Some(after[..value_len].to_string());
                    if !keep_last {
                        return found;
                    }
                    break;
                }
                from = start + 1;
            }
        }
        found
    }

    /// Fetches a FUMBBL gamestate URL and parses the XML response into a FumbblGameState.
    pub fn process_fumbbl_game_state_request(
        client: &dyn HttpClient,
        request_url: &str,
    ) -> Result<Option<super::fumbbl_game_state::FumbblGameState>, String> {
        if request_url.is_empty() {
            return Ok(None);
        }
        let response_xml = client.fetch_page(request_url)?;
        // Java :47: every answer at DEBUG, without a game id.
        log_without_game(client, crate::debug_log::DebugLog::FUMBBL_RESPONSE, &response_xml);
        Ok(Self::process_fumbbl_game_state_response(request_url, &response_xml))
    }

    fn process_fumbbl_game_state_response(
        request_url: &str,
        response_xml: &str,
    ) -> Option<super::fumbbl_game_state::FumbblGameState> {
        // Java :54-67: `new FumbblGameState(url)` read by XmlHandler (options included).
        if response_xml.is_empty() {
            return None;
        }
        let state = super::fumbbl_game_state::FumbblGameState::new(request_url.to_string());
        let parsed = ffb_model::xml::XmlHandler::parse(None, response_xml, Box::new(state));
        parsed.into_any().downcast::<super::fumbbl_game_state::FumbblGameState>().ok().map(|s| *s)
    }

    /// Fetches the auth challenge for the given coach and turns it into a challenge response.
    pub fn get_fumbbl_auth_challenge_response_for_fumbbl_user(
        client: &dyn HttpClient,
        challenge_url_template: &str,
        fumbbl_user: &str,
        fumbbl_user_password: &str,
    ) -> Result<Option<String>, String> {
        let challenge = Self::get_fumbbl_auth_challenge_for(client, challenge_url_template, fumbbl_user)?;
        Ok(match challenge {
            Some(challenge) => Self::create_fumbbl_auth_challenge_response(&challenge, fumbbl_user_password),
            None => None,
        })
    }

    /// Java `createFumbblAuthChallengeResponse(challenge, password)` (:80-90): the password is
    /// the hex of its MD5 (`fromHexString`), the response `PasswordChallenge.createResponse`.
    pub fn create_fumbbl_auth_challenge_response(challenge: &str, password: &str) -> Option<String> {
        use ffb_model::model::password_challenge::PasswordChallenge;
        if challenge.is_empty() || password.is_empty() {
            return None;
        }
        let encoded_password = PasswordChallenge::from_hex_string(password)?;
        PasswordChallenge::create_response(challenge, &encoded_password)
    }

    /// Fetches the auth challenge XML for a specific coach.
    pub fn get_fumbbl_auth_challenge_for(
        client: &dyn HttpClient,
        challenge_url_template: &str,
        coach: &str,
    ) -> Result<Option<String>, String> {
        if coach.is_empty() {
            return Ok(None);
        }
        // Java :98-99: the coach URL-encoded.
        let challenge_url = Self::bind(challenge_url_template, &[&Self::url_encode(coach)]);
        // Java :100-103: the request, and a non-empty answer, at DEBUG.
        log_without_game(client, crate::debug_log::DebugLog::FUMBBL_REQUEST, &challenge_url);
        let response_xml = client.fetch_page(&challenge_url)?;
        if response_xml.is_empty() {
            return Ok(None);
        }
        log_without_game(client, crate::debug_log::DebugLog::FUMBBL_RESPONSE, &response_xml);
        Ok(Self::extract_xml_tag_first(&response_xml, "challenge"))
    }

    /// Builds the FUMBBL_ERROR status message/log line for a failed request.
    pub fn report_fumbbl_error(game_state: Option<&super::fumbbl_game_state::FumbblGameState>) -> String {
        match game_state {
            Some(state) => state.get_description().to_string(),
            None => Self::UNKNOWN_FUMBBL_ERROR.to_string(),
        }
    }

    /// Fetches FUMBBL_TEAM URL for a team id.
    pub fn load_fumbbl_team(client: &dyn HttpClient, team_url_template: &str, team_id: &str) -> Result<Option<String>, String> {
        if team_id.is_empty() {
            return Ok(None);
        }
        let team_url = Self::bind(team_url_template, &[team_id]);
        let team_xml = client.fetch_page(&team_url)?;
        if team_xml.is_empty() {
            return Ok(None);
        }
        Ok(Some(team_xml))
    }

    /// Fetches FUMBBL_ROSTER_TEAM URL for a team id.
    pub fn load_fumbbl_roster_for_team(
        client: &dyn HttpClient,
        roster_url_template: &str,
        team_id: &str,
    ) -> Result<Option<String>, String> {
        if team_id.is_empty() {
            return Ok(None);
        }
        let roster_url = Self::bind(roster_url_template, &[team_id]);
        let roster_xml = client.fetch_page(&roster_url)?;
        if roster_xml.is_empty() {
            return Ok(None);
        }
        Ok(Some(roster_xml))
    }
}

#[cfg(test)]
pub(crate) struct MockHttpClient {
    pub response: Result<String, String>,
}

#[cfg(test)]
impl HttpClient for MockHttpClient {
    fn fetch_page(&self, _url: &str) -> Result<String, String> {
        self.response.clone()
    }

    fn load_file(&self, _url: &str) -> Result<String, String> {
        self.response.clone()
    }

    fn post_multipart_xml(&self, _url: &str, _challenge_response: &str, _result_xml: &str) -> Result<String, String> {
        self.response.clone()
    }

    fn post_authorized_form(&self, _url: &str, _challenge_response: &str, _key: &str, _payload: &str) -> Result<String, String> {
        self.response.clone()
    }

    fn post_file(&self, _url: &str, _file_path: &std::path::Path) -> Result<String, String> {
        self.response.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java UrlEncodedFormEntity(params) (UtilServerHttpClient :103) encodes ISO-8859-1: "é" is
    /// one byte (%E9), a character outside Latin-1 is "?" (%3F), space is "+".
    #[test]
    fn the_talk_form_is_encoded_in_iso_8859_1() {
        assert_eq!(latin1_form_body(&[("response", "a b"), ("talk", "é€*")]), "response=a+b&talk=%E9%3F*");
    }

    /// UtilFumbblRequest :47 and :100-103: a client with the server's log writes the challenge
    /// request (` ->F`), its answer and a gamestate answer (` F->`) at DEBUG without a game id;
    /// a bare client writes nothing.
    #[test]
    fn the_server_client_writes_java_s_request_and_response_lines() {
        let dir = std::env::temp_dir().join(format!("ffb_fumbbl_log_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = std::sync::Arc::new(crate::debug_log::DebugLog::new(
            dir.join("server.log"), dir.clone(), ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, false));
        let client = ServerHttpClient {
            inner: std::sync::Arc::new(MockHttpClient { response: Ok("<challenge>abc</challenge>".into()) }),
            log: Some(log),
        };
        let challenge = UtilFumbblRequest::get_fumbbl_auth_challenge_for(&client, "http://f/c/$1", "Lord Crunchy").unwrap();
        assert_eq!(challenge.as_deref(), Some("abc"));
        UtilFumbblRequest::process_fumbbl_game_state_request(&client, "http://f/g").unwrap();
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        let tails: Vec<&str> = text.lines()
            .filter_map(|l| l.split_once(" -------- ").map(|(_, t)| t))
            .filter(|t| t.starts_with(" ->F") || t.starts_with(" F->"))
            .collect();
        assert_eq!(tails, vec![
            " ->F http://f/c/Lord+Crunchy",
            " F-> <challenge>abc</challenge>",
            " F-> <challenge>abc</challenge>",
        ]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encoding_constant() {
        assert_eq!(UtilFumbblRequest::CHARACTER_ENCODING, "UTF-8");
    }

    #[test]
    fn bind_replaces_placeholders_in_order() {
        let bound = UtilFumbblRequest::bind("http://x/$1/$2", &["10", "20"]);
        assert_eq!(bound, "http://x/10/20");
    }

    #[test]
    fn bind_ignores_out_of_range_placeholder() {
        let bound = UtilFumbblRequest::bind("http://x/$1/$3", &["10", "20"]);
        assert_eq!(bound, "http://x/10/");
    }

    #[test]
    fn extract_xml_tag_follows_javas_non_empty_pattern() {
        // Java `<challenge>([^<]+)</challenge>`: an empty value does not match, and find() keeps
        // scanning the line past it.
        assert_eq!(UtilFumbblRequest::extract_xml_tag_first("<challenge></challenge>", "challenge"), None);
        assert_eq!(UtilFumbblRequest::extract_xml_tag_first("<challenge></challenge><challenge>ab</challenge>", "challenge"),
            Some("ab".to_string()));
        assert_eq!(UtilFumbblRequest::extract_xml_tag_first("<result><b>x</b></result>", "result"), None);
    }

    #[test]
    fn extract_xml_tag_first_returns_first_match() {
        let xml = "<response>OK foo</response>\n<response>OK bar</response>";
        assert_eq!(
            UtilFumbblRequest::extract_xml_tag_first(xml, "response"),
            Some("OK foo".to_string())
        );
    }

    #[test]
    fn extract_xml_tag_last_returns_last_match() {
        let xml = "<response>OK foo</response>\n<response>OK bar</response>";
        assert_eq!(
            UtilFumbblRequest::extract_xml_tag_last(xml, "response"),
            Some("OK bar".to_string())
        );
    }

    #[test]
    fn process_fumbbl_game_state_request_parses_ok_response() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>ok</result><gameid>7</gameid></gamestate>".to_string()),
        };
        let state = UtilFumbblRequest::process_fumbbl_game_state_request(&client, "http://fumbbl/x")
            .unwrap()
            .unwrap();
        assert!(state.is_ok());
        assert_eq!(state.get_game_id(), "7");
    }

    #[test]
    fn process_fumbbl_game_state_request_empty_url_returns_none() {
        let client = MockHttpClient { response: Ok(String::new()) };
        let result = UtilFumbblRequest::process_fumbbl_game_state_request(&client, "").unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn report_fumbbl_error_uses_description_when_present() {
        let mut state = super::super::fumbbl_game_state::FumbblGameState::new("http://x".to_string());
        state.description = "boom".to_string();
        assert_eq!(UtilFumbblRequest::report_fumbbl_error(Some(&state)), "boom");
    }

    #[test]
    fn report_fumbbl_error_uses_unknown_message_when_absent() {
        assert_eq!(
            UtilFumbblRequest::report_fumbbl_error(None),
            "Unknown problem accessing Fumbbl."
        );
    }

    #[test]
    fn get_fumbbl_auth_challenge_for_extracts_challenge() {
        let client = MockHttpClient {
            response: Ok("<challenge>abc123</challenge>".to_string()),
        };
        let challenge =
            UtilFumbblRequest::get_fumbbl_auth_challenge_for(&client, "http://fumbbl/auth/$1", "coach").unwrap();
        assert_eq!(challenge, Some("abc123".to_string()));
    }

    #[test]
    fn load_fumbbl_team_returns_none_for_empty_team_id() {
        let client = MockHttpClient { response: Ok("<team/>".to_string()) };
        let result = UtilFumbblRequest::load_fumbbl_team(&client, "http://fumbbl/team/$1", "").unwrap();
        assert!(result.is_none());
    }

    /// Construction only — does not perform any network I/O.
    #[test]
    fn reqwest_http_client_constructs() {
        let _client = ReqwestHttpClient::new();
        let _default_client = ReqwestHttpClient::default();
    }

    /// Malformed URL should fail fast with an `Err`, without any network round trip.
    #[test]
    fn reqwest_http_client_fetch_page_invalid_url_is_error() {
        let client = ReqwestHttpClient::new();
        let result = client.fetch_page("not-a-valid-url");
        assert!(result.is_err());
    }

    #[test]
    fn reqwest_http_client_load_file_invalid_url_is_error() {
        let client = ReqwestHttpClient::new();
        assert!(client.load_file("not-a-valid-url").is_err());
    }

    #[test]
    fn reqwest_http_client_post_multipart_xml_invalid_url_is_error() {
        let client = ReqwestHttpClient::new();
        assert!(client
            .post_multipart_xml("not-a-valid-url", "chal", "<xml/>")
            .is_err());
    }

    #[test]
    fn reqwest_http_client_post_authorized_form_invalid_url_is_error() {
        let client = ReqwestHttpClient::new();
        assert!(client
            .post_authorized_form("not-a-valid-url", "chal", "chat", "{}")
            .is_err());
    }

    #[test]
    fn reqwest_http_client_post_file_invalid_url_is_error() {
        let client = ReqwestHttpClient::new();
        let missing = std::path::Path::new("does-not-exist.tmp");
        assert!(client.post_file("http://127.0.0.1:0", missing).is_err());
    }

    #[test]
    fn mock_http_client_implements_extended_methods() {
        let client = MockHttpClient { response: Ok("ok".to_string()) };
        assert_eq!(client.load_file("http://x").unwrap(), "ok");
        assert_eq!(client.post_multipart_xml("http://x", "c", "<xml/>").unwrap(), "ok");
        assert_eq!(client.post_authorized_form("http://x", "c", "k", "v").unwrap(), "ok");
        assert_eq!(
            client.post_file("http://x", std::path::Path::new("f")).unwrap(),
            "ok"
        );
    }
}
