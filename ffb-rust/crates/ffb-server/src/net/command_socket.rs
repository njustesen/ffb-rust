/// 1:1 translation of com.fumbbl.ffb.server.net.CommandSocket (Jetty → axum WebSocket).
///
/// Java's `CommandSocket` only *receives*: `onBinaryMessage` decodes the UTF-8 bytes and
/// forwards to `onTextMessage`, which LZString-decompresses (when command compression is on),
/// parses the JSON, builds the `NetCommand` via `NetCommandFactory.forJsonValue` and enqueues
/// a `ReceivedCommand`; `onClose` enqueues `InternalServerCommandSocketClosed`. Sending lives in
/// `ServerCommunication.send(Session, NetCommand)`, which serializes `command.toJsonValue()`,
/// LZString-compresses it when compression is on, and writes the UTF-8 bytes as one BINARY
/// frame. Jetty gives every connection a `Session` before any command arrives; here each
/// connection registers its outgoing channel with `SessionManager::register_socket` on
/// connect, so handlers can answer a session that has not joined a game yet (version
/// request, password challenge, team list) exactly as Java's `send(session, ...)` can. The
/// per-connection writer task below is the `session.getRemote().sendBytesByFuture(...)` half
/// of `ServerCommunication.send` — handlers hand it the `toJsonValue().toString()` text.
use std::sync::{Arc, Mutex};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::IntoResponse;
use tokio::sync::mpsc;
use ffb_model::json::lz_string::{compress_to_utf16, decompress_from_utf16};
use ffb_protocol::net_command_factory::{AnyNetCommand, NetCommandFactory};
use crate::game_cache::GameCache;
use crate::model::received_command::{ReceivedCommand, SessionId};
use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;
use crate::net::commands::internal_server_command_socket_closed::InternalServerCommandSocketClosed;
use crate::net::session_manager::SessionManager;

static NEXT_SESSION_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_session_id() -> SessionId {
    NEXT_SESSION_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Shared server state passed to each axum handler via `State`.
#[derive(Clone)]
pub struct AppState {
    pub game_cache: Arc<Mutex<GameCache>>,
    pub session_manager: Arc<Mutex<SessionManager>>,
    pub dispatch_tx: mpsc::UnboundedSender<ReceivedCommand>,
    /// Java: `CommandSocket.fCommandCompression` / `ServerCommunication.fCommandCompression`,
    /// both from `IServerProperty.SERVER_COMMAND_COMPRESSION`.
    pub command_compression: bool,
}

/// axum route handler for `/command` (Java: `CommandServlet` → `new CommandSocket(...)`).
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    // Java `@WebSocket(maxTextMessageSize = 64 * 1024)` (CommandSocket :26), and Jetty's binary
    // default of the same size: a larger message closes the connection.
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| handle_connection(socket, state))
}

/// Java CommandSocket :26 `maxTextMessageSize = 64 * 1024`.
pub const MAX_MESSAGE_SIZE: usize = 64 * 1024;

/// Java: `CommandSocket.onTextMessage(Session, String)` minus the enqueue — returns the
/// decoded client command, or `None` where Java returns early / logs and drops the message
/// (`netCommand == null`, malformed JSON, failed decompression).
pub fn decode_text_message(text: &str, command_compression: bool) -> Option<AnyNetCommand> {
    let decompressed = if command_compression {
        decompress_from_utf16(text)?
    } else {
        text.to_string()
    };
    let json_value: serde_json::Value = serde_json::from_str(&decompressed).ok()?;
    NetCommandFactory::new().for_json_value(&json_value)
}

/// Java: the payload half of `ServerCommunication.send(Session, NetCommand)` — the
/// `toJsonValue().toString()` text, LZString-compressed when compression is on, as the UTF-8
/// bytes of one BINARY frame (`sendBytesByFuture(ByteBuffer.wrap(text.getBytes(UTF_8)))`).
/// `None` where Java skips the send (`!StringTool.isProvided(textMessage)`).
pub fn encode_text_message(json_text: &str, command_compression: bool) -> Option<Vec<u8>> {
    let text_message = if command_compression {
        compress_to_utf16(json_text)
    } else {
        json_text.to_string()
    };
    if text_message.is_empty() {
        return None;
    }
    Some(text_message.into_bytes())
}

