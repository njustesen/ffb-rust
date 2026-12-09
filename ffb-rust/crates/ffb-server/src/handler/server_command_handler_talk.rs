/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerTalk.
use std::sync::{Arc, Mutex};
use ffb_model::enums::NetCommandId;
use ffb_protocol::commands::client_command_talk::ClientCommandTalk;
use ffb_protocol::commands::server_command_talk::ServerCommandTalk;
use crate::game_cache::GameCache;
use crate::handler::talk::talk_dispatch::{self, handle_talk, TalkCommand, TalkContext, TalkSend};
use crate::model::received_command::SessionId;
use crate::net::replay_session_manager::ReplaySessionManager;
use crate::net::session_manager::SessionManager;

/// Java: `ServerCommandHandlerTalk extends ServerCommandHandler`.
pub struct ServerCommandHandlerTalk {
    game_cache: Arc<Mutex<GameCache>>,
    session_manager: Arc<Mutex<SessionManager>>,
    replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    /// Java: `handlers` (`new Scanner<>(TalkHandler.class).getSubclassInstances()`); the
    /// commands wired so far, `talk_dispatch::handlers` (FINISH_BACKLOG R5.8).
    handlers: Vec<Box<dyn TalkCommand>>,
    /// Java `getServer().getRequestProcessor()` and the HTTP client of the FUMBBL-mode upload
    /// (FumbblRequestUploadTalk, :97-99).
    fumbbl: Option<(
        Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
        Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    )>,
    /// Java `getServer().getReplayCache()` (handleReplayTalk's ReplayState).
    replay_cache: Option<Arc<Mutex<ffb_engine::replay_cache::ReplayCache>>>,
}

impl ServerCommandHandlerTalk {
    /// Java: `protected ServerCommandHandlerTalk(FantasyFootballServer server)`
    pub fn new(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    ) -> Self {
        Self { game_cache, session_manager, replay_session_manager, handlers: talk_dispatch::handlers(), fumbbl: None,
            replay_cache: None }
    }

    /// The server's replay cache (Java handleReplayTalk reads the ReplayState from it).
    pub fn with_replay_cache(mut self, replay_cache: Arc<Mutex<ffb_engine::replay_cache::ReplayCache>>) -> Self {
        self.replay_cache = Some(replay_cache);
        self
    }

    /// The request processor and client for the FUMBBL-mode upload.
    pub fn with_fumbbl_requests(
        mut self,
        request_processor: Arc<Mutex<crate::request::server_request_processor::ServerRequestProcessor>>,
        client: Arc<dyn crate::request::fumbbl::util_fumbbl_request::HttpClient + Send + Sync>,
    ) -> Self {
        self.fumbbl = Some((request_processor, client));
        self
    }

    /// Java: `getId()` — returns `NetCommandId.CLIENT_TALK`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientTalk
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    pub fn handle_command(&self, session_id: SessionId, talk_command: &ClientCommandTalk) -> bool {
        if let Some(talk) = talk_command.get_talk() {
            let is_replay = self.replay_session_manager.lock().unwrap().has(session_id);
            if is_replay {
                self.handle_replay_talk(session_id, talk);
            } else {
                self.handle_game_talk(session_id, talk);
            }
        }
        true
    }

    /// Java: `private void handleReplayTalk(Session, ReplaySessionManager, String)`.
    fn handle_replay_talk(&self, session_id: SessionId, talk: &str) {
        let rsm = self.replay_session_manager.lock().unwrap();
        let replay_name = rsm.replay_name_for_session(session_id);
        let coach = match rsm.coach(session_id) {
            Some(c) => c,
            None => return,
        };
        // Java :64-66: no ReplayState for the replay, nothing sent.
        let has_state = match &self.replay_cache {
            Some(cache) => cache.lock().unwrap().replay_state(&replay_name).is_some(),
            None => !replay_name.is_empty(),
        };
        if !has_state {
            return;
        }

        // Java `sendReplayTalk(replayState, coach, talk, REGULAR)` (ServerCommunication :545-548):
        // `mode.cleanIndicator(talk).trim()` (REGULAR has no indicator) to every session of the
        // replay (`sendAllSessions(ReplayState)`).
        let msg = ServerCommandTalk::new(coach, vec![talk.trim().to_string()], "REGULAR");
        let json = talk_to_json(&msg);
        rsm.send_all_sessions(&replay_name, &json);
    }

