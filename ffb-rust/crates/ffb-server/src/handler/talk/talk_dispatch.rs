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
    /// `sendAddPlayer(gameState, teamId, player, playerState, playerResult)` for a player of the
    /// game (sent as the game now holds it).
    AddPlayer { home: bool, player_id: String },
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
    /// Java `gameState.getDiceRoller()`: the engine's dice (`None` before the game starts).
    pub rng: Option<&'a mut ffb_model::util::rng::GameRng>,
    /// `GameStateService.resetStepStack(gameState)` was called (TalkHandlerResetStateLive); the
    /// caller, which holds the whole GameState, runs it before the sends and the sync.
    pub reset_step_stack: bool,
    /// Java `server.getProperties()` (TalkHandlerRedeploy's RedeployHandler).
    pub properties: std::sync::Arc<HashMap<String, String>>,
    /// A handler body threw in Java after part of its work (e.g. TalkHandlerInjuryTest's
    /// `getName()` on the null injury, after its sendAddPlayer): `TeamCommand::run` returns it as
    /// the failure that makes the talk chat, the sends made so far kept.
    pub failure: Option<String>,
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
        // TurnTest / Weather sync themselves only on valid input (a turn >= 0, a known weather);
        // the Live forms need a privilege, so Java's template syncs them anyway.
        Box::new(TeamCommand::test_ctx("/turn", 1, turn_test).without_own_sync()),
        Box::new(TeamCommand::live_per_team("/turn", 1, turn_live)),
        Box::new(TeamCommand::test_ctx("/weather", 1, weather).without_own_sync()),
        Box::new(TeamCommand::live_identity_ctx("/weather", 1, weather).without_own_sync()),
        Box::new(TeamCommand::test("/action_used", 2, used_actions).without_own_sync()),
        Box::new(TeamCommand::live_per_team("/action_used", 2, used_actions).without_own_sync()),
        // Stat and Skill send the changed player (sendAddPlayer) and do not sync themselves.
        Box::new(TeamCommand::test_ctx("/stat", 3, stat).without_own_sync()),
        Box::new(TeamCommand::live_per_team_ctx("/stat", 3, stat).without_own_sync()),
        Box::new(TeamCommand::test_ctx("/skill", 3, skill).without_own_sync()),
        Box::new(TeamCommand::live_per_team_ctx("/skill", 3, skill).without_own_sync()),
        // Set / move ball and player: no sync of their own.
        Box::new(TeamCommand::test_ctx("/set_ball", 2, set_ball).without_own_sync()),
        Box::new(TeamCommand::live_identity_ctx("/set_ball", 2, set_ball).without_own_sync()),
        Box::new(TeamCommand::test_ctx("/move_ball", 2, move_ball).without_own_sync()),
        Box::new(TeamCommand::live_identity_ctx("/move_ball", 2, move_ball).without_own_sync()),
        Box::new(TeamCommand::test_ctx("/set_player", 3, set_player).without_own_sync()),
        Box::new(TeamCommand::live_per_team_ctx("/set_player", 3, set_player).without_own_sync()),
        Box::new(TeamCommand::test_ctx("/move_player", 3, move_player).without_own_sync()),
        Box::new(TeamCommand::live_per_team_ctx("/move_player", 3, move_player).without_own_sync()),
        Box::new(OptionCmd::new()),
        // TurnMode answers the issuer (sendTalk); no sync of its own.
        Box::new(TeamCommand::test_ctx("/turn_mode", 0, turn_mode).without_own_sync()),
        Box::new(TeamCommand::live_identity_ctx("/turn_mode", 0, turn_mode).without_own_sync()),
        // TalkHandlerPlayingLive has no Test twin.
        Box::new(TeamCommand::live_per_team("/playing", 0, playing).without_own_sync()),
        Box::new(TeamCommand::test_ctx("/box", 2, box_players)),
        Box::new(TeamCommand::live_per_team_ctx("/box", 2, box_players)),
        // Injury: the Test twin adds a lasting injury, the Live twin edits the player result.
        Box::new(TeamCommand::test_ctx("/injury", 2, injury_test).without_own_sync()),
        Box::new(TeamCommand::live_per_team_ctx("/injury", 2, injury_live).without_own_sync()),
        // TalkHandlerPrayer has only this form (`super("/prayer", 0, PLAYER, TEST_GAME)`).
        Box::new(TeamCommand::test_ctx("/prayer", 0, prayer).without_own_sync()),
        Box::new(CardCmd::new()),
        // TalkHandlerRoll: `super("/roll", 0, PLAYER, TEST_GAME)`, identity adapter, no sync.
        Box::new(TeamCommand::test_ctx("/roll", 0, roll).without_own_sync()),
        Box::new(ResetStateCmd::new()),
        Box::new(RedeployCmd { inner: super::talk_handler_redeploy::TalkHandlerRedeploy::new() }),
    ]
}

