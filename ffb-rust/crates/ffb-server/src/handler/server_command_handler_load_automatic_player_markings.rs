/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerLoadAutomaticPlayerMarkings.
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use ffb_model::enums::NetCommandId;
use ffb_model::model::Game;
use ffb_protocol::commands::client_command_load_automatic_player_markings::ClientCommandLoadAutomaticPlayerMarkings;
use crate::model::received_command::{ReceivedCommand, SessionId};
use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
use crate::net::commands::internal_server_command_calculate_automatic_player_markings::InternalServerCommandCalculateAutomaticPlayerMarkings;
use crate::request::fumbbl::fumbbl_request_load_player_markings_for_game_version::FumbblRequestLoadPlayerMarkingsForGameVersion;
use crate::request::fumbbl::util_fumbbl_request::HttpClient;
use crate::request::server_request::ServerRequest;
use crate::request::server_request_processor::ServerRequestProcessor;

pub struct ServerCommandHandlerLoadAutomaticPlayerMarkings {
    /// `pub(crate)` (rather than private) so `ServerCommandHandlerFactory`'s own tests can
    /// observe the enqueued request without a network round trip.
    pub(crate) request_processor: Arc<Mutex<ServerRequestProcessor>>,
    client: Arc<dyn HttpClient + Send + Sync>,
    markings_url_template: String,
    dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    /// Java `server.getReplaySessionManager()` (the session's AutoMarkingConfig cache).
    replay_session_manager: Option<Arc<Mutex<crate::net::replay_session_manager::ReplaySessionManager>>>,
    /// Java `server.getDbQueryFactory()`, for updateSearchMode.
    db_connection_manager: Option<Arc<Mutex<crate::db::db_connection_manager::DbConnectionManager>>>,
}

/// A `ServerRequest` adapter around [`FumbblRequestLoadPlayerMarkingsForGameVersion`].
///
/// Java's `FumbblRequestLoadPlayerMarkingsForGameVersion.process(ServerRequestProcessor)`
/// fetches the auto-marking config (via `AbstractFumbblRequestLoadPlayerMarkings`) and then
/// dispatches an `InternalServerCommandCalculateAutomaticPlayerMarkings` with the result. That
/// command already exists and is wired into `ServerCommandHandlerFactory`'s dispatch, so this
/// adapter redispatches it for real once the config is fetched; if the client command carried
/// no `game` (see this file's `build_request` doc comment on why that field can be absent),
/// there is nothing to build the command from and the fetch result is dropped, matching Java's
/// behavior of operating on the game the client-supplied command actually carried.
struct QueuedLoadAutomaticPlayerMarkingsRequest {
    request: FumbblRequestLoadPlayerMarkingsForGameVersion,
    client: Arc<dyn HttpClient + Send + Sync>,
    markings_url_template: String,
    game: Option<Game>,
    dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    session_id: SessionId,
    replay_session_manager: Option<Arc<Mutex<crate::net::replay_session_manager::ReplaySessionManager>>>,
    /// Java `server.getDebugLog()`: where a failed load is logged.
    debug_log: Option<Arc<crate::debug_log::DebugLog>>,
    /// Java `server.getDbQueryFactory()` (updateSearchMode's DbUserSettingsQuery).
    db_connection_manager: Option<Arc<Mutex<crate::db::db_connection_manager::DbConnectionManager>>>,
    /// The server's tokio runtime, which runs the DB query for the processor thread.
    runtime: Option<tokio::runtime::Handle>,
}

impl ServerRequest for QueuedLoadAutomaticPlayerMarkingsRequest {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestLoadPlayerMarkingsForGameVersion"
    }

    fn process(&self) -> Result<(), String> {
        let mut request = FumbblRequestLoadPlayerMarkingsForGameVersion::new(
            self.request.get_index(),
            self.request.get_coach().to_string(),
        );
        // Java :37-44: the session's cached config (ReplaySessionManager.getAutoMarking), else
        // loaded and cached there (addAutoMarking).
        let cached = self.replay_session_manager.as_ref()
            .and_then(|rsm| rsm.lock().unwrap().get_auto_marking(self.session_id).cloned());
        // Java :42 logs a failure under `game.getId()`.
        let game_id = self.game.as_ref().map_or(0, |g| g.id as i64);
        let log = self.debug_log.as_deref().map(|l| (l, game_id));
        let mut config = request.process_logged(self.client.as_ref(), &self.markings_url_template, cached, log);
        // Java :45 updateSearchMode: the coach's sort setting from the DB, set on the config
        // (the object the session caches). The DB is async; the processor thread waits for it.
        if let (Some(db), Some(runtime)) = (&self.db_connection_manager, &self.runtime) {
            let db = db.lock().unwrap().clone();
            let coach = request.get_coach().to_string();
            std::thread::scope(|scope| {
                scope.spawn(|| runtime.block_on(FumbblRequestLoadPlayerMarkingsForGameVersion::update_search_mode(
                    &db, &coach, &mut config, log)));
            });
        }
        // Java :40-43 caches a loaded config; a cached one is the same object updateSearchMode
        // changed, so it is stored back either way.
        if let Some(rsm) = &self.replay_session_manager {
            rsm.lock().unwrap().add_auto_marking(self.session_id, config.clone());
        }
        if let Some(game) = self.game.clone() {
            let cmd = InternalServerCommandCalculateAutomaticPlayerMarkings::new(config, request.get_index(), game);
            let _ = self.dispatch_tx.send(ReceivedCommand::new_internal(
                AnyInternalServerCommand::CalculateAutomaticPlayerMarkings(cmd),
                self.session_id,
            ));
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        self.request.get_request_url()
    }

    fn set_request_url(&mut self, url: String) {
        self.request.set_request_url(url);
    }
}

