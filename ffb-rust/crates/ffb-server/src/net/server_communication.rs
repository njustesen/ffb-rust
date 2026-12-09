/// 1:1 translation of com.fumbbl.ffb.server.net.ServerCommunication.
///
/// Java uses a `BlockingQueue<ReceivedCommand>` + single dispatch thread.
/// Rust uses a tokio mpsc channel + single async task.
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::game_cache::GameCache;
use crate::handler::ServerCommandHandlerFactory;
use crate::model::received_command::{ReceivedCommand, SessionId};
use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
use crate::net::replay_session_manager::ReplaySessionManager;
use crate::net::session_manager::SessionManager;

/// Java: `ServerCommunication` (one per server; a clone shares the same queue and managers).
#[derive(Clone)]
pub struct ServerCommunication {
    /// Java: the Jetty server reference (here we keep the sender to enqueue commands)
    tx: mpsc::UnboundedSender<ReceivedCommand>,
    session_manager: Arc<Mutex<SessionManager>>,
    replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
}

impl ServerCommunication {
    /// Java: `new ServerCommunication(server)` — creates the channel and spawns the dispatch task.
    pub fn new(
        game_cache: Arc<Mutex<GameCache>>,
        session_manager: Arc<Mutex<SessionManager>>,
        db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel::<ReceivedCommand>();
        // Own the ReplaySessionManager here and share it with the handler
        // factory, so `sendToReplaySession`/`close` (below) and the replay
        // handlers (`ServerCommandHandlerJoinReplay`, etc.) see the same
        // bookkeeping — mirrors Java's single `FantasyFootballServer`-owned
        // `ReplaySessionManager` instance.
        let replay_session_manager = Arc::new(Mutex::new(ReplaySessionManager::new()));
        replay_session_manager.lock().unwrap().set_debug_log(game_cache.lock().unwrap().debug_log());
        let factory = ServerCommandHandlerFactory::with_replay_session_manager(
            Arc::clone(&game_cache),
            Arc::clone(&session_manager),
            Arc::clone(&replay_session_manager),
            db_connection_manager,
            tx.clone(),
        );
        tokio::spawn(dispatch_loop(rx, factory, game_cache));
        Self { tx, session_manager, replay_session_manager }
    }

    /// Builds a `ServerCommunication` handle sharing an existing `tx`/`session_manager`/
    /// `replay_session_manager` triple, instead of spawning a fresh dispatch task and private
    /// `ReplaySessionManager` the way `new` does. `ServerCommandHandlerFactory` uses this to
    /// get a real `&ServerCommunication` to hand to `ServerCommandHandlerCloseGame` (Java:
    /// `getServer().getCommunication()`) — it already owns these same three cheaply-cloneable
    /// handles, and calling `new` here would spawn a second, disconnected dispatch loop (and,
    /// since the factory itself is what `new`'s spawned task owns, calling it from inside the
    /// factory's own constructor would recurse indefinitely).
    pub(crate) fn from_parts(
        tx: mpsc::UnboundedSender<ReceivedCommand>,
        session_manager: Arc<Mutex<SessionManager>>,
        replay_session_manager: Arc<Mutex<ReplaySessionManager>>,
    ) -> Self {
        Self { tx, session_manager, replay_session_manager }
    }

    /// Java: `receiveCommand(ReceivedCommand)` — enqueue for dispatch.
    pub fn receive_command(&self, cmd: ReceivedCommand) {
        if let Err(e) = self.tx.send(cmd) {
            log::error!("dispatch channel closed, could not enqueue command: {}", e);
        }
    }

    /// Java: `handleCommand(InternalServerCommand)` — wraps the internal command in a
    /// `ReceivedCommand` and enqueues it on the same dispatch queue as client commands
    /// (`fCommandQueue.offer(new ReceivedCommand(internalCommand, null))`). This is the
    /// redispatch sink a handler uses to hand a follow-up command back through dispatch —
    /// e.g. `ServerCommandHandlerJoin` enqueuing an `InternalServerCommandJoinApproved`
    /// (see that handler's doc comment for why it isn't wired to call this yet: its own
    /// blocker is the async DB password check that must happen first, not this sink).
    /// The single-consumer `dispatch_loop` task already serializes processing exactly like
    /// Java's single `BlockingQueue` thread, so redispatching here needs no extra
    /// synchronization beyond the existing channel.
    pub fn receive_internal(&self, cmd: AnyInternalServerCommand, session_id: SessionId) {
        if let Err(e) = self.tx.send(ReceivedCommand::new_internal(cmd, session_id)) {
            log::error!("dispatch channel closed, could not enqueue internal command: {}", e);
        }
    }