/// Java `TalkHandlerRedeploy`: `super("/redeploy", 0, PLAYER, TEST_SERVER, DEV)`;
/// `redeployHandler.redeploy(server, commands[1] or null)`, which exits the process.
struct RedeployCmd { inner: super::talk_handler_redeploy::TalkHandlerRedeploy }
impl TalkCommand for RedeployCmd {
    fn base(&self) -> &TalkHandler { self.inner.base() }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        self.inner.handle(commands, &ctx.properties)
    }
}

/// Java `TalkHandlerResetStateLive`: `super("/reset_state", 0, Identity, SPEC, NONE, EDIT_STATE)`;
/// `gameStateService.resetStepStack(gameState)`, then `sendPlayerTalk` with what was reset (the
/// template syncs, the handler needing a privilege). Before the game started Java's reset meets
/// no step stack and throws (the talk is chat).
struct ResetStateCmd { base: TalkHandler }
impl ResetStateCmd {
    fn new() -> Self {
        Self { base: config(&["/reset_state"], 0, Client::Spec, Environment::None, &[Privilege::EditState]) }
    }
}
impl TalkCommand for ResetStateCmd {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, _commands: &[String]) -> Result<(), String> {
        if ctx.rng.is_none() {
            return Err("game not started".into());
        }
        ctx.reset_step_stack = true;
        ctx.sent.push(TalkSend::PlayerTalk(super::talk_handler_reset_state_live::TalkHandlerResetStateLive::reset_message()));
        Ok(())
    }
}

/// Java `TalkHandlerRoll.handle`: test rolls on the game's dice (`gameState.getDiceRoller()`),
/// then a `sendPlayerTalk` per queued category. Before the engine starts there are no dice.
fn roll(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let Some(rng) = ctx.rng.as_deref_mut() else { return };
    for info in super::talk_handler_roll::TalkHandlerRoll::new().handle(rng, ctx.game, team, commands) {
        ctx.sent.push(TalkSend::PlayerTalk(info));
    }
}

/// Java `TalkHandlerCard`: `super("/card", 2, PLAYER, TEST_GAME)` (identity adapter). The card by
/// short name (`_` as space) from the game's `CardFactory` -- a ruleset without cards throws
/// there (the talk becomes chat); no card found ends quietly; else added to / removed from the
/// coach's available cards, `sendPlayerTalk`, `syncGameModel`.
struct CardCmd { base: TalkHandler }
impl CardCmd {
    fn new() -> Self { Self { base: config(&["/card"], 2, Client::Player, Environment::TestGame, &[]) } }
}
impl TalkCommand for CardCmd {
    fn base(&self) -> &TalkHandler { &self.base }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        let team = IdentityCommandAdapter::new().determine_team(ctx.game, ctx.session_manager, ctx.session, commands)?.clone();
        if commands.len() <= 2 {
            return Ok(());
        }
        let short_name = commands[2].replace('_', " ");
        let Some(card) = ffb_model::factory::card_factory::card_for_short_name_in(ctx.game.rules, &short_name)? else {
            return Ok(());
        };
        let infos = super::talk_handler_card::TalkHandlerCard::new().handle(ctx.game, commands, &team, Some(&card.name));
        infos.into_iter().for_each(|info| ctx.sent.push(TalkSend::PlayerTalk(info)));
        ctx.sync = true;
        Ok(())
    }
}

