/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestCreateGamestate.
/// In non-testing mode: calls FUMBBL_GAMESTATE_CREATE with challenge + gameId + teamIds.
pub struct FumbblRequestCreateGamestate {
    request_url: String,
}

impl FumbblRequestCreateGamestate {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_GAMESTATE_CREATE URL from `url_template` with the auth challenge
    /// response, game id and home/away team ids bound in, fetches it, and returns the parsed
    /// gamestate response.
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        url_template: &str,
        challenge_response: &str,
        game_id: &str,
        home_team_id: &str,
        away_team_id: &str,
    ) -> Result<Option<super::fumbbl_game_state::FumbblGameState>, String> {
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(
            url_template,
            &[challenge_response, game_id, home_team_id, away_team_id],
        );
        self.set_request_url(url);
        super::util_fumbbl_request::UtilFumbblRequest::process_fumbbl_game_state_request(
            client,
            self.get_request_url(),
        )
    }
}

/// Java `FumbblRequestCreateGamestate.process(ServerRequestProcessor)` (:31-52) on the processor.
pub struct QueuedFumbblRequestCreateGamestate {
    game_id: i64,
    game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    communication: crate::net::server_communication::ServerCommunication,
}

impl QueuedFumbblRequestCreateGamestate {
    pub fn new(
        game_id: i64,
        game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        communication: crate::net::server_communication::ServerCommunication,
    ) -> Self {
        Self { game_id, game_cache, client, communication }
    }

    fn created(&self) {
        self.communication.receive_internal(
            crate::net::commands::any_internal_server_command::AnyInternalServerCommand::FumbblGameCreated(
                crate::net::commands::internal_server_command_fumbbl_game_created::InternalServerCommandFumbblGameCreated::new(self.game_id)),
            0,
        );
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestCreateGamestate {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestCreateGamestate"
    }

    fn process(&self) -> Result<(), String> {
        use crate::util::server_url_property::ServerUrlProperty;
        use ffb_engine::i_server_property::IServerProperty as P;
        let (testing, home_id, away_id, properties, debug_log) = {
            let gc = self.game_cache.lock().unwrap();
            let Some(game) = gc.get_game_state_by_id(self.game_id).and_then(|gs| gs.get_game()) else {
                return Ok(());
            };
            (game.testing, game.team_home.id.clone(), game.team_away.id.clone(), gc.properties(), gc.debug_log())
        };
        // Java :33: the FUMBBL user's challenge response, asked first in either case.
        let challenge_response = super::util_fumbbl_request::UtilFumbblRequest::get_fumbbl_auth_challenge_response_for_fumbbl_user(
            self.client.as_ref(), &ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(&properties),
            properties.get(P::FUMBBL_USER).map(String::as_str).unwrap_or(""),
            properties.get(P::FUMBBL_PASSWORD).map(String::as_str).unwrap_or(""),
        )?.unwrap_or_else(|| "null".to_string()); // Java: an IOException retries (processor); a null challenge binds "null"
        if testing {
            // Java :47-50.
            self.created();
            return Ok(());
        }
        let template = ServerUrlProperty::FUMBBL_GAMESTATE_CREATE.url(&properties);
        let mut request = FumbblRequestCreateGamestate::new();
        request.set_request_url(super::util_fumbbl_request::UtilFumbblRequest::bind(
            &template, &[&challenge_response, &self.game_id.to_string(), &home_id, &away_id]));
        if let Some(log) = &debug_log {
            log.log_flag(ffb_engine::i_server_log_level::IServerLogLevel::INFO, self.game_id,
                crate::debug_log::DebugLog::FUMBBL_REQUEST, request.get_request_url());
        }
        let state = request.process(self.client.as_ref(), &template, &challenge_response,
            &self.game_id.to_string(), &home_id, &away_id)?;
        match &state {
            Some(s) if s.is_ok() => self.created(),
            _ => crate::util::server_game_sync::report_fumbbl_error(
                self.game_id, state.as_ref(), debug_log.as_deref(), &self.communication.session_manager()),
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

impl Default for FumbblRequestCreateGamestate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn process_builds_url_with_challenge_and_ids() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>ok</result></gamestate>".to_string()),
        };
        let mut r = FumbblRequestCreateGamestate::new();
        let state = r
            .process(&client, "http://fumbbl/create/$1/$2/$3/$4", "chal", "5", "10", "20")
            .unwrap()
            .unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/create/chal/5/10/20");
        assert!(state.is_ok());
    }

    /// Java process (:31-52): a test game is created without asking FUMBBL; an ok answer creates
    /// it (FumbblGameCreated queued); a failed one is reportFumbblError and nothing is queued.
    #[test]
    fn the_queued_create_dispatches_game_created_or_reports() {
        use crate::request::server_request::ServerRequest;
        use std::sync::{Arc, Mutex};
        let run = |testing: bool, answer: &str| {
            let mut gc = crate::game_cache::GameCache::new();
            gc.set_properties(Arc::new(std::collections::HashMap::from([
                ("fumbbl.gamestate.create".to_string(), "http://f/create/$1/$2/$3/$4".to_string())])));
            let id = gc.create_game_state();
            gc.get_game_state_by_id_mut(id).unwrap().get_game_mut().unwrap().testing = testing;
            let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
            let (session_tx, session_rx) = tokio::sync::mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(2, id, "c".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], session_tx);
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let communication = crate::net::server_communication::ServerCommunication::from_parts(
                tx, sm, Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
            let client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync> =
                Arc::new(MockHttpClient { response: Ok(answer.to_string()) });
            QueuedFumbblRequestCreateGamestate::new(id, Arc::new(Mutex::new(gc)), client, communication).process().unwrap();
            (rx, session_rx)
        };
        let created = |rx: &mut tokio::sync::mpsc::UnboundedReceiver<crate::model::received_command::ReceivedCommand>| matches!(
            rx.try_recv().map(|c| c.command),
            Ok(crate::model::received_command::ReceivedNetCommand::Internal(
                crate::net::commands::any_internal_server_command::AnyInternalServerCommand::FumbblGameCreated(_))));
        let (mut rx, _s) = run(true, "");
        assert!(created(&mut rx));
        let (mut rx, mut s) = run(false, "<gamestate><result>ok</result></gamestate>");
        assert!(created(&mut rx));
        assert!(s.try_recv().is_err());
        let (mut rx, mut s) = run(false, "<gamestate><result>fail</result><description>no</description></gamestate>");
        assert!(rx.try_recv().is_err());
        let status: serde_json::Value = serde_json::from_str(&s.try_recv().unwrap()).unwrap();
        assert_eq!(status["message"], "no");
    }

    #[test]
    fn process_failure_reports_error() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>fail</result></gamestate>".to_string()),
        };
        let mut r = FumbblRequestCreateGamestate::new();
        let state = r
            .process(&client, "http://fumbbl/create/$1/$2/$3/$4", "chal", "5", "10", "20")
            .unwrap()
            .unwrap();
        assert!(!state.is_ok());
    }
}