    /// Clone the sender so WebSocket tasks can enqueue commands.
    pub fn sender(&self) -> mpsc::UnboundedSender<ReceivedCommand> {
        self.tx.clone()
    }

    /// Java: `getServer().getSessionManager()`-equivalent accessor, exposed so
    /// callers that construct `ServerCommunication` (e.g. `FantasyFootballServer::run`)
    /// can share the same `SessionManager` with tasks like `SessionTimeoutTask`.
    pub fn session_manager(&self) -> Arc<Mutex<SessionManager>> {
        Arc::clone(&self.session_manager)
    }

    /// Shares the `ReplaySessionManager` this instance owns, so replay-aware
    /// tasks (`SessionTimeoutTask`) and handlers see the same bookkeeping.
    pub fn replay_session_manager(&self) -> Arc<Mutex<ReplaySessionManager>> {
        Arc::clone(&self.replay_session_manager)
    }

    /// Java: `close(Session pSession)`.
    /// ```java
    /// public void close(Session pSession) {
    ///     if (pSession == null) { return; }
    ///     pSession.close();
    ///     handleCommand(new ReceivedCommand(new InternalServerCommandSocketClosed(), pSession));
    /// }
    /// ```
    /// `pSession.close()` drops the session's sender (`close_socket`; the socket task's
    /// `out_rx.recv() -> None` ends the connection) and leaves the session registered, so
    /// `ServerCommandHandlerSocketClosed` finds its coach and game when the queued command is
    /// handled: the leave broadcast, an ACTIVE game paused, the last session closing the game.
    /// (The socket task's own close queues a second SocketClosed, as Jetty's `onClose` does in
    /// Java; by then the session is gone and it changes nothing.)
    pub fn close(&self, session_id: SessionId) {
        let is_replay = self.replay_session_manager.lock().unwrap().has(session_id);
        if is_replay {
            self.replay_session_manager.lock().unwrap().close_socket(session_id);
        } else {
            self.session_manager.lock().unwrap().close_socket(session_id);
        }
        self.receive_internal(
            AnyInternalServerCommand::SocketClosed(
                crate::net::commands::internal_server_command_socket_closed::InternalServerCommandSocketClosed,
            ),
            session_id,
        );
    }

    /// Java: `sendToReplaySession(Session session, NetCommand command)`.
    /// ```java
    /// public void sendToReplaySession(Session session, NetCommand command) {
    ///     if ((session == null) || (command == null)) { return; }
    ///     getServer().getDebugLog().logReplay(...);
    ///     send(session, command, false);
    /// }
    /// ```
    /// `message` stands in for the already-serialized `NetCommand` (this crate's
    /// wire commands are serialized to JSON strings before being handed to a
    /// session's outgoing channel, same as `SessionManager::send_to`).
    pub fn send_to_replay_session(&self, session_id: SessionId, message: &str) {
        // The logReplay line is written by ReplaySessionManager::send_to.
        self.replay_session_manager.lock().unwrap().send_to(session_id, message);
    }

    /// Java: `sendGameTime(GameState gameState)`.
    /// ```java
    /// public void sendGameTime(GameState gameState) {
    ///     if (gameState != null) {
    ///         ServerCommandGameTime gameTimeCommand = new ServerCommandGameTime(...);
    ///         sendAllSessions(gameState, gameTimeCommand, false);
    ///     }
    /// }
    /// ```
    /// `sendAllSessions` ultimately broadcasts to `sessionManager.getSessionsForGameId(...)`,
    /// which `SessionManager::send_all` already does directly.
    pub fn send_game_time(&self, game_id: i64, message: &str) {
        self.session_manager.lock().unwrap().send_all(game_id, message);
    }
}

/// Java `ServerCommunication.run` (131-137): "fetch entropy payload" -- a client command's
/// entropy byte goes into the server's Fortuna before the command is handled.
fn add_client_entropy(game_cache: &Arc<Mutex<GameCache>>, received: &ReceivedCommand) {
    if let crate::model::received_command::ReceivedNetCommand::Client(command) = &received.command {
        if let Some(entropy) = command.get_entropy() {
            let fortuna = game_cache.lock().unwrap().fortuna();
            if let Some(fortuna) = fortuna {
                fortuna.lock().unwrap().add_entropy(entropy);
            }
        }
    }
}