/// `FFB_REPLAY_FILE=<file>`: answer a replay client's `clientReplay` from a recorded game
/// (`ffb-parity --arena --replay-out`, `{"gameState": serverGameState, "commands": [...]}`) the
/// way Java's `UtilServerReplay.startServerReplay` + `ServerReplayer` do for a stored game: the
/// `serverGameState`, then `serverReplay` commands of at most
/// `ServerCommandReplay.MAX_NR_OF_COMMANDS` (100) replayable commands each, the last one flagged.
/// Not a port of the Java game store (that needs its database); a file stands in for it.
fn send_replay_file(session_id: SessionId, state: &AppState) {
    let path = std::env::var("FFB_REPLAY_FILE").unwrap_or_default();
    let doc: serde_json::Value = match std::fs::read_to_string(&path).map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(doc) => doc,
        Err(e) => {
            log::error!("FFB_REPLAY_FILE {path}: {e}");
            return;
        }
    };
    let game_state = replay_game_state(&doc);
    state.session_manager.lock().unwrap().send_to(session_id, &game_state.to_string());
    // The client decodes a command when it arrives, against the game it holds at that moment
    // (reports and dialogs are registered per ruleset), but only takes the new game over when its
    // handler thread gets to the serverGameState. A Java server sends the replay from its
    // `ServerReplayer` thread, later; here the commands wait a moment.
    let delay = std::env::var("FFB_REPLAY_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(4000u64);
    let session_manager = Arc::clone(&state.session_manager);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        let commands = doc["commands"].as_array().cloned().unwrap_or_default();
        let total = commands.len();
        let chunks: Vec<&[serde_json::Value]> = commands.chunks(100).collect();
        let sm = session_manager.lock().unwrap();
        for (i, chunk) in chunks.iter().enumerate() {
            let command = serde_json::json!({
                "netCommandId": "serverReplay",
                "commandNr": 0,
                "totalNrOfCommands": total,
                "commandArray": chunk,
                "lastCommand": i + 1 == chunks.len(),
                "markingIntervalIndexes": [],
            });
            sm.send_to(session_id, &command.to_string());
        }
        log::info!("session {session_id}: replay {path} sent ({total} commands)");
    });
}

/// The recorded `serverGameState` with each team's roster added (positions, icons): the arena's
/// teams are built from `data/teams` and carry none, and the client cannot draw a team without
/// one. The roster is the Java server's `rosters/roster_<race>_<edition>.xml` (the positions the
/// arena team was drafted from), with portraits and icon sets taken from the stock
/// `rosters/roster_<race>.xml` where a position of the same id exists.
fn replay_game_state(doc: &serde_json::Value) -> serde_json::Value {
    use ffb_model::model::roster::Roster;
    use ffb_model::xml::XmlHandler;
    use ffb_protocol::commands::server_command_game_state::ServerCommandGameState;
    let edition = doc["edition"].as_str().unwrap_or("bb2025");
    // The arena's engine takes its ruleset from `Game.rules`; the client reads the `rulesVersion`
    // option (Java `UtilServerStartGame.addDefaultGameOptions`) and falls back to BB2016 without.
    let mut recorded = doc["gameState"].clone();
    if let Some(options) = recorded["game"]["gameOptions"]["gameOptionArray"].as_array_mut() {
        if !options.iter().any(|o| o["gameOptionId"] == "rulesVersion") {
            options.push(serde_json::json!({"gameOptionId": "rulesVersion", "gameOptionValue": edition.to_uppercase()}));
        }
    }
    let mut command = ServerCommandGameState::from_json(&recorded);
    let Some(game) = command.game.as_deref_mut() else { return recorded };
    let parse = |game: &ffb_model::model::game::Game, file: String| -> Option<Roster> {
        let text = std::fs::read_to_string(&file).ok()?;
        XmlHandler::parse(Some(game), &text, Box::new(Roster::default())).into_any().downcast::<Roster>().ok().map(|r| *r)
    };
    for home in [true, false] {
        let race = doc["teams"][usize::from(!home)].as_str().unwrap_or("");
        let Some(mut roster) = parse(game, format!("rosters/roster_{race}_{edition}.xml")) else {
            log::warn!("replay: no rosters/roster_{race}_{edition}.xml -- the client will not draw this team");
            continue;
        };
        if let Some(stock) = parse(game, format!("rosters/roster_{race}.xml")) {
            // The client's own list of bundled icons (URL = file in its resources jar).
            let bundled = std::fs::read_to_string("../ffb-client/src/main/resources/icons.ini").unwrap_or_default();
            roster.base_icon_path = stock.base_icon_path.clone();
            for p in &mut roster.positions {
                if let Some(s) = stock.positions.iter().find(|s| s.id == p.id) {
                    p.url_portrait = s.url_portrait.clone();
                    p.url_icon_set = s.url_icon_set.clone();
                    p.nr_of_icons = s.nr_of_icons;
                } else {
                    // A position newer than the stock roster ("human.halfling_hopeful"): the
                    // bundled icon of that name, if there is one ("human_halflinghopeful.png").
                    let name = p.id.replacen('.', "_", 1);
                    let (prefix, rest) = name.split_once('_').unwrap_or(("", name.as_str()));
                    let file = format!("{prefix}_{}.png", rest.replace('_', ""));
                    if bundled.contains(&format!("players/iconsets/{file}=")) {
                        p.url_icon_set = Some(format!("iconsets/{file}"));
                        p.nr_of_icons = 1;
                        if bundled.contains(&format!("players/portraits/{file}=")) {
                            p.url_portrait = Some(format!("portraits/{file}"));
                        }
                    } else {
                        log::warn!("replay: no icon for position {}", p.id);
                    }
                }
            }
        }
        let team = if home { &mut game.team_home } else { &mut game.team_away };
        team.update_roster_json(Some(Box::new(roster)));
    }
    command.to_json_value()
}

