/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestRemoveGamestate.
/// Calls FUMBBL_GAMESTATE_REMOVE; always calls server.closeResources(gameId).
pub struct FumbblRequestRemoveGamestate {
    request_url: String,
}

impl FumbblRequestRemoveGamestate {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_GAMESTATE_REMOVE URL with the challenge response and game id bound in,
    /// fetches it, and returns the parsed gamestate response (the rest of Java's `process` is
    /// [`QueuedFumbblRequestRemoveGamestate`]).
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        url_template: &str,
        challenge_response: &str,
        game_id: &str,
    ) -> Result<Option<super::fumbbl_game_state::FumbblGameState>, String> {
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(url_template, &[challenge_response, game_id]);
        self.set_request_url(url);
        super::util_fumbbl_request::UtilFumbblRequest::process_fumbbl_game_state_request(
            client,
            self.get_request_url(),
        )
    }
}

/// Java `FumbblRequestRemoveGamestate.process(ServerRequestProcessor)` (:28-43): the FUMBBL
/// user's challenge response, FUMBBL_GAMESTATE_REMOVE (challenge, game id), reportFumbblError on a
/// bad answer, then `server.closeResources(gameId)` (the game's debug-log files) either way.
pub struct QueuedFumbblRequestRemoveGamestate {
    game_id: i64,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    properties: std::sync::Arc<std::collections::HashMap<String, String>>,
    session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
    debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
}

impl QueuedFumbblRequestRemoveGamestate {
    pub fn new(
        game_id: i64,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        properties: std::sync::Arc<std::collections::HashMap<String, String>>,
        session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
        debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
    ) -> Self {
        Self { game_id, client, properties, session_manager, debug_log }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestRemoveGamestate {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestRemoveGamestate"
    }

    fn process(&self) -> Result<(), String> {
        use super::util_fumbbl_request::UtilFumbblRequest;
        use crate::util::server_url_property::ServerUrlProperty;
        use ffb_engine::i_server_property::IServerProperty as P;
        let challenge_response = UtilFumbblRequest::get_fumbbl_auth_challenge_response_for_fumbbl_user(
            self.client.as_ref(), &ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(&self.properties),
            self.properties.get(P::FUMBBL_USER).map(String::as_str).unwrap_or(""),
            self.properties.get(P::FUMBBL_PASSWORD).map(String::as_str).unwrap_or(""),
        )?.unwrap_or_else(|| "null".to_string()); // Java: an IOException retries (processor); a null challenge binds "null"
        let template = ServerUrlProperty::FUMBBL_GAMESTATE_REMOVE.url(&self.properties);
        let game_id = self.game_id.to_string();
        if let Some(log) = &self.debug_log {
            log.log_flag(ffb_engine::i_server_log_level::IServerLogLevel::INFO, self.game_id,
                crate::debug_log::DebugLog::FUMBBL_REQUEST, &UtilFumbblRequest::bind(&template, &[&challenge_response, &game_id]));
        }
        let state = FumbblRequestRemoveGamestate::new().process(self.client.as_ref(), &template, &challenge_response, &game_id)?;
        if !state.as_ref().is_some_and(|s| s.is_ok()) {
            crate::util::server_game_sync::report_fumbbl_error(
                self.game_id, state.as_ref(), self.debug_log.as_deref(), &self.session_manager);
        }
        if let Some(log) = &self.debug_log {
            log.close_resources(self.game_id);
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

impl Default for FumbblRequestRemoveGamestate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn process_builds_url_with_challenge_and_game_id() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>ok</result></gamestate>".to_string()),
        };
        let mut r = FumbblRequestRemoveGamestate::new();
        let state = r.process(&client, "http://fumbbl/remove/$1/$2", "chal", "5").unwrap().unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/remove/chal/5");
        assert!(state.is_ok());
    }

    /// Java UtilFumbblRequest.getFumbblAuthChallengeFor :116-117: an IOException becomes a
    /// FantasyFootballException, so the request fails and the processor tries it again; the
    /// game's resources are not closed yet.
    #[test]
    fn an_io_failure_on_the_challenge_fails_the_request_for_a_retry() {
        use crate::request::server_request::ServerRequest;
        let client: std::sync::Arc<dyn super::super::util_fumbbl_request::HttpClient + Send + Sync> =
            std::sync::Arc::new(MockHttpClient { response: Err("connection refused".to_string()) });
        let mut properties = std::collections::HashMap::new();
        properties.insert(ffb_engine::i_server_property::IServerProperty::FUMBBL_USER.to_string(), "ffb".to_string());
        let queued = QueuedFumbblRequestRemoveGamestate::new(5, client, std::sync::Arc::new(properties),
            std::sync::Arc::new(std::sync::Mutex::new(crate::net::session_manager::SessionManager::new())), None);
        assert!(queued.process().is_err());
    }
}