/// Java `ServerCommunication.handleCommandInternal` (:125-129): a command is logged at DEBUG
/// before it is handled, a replay session's with `logReplayCommand`, any other with
/// `logClientCommand`. Game cache before session manager. An internal command goes through
/// `logClientCommand` too, with its own `toJsonValue`.
fn log_client_command(game_cache: &Arc<Mutex<GameCache>>, factory: &ServerCommandHandlerFactory, received: &ReceivedCommand) {
    let command = match &received.command {
        crate::model::received_command::ReceivedNetCommand::Client(command) => command,
        crate::model::received_command::ReceivedNetCommand::Internal(internal) => {
            let gc = game_cache.lock().unwrap();
            let Some(debug_log) = gc.debug_log() else { return };
            let level = ffb_engine::i_server_log_level::IServerLogLevel::DEBUG;
            let replay_name = {
                let rsm = factory.replay_session_manager.lock().unwrap();
                rsm.has(received.session_id).then(|| rsm.replay_name_for_session(received.session_id))
            };
            match replay_name {
                Some(name) => debug_log.log_replay(level, &name, Some(crate::debug_log::DebugLog::COMMAND_CLIENT_REPLAY),
                    &internal.to_json_value().to_string()),
                None => {
                    let sm = factory.session_manager.lock().unwrap();
                    debug_log.log_internal_command(level, received.session_id, internal, &sm, &gc);
                }
            }
            return;
        }
    };
    let gc = game_cache.lock().unwrap();
    let Some(debug_log) = gc.debug_log() else { return };
    let level = ffb_engine::i_server_log_level::IServerLogLevel::DEBUG;
    let replay_name = {
        let rsm = factory.replay_session_manager.lock().unwrap();
        rsm.has(received.session_id).then(|| rsm.replay_name_for_session(received.session_id))
    };
    match replay_name {
        // Java logReplayCommand (:154-163): not for a ping; the replay's name, ` R->`.
        Some(name) => {
            if !matches!(command, ffb_protocol::commands::any_client_command::AnyClientCommand::ClientPing(_)) {
                debug_log.log_replay(level, &name, Some(crate::debug_log::DebugLog::COMMAND_CLIENT_REPLAY),
                    &command.to_json_value().to_string());
            }
        }
        None => {
            let sm = factory.session_manager.lock().unwrap();
            debug_log.log_client_command(level, received.session_id, command, &sm, &gc);
        }
    }
}

/// Single async dispatch task — mirrors Java's single BlockingQueue consumer thread.
async fn dispatch_loop(
    mut rx: mpsc::UnboundedReceiver<ReceivedCommand>,
    factory: ServerCommandHandlerFactory,
    game_cache: Arc<Mutex<GameCache>>,
) {
    log::info!("ServerCommunication dispatch loop started");
    let factory = Arc::new(factory);
    while let Some(received) = rx.recv().await {
        add_client_entropy(&game_cache, &received);
        log_client_command(&game_cache, &factory, &received);
        // Java :139-143 `try { handleCommand(command) } catch (Exception any) { shutdown(command,
        // any) }`. A Rust handler fails by panicking: the command runs in its own task, awaited
        // in place (the queue stays sequential), and a panic shuts down that command's game or
        // replay only, where it would otherwise have ended the dispatch for the whole server.
        let session_id = received.session_id;
        let handler = Arc::clone(&factory);
        if let Err(error) = tokio::spawn(async move { handler.handle_command(received).await }).await {
            if error.is_panic() {
                shutdown(&factory, session_id, &format!("{error}"));
            }
        }
    }
    log::info!("ServerCommunication dispatch loop ended (channel closed)");
}

