/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestResumeGamestate.
/// In non-testing mode: calls FUMBBL_GAMESTATE_RESUME with game state fields.
pub struct FumbblRequestResumeGamestate {
    request_url: String,
}

impl FumbblRequestResumeGamestate {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FUMBBL_GAMESTATE_RESUME URL with challenge/gameId/teamIds/half/turn/scores/
    /// spectators bound in, fetches it, and returns the parsed gamestate response.
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        url_template: &str,
        challenge_response: &str,
        game_id: &str,
        home_team_id: &str,
        away_team_id: &str,
        half: &str,
        turn_nr: &str,
        home_score: &str,
        away_score: &str,
        spectators: &str,
    ) -> Result<Option<super::fumbbl_game_state::FumbblGameState>, String> {
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(
            url_template,
            &[
                challenge_response,
                game_id,
                home_team_id,
                away_team_id,
                half,
                turn_nr,
                home_score,
                away_score,
                spectators,
            ],
        );
        self.set_request_url(url);
        super::util_fumbbl_request::UtilFumbblRequest::process_fumbbl_game_state_request(
            client,
            self.get_request_url(),
        )
    }
}

/// What FumbblRequestResumeGamestate reads from the game (:35-41), taken when it is queued.
#[derive(Debug, Clone, PartialEq)]
pub struct ResumeSnapshot {
    pub game_id: i64,
    pub testing: bool,
    pub home_team_id: String,
    pub away_team_id: String,
    pub half: i32,
    pub turn_nr: i32,
    pub home_score: i32,
    pub away_score: i32,
}

impl ResumeSnapshot {
    /// The game's values (Java `game.getTurnData()`: the turn data of the team now playing).
    pub fn of(game_id: i64, game: &ffb_model::model::game::Game) -> Self {
        Self {
            game_id,
            testing: game.testing,
            home_team_id: game.team_home.id.clone(),
            away_team_id: game.team_away.id.clone(),
            half: game.half,
            turn_nr: if game.home_playing { game.turn_data_home.turn_nr } else { game.turn_data_away.turn_nr },
            home_score: game.game_result.home.score,
            away_score: game.game_result.away.score,
        }
    }
}

/// Java `FumbblRequestResumeGamestate.process(ServerRequestProcessor)` (:30-49) on the processor:
/// the challenge response, then (not a test game) FUMBBL_GAMESTATE_RESUME with the game's
/// half / turn / score / spectators; a bad answer is reportFumbblError.
pub struct QueuedFumbblRequestResumeGamestate {
    snapshot: ResumeSnapshot,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    properties: std::sync::Arc<std::collections::HashMap<String, String>>,
    session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
    debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
}