/// Java `TalkHandlerPrayer.handle` (needs the game's dice for `initEffect`); syncs only when it
/// gets to the end.
fn prayer(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let Some(rng) = ctx.rng.as_deref_mut() else { return };
    let (infos, synced, failure) =
        super::talk_handler_prayer::TalkHandlerPrayer::new().handle_with_failure(ctx.game, commands, team, rng);
    infos.into_iter().for_each(|info| ctx.sent.push(TalkSend::PlayerTalk(info)));
    ctx.sync |= synced;
    // Java TalkHandler.handle (:96-99): the exception is logged and the talk is chat.
    if failure.is_some() {
        ctx.failure = failure;
    }
}

/// Java `TalkHandlerBox.handle`: `putPlayerIntoBox` per named player (a Serious Injury rolled
/// on the game's dice); the handler syncs.
fn box_players(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let Some(rng) = ctx.rng.as_deref_mut() else { return };
    let handler = super::talk_handler_box_test::TalkHandlerBoxTest::new();
    for info in handler.handle(ctx.game, rng, commands, team) {
        ctx.sent.push(TalkSend::PlayerTalk(info));
    }
}

/// Java `TalkHandlerInjury.handle` with `TalkHandlerInjuryTest.applyInjury`: per player, the
/// injury added and the stats recomputed, then `sendAddPlayer` + `sendPlayerTalk`.
fn injury_test(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let handler = super::talk_handler_injury_test::TalkHandlerInjuryTest::new();
    let home = ctx.game.team_home.id == team.id;
    for (player_id, attribute) in handler.handle(team, commands) {
        match handler.apply_injury(ctx.game, &player_id, attribute) {
            Ok(infos) => {
                ctx.sent.push(TalkSend::AddPlayer { home, player_id: player_id.clone() });
                infos.into_iter().for_each(|info| ctx.sent.push(TalkSend::PlayerTalk(info)));
            }
            // Java's exception ends the handler and the talk is chat; the AddPlayer it sent
            // before throwing (the null injury) stays sent.
            Err((add_player_sent, e)) => {
                if add_player_sent {
                    ctx.sent.push(TalkSend::AddPlayer { home, player_id: player_id.clone() });
                }
                ctx.failure = Some(e);
                return;
            }
        }
    }
}

/// Java `TalkHandlerInjuryLive.applyInjury`: per player, the serious injury (or its decay, or
/// both removed), then `sendAddPlayer` and the talk when there is one.
fn injury_live(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let handler = super::talk_handler_injury_live::TalkHandlerInjuryLive::new();
    let home = ctx.game.team_home.id == team.id;
    for (player_id, attribute) in handler.handle(team, commands) {
        let infos = handler.apply_injury(ctx.game, &player_id, attribute);
        ctx.sent.push(TalkSend::AddPlayer { home, player_id: player_id.clone() });
        infos.into_iter().for_each(|info| ctx.sent.push(TalkSend::PlayerTalk(info)));
    }
}

/// Java `TalkHandlerOption`: `super("/option", 1, PLAYER, TEST_GAME)`; `sendPlayerTalk`, then
/// `syncGameModel` once the game has started. `commands[2]` missing is Java's
/// ArrayIndexOutOfBounds: the handler fails and the talk is chat.
struct OptionCmd { inner: super::talk_handler_option::TalkHandlerOption }
impl OptionCmd {
    fn new() -> Self { Self { inner: Default::default() } }
}
impl TalkCommand for OptionCmd {
    fn base(&self) -> &TalkHandler { self.inner.base() }
    fn run(&self, ctx: &mut TalkContext<'_>, commands: &[String]) -> Result<(), String> {
        // TalkHandlerOption.java:21-29: an unknown option id (or one the factory cannot create)
        // returns before `commands[2]` is read; only then is a missing value the exception.
        let known = commands.get(1)
            .and_then(|name| ffb_model::factory::game_option_id_factory::GameOptionIdFactory::default().for_name(name))
            .and_then(|id| ffb_model::factory::game_option_factory::GameOptionFactory::new().create_game_option(id))
            .is_some();
        if !known {
            return Ok(());
        }
        if commands.len() < 3 {
            return Err("commands[2]: index out of bounds".into());
        }
        if let Some(info) = self.inner.handle(ctx.game, commands) {
            ctx.sent.push(TalkSend::PlayerTalk(info));
            ctx.sync |= ctx.game.started.is_some();
        }
        Ok(())
    }
}