/// Java `ServerCommunication.shutdown(ReceivedCommand, Exception)` (:200-226). The panic left the
/// shared mutexes poisoned; their data is what Java's exception left behind too, so the poison is
/// cleared before the shutdown reads them.
fn shutdown(factory: &ServerCommandHandlerFactory, session_id: SessionId, error: &str) {
    factory.game_cache.clear_poison();
    factory.session_manager.clear_poison();
    factory.replay_session_manager.clear_poison();
    factory.replay_cache.clear_poison();
    let debug_log = factory.game_cache.lock().unwrap().debug_log();
    let replay_name = {
        let rsm = factory.replay_session_manager.lock().unwrap();
        rsm.has(session_id).then(|| rsm.replay_name_for_session(session_id))
    };
    match replay_name {
        Some(name) => {
            if let Some(log) = &debug_log {
                log.log_replay(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, &name, None,
                    &format!("Shutting down replay {name}: {error}"));
            }
            let has_state = factory.replay_cache.lock().unwrap().replay_state(&name).is_some();
            if has_state {
                let sessions = factory.replay_session_manager.lock().unwrap().sessions_for_replay(&name).unwrap_or_default();
                shutdown_sessions(factory, sessions, true);
            }
        }
        None => {
            let game_id = factory.session_manager.lock().unwrap().get_game_id_for_session(session_id);
            let known = factory.game_cache.lock().unwrap().get_game_state_by_id(game_id).is_some();
            if let Some(log) = &debug_log {
                log.log_error(if known { game_id } else { -1 }, &error);
            }
            if known {
                let sessions = factory.session_manager.lock().unwrap().get_sessions_for_game_id(game_id);
                shutdown_sessions(factory, sessions.into_iter().collect(), false);
            }
        }
    }
}