impl ServerCommandHandlerLoadAutomaticPlayerMarkings {
    pub fn new(
        request_processor: Arc<Mutex<ServerRequestProcessor>>,
        client: Arc<dyn HttpClient + Send + Sync>,
        markings_url_template: impl Into<String>,
        dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    ) -> Self {
        Self { request_processor, client, markings_url_template: markings_url_template.into(), dispatch_tx,
            replay_session_manager: None, db_connection_manager: None }
    }

    /// The server's DB, which updateSearchMode reads the coach's settings from.
    pub fn with_db_connection_manager(
        mut self,
        db_connection_manager: Arc<Mutex<crate::db::db_connection_manager::DbConnectionManager>>,
    ) -> Self {
        self.db_connection_manager = Some(db_connection_manager);
        self
    }

    /// The server's ReplaySessionManager, which caches the session's AutoMarkingConfig.
    pub fn with_replay_session_manager(
        mut self,
        replay_session_manager: Arc<Mutex<crate::net::replay_session_manager::ReplaySessionManager>>,
    ) -> Self {
        self.replay_session_manager = Some(replay_session_manager);
        self
    }

    /// Java: getId() — returns NetCommandId for LOAD_AUTOMATIC_PLAYER_MARKINGS.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientLoadAutomaticPlayerMarkings
    }

    /// Java: `build_request` step of `handleCommand`:
    /// `new FumbblRequestLoadPlayerMarkingsForGameVersion(command.getGame(), command.getIndex(),
    /// command.getCoach(), receivedCommand.getSession())`.
    ///
    /// (The Rust `ClientCommandLoadAutomaticPlayerMarkings` omits the `game` field — see its own
    /// doc comment — and `FumbblRequestLoadPlayerMarkingsForGameVersion`'s constructor was ported
    /// to match, taking only `index` and `coach`.)
    fn build_request(
        command: &ClientCommandLoadAutomaticPlayerMarkings,
    ) -> FumbblRequestLoadPlayerMarkingsForGameVersion {
        FumbblRequestLoadPlayerMarkingsForGameVersion::new(
            command.get_index(),
            command.get_coach().unwrap_or_default().to_string(),
        )
    }

    /// Java: handleCommand(ReceivedCommand) — loads automatic player markings from storage.
    /// ```java
    /// getServer().getRequestProcessor().add(new FumbblRequestLoadPlayerMarkingsForGameVersion(
    ///     command.getGame(), command.getIndex(), command.getCoach(), receivedCommand.getSession()));
    /// return true;
    /// ```
    pub fn handle_command(&self, command: &ClientCommandLoadAutomaticPlayerMarkings, session_id: SessionId) -> bool {
        let request = Self::build_request(command);
        let queued = QueuedLoadAutomaticPlayerMarkingsRequest {
            request,
            client: Arc::clone(&self.client),
            markings_url_template: self.markings_url_template.clone(),
            game: command.get_game().cloned(),
            dispatch_tx: self.dispatch_tx.clone(),
            session_id,
            replay_session_manager: self.replay_session_manager.clone(),
            debug_log: self.request_processor.lock().unwrap().debug_log(),
            db_connection_manager: self.db_connection_manager.clone(),
            runtime: tokio::runtime::Handle::try_current().ok(),
        };
        self.request_processor.lock().unwrap().add(Box::new(queued));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    fn handler_with_client(client: MockHttpClient) -> ServerCommandHandlerLoadAutomaticPlayerMarkings {
        let (dispatch_tx, _dispatch_rx) = mpsc::unbounded_channel();
        ServerCommandHandlerLoadAutomaticPlayerMarkings::new(
            Arc::new(Mutex::new(ServerRequestProcessor::new())),
            Arc::new(client),
            "http://fumbbl/markings/$1",
            dispatch_tx,
        )
    }

    #[test]
    fn build_request_carries_index_and_coach() {
        let command = ClientCommandLoadAutomaticPlayerMarkings {
            entropy: None,
            index: 5,
            coach: Some("CoachA".to_string()),
            game: None,
        };
        let request = ServerCommandHandlerLoadAutomaticPlayerMarkings::build_request(&command);
        assert_eq!(request.get_index(), 5);
        assert_eq!(request.get_coach(), "CoachA");
    }

    #[test]
    fn build_request_defaults_missing_coach_to_empty() {
        let command = ClientCommandLoadAutomaticPlayerMarkings { entropy: None, index: 0, coach: None, game: None };
        let request = ServerCommandHandlerLoadAutomaticPlayerMarkings::build_request(&command);
        assert_eq!(request.get_coach(), "");
    }

    #[test]
    fn handle_command_enqueues_a_request() {
        let processor = Arc::new(Mutex::new(ServerRequestProcessor::new()));
        let (dispatch_tx, _dispatch_rx) = mpsc::unbounded_channel();
        let h = ServerCommandHandlerLoadAutomaticPlayerMarkings::new(
            Arc::clone(&processor),
            Arc::new(MockHttpClient { response: Ok("{}".to_string()) }),
            "http://fumbbl/markings/$1",
            dispatch_tx,
        );
        let command = ClientCommandLoadAutomaticPlayerMarkings { entropy: None, index: 1, coach: Some("Coach".to_string()), game: None };
        assert!(h.handle_command(&command, 1));
        assert_eq!(processor.lock().unwrap().queue_len(), 1);
    }

    #[test]
    fn queued_request_processes_and_fetches_config_over_http() {
        let processor = Arc::new(Mutex::new(ServerRequestProcessor::new()));
        let (dispatch_tx, _dispatch_rx) = mpsc::unbounded_channel();
        let h = ServerCommandHandlerLoadAutomaticPlayerMarkings::new(
            Arc::clone(&processor),
            Arc::new(MockHttpClient { response: Ok("{\"markings\":[]}".to_string()) }),
            "http://fumbbl/markings/$1",
            dispatch_tx,
        );
        let command = ClientCommandLoadAutomaticPlayerMarkings { entropy: None, index: 1, coach: Some("Coach".to_string()), game: None };
        assert!(h.handle_command(&command, 1));
        assert!(processor.lock().unwrap().run().is_ok());
        assert_eq!(processor.lock().unwrap().queue_len(), 0);
    }

    /// Java ForGameVersion.process :37-44: the first request loads the config and caches it on
    /// the session; the next one uses the cache without asking FUMBBL.
    #[test]
    fn the_session_caches_its_auto_marking_config() {
        let processor = Arc::new(Mutex::new(ServerRequestProcessor::new()));
        let (dispatch_tx, _dispatch_rx) = mpsc::unbounded_channel();
        let rsm = Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new()));
        let h = ServerCommandHandlerLoadAutomaticPlayerMarkings::new(
            Arc::clone(&processor),
            Arc::new(MockHttpClient { response: Ok(r#"{"autoMarkingSeparator":"-","autoMarkingRecords":[]}"#.to_string()) }),
            "http://fumbbl/markings/$1",
            dispatch_tx,
        ).with_replay_session_manager(Arc::clone(&rsm));
        let command = ClientCommandLoadAutomaticPlayerMarkings { entropy: None, index: 1, coach: Some("Coach".to_string()), game: None };
        assert!(h.handle_command(&command, 4));
        assert!(processor.lock().unwrap().run().is_ok());
        assert_eq!(rsm.lock().unwrap().get_auto_marking(4).map(|c| c.get_separator().to_string()), Some("-".to_string()));
    }

    #[test]
    fn queued_request_with_game_dispatches_calculate_command() {
        let processor = Arc::new(Mutex::new(ServerRequestProcessor::new()));
        let (dispatch_tx, mut dispatch_rx) = mpsc::unbounded_channel();
        let h = ServerCommandHandlerLoadAutomaticPlayerMarkings::new(
            Arc::clone(&processor),
            Arc::new(MockHttpClient {
                response: Ok(r#"{"autoMarkingSeparator":"-","autoMarkingRecords":[]}"#.to_string()),
            }),
            "http://fumbbl/markings/$1",
            dispatch_tx,
        );
        let game = ffb_model::model::game::Game::new(
            ffb_model::model::team::Team {
                id: "home".into(), name: "home".into(), race: "Human".into(), roster_id: "human".into(),
                coach: "c".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
                prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
                assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
                special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
            },
            ffb_model::model::team::Team {
                id: "away".into(), name: "away".into(), race: "Human".into(), roster_id: "human".into(),
                coach: "c".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
                prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
                assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
                special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
            },
            ffb_model::enums::Rules::Bb2025,
        );
        let command = ClientCommandLoadAutomaticPlayerMarkings {
            entropy: None, index: 2, coach: Some("Coach".to_string()), game: Some(game),
        };
        assert!(h.handle_command(&command, 9));
        assert!(processor.lock().unwrap().run().is_ok());

        let received = dispatch_rx.try_recv().expect("expected a redispatched CalculateAutomaticPlayerMarkings command");
        assert_eq!(received.session_id, 9);
        match received.command {
            crate::model::received_command::ReceivedNetCommand::Internal(
                AnyInternalServerCommand::CalculateAutomaticPlayerMarkings(cmd),
            ) => {
                assert_eq!(cmd.get_index(), 2);
                assert_eq!(cmd.get_auto_marking_config().get_separator(), "-");
                assert_eq!(cmd.get_game().team_home.id, "home");
            }
            _ => panic!("expected an internal CalculateAutomaticPlayerMarkings command"),
        }
    }
}
