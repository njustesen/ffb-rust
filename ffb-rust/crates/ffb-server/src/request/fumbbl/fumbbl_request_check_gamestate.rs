/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestCheckGamestate.
pub struct FumbblRequestCheckGamestate {
    request_url: String,
}

impl FumbblRequestCheckGamestate {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_GAMESTATE_CHECK (or FUMBBL_GAMESTATE_OPTIONS when `testing`) URL from
    /// `url_template` with the home/away team ids bound in, fetches it, and returns the parsed
    /// gamestate response.
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        url_template: &str,
        home_team_id: &str,
        away_team_id: &str,
    ) -> Result<Option<super::fumbbl_game_state::FumbblGameState>, String> {
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(url_template, &[home_team_id, away_team_id]);
        self.set_request_url(url);
        super::util_fumbbl_request::UtilFumbblRequest::process_fumbbl_game_state_request(
            client,
            self.get_request_url(),
        )
    }
}

/// Java `FumbblRequestCheckGamestate.process(ServerRequestProcessor)` (:32-71) on the request
/// processor: the game's FUMBBL options read, the options copied into the game and
/// `InternalServerCommandFumbblGameChecked` handed back to the dispatch queue.
pub struct QueuedFumbblRequestCheckGamestate {
    game_id: i64,
    game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    communication: crate::net::server_communication::ServerCommunication,
}

impl QueuedFumbblRequestCheckGamestate {
    pub fn new(
        game_id: i64,
        game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        communication: crate::net::server_communication::ServerCommunication,
    ) -> Self {
        Self { game_id, game_cache, client, communication }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestCheckGamestate {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestCheckGamestate"
    }

    fn process(&self) -> Result<(), String> {
        use crate::util::server_url_property::ServerUrlProperty;
        use ffb_engine::i_server_log_level::IServerLogLevel;
        let (testing, home_id, away_id, properties, debug_log) = {
            let gc = self.game_cache.lock().unwrap();
            let Some(game) = gc.get_game_state_by_id(self.game_id).and_then(|gs| gs.get_game()) else {
                return Ok(());
            };
            (game.testing, game.team_home.id.clone(), game.team_away.id.clone(), gc.properties(), gc.debug_log())
        };
        // Java :37-38 / :51-52: GAMESTATE_OPTIONS for a test game, GAMESTATE_CHECK otherwise.
        let template = if testing { ServerUrlProperty::FUMBBL_GAMESTATE_OPTIONS } else { ServerUrlProperty::FUMBBL_GAMESTATE_CHECK }
            .url(&properties);
        let mut request = FumbblRequestCheckGamestate::new();
        request.set_request_url(super::util_fumbbl_request::UtilFumbblRequest::bind(&template, &[&home_id, &away_id]));
        if let Some(log) = &debug_log {
            log.log_flag(IServerLogLevel::DEBUG, self.game_id, crate::debug_log::DebugLog::FUMBBL_REQUEST, request.get_request_url());
        }
        // Java :40 / :54: an I/O failure is a FantasyFootballException (the processor logs it).
        let state = request.process(self.client.as_ref(), &template, &home_id, &away_id)?;
        if !testing && !state.as_ref().is_some_and(|s| s.is_ok()) {
            // Java :55-56.
            crate::util::server_game_sync::report_fumbbl_error(
                self.game_id, state.as_ref(), debug_log.as_deref(), &self.communication.session_manager());
            return Ok(());
        }
        let Some(state) = state else { return Ok(()) }; // Java :41 (test game, no answer)
        {
            let mut gc = self.game_cache.lock().unwrap();
            let Some(game) = gc.get_game_state_by_id_mut(self.game_id).and_then(|gs| gs.get_game_mut()) else {
                return Ok(());
            };
            // Java :42 / :58 `game.getOptions().init(fumbblGameState.getOptions())`.
            game.options.init(Some(state.get_options()));
            if let Some(log) = &debug_log {
                log.log(IServerLogLevel::TRACE, self.game_id, &game.options.to_json_value().to_string());
            }
            if !testing {
                // Java :61 `game.setTesting(game.isTesting() || TEST_MODE enabled)`.
                let test_mode = game.options
                    .get_option_with_default(ffb_model::option::game_option_id::GameOptionId::TEST_MODE)
                    .get_value_as_string() == "true";
                game.testing = game.testing || test_mode;
            }
        }
        // Java :46-48 / :62-64 `server.getCommunication().handleCommand(gameCheckedCommand)`.
        self.communication.receive_internal(
            crate::net::commands::any_internal_server_command::AnyInternalServerCommand::FumbblGameChecked(
                crate::net::commands::internal_server_command_fumbbl_game_checked::InternalServerCommandFumbblGameChecked::new(self.game_id)),
            0,
        );
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

impl Default for FumbblRequestCheckGamestate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn process_builds_url_with_team_ids() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>ok</result></gamestate>".to_string()),
        };
        let mut r = FumbblRequestCheckGamestate::new();
        let state = r
            .process(&client, "http://fumbbl/check/$1/$2", "10", "20")
            .unwrap()
            .unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/check/10/20");
        assert!(state.is_ok());
    }