/// Java `shutdownGame` / `shutdownReplay` (:228-277): the admin message to every session, then
/// `close(session)` for each.
fn shutdown_sessions(factory: &ServerCommandHandlerFactory, sessions: Vec<SessionId>, replay: bool) {
    let text = if replay {
        "This replay session has entered an invalid state and is shutting down."
    } else {
        "This match has entered an invalid state and is shutting down."
    };
    let message = ffb_protocol::commands::server_command_admin_message::ServerCommandAdminMessage::new(vec![text.to_string()])
        .to_json_value().to_string();
    for &session in &sessions {
        if replay {
            factory.replay_session_manager.lock().unwrap().send_to(session, &message);
        } else {
            factory.session_manager.lock().unwrap().send_to(session, &message);
        }
    }
    for session in sessions {
        factory.communication_handle.close(session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_protocol::client_commands::{ClientCommand, ClientPing};

    /// Java ServerCommunication.shutdown / shutdownGame (:200-251): after a failed handler every
    /// session of the game gets the admin message and is closed -- also when the failure left
    /// the game cache's lock poisoned.
    #[tokio::test]
    async fn a_failed_handler_shuts_its_game_down() {
        use ffb_model::model::ClientMode;
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        let (tx1, mut rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
        sm.lock().unwrap().add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
        let factory = ServerCommandHandlerFactory::new(Arc::clone(&gc), Arc::clone(&sm), db());
        let poison = Arc::clone(&gc);
        let _ = std::thread::spawn(move || { let _guard = poison.lock().unwrap(); panic!("handler failed"); }).join();
        assert!(gc.is_poisoned());

        shutdown(&factory, 1, "handler failed");

        for rx in [&mut rx1, &mut rx2] {
            let msg = rx.try_recv().expect("the admin message");
            assert!(msg.contains("This match has entered an invalid state and is shutting down."), "{msg}");
        }
        assert!(!gc.is_poisoned());
        assert!(rx1.try_recv().is_err(), "closed: the sender is gone");
    }

    fn db() -> Arc<Mutex<DbConnectionManager>> {
        Arc::new(Mutex::new(DbConnectionManager::new()))
    }

    #[tokio::test]
    async fn receive_internal_reaches_socket_closed_handler_via_dispatch_loop() {
        use crate::net::commands::internal_server_command_socket_closed::InternalServerCommandSocketClosed;
        use ffb_model::model::ClientMode;

        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        {
            let (tx, _rx) = mpsc::unbounded_channel();
            sm.lock().unwrap().add_session(1, 0, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        }
        let sc = ServerCommunication::new(Arc::clone(&gc), Arc::clone(&sm), db());

        assert!(sm.lock().unwrap().get_coach_for_session(1).is_some());
        sc.receive_internal(AnyInternalServerCommand::SocketClosed(InternalServerCommandSocketClosed), 1);

        // Give the real dispatch loop task a chance to drain the queue.
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }

        assert!(sm.lock().unwrap().get_coach_for_session(1).is_none(), "SocketClosed should have removed the session");
    }

    async fn drain_dispatch() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    /// Java ServerCommunication.close (:292-298): `pSession.close()` then
    /// `handleCommand(SocketClosed)`. The session is still registered when the handler runs,
    /// so the other coach gets the leave; the closed session's socket ends at once.
    #[tokio::test]
    async fn close_ends_the_socket_and_the_socket_closed_handler_removes_the_session() {
        use ffb_model::model::ClientMode;
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let game_id = gc.lock().unwrap().create_game_state();
        gc.lock().unwrap().get_game_state_by_id_mut(game_id).unwrap().set_status(ffb_model::enums::GameStatus::Active);
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, game_id, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        sm.lock().unwrap().add_session(2, game_id, "Other".into(), ClientMode::PLAYER, false, vec![], tx2);
        let sc = ServerCommunication::new(Arc::clone(&gc), Arc::clone(&sm), db());

        sc.close(1);

        assert!(rx.try_recv().is_err() && rx.is_closed(), "the closed session's socket ends");
        assert_eq!(sm.lock().unwrap().get_game_id_for_session(1), game_id, "still registered until SocketClosed");
        drain_dispatch().await;
        assert_eq!(sm.lock().unwrap().get_game_id_for_session(1), 0);
        let leave = rx2.try_recv().expect("the other coach hears the leave");
        assert!(leave.contains("serverLeave") && leave.contains("Coach"), "{leave}");
        // ServerCommandHandlerSocketClosed: an ACTIVE game missing a coach is PAUSED.
        assert_eq!(gc.lock().unwrap().get_game_state_by_id(game_id).unwrap().get_status(),
            Some(ffb_model::enums::GameStatus::Paused));
    }

    #[tokio::test]
    async fn close_removes_replay_session() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let sc = ServerCommunication::new(gc, sm, db());
        sc.replay_session_manager().lock().unwrap().add_session(7, "replay".into(), "Coach".into());

        sc.close(7);
        drain_dispatch().await;

        assert!(!sc.replay_session_manager().lock().unwrap().has(7));
    }

    #[tokio::test]
    async fn send_to_replay_session_delivers_message() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let sc = ServerCommunication::new(gc, sm, db());
        let (tx, mut rx) = mpsc::unbounded_channel();
        {
            let rsm = sc.replay_session_manager();
            let mut guard = rsm.lock().unwrap();
            guard.add_session(3, "replay".into(), "Coach".into());
            guard.register_sender(3, tx);
        }

        sc.send_to_replay_session(3, "hello replay");

        assert_eq!(rx.try_recv().unwrap(), "hello replay");
    }

    /// ServerCommunication.run:131-137: a client command with an entropy byte feeds Fortuna
    /// (one pool step); one without, and an internal command, feed nothing.
    #[test]
    fn client_entropy_feeds_the_servers_fortuna() {
        use ffb_engine::util::rng::fortuna::Fortuna;
        use ffb_protocol::commands::any_client_command::AnyClientCommand;
        use ffb_protocol::commands::client_command_end_turn::ClientCommandEndTurn;
        let fortuna = Arc::new(Mutex::new(Fortuna::seeded([2u8; 32])));
        let gc = Arc::new(Mutex::new(GameCache::new()));
        gc.lock().unwrap().set_fortuna(Arc::clone(&fortuna));
        let start = fortuna.lock().unwrap().current_pool();

        let mut with = ClientCommandEndTurn::default();
        with.entropy = Some(77);
        add_client_entropy(&gc, &ReceivedCommand::new(AnyClientCommand::ClientEndTurn(with), 1));
        assert_eq!(fortuna.lock().unwrap().current_pool(), start - 1);

        let without = AnyClientCommand::ClientEndTurn(ClientCommandEndTurn::default());
        add_client_entropy(&gc, &ReceivedCommand::new(without, 1));
        assert_eq!(fortuna.lock().unwrap().current_pool(), start - 1);
    }

    #[tokio::test]
    async fn send_game_time_broadcasts_to_game_sessions() {
        use ffb_model::model::ClientMode;
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 100, "Coach".into(), ClientMode::PLAYER, true, vec![], tx);
        let sc = ServerCommunication::new(gc, Arc::clone(&sm), db());

        sc.send_game_time(100, "tick");

        assert_eq!(rx.try_recv().unwrap(), "tick");
    }

}