/// Java `TalkHandlerTurnMode.handle`: the list of modes, or set turn mode / last turn mode;
/// `sendResponseWithCurrentModes` -> `sendTalk` to the issuer.
fn turn_mode(ctx: &mut TalkContext<'_>, _team: &Team, commands: &[String]) {
    let response = super::talk_handler_turn_mode::TalkHandlerTurnMode::default().handle(ctx.game, commands);
    ctx.sent.push(TalkSend::Talk(response));
}

/// Java `TalkHandlerPlayingLive.handle`.
fn playing(game: &mut Game, team: &Team, _commands: &[String]) -> Vec<String> {
    vec![super::talk_handler_playing_live::TalkHandlerPlayingLive::new().handle(game, team)]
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
            now_millis: 0, sent: vec![], sync: false, rng: None, reset_step_stack: false,
            properties: Default::default(), failure: None,
        };
        let handled = handle_talk(&handlers(), &mut ctx, text);
        (handled, ctx.sent)
    }

    /// TalkHandler.playSoundAfterCooldown (:169-172): a SERVER_SPECTATOR_COOLDOWN that is not a
    /// number throws in `Long.parseLong`; TalkHandler.handle catches it and the emote is chat.
    #[test]
    fn an_unparsable_spectator_cooldown_makes_the_emote_chat() {
        let (sm, mut game) = fixture();
        let mut cooldowns = HashMap::new();
        let mut properties = HashMap::new();
        properties.insert(ffb_engine::i_server_property::IServerProperty::SERVER_SPECTATOR_COOLDOWN.to_string(), " 5".to_string());
        let mut ctx = TalkContext {
            session_manager: &sm, game_id: 7, session: 3, game: &mut game, server_test_mode: false,
            spectator_cooldown_ms: None, spectator_cooldown_time: &mut cooldowns, active_games: vec![],
            now_millis: 0, sent: vec![], sync: false, rng: None, reset_step_stack: false,
            properties: std::sync::Arc::new(properties), failure: None,
        };
        assert_eq!(handle_talk(&handlers(), &mut ctx, "/cheer"), None, "Long.parseLong(\" 5\") throws: chat");
        assert!(ctx.sent.is_empty());
    }

    /// TalkHandlerRedeploy (:14): TEST_SERVER and DEV; on a server not in test mode it is chat,
    /// and on a test server without the redeploy properties Java's RedeployHandler throws
    /// (the handler fails, the talk is chat) -- the process does not exit.
    #[test]
    fn redeploy_needs_a_test_server_and_its_properties() {
        let (mut sm, mut game) = fixture();
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        sm.add_session(9, 7, "Dev".into(), ClientMode::PLAYER, true, vec!["DEV".into()], tx);
        assert_eq!(talk(&sm, &mut game, 9, "/redeploy main").0, None, "not a test server");
        let mut cooldowns = HashMap::new();
        let mut ctx = TalkContext {
            session_manager: &sm, game_id: 7, session: 9, game: &mut game, server_test_mode: true,
            spectator_cooldown_ms: None, spectator_cooldown_time: &mut cooldowns, active_games: vec![],
            now_millis: 0, sent: vec![], sync: false, rng: None, reset_step_stack: false,
            properties: Default::default(), failure: None,
        };
        assert_eq!(handle_talk(&handlers(), &mut ctx, "/redeploy bad branch!"), None, "no properties: throws");
    }

    /// TalkHandlerResetStateLive (:25-35): a STATE_EDIT spectator's `/reset_state` asks for
    /// GameStateService.resetStepStack, tells everyone what was reset, and syncs (privilege);
    /// a player may not; before the game started (no dice, no step stack) it is chat.
    #[test]
    fn reset_state_resets_and_reports() {
        let (sm, mut game) = fixture();
        let mut rng = ffb_model::util::rng::GameRng::new(1);
        let mut cooldowns = HashMap::new();
        let mut ctx = TalkContext {
            session_manager: &sm, game_id: 7, session: 3, game: &mut game, server_test_mode: false,
            spectator_cooldown_ms: None, spectator_cooldown_time: &mut cooldowns, active_games: vec![],
            now_millis: 0, sent: vec![], sync: false, rng: Some(&mut rng), reset_step_stack: false,
            properties: Default::default(), failure: None,
        };
        assert_eq!(handle_talk(&handlers(), &mut ctx, "/reset_state"), Some(true));
        assert!(ctx.reset_step_stack);
        assert_eq!(ctx.sent, vec![TalkSend::PlayerTalk(
            super::super::talk_handler_reset_state_live::TalkHandlerResetStateLive::reset_message())]);
        assert_eq!(talk(&sm, &mut game, 3, "/reset_state").0, None, "not started: chat");
        assert_eq!(talk(&sm, &mut game, 1, "/reset_state").0, None, "a player may not");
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

    /// TalkHandlerStat.reportStatChange: the player is sent (sendAddPlayer) before the talk; the
    /// stat changes in the game's team; no sync of its own.
    #[test]
    fn stat_sends_the_player_then_the_talk() {
        let (sm, mut game) = fixture();
        let (handled, sent) = talk(&sm, &mut game, 1, "/stat ma 9 1");
        assert_eq!(handled, Some(false));
        assert_eq!(sent, vec![
            TalkSend::AddPlayer { home: true, player_id: "h1".into() },
            TalkSend::PlayerTalk("Set MA stat of player Hank to 9.".into()),
        ]);
        assert_eq!(game.team_home.player("h1").unwrap().movement, 9);
    }

    /// TalkHandlerSetBall: the away coach's coordinate is mirrored (`transform`); the message
    /// prints it as Java's `FieldCoordinate.toString()`; a home player moved into the box
    /// becomes RESERVE in a second talk (movePlayerToCoordinate).
    #[test]
    fn set_ball_mirrors_the_away_coach_and_set_player_reports_like_java() {
        let (sm, mut game) = fixture();
        let (_, sent) = talk(&sm, &mut game, 2, "/set_ball 3 4");
        let mirrored = ffb_model::types::FieldCoordinate::new(3, 4).transform();
        assert_eq!(game.field_model.ball_coordinate, Some(mirrored));
        assert_eq!(sent, vec![TalkSend::PlayerTalk(format!("Set ball to coordinate {mirrored}."))]);

        let (_, sent) = talk(&sm, &mut game, 1, "/set_player 1 7 7");
        assert_eq!(sent, vec![TalkSend::PlayerTalk("Set player Hank to coordinate (7,7).".into())]);
        let (_, sent) = talk(&sm, &mut game, 1, "/set_player 1 99 99");
        assert_eq!(sent, vec![TalkSend::PlayerTalk("Coordinate (99,99) is not on the pitch.".into())]);
    }

    /// TalkHandlerBox (`putPlayerIntoBox`): the player goes to the KO box, everyone is told,
    /// the handler syncs; without the engine's dice (game not started) nothing happens.
    #[test]
    fn box_puts_the_player_into_the_box() {
        let (sm, mut game) = fixture();
        let mut rng = ffb_model::util::rng::GameRng::new(1);
        let mut cooldowns = HashMap::new();
        let mut ctx = TalkContext {
            session_manager: &sm, game_id: 7, session: 1, game: &mut game, server_test_mode: false,
            spectator_cooldown_ms: None, spectator_cooldown_time: &mut cooldowns, active_games: vec![],
            now_millis: 0, sent: vec![], sync: false, rng: Some(&mut rng), reset_step_stack: false,
            properties: Default::default(), failure: None,
        };
        assert_eq!(handle_talk(&handlers(), &mut ctx, "/box ko 1"), Some(true));
        assert_eq!(ctx.sent, vec![TalkSend::PlayerTalk("Player Hank moved into box Knocked Out.".into())]);
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), ffb_model::enums::PS_KNOCKED_OUT);
        assert!(game.field_model.player_coordinate("h1").unwrap().is_box_coordinate());
    }

    /// TalkHandlerInjuryLive (decorating adapter, STATE_EDIT spectator): the first injury goes
    /// to the player result's serious injury; the player is sent, then the talk.
    #[test]
    fn injury_live_sets_the_serious_injury() {
        let (sm, mut game) = fixture();
        let (handled, sent) = talk(&sm, &mut game, 3, "/injury_home ni 1");
        assert_eq!(handled, Some(true));
        assert_eq!(sent[0], TalkSend::AddPlayer { home: true, player_id: "h1".into() });
        assert!(matches!(&sent[1], TalkSend::PlayerTalk(t) if t.starts_with("Player Hank suffers a injury: ")));
        assert!(game.game_result.team_result(true).player_result("h1").unwrap().serious_injury.is_some());
    }

    /// TalkHandlerCard: BB2025 has no cards (CardFactory throws, the talk is chat); in a bb2016
    /// game the card is found by its short name and added for the coach.
    #[test]
    fn card_follows_the_games_deck() {
        let (sm, mut game) = fixture();
        assert_eq!(talk(&sm, &mut game, 1, "/card add Force_Shield").0, None);
        game.rules = ffb_model::enums::Rules::Bb2016;
        let (handled, sent) = talk(&sm, &mut game, 1, "/card add Invulnerability_Belt");
        assert_eq!(handled, Some(true));
        assert!(matches!(&sent[0], TalkSend::PlayerTalk(t) if t.starts_with("Added card Belt of Invulnerability for coach")));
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

/// The team the adapter determined, as the game holds it (the adapter hands out a copy).
fn team_in_game<'g>(game: &'g mut Game, team: &Team) -> (&'g mut Team, bool) {
    if game.team_home.id == team.id { (&mut game.team_home, true) } else { (&mut game.team_away, false) }
}