    struct Recording { answer: String, urls: std::sync::Mutex<Vec<String>> }
    impl super::super::util_fumbbl_request::HttpClient for Recording {
        fn fetch_page(&self, url: &str) -> Result<String, String> {
            self.urls.lock().unwrap().push(url.to_string());
            Ok(self.answer.clone())
        }
        fn load_file(&self, _: &str) -> Result<String, String> { unimplemented!() }
        fn post_multipart_xml(&self, _: &str, _: &str, _: &str) -> Result<String, String> { unimplemented!() }
        fn post_authorized_form(&self, _: &str, _: &str, _: &str, _: &str) -> Result<String, String> { unimplemented!() }
        fn post_file(&self, _: &str, _: &std::path::Path) -> Result<String, String> { unimplemented!() }
    }

    type Fixture = (
        std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>, i64,
        crate::net::server_communication::ServerCommunication,
        tokio::sync::mpsc::UnboundedReceiver<crate::model::received_command::ReceivedCommand>,
        tokio::sync::mpsc::UnboundedReceiver<String>,
    );

    /// A FUMBBL-mode game "h" v "a" with one player session (3) and the two gamestate URLs.
    fn fixture(testing: bool) -> Fixture {
        use std::sync::{Arc, Mutex};
        let mut gc = crate::game_cache::GameCache::new();
        gc.set_properties(Arc::new(std::collections::HashMap::from([
            ("fumbbl.gamestate.check".to_string(), "http://f/check/$1/$2".to_string()),
            ("fumbbl.gamestate.options".to_string(), "http://f/options/$1/$2".to_string()),
        ])));
        let id = gc.create_game_state();
        let team = |tid: &str| {
            let mut t = ffb_model::model::team::Team::default();
            t.id = tid.into();
            t.name = tid.into();
            t
        };
        let (home, away) = (team("h"), team("a"));
        let gs = gc.get_game_state_by_id_mut(id).unwrap();
        gs.start_game(home, away, ffb_model::enums::Rules::Bb2025, 0);
        gs.get_game_mut().unwrap().testing = testing;
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (session_tx, session_rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(3, id, "c".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], session_tx);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let communication = crate::net::server_communication::ServerCommunication::from_parts(
            tx, sm, Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
        (Arc::new(Mutex::new(gc)), id, communication, rx, session_rx)
    }

    fn run(f: &Fixture, answer: &str) -> Vec<String> {
        use crate::request::server_request::ServerRequest;
        let client = std::sync::Arc::new(Recording { answer: answer.into(), urls: Default::default() });
        QueuedFumbblRequestCheckGamestate::new(f.1, std::sync::Arc::clone(&f.0), client.clone(), f.2.clone())
            .process().unwrap();
        let urls = client.urls.lock().unwrap().clone();
        urls
    }

    fn game_checked_queued(rx: &mut tokio::sync::mpsc::UnboundedReceiver<crate::model::received_command::ReceivedCommand>) -> bool {
        matches!(rx.try_recv().map(|c| c.command), Ok(crate::model::received_command::ReceivedNetCommand::Internal(
            crate::net::commands::any_internal_server_command::AnyInternalServerCommand::FumbblGameChecked(_))))
    }

    /// Java :50-65: GAMESTATE_CHECK with the team ids; an ok answer's options go into the game,
    /// TEST_MODE makes it a test game, and FumbblGameChecked is queued.
    #[test]
    fn an_ok_check_copies_the_options_and_queues_game_checked() {
        let mut f = fixture(false);
        let urls = run(&f, r#"<gamestate><result>ok</result><options><option name="overtime" value="true"/><option name="testMode" value="true"/></options></gamestate>"#);
        assert_eq!(urls, vec!["http://f/check/h/a".to_string()]);
        {
            let gc = f.0.lock().unwrap();
            let game = gc.get_game_state_by_id(f.1).unwrap().get_game().unwrap();
            assert_eq!(game.options.get("overtime"), Some("true"));
            assert!(game.testing);
        }
        assert!(game_checked_queued(&mut f.3));
        assert!(f.4.try_recv().is_err());
    }

    /// Java :55-56 -> reportFumbblError (:121-134): FUMBBL_ERROR with the description to the
    /// game's sessions; nothing is queued.
    #[test]
    fn a_failed_check_reports_fumbbl_error_and_queues_nothing() {
        let mut f = fixture(false);
        run(&f, "<gamestate><result>fail</result><description>Team not ready</description></gamestate>");
        let status: serde_json::Value = serde_json::from_str(&f.4.try_recv().unwrap()).unwrap();
        assert_eq!(status["message"], "Team not ready");
        assert!(f.3.try_recv().is_err());
    }

    /// Java :36-48: a test game reads GAMESTATE_OPTIONS and needs no ok result.
    #[test]
    fn a_test_game_reads_the_options_url() {
        let mut f = fixture(true);
        let urls = run(&f, r#"<gamestate><options><option name="overtime" value="true"/></options></gamestate>"#);
        assert_eq!(urls, vec!["http://f/options/h/a".to_string()]);
        assert!(game_checked_queued(&mut f.3));
    }

    #[test]
    fn process_not_ok_result_is_reported() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>fail</result><description>bad</description></gamestate>".to_string()),
        };
        let mut r = FumbblRequestCheckGamestate::new();
        let state = r
            .process(&client, "http://fumbbl/check/$1/$2", "10", "20")
            .unwrap()
            .unwrap();
        assert!(!state.is_ok());
    }
}
