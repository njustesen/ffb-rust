/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestPasswordChallenge.
/// Fetches FUMBBL_AUTH_CHALLENGE URL, extracts challenge from XML, sends to session.
pub struct FumbblRequestPasswordChallenge {
    pub coach: String,
    request_url: String,
}

impl FumbblRequestPasswordChallenge {
    pub fn new(coach: String) -> Self {
        Self { coach, request_url: String::new() }
    }

    pub fn get_coach(&self) -> &str {
        &self.coach
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_AUTH_CHALLENGE URL for the coach, fetches it, and extracts the
    /// `<challenge>` value from the response (mirrors Java's `_PATTERN_CHALLENGE` matcher loop).
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        challenge_url_template: &str,
    ) -> Result<Option<String>, String> {
        // Java :49-50: the coach URL-encoded.
        use super::util_fumbbl_request::UtilFumbblRequest as U;
        let url = U::bind(challenge_url_template, &[&U::url_encode(&self.coach)]);
        self.set_request_url(url);
        // Java :51-54: the request, and a non-empty answer, at DEBUG without a game id.
        use crate::debug_log::DebugLog;
        use ffb_engine::i_server_log_level::IServerLogLevel;
        if let Some(log) = client.debug_log() {
            log.log_with_out_game_id_flag(IServerLogLevel::DEBUG, DebugLog::FUMBBL_REQUEST, self.get_request_url());
        }
        let response_xml = client.fetch_page(self.get_request_url())?;
        if response_xml.is_empty() {
            return Ok(None);
        }
        if let Some(log) = client.debug_log() {
            log.log_with_out_game_id_flag(IServerLogLevel::DEBUG, DebugLog::FUMBBL_RESPONSE, &response_xml);
        }
        Ok(super::util_fumbbl_request::UtilFumbblRequest::extract_xml_tag_first(
            &response_xml,
            "challenge",
        ))
    }
}

/// The request on the processor, Java `FumbblRequestPasswordChallenge.process` (:44-66): the
/// challenge fetched, then `communication.sendPasswordChallenge(session, challenge)`. An
/// IOException throws (FantasyFootballException): nothing is sent and the processor tries again.
pub struct QueuedFumbblRequestPasswordChallenge {
    request: std::sync::Mutex<FumbblRequestPasswordChallenge>,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    challenge_url_template: String,
    session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
    session_id: crate::model::received_command::SessionId,
}

impl QueuedFumbblRequestPasswordChallenge {
    pub fn new(
        coach: String,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        challenge_url_template: String,
        session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
        session_id: crate::model::received_command::SessionId,
    ) -> Self {
        Self { request: std::sync::Mutex::new(FumbblRequestPasswordChallenge::new(coach)), client,
            challenge_url_template, session_manager, session_id }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestPasswordChallenge {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestPasswordChallenge"
    }

    fn process(&self) -> Result<(), String> {
        let challenge = self.request.lock().unwrap().process(self.client.as_ref(), &self.challenge_url_template)?;
        let command = ffb_protocol::commands::server_command_password_challenge::ServerCommandPasswordChallenge::with_challenge(challenge);
        self.session_manager.lock().unwrap().send_to(self.session_id, &command.to_json_value().to_string());
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    /// Java FumbblRequestPasswordChallenge.process: the challenge goes to the session; an I/O
    /// failure throws, so nothing is sent and the processor retries.
    #[test]
    fn the_queued_request_sends_the_challenge_or_fails_for_a_retry() {
        use crate::request::server_request::ServerRequest;
        let run = |response: Result<String, String>| {
            let sm = std::sync::Arc::new(std::sync::Mutex::new(crate::net::session_manager::SessionManager::new()));
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            sm.lock().unwrap().register_socket(3, tx);
            let client: std::sync::Arc<dyn super::super::util_fumbbl_request::HttpClient + Send + Sync> =
                std::sync::Arc::new(MockHttpClient { response });
            let result = QueuedFumbblRequestPasswordChallenge::new("coach".into(), client, "c/$1".into(), sm, 3).process();
            (result, rx)
        };
        let (result, mut rx) = run(Ok("<challenge>abc</challenge>".into()));
        assert!(result.is_ok());
        assert!(rx.try_recv().unwrap().contains("\"challenge\":\"abc\""));
        let (result, mut rx) = run(Err("down".into()));
        assert!(result.is_err());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn process_builds_url_and_extracts_challenge() {
        let client = MockHttpClient {
            response: Ok("<challenge>abc123</challenge>".to_string()),
        };
        let mut r = FumbblRequestPasswordChallenge::new("coach".to_string());
        let challenge = r.process(&client, "http://fumbbl/auth/challenge/$1").unwrap();
        assert_eq!(challenge, Some("abc123".to_string()));
        assert_eq!(r.get_request_url(), "http://fumbbl/auth/challenge/coach");
    }

    #[test]
    fn process_empty_response_returns_none() {
        let client = MockHttpClient { response: Ok(String::new()) };
        let mut r = FumbblRequestPasswordChallenge::new("coach".to_string());
        let challenge = r.process(&client, "http://fumbbl/auth/challenge/$1").unwrap();
        assert!(challenge.is_none());
    }
}
