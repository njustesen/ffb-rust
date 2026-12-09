/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestCheckAuthorization.
/// POSTs coach+password to FUMBBL_AUTH_RESPONSE; on OK dispatches JoinApproved command.
pub struct FumbblRequestCheckAuthorization {
    pub coach: String,
    pub password: String,
    pub game_id: i64,
    pub game_name: String,
    pub team_id: String,
    request_url: String,
}

impl FumbblRequestCheckAuthorization {
    pub fn new(coach: String, password: String, game_id: i64, game_name: String, team_id: String) -> Self {
        Self {
            coach,
            password,
            game_id,
            game_name,
            team_id,
            request_url: String::new(),
        }
    }

    pub fn get_coach(&self) -> &str {
        &self.coach
    }

    pub fn get_game_id(&self) -> i64 {
        self.game_id
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_AUTH_RESPONSE URL from `auth_url_template` (a `$1`/`$2`-style template,
    /// see [`super::util_fumbbl_request::UtilFumbblRequest::bind`]), fetches it, and parses the
    /// `<response>` tag: "OK ..." means the password was accepted, and any tokens after "OK" are
    /// returned as account properties.
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        auth_url_template: &str,
    ) -> Result<(bool, Vec<String>), String> {
        let mut password_ok = false;
        let mut account_properties = Vec::new();

        if !self.coach.is_empty() && !self.password.is_empty() {
            // Java :91-93: coach and password URL-encoded.
            use super::util_fumbbl_request::UtilFumbblRequest as U;
            let url = U::bind(auth_url_template, &[&U::url_encode(&self.coach), &U::url_encode(&self.password)]);
            self.set_request_url(url);
            use crate::debug_log::DebugLog;
            use ffb_engine::i_server_log_level::IServerLogLevel;
            // Java :94-96: the request and the answer at DEBUG, under the game id.
            if let Some(log) = client.debug_log() {
                log.log_flag(IServerLogLevel::DEBUG, self.game_id, DebugLog::FUMBBL_REQUEST, self.get_request_url());
            }
            let response_xml = client.fetch_page(self.get_request_url())?;
            if let Some(log) = client.debug_log() {
                log.log_flag(IServerLogLevel::DEBUG, self.game_id, DebugLog::FUMBBL_RESPONSE, &response_xml);
            }
            if !response_xml.is_empty() {
                if let Some(response) =
                    super::util_fumbbl_request::UtilFumbblRequest::extract_xml_tag_last(&response_xml, "response")
                {
                    password_ok = response.starts_with("OK");
                    let mut segments = response.split(' ');
                    segments.next(); // "OK"
                    account_properties = segments.map(|s| s.to_string()).collect();
                }
            }
        }
        Ok((password_ok, account_properties))
    }
}

/// The request on the processor, Java `process` (:83-131) end to end: on an OK answer
/// `InternalServerCommandJoinApproved(gameId, gameName, coach, teamId, mode, accountProperties)`
/// goes back to the dispatch queue with the session, otherwise the session gets
/// ERROR_WRONG_PASSWORD. (Java's null coach / password -- no request -- is the empty string here.)
pub struct QueuedFumbblRequestCheckAuthorization {
    request: std::sync::Mutex<FumbblRequestCheckAuthorization>,
    /// Java `fMode` (`ClientMode` name).
    client_mode: String,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    auth_url_template: String,
    communication: crate::net::server_communication::ServerCommunication,
    session_id: crate::model::received_command::SessionId,
}

impl QueuedFumbblRequestCheckAuthorization {
    pub fn new(
        request: FumbblRequestCheckAuthorization,
        client_mode: String,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        auth_url_template: impl Into<String>,
        communication: crate::net::server_communication::ServerCommunication,
        session_id: crate::model::received_command::SessionId,
    ) -> Self {
        Self {
            request: std::sync::Mutex::new(request), client_mode, client,
            auth_url_template: auth_url_template.into(), communication, session_id,
        }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestCheckAuthorization {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestCheckAuthorization"
    }

    fn process(&self) -> Result<(), String> {
        let mut request = self.request.lock().unwrap();
        // Java :116-118: an I/O failure is a FantasyFootballException.
        let (password_ok, account_properties) = request.process(self.client.as_ref(), &self.auth_url_template)?;
        if password_ok {
            let approved = crate::net::commands::internal_server_command_join_approved::InternalServerCommandJoinApproved::new(
                request.game_id, request.game_name.clone(), request.coach.clone(), request.team_id.clone(),
                self.client_mode.clone(), account_properties);
            self.communication.receive_internal(
                crate::net::commands::any_internal_server_command::AnyInternalServerCommand::JoinApproved(approved),
                self.session_id,
            );
        } else {
            // Java :123 `sendStatus(getSession(), ServerStatus.ERROR_WRONG_PASSWORD, null)`.
            // sendStatus(Session) -> send(Session[], command, true): logged at DEBUG.
            let status = ffb_protocol::commands::server_command_status::ServerCommandStatus::with_null_message(
                ffb_model::enums::ServerStatus::ErrorWrongPassword);
            let sm = self.communication.session_manager();
            let sm = sm.lock().unwrap();
            crate::util::server_game_sync::send_sessions_logged(
                self.client.debug_log(), &sm, &[self.session_id], &status.to_json_value().to_string());
        }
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

    #[test]
    fn process_builds_url_from_coach_and_password() {
        let client = MockHttpClient {
            response: Ok("<response>OK</response>".to_string()),
        };
        let mut r = FumbblRequestCheckAuthorization::new(
            "coach".to_string(),
            "pass".to_string(),
            1,
            "game".to_string(),
            "team".to_string(),
        );
        r.process(&client, "http://fumbbl/auth/$1/$2").unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/auth/coach/pass");
    }

    #[test]
    fn process_ok_response_returns_password_ok() {
        let client = MockHttpClient {
            response: Ok("<response>OK premium</response>".to_string()),
        };
        let mut r = FumbblRequestCheckAuthorization::new(
            "coach".to_string(),
            "pass".to_string(),
            1,
            "game".to_string(),
            "team".to_string(),
        );
        let (ok, props) = r.process(&client, "http://fumbbl/auth/$1/$2").unwrap();
        assert!(ok);
        assert_eq!(props, vec!["premium".to_string()]);
    }

    #[test]
    fn process_wrong_password_response_is_not_ok() {
        let client = MockHttpClient {
            response: Ok("<response>WRONG</response>".to_string()),
        };
        let mut r = FumbblRequestCheckAuthorization::new(
            "coach".to_string(),
            "pass".to_string(),
            1,
            "game".to_string(),
            "team".to_string(),
        );
        let (ok, _) = r.process(&client, "http://fumbbl/auth/$1/$2").unwrap();
        assert!(!ok);
    }

    /// Java :119-130: OK -> JoinApproved (game, name, coach, team, mode, the account properties
    /// after "OK") with the session; anything else -> ERROR_WRONG_PASSWORD to the session.
    #[test]
    fn the_queued_check_approves_or_rejects_the_join() {
        use crate::request::server_request::ServerRequest;
        use std::sync::{Arc, Mutex};
        let run = |answer: &str| {
            let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
            let (session_tx, session_rx) = tokio::sync::mpsc::unbounded_channel();
            sm.lock().unwrap().register_socket(5, session_tx);
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let communication = crate::net::server_communication::ServerCommunication::from_parts(
                tx, sm, Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
            let request = FumbblRequestCheckAuthorization::new("Lord Crunchy".into(), "pw".into(), 0, "G1".into(), "t7".into());
            let client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync> =
                Arc::new(MockHttpClient { response: Ok(answer.to_string()) });
            QueuedFumbblRequestCheckAuthorization::new(request, "PLAYER".into(), client, "a/$1/$2", communication, 5)
                .process().unwrap();
            (rx, session_rx)
        };
        let (mut rx, mut session_rx) = run("<response>OK DEV</response>");
        match rx.try_recv().unwrap() {
            crate::model::received_command::ReceivedCommand { session_id: 5, command: crate::model::received_command::ReceivedNetCommand::Internal(
                crate::net::commands::any_internal_server_command::AnyInternalServerCommand::JoinApproved(cmd)), .. } => {
                assert_eq!((cmd.get_game_name(), cmd.get_coach(), cmd.get_team_id(), cmd.get_client_mode()), ("G1", "Lord Crunchy", "t7", "PLAYER"));
                assert_eq!(cmd.get_account_properties(), &["DEV".to_string()]);
            }
            _ => panic!("expected JoinApproved for session 5"),
        }
        assert!(session_rx.try_recv().is_err());

        let (mut rx, mut session_rx) = run("<response>FAIL</response>");
        assert!(rx.try_recv().is_err());
        let status: serde_json::Value = serde_json::from_str(&session_rx.try_recv().unwrap()).unwrap();
        assert_eq!(status["serverStatus"], ffb_model::enums::ServerStatus::ErrorWrongPassword.name());
    }

    #[test]
    fn process_missing_coach_or_password_skips_request() {
        let client = MockHttpClient { response: Ok(String::new()) };
        let mut r = FumbblRequestCheckAuthorization::new(
            String::new(),
            "pass".to_string(),
            1,
            "game".to_string(),
            "team".to_string(),
        );
        let (ok, props) = r.process(&client, "http://fumbbl/auth/$1/$2").unwrap();
        assert!(!ok);
        assert!(props.is_empty());
        assert_eq!(r.get_request_url(), "");
    }
}
