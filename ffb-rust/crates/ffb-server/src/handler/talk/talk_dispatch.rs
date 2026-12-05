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

use ffb_model::model::team::Team;

use super::command_adapter::CommandAdapter;
use super::decorating_command_adapter::DecoratingCommandAdapter;
use super::identity_command_adapter::IdentityCommandAdapter;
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
    /// The handler called `UtilServerGame.syncGameModel` itself.
    pub sync: bool,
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
            Ok(()) => return Some(base.requires_privilege() || ctx.sync),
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
        // R5.8b: the per-team editing commands, each as its Java Test and Live twin.
        Box::new(TeamCommand::test("/prone", 1, prone)),
        Box::new(TeamCommand::live_per_team("/prone", 1, prone)),
        Box::new(TeamCommand::test("/stun", 1, stun)),
        Box::new(TeamCommand::live_per_team("/stun", 1, stun)),
        Box::new(TeamCommand::test("/standup", 1, standup)),
        Box::new(TeamCommand::live_per_team("/standup", 1, standup)),
        Box::new(TeamCommand::test("/set_activated", 2, activated)),
        Box::new(TeamCommand::live_per_team("/set_activated", 2, activated)),
        Box::new(TeamCommand::test("/set_rerolls", 1, re_roll).without_own_sync()),
        Box::new(TeamCommand::live_identity("/set_rerolls", 1, re_roll).without_own_sync()),
        // TalkHandlerTurnTest / TalkHandlerTurnLive are separate classes, not one abstract.
        Box::new(TeamCommand::test("/turn", 1, turn_test)),
        Box::new(TeamCommand::live_per_team("/turn", 1, turn_live)),
        Box::new(TeamCommand::test("/weather", 1, weather)),
        Box::new(TeamCommand::live_identity("/weather", 1, weather)),
        Box::new(TeamCommand::test("/action_used", 2, used_actions).without_own_sync()),
        Box::new(TeamCommand::live_per_team("/action_used", 2, used_actions).without_own_sync()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::model::ClientMode;
    use ffb_model::model::player::Player;

    /// Home coach = session 1, away = 2, a spectator with STATE_EDIT = 3; a test game with one
    /// home player (#1, on the pitch).
    fn fixture() -> (SessionManager, Game) {
        let mut sm = SessionManager::new();
        for (sid, coach, mode, home, props) in [
            (1, "Home", ClientMode::PLAYER, true, vec![]),
            (2, "Away", ClientMode::PLAYER, false, vec![]),
            (3, "Staff", ClientMode::SPECTATOR, false, vec!["STATE_EDIT".to_string()]),
        ] {
            let (tx, _) = tokio::sync::mpsc::unbounded_channel();
            sm.add_session(sid, 7, coach.into(), mode, home, props, tx);
        }
        let mut home = Team { id: "home".into(), name: "Homers".into(), ..Team::default() };
        home.players.push(Player { id: "h1".into(), name: "Hank".into(), nr: 1, ..Default::default() });
        let away = Team { id: "away".into(), name: "Awayers".into(), ..Team::default() };
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.id = 7;
        game.testing = true;
        game.field_model.set_player_coordinate("h1", ffb_model::types::FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("h1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        (sm, game)
    }

    fn talk(sm: &SessionManager, game: &mut Game, session: SessionId, text: &str) -> (Option<bool>, Vec<TalkSend>) {
        let mut cooldowns = HashMap::new();
        let mut ctx = TalkContext {
            session_manager: sm, game_id: 7, session, game, server_test_mode: false,
            spectator_cooldown_ms: None, spectator_cooldown_time: &mut cooldowns, active_games: vec![],
            now_millis: 0, sent: vec![], sync: false,
        };
        let handled = handle_talk(&handlers(), &mut ctx, text);
        (handled, ctx.sent)
    }

    /// TalkHandlerTurnTest: both teams move by the same delta; TalkHandlerTurnLive (decorating
    /// adapter, STATE_EDIT spectator): only the named team.
    #[test]
    fn turn_test_and_live() {
        let (sm, mut game) = fixture();
        game.turn_data_home.turn_nr = 2;
        game.turn_data_away.turn_nr = 1;
        let (handled, sent) = talk(&sm, &mut game, 1, "/turn 5");
        assert_eq!(handled, Some(true));
        assert_eq!((game.turn_data_home.turn_nr, game.turn_data_away.turn_nr), (5, 4));
        assert_eq!(sent, vec![TalkSend::PlayerTalk("Jumping to turn 5.".into())]);

        let (handled, sent) = talk(&sm, &mut game, 3, "/turn_away 8");
        assert_eq!(handled, Some(true));
        assert_eq!((game.turn_data_home.turn_nr, game.turn_data_away.turn_nr), (5, 8));
        assert_eq!(sent, vec![TalkSend::PlayerTalk("Jumping to turn 8 for Awayers.".into())]);

        // A player may not use the Live form, a spectator not the Test form.
        assert_eq!(talk(&sm, &mut game, 1, "/turn_away 1").0, None);
        assert_eq!(talk(&sm, &mut game, 3, "/turn 1").0, None);
    }

    /// TalkHandlerActivated: `Boolean.parseBoolean` ignores case; activated = not active.
    #[test]
    fn set_activated_parses_like_java() {
        let (sm, mut game) = fixture();
        let (_, sent) = talk(&sm, &mut game, 1, "/set_activated TRUE 1");
        assert_eq!(sent, vec![TalkSend::PlayerTalk("Player Hank set activated.".into())]);
        assert!(!game.field_model.player_state("h1").unwrap().is_active());
    }

    /// TalkHandlerReRoll: clamped to 0..9, no talk; the Test form syncs nothing itself.
    #[test]
    fn set_rerolls_clamps_and_does_not_sync() {
        let (sm, mut game) = fixture();
        let (handled, sent) = talk(&sm, &mut game, 1, "/set_rerolls 12");
        assert_eq!(handled, Some(false));
        assert!(sent.is_empty());
        assert_eq!(game.turn_data_home.rerolls, 9);
    }
}

/// Java `TalkHandlerActivated.handle`.
fn activated(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_activated_test::TalkHandlerActivatedTest::new().handle(&mut game.field_model, commands, team)
}

/// Java `TalkHandlerReRoll.handle` (no talk, no sync of its own).
fn re_roll(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_re_roll_test::TalkHandlerReRollTest::new().handle(game, commands, team);
    Vec::new()
}

/// Java `TalkHandlerTurnTest.handle`: both teams move by the same number of turns.
fn turn_test(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_turn_test::TalkHandlerTurnTest::new().handle(game, team, commands).into_iter().collect()
}

/// Java `TalkHandlerTurnLive.handle`: only the named team's turn changes.
fn turn_live(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_turn_live::TalkHandlerTurnLive::new().handle(game, team, commands).into_iter().collect()
}

/// Java `TalkHandlerWeather.handle`.
fn weather(game: &mut Game, _team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_weather_test::TalkHandlerWeatherTest::new().handle(game, commands).into_iter().collect()
}

/// Java `TalkHandlerUsedActions.handle` (no sync of its own).
fn used_actions(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_used_actions_test::TalkHandlerUsedActionsTest::new().handle(game, team, commands)
}

/// A team-editing Java handler with its two configurations: `*Test` = (IdentityCommandAdapter,
/// PLAYER, TEST_GAME), `*Live` = (DecoratingCommandAdapter for a per-team command, else
/// IdentityCommandAdapter; SPEC, NONE, EDIT_STATE). `run` is the abstract class's `handle`: it
/// edits the game for the team the adapter determines and returns the `sendPlayerTalk` lines;
/// the handlers all end with `UtilServerGame.syncGameModel`.
struct TeamCommand {
    base: TalkHandler,
    adapter: Box<dyn CommandAdapter + Send + Sync>,
    run: fn(&mut Game, &Team, &[String]) -> Vec<String>,
    /// The handler ends with its own `syncGameModel` (all but ReRoll and UsedActions).
    syncs: bool,
}

impl TeamCommand {
    fn new(
        command: &str,
        threshold: usize,
        adapter: Box<dyn CommandAdapter + Send + Sync>,
        client: Client,
        environment: Environment,
        privileges: &[Privilege],
        run: fn(&mut Game, &Team, &[String]) -> Vec<String>,
    ) -> Self {
        let commands = adapter.decorate_commands(std::iter::once(command.to_string()).collect());
        let base = TalkHandler::new(commands, threshold, client, environment, privileges.iter().copied().collect());
        Self { base, adapter, run, syncs: true }
    }

    fn without_own_sync(mut self) -> Self {
        self.syncs = false;
        self
    }

    fn live_identity(command: &str, threshold: usize, run: fn(&mut Game, &Team, &[String]) -> Vec<String>) -> Self {
        Self::new(command, threshold, Box::new(IdentityCommandAdapter::new()), Client::Spec, Environment::None,
            &[Privilege::EditState], run)
    }

    fn test(command: &str, threshold: usize, run: fn(&mut Game, &Team, &[String]) -> Vec<String>) -> Self {
        Self::new(command, threshold, Box::new(IdentityCommandAdapter::new()), Client::Player, Environment::TestGame, &[], run)
    }

    fn live_per_team(command: &str, threshold: usize, run: fn(&mut Game, &Team, &[String]) -> Vec<String>) -> Self {
        Self::new(command, threshold, Box::new(DecoratingCommandAdapter::new()), Client::Spec, Environment::None,
            &[Privilege::EditState], run)
    }
}

impl TalkCommand for TeamCommand {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        // Java `commandAdapter.determineTeam(game, sessionManager, session, commands)`.
        let team = self.adapter.determine_team(ctx.game, ctx.session_manager, ctx.session, commands)?.clone();
        for info in (self.run)(ctx.game, &team, commands) {
            ctx.sent.push(TalkSend::PlayerTalk(info));
        }
        ctx.sync |= self.syncs;
        Ok(())
    }
}

/// Java `TalkHandlerProne.handle`.
fn prone(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_prone_test::TalkHandlerProneTest::new().handle(&mut game.field_model, commands, team)
}

/// Java `TalkHandlerStun.handle`.
fn stun(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_stun_test::TalkHandlerStunTest::new().handle(game, team, commands)
}

/// Java `TalkHandlerStandup.handle`.
fn standup(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_standup::TalkHandlerStandup::default().handle(game, team, commands)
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