/// Per-connection lifecycle: Java `onConnect` / `onBinaryMessage` / `onTextMessage` / `onClose`.
async fn handle_connection(mut socket: WebSocket, state: AppState) {
    let session_id = next_session_id();
    log::debug!("WebSocket session {} opened", session_id);

    // The Jetty `Session` exists from connect on: register its outgoing channel.
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    // (A replay session's channel reaches the ReplaySessionManager when it joins a replay:
    // the factory's ClientJoinReplay arm.)
    state.session_manager.lock().unwrap().register_socket(session_id, out_tx);

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let text = match incoming {
                    // Java: `onBinaryMessage` -> `new String(buf, offset, length, UTF_8)`.
                    Some(Ok(Message::Binary(bytes))) => String::from_utf8_lossy(&bytes).into_owned(),
                    Some(Ok(Message::Text(text))) => text.to_string(),
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        log::warn!("session {} recv error: {}", session_id, e);
                        break;
                    }
                    _ => continue,
                };
                match decode_text_message(&text, state.command_compression) {
                    Some(AnyNetCommand::Client(ffb_protocol::commands::any_client_command::AnyClientCommand::ClientReplay(_)))
                        if std::env::var_os("FFB_REPLAY_FILE").is_some() =>
                    {
                        send_replay_file(session_id, &state);
                    }
                    Some(AnyNetCommand::Client(cmd)) => {
                        log::debug!("session {} <- {:?}", session_id, ffb_protocol::net_command::NetCommand::get_id(&cmd));
                        // R5.1: FFB_CAPTURE_CLIENT_JSON=<file> appends each client command's JSON
                        // as the Java client sent it (decompressed), one per line -- the source
                        // of `ffb-protocol`'s Java client-command fixtures. Off unless set.
                        if let Some(path) = std::env::var_os("FFB_CAPTURE_CLIENT_JSON") {
                            let json = if state.command_compression { decompress_from_utf16(&text) } else { Some(text.clone()) };
                            if let (Some(json), Ok(mut f)) = (json, std::fs::OpenOptions::new().create(true).append(true).open(path)) {
                                use std::io::Write;
                                let _ = writeln!(f, "{json}");
                            }
                        }
                        let _ = state.dispatch_tx.send(ReceivedCommand::new(cmd, session_id));
                    }
                    Some(AnyNetCommand::Server(_)) => {
                        log::warn!("session {} sent a server command — dropped", session_id);
                    }
                    None => log::warn!(
                        "session {} sent an undecodable message — dropped: {:?}",
                        session_id,
                        text.chars().take(80).collect::<String>()
                    ),
                }
            }
            out = out_rx.recv() => {
                match out {
                    Some(json_text) => {
                        log::debug!(
                            "session {} -> {}",
                            session_id,
                            json_text.chars().take(160).collect::<String>()
                        );
                        if let Some(bytes) = encode_text_message(&json_text, state.command_compression) {
                            if socket.send(Message::Binary(bytes.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    None => break,
                }
            }
        }
    }

    // Java: `onClose` -> `handleCommand(new ReceivedCommand(new InternalServerCommandSocketClosed(), session))`;
    // `ServerCommandHandlerSocketClosed` does the session removal and leave broadcast.
    let _ = state.dispatch_tx.send(ReceivedCommand::new_internal(
        AnyInternalServerCommand::SocketClosed(InternalServerCommandSocketClosed),
        session_id,
    ));
    log::debug!("WebSocket session {} closed", session_id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::ClientMode;
    use ffb_protocol::commands::any_client_command::AnyClientCommand;

    #[test]
    fn next_session_id_increases() {
        let a = next_session_id();
        let b = next_session_id();
        assert!(b > a);
    }

    #[test]
    fn decodes_plain_java_command() {
        let cmd = decode_text_message(r#"{"netCommandId":"clientRequestVersion"}"#, false);
        assert!(matches!(cmd, Some(AnyNetCommand::Client(AnyClientCommand::ClientRequestVersion(_)))));
    }

    /// A compressed client frame (Java `CommandEndpoint.send` with compression on);
    /// `compress_to_utf16` is byte-identical to Java's (vectors in lz_string.rs).
    #[test]
    fn decodes_compressed_java_command() {
        let compressed = compress_to_utf16(r#"{"netCommandId":"clientPasswordChallenge","coach":"Kalimar"}"#);
        let cmd = decode_text_message(&compressed, true);
        match cmd {
            Some(AnyNetCommand::Client(AnyClientCommand::ClientPasswordChallenge(c))) => {
                assert_eq!(c.coach.as_deref(), Some("Kalimar"));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn undecodable_messages_are_dropped() {
        assert!(decode_text_message("not json", false).is_none());
        assert!(decode_text_message(r#"{"netCommandId":"noSuchCommand"}"#, false).is_none());
    }

    #[test]
    fn encode_round_trips_through_decompress() {
        let json = r#"{"netCommandId":"serverVersion","commandNr":0}"#;
        let bytes = encode_text_message(json, true).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(decompress_from_utf16(&text).as_deref(), Some(json));
        assert_eq!(encode_text_message(json, false).unwrap(), json.as_bytes());
    }

    /// Proves the disconnect cleanup — enqueuing `AnyInternalServerCommand::SocketClosed` —
    /// reaches the real `ServerCommandHandlerSocketClosed` via `ServerCommunication`'s dispatch
    /// loop, observed through its `serverLeave` broadcast to a second session.
    #[tokio::test]
    async fn disconnect_cleanup_reaches_real_socket_closed_handler() {
        use crate::net::server_communication::ServerCommunication;
        use crate::db::db_connection_manager::DbConnectionManager;

        let gc = Arc::new(Mutex::new(GameCache::new()));
        let sm = Arc::new(Mutex::new(SessionManager::new()));
        let db = Arc::new(Mutex::new(DbConnectionManager::new()));
        let game_id = gc.lock().unwrap().create_game_state();

        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        {
            let mut guard = sm.lock().unwrap();
            guard.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx1);
            guard.add_session(2, game_id, "Away".into(), ClientMode::PLAYER, false, vec![], tx2);
        }

        let comms = ServerCommunication::new(Arc::clone(&gc), Arc::clone(&sm), db);
        let state = AppState {
            game_cache: Arc::clone(&gc),
            session_manager: Arc::clone(&sm),
            dispatch_tx: comms.sender(),
            command_compression: false,
        };

        let _ = state.dispatch_tx.send(ReceivedCommand::new_internal(
            AnyInternalServerCommand::SocketClosed(InternalServerCommandSocketClosed),
            1,
        ));

        for _ in 0..10 {
            tokio::task::yield_now().await;
        }

        assert_eq!(sm.lock().unwrap().get_game_id_for_session(1), 0, "session should have been removed");
        let msg = rx2.try_recv().expect("expected a real serverLeave broadcast from the handler");
        assert!(msg.contains("serverLeave"));
    }
}
