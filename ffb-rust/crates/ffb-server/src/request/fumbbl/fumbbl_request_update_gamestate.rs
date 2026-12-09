/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestUpdateGamestate.
/// In non-testing mode: calls FUMBBL_GAMESTATE_UPDATE with half/turn/scores/spectators.
pub struct FumbblRequestUpdateGamestate {
    request_url: String,
}

impl FumbblRequestUpdateGamestate {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_GAMESTATE_UPDATE URL with challenge/gameId/half/turn/scores/spectators
    /// bound in, fetches it, and returns the parsed gamestate response.
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        url_template: &str,
        challenge_response: &str,
        game_id: &str,
        half: &str,
        turn_nr: &str,
        home_score: &str,
        away_score: &str,
        spectators: &str,
    ) -> Result<Option<super::fumbbl_game_state::FumbblGameState>, String> {
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(
            url_template,
            &[challenge_response, game_id, half, turn_nr, home_score, away_score, spectators],
        );
        self.set_request_url(url);
        // Java :41: the request at DEBUG under the game id.
        if let Some(log) = client.debug_log() {
            log.log_flag(ffb_engine::i_server_log_level::IServerLogLevel::DEBUG, game_id.parse().unwrap_or(0),
                crate::debug_log::DebugLog::FUMBBL_REQUEST, self.get_request_url());
        }
        super::util_fumbbl_request::UtilFumbblRequest::process_fumbbl_game_state_request(
            client,
            self.get_request_url(),
        )
    }
}

/// Java `FumbblRequestUpdateGamestate.process(ServerRequestProcessor)` (:31-46) on the processor,
/// queued by StepEndTurn's `updateFumbblGame`: the FUMBBL user's challenge response first, then --
/// for a game that is not a test -- the half, turn, scores and spectators as they are when the
/// request runs; an I/O failure throws and the processor retries it.
pub struct QueuedFumbblRequestUpdateGamestate {
    game_id: i64,
    game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
}

impl QueuedFumbblRequestUpdateGamestate {
    pub fn new(
        game_id: i64,
        game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
    ) -> Self {
        Self { game_id, game_cache, client, session_manager }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestUpdateGamestate {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestUpdateGamestate"
    }

    fn process(&self) -> Result<(), String> {
        use crate::util::server_url_property::ServerUrlProperty;
        use ffb_engine::i_server_property::IServerProperty as P;
        let (properties, debug_log) = {
            let gc = self.game_cache.lock().unwrap();
            (gc.properties(), gc.debug_log())
        };
        // Java :33: asked before the testing check; an IOException retries, null binds "null".
        let challenge_response = super::util_fumbbl_request::UtilFumbblRequest::get_fumbbl_auth_challenge_response_for_fumbbl_user(
            self.client.as_ref(), &ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(&properties),
            properties.get(P::FUMBBL_USER).map(String::as_str).unwrap_or(""),
            properties.get(P::FUMBBL_PASSWORD).map(String::as_str).unwrap_or(""),
        )?.unwrap_or_else(|| "null".to_string());
        // Java :34-37: the game as it is now.
        let values = {
            let gc = self.game_cache.lock().unwrap();
            let Some(game) = gc.get_game_state_by_id(self.game_id).and_then(|gs| gs.get_game()) else {
                return Ok(());
            };
            if game.testing {
                return Ok(());
            }
            let turn_nr = if game.home_playing { game.turn_data_home.turn_nr } else { game.turn_data_away.turn_nr };
            (game.half, turn_nr, game.game_result.home.score, game.game_result.away.score)
        };
        let spectators = self.session_manager.lock().unwrap().get_sessions_of_spectators(self.game_id).len();
        let mut request = FumbblRequestUpdateGamestate::new();
        let state = request.process(
            self.client.as_ref(), &ServerUrlProperty::FUMBBL_GAMESTATE_UPDATE.url(&properties), &challenge_response,
            &self.game_id.to_string(), &values.0.to_string(), &values.1.to_string(),
            &values.2.to_string(), &values.3.to_string(), &spectators.to_string(),
        )?;
        // Java :43-45.
        if !state.as_ref().is_some_and(|s| s.is_ok()) {
            crate::util::server_game_sync::report_fumbbl_error(
                self.game_id, state.as_ref(), debug_log.as_deref(), &self.session_manager);
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

impl Default for FumbblRequestUpdateGamestate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn process_builds_url_with_all_fields() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>ok</result></gamestate>".to_string()),
        };
        let mut r = FumbblRequestUpdateGamestate::new();
        let state = r
            .process(
                &client,
                "http://fumbbl/update/$1/$2/$3/$4/$5/$6/$7",
                "chal",
                "5",
                "1",
                "3",
                "2",
                "1",
                "4",
            )
            .unwrap()
            .unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/update/chal/5/1/3/2/1/4");
        assert!(state.is_ok());
    }
}