/// Java `TalkHandlerStat.handle`: per named player, the stat set, then `reportStatChange` =
/// `sendAddPlayer` + `sendPlayerTalk`. The Rust handler runs once per player (the command with
/// that player's number) so the sends interleave as in Java.
fn stat(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    use super::talk_handler_stat::TalkHandlerStat as Stat;
    if commands.len() <= Stat::COMMAND_PARTS_THRESHOLD {
        return;
    }
    let ids = super::talk_handler_skill::find_player_ids_in_command(team, commands, Stat::COMMAND_PARTS_THRESHOLD);
    for id in ids {
        // Java `if ((player instanceof RosterPlayer) && ...)` (TalkHandlerStat.java:27): a
        // zapped player is not changed.
        let Some(nr) = team.player(&id).filter(|p| !p.zapped).map(|p| p.nr) else { continue };
        let one = [commands[0].clone(), commands[1].clone(), commands[2].clone(), nr.to_string()];
        let (game_team, home) = team_in_game(ctx.game, team);
        for info in Stat::default().handle(game_team, &one) {
            ctx.sent.push(TalkSend::AddPlayer { home, player_id: id.clone() });
            ctx.sent.push(TalkSend::PlayerTalk(info));
        }
    }
}

/// Java `TalkHandlerSkill.handle`: per named player, the skill added or removed, then
/// `sendAddPlayer` + `sendPlayerTalk` (run per player as in [`stat`]).
fn skill(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    use super::talk_handler_skill::TalkHandlerSkill as Skill;
    if commands.len() <= Skill::COMMAND_PARTS_THRESHOLD {
        return;
    }
    let rules = ctx.game.rules;
    for id in Skill::player_ids(team, commands) {
        // Java `if (player instanceof RosterPlayer)` (TalkHandlerSkill.java:32-34).
        let Some(nr) = team.player(&id).filter(|p| !p.zapped).map(|p| p.nr) else { continue };
        let one = [commands[0].clone(), commands[1].clone(), commands[2].clone(), nr.to_string()];
        let (game_team, home) = team_in_game(ctx.game, team);
        for info in Skill::default().handle(rules, game_team, &one) {
            ctx.sent.push(TalkSend::AddPlayer { home, player_id: id.clone() });
            ctx.sent.push(TalkSend::PlayerTalk(info));
        }
    }
}