impl QueuedFumbblRequestResumeGamestate {
    pub fn new(
        snapshot: ResumeSnapshot,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        properties: std::sync::Arc<std::collections::HashMap<String, String>>,
        session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
        debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
    ) -> Self {
        Self { snapshot, client, properties, session_manager, debug_log }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestResumeGamestate {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestResumeGamestate"
    }

    fn process(&self) -> Result<(), String> {
        use crate::util::server_url_property::ServerUrlProperty;
        use ffb_engine::i_server_property::IServerProperty as P;
        let s = &self.snapshot;
        let challenge_response = super::util_fumbbl_request::UtilFumbblRequest::get_fumbbl_auth_challenge_response_for_fumbbl_user(
            self.client.as_ref(), &ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(&self.properties),
            self.properties.get(P::FUMBBL_USER).map(String::as_str).unwrap_or(""),
            self.properties.get(P::FUMBBL_PASSWORD).map(String::as_str).unwrap_or(""),
        )?.unwrap_or_else(|| "null".to_string()); // Java: an IOException retries (processor); a null challenge binds "null"
        if s.testing {
            return Ok(());
        }
        let spectators = self.session_manager.lock().unwrap().get_sessions_of_spectators(s.game_id).len();
        let template = ServerUrlProperty::FUMBBL_GAMESTATE_RESUME.url(&self.properties);
        let values = [
            challenge_response, s.game_id.to_string(), s.home_team_id.clone(), s.away_team_id.clone(),
            s.half.to_string(), s.turn_nr.to_string(), s.home_score.to_string(), s.away_score.to_string(),
            spectators.to_string(),
        ];
        if let Some(log) = &self.debug_log {
            // Java :42, before the request.
            let refs: Vec<&str> = values.iter().map(String::as_str).collect();
            log.log_flag(ffb_engine::i_server_log_level::IServerLogLevel::INFO, s.game_id,
                crate::debug_log::DebugLog::FUMBBL_REQUEST, &super::util_fumbbl_request::UtilFumbblRequest::bind(&template, &refs));
        }
        let [c, g, h, a, half, turn, hs, aws, sp] = &values;
        let state = FumbblRequestResumeGamestate::new().process(self.client.as_ref(), &template, c, g, h, a, half, turn, hs, aws, sp)?;
        if !state.as_ref().is_some_and(|st| st.is_ok()) {
            crate::util::server_game_sync::report_fumbbl_error(
                s.game_id, state.as_ref(), self.debug_log.as_deref(), &self.session_manager);
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

impl Default for FumbblRequestResumeGamestate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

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

    /// Java process (:30-49): FUMBBL_GAMESTATE_RESUME bound with (challenge, id, home, away, half,
    /// turn, home score, away score, spectators); a bad answer is FUMBBL_ERROR to the game's
    /// sessions; a test game sends nothing but the challenge request.
    #[test]
    fn the_queued_resume_reports_the_game_to_fumbbl() {
        use crate::request::server_request::ServerRequest;
        use std::sync::{Arc, Mutex};
        let snapshot = ResumeSnapshot {
            game_id: 8, testing: false, home_team_id: "h".into(), away_team_id: "a".into(),
            half: 2, turn_nr: 5, home_score: 1, away_score: 0,
        };
        let run = |snapshot: ResumeSnapshot, answer: &str| {
            let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(3, 8, "c".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], tx);
            let (stx, _srx) = tokio::sync::mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(4, 8, "s".into(), ffb_model::model::ClientMode::SPECTATOR, false, vec![], stx);
            let client = Arc::new(Recording { answer: answer.into(), urls: Default::default() });
            let properties = Arc::new(std::collections::HashMap::from([(
                "fumbbl.gamestate.resume".to_string(), "http://f/r/$1/$2/$3/$4/$5/$6/$7/$8/$9".to_string())]));
            QueuedFumbblRequestResumeGamestate::new(snapshot, client.clone(), properties, sm, None).process().unwrap();
            let urls = client.urls.lock().unwrap().clone();
            (urls, rx)
        };
        let (urls, mut rx) = run(snapshot.clone(), "<gamestate><result>ok</result></gamestate>");
        // No FUMBBL user: a null challenge response, which StringTool.bind (:67) writes as "null".
        assert_eq!(urls, vec!["http://f/r/null/8/h/a/2/5/1/0/1".to_string()]);
        assert!(rx.try_recv().is_err());
        let (_, mut rx) = run(snapshot.clone(), "<gamestate><result>no</result><description>gone</description></gamestate>");
        let status: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(status["message"], "gone");
        let (urls, _) = run(ResumeSnapshot { testing: true, ..snapshot }, "");
        assert!(urls.is_empty());
    }

    #[test]
    fn process_builds_url_with_all_fields() {
        let client = MockHttpClient {
            response: Ok("<gamestate><result>ok</result></gamestate>".to_string()),
        };
        let mut r = FumbblRequestResumeGamestate::new();
        let state = r
            .process(
                &client,
                "http://fumbbl/resume/$1/$2/$3/$4/$5/$6/$7/$8/$9",
                "chal",
                "5",
                "10",
                "20",
                "1",
                "3",
                "2",
                "1",
                "4",
            )
            .unwrap()
            .unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/resume/chal/5/10/20/1/3/2/1/4");
        assert!(state.is_ok());
    }
}