    /// Java: `private void handleGameTalk(Session, ClientCommandTalk, String)`.
    fn handle_game_talk(&self, session_id: SessionId, talk: &str) {
        // Lock order as everywhere else: the game cache, then the session manager.
        let game_id = self.session_manager.lock().unwrap().get_game_id_for_session(session_id);
        let mut gc = self.game_cache.lock().unwrap();
        let sm = self.session_manager.lock().unwrap();
        let coach = match sm.get_coach_for_session(session_id) {
            Some(c) => c.to_string(),
            None => return,
        };
        if gc.get_game_state_by_id(game_id).is_none() {
            return;
        }

        let is_home = sm.get_session_of_home_coach(game_id) == Some(session_id);
        let is_away = sm.get_session_of_away_coach(game_id) == Some(session_id);
        let is_admin = sm.is_session_admin(session_id);
        let is_dev = sm.is_session_dev(session_id);

        // Java :84-99: the session's mode, then in FUMBBL mode the line goes to FUMBBL.
        use ffb_engine::session_mode::SessionMode;
        let session_mode = if is_home {
            SessionMode::HOME
        } else if is_away {
            SessionMode::AWAY
        } else if is_admin {
            SessionMode::ADMIN
        } else if is_dev {
            SessionMode::DEV
        } else {
            SessionMode::SPEC
        };
        if gc.mode() == Some(ffb_engine::server_mode::ServerMode::Fumbbl) {
            if let Some((processor, client)) = &self.fumbbl {
                processor.lock().unwrap().add(Box::new(
                    crate::request::fumbbl::fumbbl_request_upload_talk::QueuedFumbblRequestUploadTalk::new(
                        ffb_engine::talk::Talk::new(game_id, coach.clone(), session_mode, talk.to_string()),
                        Arc::clone(client), gc.properties(), gc.debug_log())));
            }
        }

        // Java: `if (handlers.stream().anyMatch(handler -> handler.handle(...))) return;`
        let active_games = active_games(&gc);
        // Java `server.isInTestMode()` and `server.getProperty(SERVER_SPECTATOR_COOLDOWN)`
        // (TalkHandler :171-172, `Long.parseLong`).
        let server_test_mode = gc.is_in_test_mode();
        let properties = gc.properties();
        let spectator_cooldown_ms = gc
            .property(ffb_engine::i_server_property::IServerProperty::SERVER_SPECTATOR_COOLDOWN)
            .filter(|v| !v.is_empty())
            .and_then(|v| v.parse::<i64>().ok());
        // Sends a handler made before it failed (Java sent them at once; the talk is then chat).
        let mut pending: Vec<TalkSend> = Vec::new();
        // Java's GameState has its DiceRoller (over the server's Fortuna) from creation on, so
        // /roll, /box and /prayer act before the game starts too: dice from the same source.
        let mut pre_engine_rng = gc.die_source().map(|source| {
            let mut rng = ffb_model::util::rng::GameRng::new(0);
            rng.set_source(source);
            rng
        });
        if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
            let mut cooldowns = std::mem::take(&mut gs.spectator_cooldown_time);
            // The test rolls queued before the start live on the GameState (one DiceRoller in
            // Java, kept from creation on); they go to the engine's dice when it starts.
            let pre_engine = gs.driver.is_none();
            if let (true, Some(rng)) = (pre_engine, pre_engine_rng.as_mut()) {
                for (category, rolls) in &gs.pre_engine_test_rolls {
                    rolls.iter().for_each(|roll| rng.add_test_roll(category, *roll));
                }
            }
            // The game and its dice (Java gameState.getDiceRoller()): the engine's once it runs.
            let (game, rng) = if gs.driver.is_some() {
                let d = gs.driver.as_mut().expect("checked");
                (Some(&mut d.game), Some(&mut d.rng))
            } else {
                (gs.get_game_mut(), pre_engine_rng.as_mut())
            };
            let handled = game.map(|game| {
                let mut ctx = TalkContext {
                    session_manager: &sm,
                    game_id,
                    session: session_id,
                    game,
                    server_test_mode,
                    spectator_cooldown_ms,
                    spectator_cooldown_time: &mut cooldowns,
                    active_games,
                    now_millis: ffb_engine::util::util_server_timer::now_millis(),
                    sent: Vec::new(),
                    sync: false,
                    rng,
                    reset_step_stack: false,
                    properties,
                    failure: None,
                };
                let handled = handle_talk(&self.handlers, &mut ctx, talk);
                (handled, ctx.sent, ctx.reset_step_stack)
            });
            gs.spectator_cooldown_time = cooldowns;
            if let (true, Some(rng)) = (pre_engine, pre_engine_rng.as_ref()) {
                gs.pre_engine_test_rolls = rng.test_rolls().to_vec();
            }
            match handled {
                Some((Some(sync_model), sent, reset_step_stack)) => {
                // TalkHandlerResetStateLive: the reset comes before its talk and the sync.
                if reset_step_stack {
                    let _ = crate::admin::game_state_service::GameStateService::new().reset_step_stack(gs);
                }
                // The sends lock the session manager themselves (sendAddPlayer).
                drop(sm);
                self.deliver_talk_sends(gs, game_id, session_id, sent);
                // Java TalkHandler.handle: `if (!requiresOnePrivilegeOf.isEmpty())
                // UtilServerGame.syncGameModel(gameState, null, null, null)`.
                if sync_model {
                    crate::util::server_game_sync::sync_game(gs, &self.session_manager);
                }
                return;
                }
                Some((None, sent, _)) => pending = sent,
                None => {}
            }
        }
        let sm = if pending.is_empty() {
            sm
        } else {
            drop(sm);
            if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
                self.deliver_talk_sends(gs, game_id, session_id, pending);
            }
            self.session_manager.lock().unwrap()
        };

        // Java: every talk below goes out through sendAllSessions / sendSpectatorSessions, which
        // add it to the game log.
        self.send_chat_talk(&gc, &sm, game_id, &coach, talk, is_home, is_away, is_admin, is_dev);
    }

    /// The handlers' sends, in order (Java's `sendPlayerTalk` / `sendTalk` / `sendSound` /
    /// `sendAdminMessage` / `sendAddPlayer`). The session manager must not be held.
    fn deliver_talk_sends(&self, gs: &mut crate::game_state::GameState, game_id: i64, session_id: SessionId, sent: Vec<TalkSend>) {
                for send in sent {
                    match send {
                        TalkSend::PlayerTalk(info) => {
                            let text = talk_json(None, &[info], "REGULAR");
                            crate::util::server_game_sync::log_server_command(gs, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
                            self.session_manager.lock().unwrap().send_all(game_id, &text);
                            crate::util::server_game_sync::log_sent(gs, &text);
                        }
                        // Java sendTalk(session, ..) -> send(session, command, true).
                        TalkSend::Talk(info) => {
                            let started = gs.get_game().is_some_and(|g| g.started.is_some());
                            crate::util::server_game_sync::send_session_logged(
                                gs.debug_log.as_deref(), &self.session_manager.lock().unwrap(), session_id,
                                &talk_json(None, &info, "REGULAR"), |_| started)
                        }
                        TalkSend::Sound(sound) => {
                            let mut command = ffb_protocol::commands::server_command_sound::ServerCommandSound::new(sound);
                            command.command_nr = gs.generate_command_nr() as i32;
                            let text = command.to_json_value().to_string();
                            crate::util::server_game_sync::log_server_command(gs, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
                            self.session_manager.lock().unwrap().send_all(game_id, &text);
                            crate::util::server_game_sync::log_sent(gs, &text);
                        }
                        TalkSend::AdminMessage(messages) => {
                            let json = ffb_protocol::commands::server_command_admin_message::ServerCommandAdminMessage::new(messages)
                                .to_json_value()
                                .to_string();
                            let sm = self.session_manager.lock().unwrap();
                            for s in sm.get_all_sessions() {
                                sm.send_to(s, &json);
                            }
                        }
                        TalkSend::AddPlayer { home, player_id } => {
                            crate::util::server_game_sync::send_add_player(gs, home, &player_id, &self.session_manager)
                        }
                    }
                }
    }

    /// Java: the talk no handler took, as chat (`sendPlayerTalk` for a coach,
    /// `sendSpectatorTalk` otherwise).
    #[allow(clippy::too_many_arguments)]
    fn send_chat_talk(&self, gc: &crate::game_cache::GameCache, sm: &crate::net::session_manager::SessionManager,
                      game_id: i64, coach: &str, talk: &str, is_home: bool, is_away: bool, is_admin: bool, is_dev: bool) {
        let coach = coach.to_string();
        if is_home || is_away {
            // Java: `communication.sendPlayerTalk(gameState, coach, talk)`.
            let text = talk_json(Some(&coach), &[talk.to_string()], "REGULAR");
            sm.send_all(game_id, &text);
            if let Some(gs) = gc.get_game_state_by_id(game_id) {
                crate::util::server_game_sync::log_server_command(gs, crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS, &text);
                crate::util::server_game_sync::log_sent(gs, &text);
            }
        } else {
            // Java: STAFF takes precedence over DEV; `sendSpectatorTalk` strips the mode's
            // indicator and trims, sends a STAFF / DEV talk to everyone and a REGULAR one to the
            // spectators only (ServerCommunication.sendSpectatorTalk).
            let mode = if is_admin && talk.starts_with('!') {
                "STAFF"
            } else if is_dev && talk.starts_with('!') {
                "DEV"
            } else {
                "REGULAR"
            };
            let text = if mode == "REGULAR" { talk.trim() } else { talk[1..].trim() };
            let json = talk_json(Some(&coach), &[text.to_string()], mode);
            if mode == "REGULAR" {
                for s in sm.get_sessions_of_spectators(game_id) {
                    sm.send_to(s, &json);
                }
            } else {
                sm.send_all(game_id, &json);
            }
            if let Some(gs) = gc.get_game_state_by_id(game_id) {
                // Java sendSpectatorSessions (SPECTATOR) for a REGULAR talk, else sendAllSessions.
                let flag = if mode == "REGULAR" {
                    crate::debug_log::DebugLog::COMMAND_SERVER_SPECTATOR
                } else {
                    crate::debug_log::DebugLog::COMMAND_SERVER_ALL_CLIENTS
                };
                crate::util::server_game_sync::log_server_command(gs, flag, &json);
                crate::util::server_game_sync::log_sent(gs, &json);
            }
        }
    }
}

/// Java `GameCache.findActiveGames().getEntriesSorted()`: the games whose server status is
/// ACTIVE, latest start first (no start date counts as the epoch), as (home coach, away coach).
pub(crate) fn active_games(gc: &GameCache) -> Vec<(String, String)> {
    let mut games: Vec<(String, String, Option<String>)> = gc
        .all_game_ids()
        .into_iter()
        .filter_map(|id| gc.get_game_state_by_id(id))
        .filter(|gs| gs.get_status() == Some(ffb_model::enums::GameStatus::Active))
        .filter_map(|gs| gs.get_game())
        .map(|g| (g.team_home.coach.clone(), g.team_away.coach.clone(), g.started.clone()))
        .collect();
    let millis = |s: &Option<String>| s.as_deref().and_then(ffb_model::util::java_json::parse_date_millis).unwrap_or(0);
    games.sort_by(|a, b| millis(&b.2).cmp(&millis(&a.2)));
    games.into_iter().map(|(h, a, _)| (h, a)).collect()
}

/// `ServerCommandTalk.toJsonValue()`; a system message has no coach (Java passes null).
fn talk_json(coach: Option<&str>, talks: &[String], mode: &str) -> String {
    serde_json::json!({
        "netCommandId": "serverTalk",
        "coach": coach,
        "talks": talks,
        "mode": mode,
    })
    .to_string()
}

/// Manual JSON encoding for `ServerCommandTalk` — the `ffb_protocol::commands`
/// structs (as opposed to the `server_commands::ServerCommand` enum) do not
/// derive `Serialize`.
fn talk_to_json(msg: &ServerCommandTalk) -> String {
    serde_json::json!({
        "netCommandId": "serverTalk",
        "coach": msg.get_coach(),
        "talks": msg.get_talks(),
        "mode": msg.get_mode(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::ClientMode;
    use tokio::sync::mpsc;

    fn setup() -> (
        Arc<Mutex<GameCache>>,
        Arc<Mutex<SessionManager>>,
        Arc<Mutex<ReplaySessionManager>>,
    ) {
        (
            Arc::new(Mutex::new(GameCache::new())),
            Arc::new(Mutex::new(SessionManager::new())),
            Arc::new(Mutex::new(ReplaySessionManager::new())),
        )
    }

    #[test]
    fn no_talk_text_is_a_noop() {
        let (gc, sm, rsm) = setup();
        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm);
        let result = handler.handle_command(1, &ClientCommandTalk::new());
        assert!(result);
    }

    /// Java :84-99: in FUMBBL mode every game line is uploaded (FumbblRequestUploadTalk queued);
    /// a standalone server uploads nothing.
    #[test]
    fn a_fumbbl_mode_game_talk_is_uploaded() {
        let talk = |mode: ffb_engine::server_mode::ServerMode| {
            let (gc, sm, rsm) = setup();
            gc.lock().unwrap().set_mode(mode);
            let game_id = gc.lock().unwrap().create_game_state();
            let (tx, _rx) = mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
            let processor = Arc::new(Mutex::new(crate::request::server_request_processor::ServerRequestProcessor::new()));
            let handler = ServerCommandHandlerTalk::new(gc, sm, rsm).with_fumbbl_requests(Arc::clone(&processor),
                Arc::new(crate::request::fumbbl::util_fumbbl_request::MockHttpClient { response: Ok(String::new()) }));
            assert!(handler.handle_command(1, &ClientCommandTalk::with_talk("hello")));
            let added = processor.lock().unwrap().added_count();
            added
        };
        assert_eq!(talk(ffb_engine::server_mode::ServerMode::Fumbbl), 1);
        assert_eq!(talk(ffb_engine::server_mode::ServerMode::Standalone), 0);
    }

    #[test]
    fn game_talk_from_home_coach_broadcasts_to_all_sessions() {
        let (gc, sm, rsm) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        {
            let mut s = sm.lock().unwrap();
            s.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            s.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
        }

        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm);
        let result = handler.handle_command(1, &ClientCommandTalk::with_talk("hello"));
        assert!(result);

        let msg1 = rx1.try_recv().unwrap();
        let msg2 = rx2.try_recv().unwrap();
        assert!(msg1.contains("Home"));
        assert!(msg1.contains("hello"));
        assert_eq!(msg1, msg2);
    }

    /// ServerCommandHandlerTalk.java:107-118 + ServerCommunication.sendSpectatorTalk: a
    /// spectator's regular chat goes to the spectators only.
    #[test]
    fn regular_spectator_talk_reaches_spectators_only() {
        let (gc, sm, rsm) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        let (tx3, mut rx3) = mpsc::unbounded_channel();
        {
            let mut s = sm.lock().unwrap();
            s.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            s.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
            s.add_session(3, game_id, "Watcher".into(), ClientMode::SPECTATOR, false, vec![], tx3);
        }
        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm);
        handler.handle_command(3, &ClientCommandTalk::with_talk("go home!"));
        assert!(rx1.try_recv().is_err());
        assert!(rx2.try_recv().is_err());
        assert!(rx3.try_recv().unwrap().contains("go home!"));
    }

    /// TalkHandlerSpecs via TalkHandler.handle: `/specs` is answered to the issuing session
    /// (`sendTalk`) and not broadcast as chat.
    #[test]
    fn specs_command_is_answered_to_the_issuer_only() {
        let (gc, sm, rsm) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx3, mut rx3) = mpsc::unbounded_channel();
        {
            let mut s = sm.lock().unwrap();
            s.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            s.add_session(3, game_id, "Watcher".into(), ClientMode::SPECTATOR, false, vec![], tx3);
        }
        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm);
        handler.handle_command(1, &ClientCommandTalk::with_talk("/specs"));
        let reply: serde_json::Value = serde_json::from_str(&rx1.try_recv().unwrap()).unwrap();
        assert_eq!(reply["coach"], serde_json::Value::Null);
        assert_eq!(reply["talks"][1], "Watcher");
        assert!(rx3.try_recv().is_err());
    }

    /// TalkHandlerSound (PLAYER, TEST_GAME): in a test game `/sound <name>` tells everyone and
    /// plays the sound; outside one it is plain chat.
    #[test]
    fn sound_command_in_a_test_game_plays_the_sound() {
        let (gc, sm, rsm) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
        let handler = ServerCommandHandlerTalk::new(gc.clone(), sm, rsm);

        handler.handle_command(1, &ClientCommandTalk::with_talk("/sound block"));
        assert!(rx1.try_recv().unwrap().contains("Home"), "not a test game: chat");

        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap().testing = true;
        handler.handle_command(1, &ClientCommandTalk::with_talk("/sound block"));
        assert!(rx1.try_recv().unwrap().contains("Playing sound block"));
        assert!(rx1.try_recv().unwrap().contains("serverSound"));
    }

    /// TalkHandlerRoll (PLAYER, TEST_GAME) acts before the game starts: Java's GameState has its
    /// DiceRoller from creation on (the server's Fortuna).
    #[test]
    fn roll_works_before_the_game_starts() {
        let (gc, sm, rsm) = setup();
        let game_id = gc.lock().unwrap().create_game_state_testing(true);
        gc.lock().unwrap().set_fortuna(Arc::new(Mutex::new(ffb_engine::util::rng::fortuna::Fortuna::seeded([3u8; 32]))));
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
        let handler = ServerCommandHandlerTalk::new(gc.clone(), sm, rsm);
        handler.handle_command(1, &ClientCommandTalk::with_talk("/roll 3"));
        let reply = rx1.try_recv().unwrap();
        assert!(reply.contains("Next General rolls will be: 3"), "{reply}");
        // One DiceRoller per GameState: the queue persists to the next talk and into the start.
        handler.handle_command(1, &ClientCommandTalk::with_talk("/roll 5"));
        let reply = rx1.try_recv().unwrap();
        assert!(reply.contains("Next General rolls will be: 3, 5"), "{reply}");
        let rolls = gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().pre_engine_test_rolls.clone();
        assert_eq!(rolls, vec![("General".to_string(), vec![3, 5])]);
    }

    /// TalkHandlerProneTest (Identity adapter: the issuing coach's team; PLAYER, TEST_GAME) and
    /// TalkHandlerProne.handle: the named player goes prone and everyone is told.
    #[test]
    fn prone_command_in_a_test_game_puts_the_player_prone() {
        let (gc, sm, rsm) = setup();
        let game_id = gc.lock().unwrap().create_game_state();
        {
            let mut cache = gc.lock().unwrap();
            let game = cache.get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap();
            game.id = game_id as _;
            game.testing = true;
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "h1".into(), name: "Hank".into(), nr: 1, ..Default::default()
            });
            game.field_model.set_player_coordinate("h1", ffb_model::types::FieldCoordinate::new(5, 5));
        }
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
        let handler = ServerCommandHandlerTalk::new(gc.clone(), sm, rsm);

        handler.handle_command(1, &ClientCommandTalk::with_talk("/prone 1"));

        assert!(rx1.try_recv().unwrap().contains("Player Hank placed prone."));
        let state = gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_game().unwrap()
            .field_model.player_state("h1").unwrap();
        assert_eq!(state.base(), ffb_model::enums::PS_PRONE);
    }

    #[test]
    fn game_talk_from_unknown_session_is_ignored() {
        let (gc, sm, rsm) = setup();
        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm);
        // Session 99 was never registered — get_coach_for_session returns None.
        let result = handler.handle_command(99, &ClientCommandTalk::with_talk("hello"));
        assert!(result);
    }

    #[test]
    fn replay_talk_broadcasts_to_other_replay_sessions() {
        let (gc, sm, rsm) = setup();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        {
            // The viewers' channels as JoinReplay leaves them in the ReplaySessionManager.
            let mut r = rsm.lock().unwrap();
            r.add_session(1, "replay1".into(), "Viewer1".into());
            r.add_session(2, "replay1".into(), "Viewer2".into());
            r.register_sender(1, tx1);
            r.register_sender(2, tx2);
        }

        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm);
        // Java sendReplayTalk (ServerCommunication :545-548): the text trimmed, to every
        // session of the replay.
        let result = handler.handle_command(1, &ClientCommandTalk::with_talk("hi replay  "));
        assert!(result);

        let msg1 = rx1.try_recv().unwrap();
        let msg2 = rx2.try_recv().unwrap();
        assert!(msg1.contains("Viewer1"));
        assert!(msg1.contains("\"hi replay\""), "{msg1}");
        assert_eq!(msg1, msg2);
    }

    /// Java handleReplayTalk :64-66: no ReplayState for the replay, nothing is sent.
    #[test]
    fn replay_talk_without_a_replay_state_sends_nothing() {
        let (gc, sm, rsm) = setup();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        {
            let mut r = rsm.lock().unwrap();
            r.add_session(1, "replay1".into(), "Viewer1".into());
            r.register_sender(1, tx1);
        }
        let handler = ServerCommandHandlerTalk::new(gc, sm, rsm)
            .with_replay_cache(Arc::new(Mutex::new(ffb_engine::replay_cache::ReplayCache::new())));
        assert!(handler.handle_command(1, &ClientCommandTalk::with_talk("hi")));
        assert!(rx1.try_recv().is_err());
    }
}
