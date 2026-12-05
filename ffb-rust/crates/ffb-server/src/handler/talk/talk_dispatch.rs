//! Java `ServerCommandHandlerTalk.handlers` (every concrete `TalkHandler`, collected by
//! `Scanner`) and the template method `TalkHandler.handle(server, talkCommand, session)`:
//! parse, check the requirements, run the handler, and sync the game model when the handler
//! needs a privilege.
//!
//! The concrete `talk_handler_*.rs` files keep their logic; each gets a small adapter here
//! that gives it what Java's handler reads from the server and turns what it returns into the
//! Java sends (`TalkSend`). FINISH_BACKLOG R5.8: the commands are wired in batches; the ones
//! not listed in [`handlers`] fall through to plain chat, as an unhandled talk does in Java.

use std::collections::{HashMap, HashSet};

use ffb_model::model::game::Game;
use ffb_model::model::SoundId;

use crate::model::received_command::SessionId;
use crate::net::session_manager::SessionManager;

use super::talk_handler::TalkHandler;
use super::talk_requirements::{Client, Environment, Privilege};

/// What a talk handler sends (Java `ServerCommunication` calls in the handlers).
#[derive(Debug, Clone, PartialEq)]
pub enum TalkSend {
    /// `sendPlayerTalk(gameState, null, info)`: every session of the game, no coach.
    PlayerTalk(String),
    /// `sendTalk(session, null, info)`: the issuing session only.
    Talk(Vec<String>),
    /// `sendSound(gameState, sound)`: every session of the game.
    Sound(SoundId),
    /// `sendAdminMessage(messages)`: every session on the server.
    AdminMessage(Vec<String>),
}

/// What Java's handlers reach through `server`, `gameState` and `session`.
pub struct TalkContext<'a> {
    pub session_manager: &'a SessionManager,
    pub game_id: i64,
    pub session: SessionId,
    pub game: &'a mut Game,
    /// Java `server.isInTestMode()` / `SERVER_TEST`.
    pub server_test_mode: bool,
    /// Java `server.getProperty(SERVER_SPECTATOR_COOLDOWN)`, `None` when not provided.
    pub spectator_cooldown_ms: Option<i64>,
    /// Java `GameState.fSpectatorCooldownTime`.
    pub spectator_cooldown_time: &'a mut HashMap<String, i64>,
    /// Java `server.getGameCache().findActiveGames().getEntriesSorted()`: (home coach, away
    /// coach), latest start first.
    pub active_games: Vec<(String, String)>,
    /// Java `System.currentTimeMillis()`.
    pub now_millis: i64,
    pub sent: Vec<TalkSend>,
}

/// One concrete Java `TalkHandler`.
pub trait TalkCommand: Send + Sync {
    /// The constructor's configuration (commands, threshold, requirements).
    fn base(&self) -> &TalkHandler;
    /// Java `handle(server, gameState, commands, team, session)`; `Err` where Java throws.
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String>;
}

/// Java `TalkHandler.handle(server, talkCommand, session)` over all handlers
/// (`handlers.stream().anyMatch(...)`). `Some(sync_model)` when a handler took the talk.
pub fn handle_talk(handlers: &[Box<dyn TalkCommand>], ctx: &mut TalkContext<'_>, talk: &str) -> Option<bool> {
    for handler in handlers {
        let base = handler.base();
        let Some(commands) =
            base.handle(ctx.session_manager, ctx.game_id, true, ctx.session, talk, ctx.server_test_mode, ctx.game.testing)
        else {
            continue;
        };
        match handler.run(ctx, &commands) {
            Ok(()) => return Some(base.requires_privilege()),
            // Java logs the exception and the handler reports `false`.
            Err(e) => log::warn!("game {}: talk {:?}: {e}", ctx.game_id, commands.first()),
        }
    }
    None
}

fn config(commands: &[&str], threshold: usize, client: Client, environment: Environment, privileges: &[Privilege]) -> TalkHandler {
    TalkHandler::new(
        commands.iter().map(|c| c.to_string()).collect(),
        threshold,
        client,
        environment,
        privileges.iter().copied().collect::<HashSet<_>>(),
    )
}

/// The wired handlers (Java finds them all by classpath scan; the order does not matter, the
/// requirements keep them apart).
pub fn handlers() -> Vec<Box<dyn TalkCommand>> {
    vec![
        Box::new(Specs::new()),
        Box::new(Games::new()),
        Box::new(GameId::new()),
        Box::new(Emote::new()),
        Box::new(Sound::new()),
        Box::new(Sounds::new()),
        Box::new(Message::new()),
        Box::new(Options::new()),
    ]
}

/// Java `TalkHandlerSpecs`: `super({"/specs"}, 0, NONE, NONE)`; `handleSpecs` -> `sendTalk`.
struct Specs { base: TalkHandler, inner: super::talk_handler_specs::TalkHandlerSpecs }
impl Specs {
    fn new() -> Self {
        Self { base: config(&["/specs"], 0, Client::None, Environment::None, &[]), inner: Default::default() }
    }
}
impl TalkCommand for Specs {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, _commands: &[String]) -> Result<(), String> {
        let info = self.inner.handle(ctx.session_manager, ctx.game_id, ctx.session);
        ctx.sent.push(TalkSend::Talk(info));
        Ok(())
    }
}