/// The issuer is the away coach: Java mirrors the coordinate / direction the client sent.
fn from_away_coach(ctx: &TalkContext<'_>) -> bool {
    ctx.session_manager.get_session_of_away_coach(ctx.game_id) == Some(ctx.session)
}

/// Java `TalkHandlerSetBall.handle`: `/set_ball x y` (mirrored for the away coach), then
/// `moveBallToCoordinate` (one `sendPlayerTalk`); parse errors are ignored.
fn set_ball(ctx: &mut TalkContext<'_>, _team: &Team, commands: &[String]) {
    let (Some(Ok(x)), Some(Ok(y))) = (commands.get(1).map(|s| s.parse::<i32>()), commands.get(2).map(|s| s.parse::<i32>())) else { return };
    let mut coordinate = ffb_model::types::FieldCoordinate::new(x, y);
    if from_away_coach(ctx) {
        coordinate = coordinate.transform();
    }
    let info = super::talk_handler_set_ball::TalkHandlerSetBall::move_ball_to_coordinate(ctx.game, coordinate);
    ctx.sent.push(TalkSend::PlayerTalk(info));
}

/// Java `TalkHandlerMoveBall.handle`: `/move_ball <direction> <distance>` from the ball's
/// square (direction mirrored for the away coach); a missing ball, an unknown direction or a
/// bad number end it silently (Java catches the exception).
fn move_ball(ctx: &mut TalkContext<'_>, _team: &Team, commands: &[String]) {
    let Some(start) = ctx.game.field_model.ball_coordinate else { return };
    let Some(mut direction) = commands.get(1).and_then(|s| ffb_model::enums::Direction::from_name(s)) else { return };
    if from_away_coach(ctx) {
        direction = direction.transform();
    }
    let Some(Ok(distance)) = commands.get(2).map(|s| s.parse::<i32>()) else { return };
    let info = super::talk_handler_set_ball::TalkHandlerSetBall::move_ball_to_coordinate(ctx.game, start.step(direction, distance));
    ctx.sent.push(TalkSend::PlayerTalk(info));
}