/// Java `TalkHandlerGames`: `super("/games", 0, PLAYER, TEST_SERVER, DEV)` -> `sendTalk`.
struct Games { base: TalkHandler, inner: super::talk_handler_games::TalkHandlerGames }
impl Games {
    fn new() -> Self {
        Self { base: config(&["/games"], 0, Client::Player, Environment::TestServer, &[Privilege::Dev]), inner: Default::default() }
    }
}
impl TalkCommand for Games {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, _commands: &[String]) -> Result<(), String> {
        let info = self.inner.handle(&ctx.active_games);
        ctx.sent.push(TalkSend::Talk(info));
        Ok(())
    }
}

/// Java `TalkHandlerGameId`: `super("/gameid", 0, PLAYER, TEST_GAME)` -> `sendPlayerTalk`.
struct GameId { base: TalkHandler, inner: super::talk_handler_game_id::TalkHandlerGameId }
impl GameId {
    fn new() -> Self {
        Self { base: config(&["/gameid"], 0, Client::Player, Environment::TestGame, &[]), inner: Default::default() }
    }
}
impl TalkCommand for GameId {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, _commands: &[String]) -> Result<(), String> {
        let message = self.inner.handle(ctx.game.id as u64, ctx.server_test_mode);
        ctx.sent.push(TalkSend::PlayerTalk(message));
        Ok(())
    }
}

/// Java `TalkHandlerEmote`: the ten effect commands, SPEC, NONE; `playSoundAfterCooldown`.
struct Emote { inner: super::talk_handler_emote::TalkHandlerEmote }
impl Emote {
    fn new() -> Self { Self { inner: Default::default() } }
}
impl TalkCommand for Emote {
    fn base(&self) -> &TalkHandler { self.inner.base() }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        let coach = ctx.session_manager.get_coach_for_session(ctx.session).map(str::to_string);
        let last = coach.as_ref().and_then(|c| ctx.spectator_cooldown_time.get(c)).copied().unwrap_or(0);
        if let Some((sound, new_cooldown)) =
            self.inner.handle(coach.as_deref(), commands, last, ctx.spectator_cooldown_ms, ctx.now_millis)
        {
            ctx.sent.push(TalkSend::Sound(sound));
            // Java stores the time only when a cooldown is configured.
            if ctx.spectator_cooldown_ms.is_some() {
                if let Some(c) = coach {
                    ctx.spectator_cooldown_time.insert(c, new_cooldown);
                }
            }
        }
        Ok(())
    }
}

/// Java `TalkHandlerSound`: `super("/sound", 1, PLAYER, TEST_GAME)` -> `sendPlayerTalk` +
/// `sendSound`.
struct Sound { base: TalkHandler, inner: super::talk_handler_sound::TalkHandlerSound }
impl Sound {
    fn new() -> Self {
        Self { base: config(&["/sound"], 1, Client::Player, Environment::TestGame, &[]), inner: Default::default() }
    }
}
impl TalkCommand for Sound {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        if let Some((message, sound)) = self.inner.handle(commands) {
            ctx.sent.push(TalkSend::PlayerTalk(message));
            ctx.sent.push(TalkSend::Sound(sound));
        }
        Ok(())
    }
}

/// Java `TalkHandlerSounds`: `super("/sounds", 0, PLAYER, TEST_GAME)` -> `sendTalk`.
struct Sounds { base: TalkHandler, inner: super::talk_handler_sounds::TalkHandlerSounds }
impl Sounds {
    fn new() -> Self {
        Self { base: config(&["/sounds"], 0, Client::Player, Environment::TestGame, &[]), inner: Default::default() }
    }
}
impl TalkCommand for Sounds {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, _commands: &[String]) -> Result<(), String> {
        ctx.sent.push(TalkSend::Talk(self.inner.handle()));
        Ok(())
    }
}

/// Java `TalkHandlerMessage`: `super("/message", 0, PLAYER, TEST_SERVER, DEV)` ->
/// `sendAdminMessage`.
struct Message { inner: super::talk_handler_message::TalkHandlerMessage }
impl Message {
    fn new() -> Self { Self { inner: Default::default() } }
}
impl TalkCommand for Message {
    fn base(&self) -> &TalkHandler { self.inner.base() }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        let messages = self.inner.handle(commands);
        if !messages.is_empty() {
            ctx.sent.push(TalkSend::AdminMessage(messages));
        }
        Ok(())
    }
}

/// Java `TalkHandlerOptions`: `super("/options", 0, PLAYER, TEST_GAME)` -> one
/// `sendPlayerTalk` per option.
struct Options { inner: super::talk_handler_options::TalkHandlerOptions }
impl Options {
    fn new() -> Self { Self { inner: Default::default() } }
}
impl TalkCommand for Options {
    fn base(&self) -> &TalkHandler { self.inner.base() }
    fn run(&self, ctx: &mut TalkContext<'_>, _commands: &[String]) -> Result<(), String> {
        for line in self.inner.handle(ctx.game) {
            ctx.sent.push(TalkSend::PlayerTalk(line));
        }
        Ok(())
    }
}