/// Java `TalkHandlerSetPlayer.handle`: `/set_player <nr> x y`, then `movePlayerToCoordinate`.
fn set_player(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let Some(player_id) = commands.get(1).and_then(|s| s.parse::<i32>().ok()).and_then(|nr| team.player_by_nr(nr)).map(|p| p.id.clone()) else { return };
    let (Some(Ok(x)), Some(Ok(y))) = (commands.get(2).map(|s| s.parse::<i32>()), commands.get(3).map(|s| s.parse::<i32>())) else { return };
    let mut coordinate = ffb_model::types::FieldCoordinate::new(x, y);
    if from_away_coach(ctx) {
        coordinate = coordinate.transform();
    }
    let info = super::talk_handler_set_player::TalkHandlerSetPlayer::move_player_to_coordinate(ctx.game, &player_id, coordinate);
    push_player_talks(ctx, &info);
}

/// `movePlayerToCoordinate` sends each line as its own `sendPlayerTalk`; the Rust helper joins
/// them with a newline.
fn push_player_talks(ctx: &mut TalkContext<'_>, info: &str) {
    for line in info.split('\n') {
        ctx.sent.push(TalkSend::PlayerTalk(line.to_string()));
    }
}

/// Java `TalkHandlerMovePlayer.handle`: `/move_player <nr> <direction> <distance>` from the
/// player's square, then `movePlayerToCoordinate`.
fn move_player(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    let Some(player_id) = commands.get(1).and_then(|s| s.parse::<i32>().ok()).and_then(|nr| team.player_by_nr(nr)).map(|p| p.id.clone()) else { return };
    let Some(start) = ctx.game.field_model.player_coordinate(&player_id) else { return };
    let Some(mut direction) = commands.get(2).and_then(|s| ffb_model::enums::Direction::from_name(s)) else { return };
    if from_away_coach(ctx) {
        direction = direction.transform();
    }
    let Some(Ok(distance)) = commands.get(3).map(|s| s.parse::<i32>()) else { return };
    let info = super::talk_handler_set_player::TalkHandlerSetPlayer::move_player_to_coordinate(ctx.game, &player_id, start.step(direction, distance));
    push_player_talks(ctx, &info);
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

/// Java `TalkHandlerTurnTest.handle` (:24-35): both teams move by the same number of turns;
/// the talk and `syncGameModel` only when the number parses and is >= 0.
fn turn_test(ctx: &mut TalkContext<'_>, team: &Team, commands: &[String]) {
    if let Some(info) = super::talk_handler_turn_test::TalkHandlerTurnTest::new().handle(ctx.game, team, commands) {
        ctx.sent.push(TalkSend::PlayerTalk(info));
        ctx.sync = true;
    }
}

/// Java `TalkHandlerTurnLive.handle`: only the named team's turn changes.
fn turn_live(game: &mut Game, team: &Team, commands: &[String]) -> Vec<String> {
    super::talk_handler_turn_live::TalkHandlerTurnLive::new().handle(game, team, commands).into_iter().collect()
}

/// Java `TalkHandlerWeather.handle` (:22-26): the talk and `syncGameModel` only when the weather
/// short name resolves.
fn weather(ctx: &mut TalkContext<'_>, _team: &Team, commands: &[String]) {
    if let Some(info) = super::talk_handler_weather_test::TalkHandlerWeatherTest::new().handle(ctx.game, commands) {
        ctx.sent.push(TalkSend::PlayerTalk(info));
        ctx.sync = true;
    }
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
    run: TeamRun,
    /// The handler ends with its own `syncGameModel` (all but ReRoll and UsedActions).
    syncs: bool,
}

type GameRun = fn(&mut Game, &Team, &[String]) -> Vec<String>;
type CtxRun = fn(&mut TalkContext<'_>, &Team, &[String]);

/// A handler body that only edits the game and returns `sendPlayerTalk` lines, or one that
/// needs the session as well and pushes its sends itself.
enum TeamRun {
    Game(GameRun),
    Ctx(CtxRun),
}

impl TeamCommand {
    fn test_ctx(command: &str, threshold: usize, run: CtxRun) -> Self {
        let mut c = Self::test(command, threshold, |_, _, _| Vec::new());
        c.run = TeamRun::Ctx(run);
        c
    }

    fn live_per_team_ctx(command: &str, threshold: usize, run: CtxRun) -> Self {
        let mut c = Self::live_per_team(command, threshold, |_, _, _| Vec::new());
        c.run = TeamRun::Ctx(run);
        c
    }

    fn live_identity_ctx(command: &str, threshold: usize, run: CtxRun) -> Self {
        let mut c = Self::live_identity(command, threshold, |_, _, _| Vec::new());
        c.run = TeamRun::Ctx(run);
        c
    }

    fn new(
        command: &str,
        threshold: usize,
        adapter: Box<dyn CommandAdapter + Send + Sync>,
        client: Client,
        environment: Environment,
        privileges: &[Privilege],
        run: GameRun,
    ) -> Self {
        let commands = adapter.decorate_commands(std::iter::once(command.to_string()).collect());
        let base = TalkHandler::new(commands, threshold, client, environment, privileges.iter().copied().collect());
        Self { base, adapter, run: TeamRun::Game(run), syncs: true }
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
        match self.run {
            TeamRun::Game(run) => {
                for info in run(ctx.game, &team, commands) {
                    ctx.sent.push(TalkSend::PlayerTalk(info));
                }
            }
            TeamRun::Ctx(run) => run(ctx, &team, commands),
        }
        if let Some(failure) = ctx.failure.take() {
            return Err(failure);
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
        // Java TalkHandler.playSoundAfterCooldown (:169-172): with a coach and a sound, a provided
        // SERVER_SPECTATOR_COOLDOWN goes through `Long.parseLong` (untrimmed); one that is not a
        // number throws -- TalkHandler.handle catches it and the talk is chat.
        let has_sound = commands.first().and_then(|c| super::talk_handler_emote::TalkHandlerEmote::sound_for_command(c)).is_some();
        if coach.is_some() && has_sound {
            if let Some(raw) = ctx.properties
                .get(ffb_engine::i_server_property::IServerProperty::SERVER_SPECTATOR_COOLDOWN)
                .filter(|v| !v.is_empty())
            {
                if raw.parse::<i64>().is_err() {
                    return Err(format!("NumberFormatException: For input string: \"{raw}\""));
                }
            }
        }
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
