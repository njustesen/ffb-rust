//! Minimal 1:1 shape of `com.fumbbl.ffb.client.handler.ClientCommandHandler`
//! (the abstract base class every `ClientCommandHandler*` subclass extends).
//!
//! The Java class also carries a `FantasyFootballClient` reference and
//! `playSound`/`refreshFieldComponent`/`refreshSideBars`/`refreshGameMenuBar`/
//! `updateDialog`/`updateGameTitle` helpers, all of which are thin wrappers
//! around Swing/AWT `UserInterface` calls. `ClientData.rs` and
//! `FantasyFootballClient.rs` are still stubs with no real fields (out of
//! scope here — see TRANSLATION_TRACKER.md), so those GUI helpers have no
//! Rust equivalent yet; each concrete handler notes the Java call it would
//! make with a `// java:` comment instead of inventing a client API.
//!
//! This trait captures only the two `abstract` methods every subclass
//! overrides: `getId()` and `handleNetCommand(NetCommand, ClientCommandHandlerMode)`.

use ffb_model::enums::NetCommandId;
use ffb_model::model::game::Game;
use ffb_model::model::ClientMode;
use ffb_protocol::commands::any_server_command::AnyServerCommand;

use crate::client::client_data::ClientData;
use crate::client::handler::client_command_handler_mode::ClientCommandHandlerMode;

pub trait ClientCommandHandler {
    /// Java: `ClientCommandHandler.getId()`.
    fn get_id(&self) -> NetCommandId;

    /// Java: `ClientCommandHandler.handleNetCommand(NetCommand, ClientCommandHandlerMode)`.
    fn handle_net_command(
        &mut self,
        net_command: &AnyServerCommand,
        mode: ClientCommandHandlerMode,
    ) -> bool;

    /// `handleNetCommand` with what Java's handlers reach through `getClient()`. The factory is a
    /// field of the client, so the client lends the rest of itself
    /// (`FantasyFootballClient::handle_net_command`). Handlers that change the game override
    /// this; the rest ignore the context.
    fn handle_net_command_in(
        &mut self,
        _client: &mut ClientContext<'_>,
        net_command: &AnyServerCommand,
        mode: ClientCommandHandlerMode,
    ) -> bool {
        self.handle_net_command(net_command, mode)
    }
}

/// The parts of `FantasyFootballClient` a command handler uses, lent by the client.
pub struct ClientContext<'a> {
    /// Java `getGame()` / `setGame(..)`; `None` before the first game state.
    pub game: &'a mut Option<Game>,
    /// Java `getMode()`.
    pub mode: Option<ClientMode>,
    /// Java `getClientData()` (`setGame` clears it).
    pub client_data: &'a mut ClientData,
    /// Java `SETTING_PLAYER_MARKING_TYPE_MANUAL.equals(getProperty(SETTING_PLAYER_MARKING_TYPE))`.
    pub manual_player_marking: bool,
}

impl ClientContext<'_> {
    /// Java `FantasyFootballClient.setGame(Game)`: `fGame = pGame; getClientData().clear();`.
    pub fn set_game(&mut self, game: Game) {
        *self.game = Some(game);
        self.client_data.clear();
    }
}

/// `handle_net_command_in` with no client behind it (no game, no mode): what the plain
/// `handle_net_command` of a game-changing handler runs.
pub fn handle_without_client<H: ClientCommandHandler + ?Sized>(
    handler: &mut H,
    net_command: &AnyServerCommand,
    mode: ClientCommandHandlerMode,
) -> bool {
    let mut game = None;
    let mut client_data = ClientData::new();
    let mut client = ClientContext { game: &mut game, mode: None, client_data: &mut client_data, manual_player_marking: false };
    handler.handle_net_command_in(&mut client, net_command, mode)
}

/// Test helper: run `handler` on `game` (put back afterwards, replaced if the handler set a new
/// one) with a fresh `ClientData` and automatic marking.
#[cfg(test)]
pub fn run_on_game(
    handler: &mut dyn ClientCommandHandler,
    game: &mut Game,
    client_mode: Option<ClientMode>,
    net_command: &AnyServerCommand,
    mode: ClientCommandHandlerMode,
) -> bool {
    let mut slot = Some(game.clone());
    let mut client_data = ClientData::new();
    let mut client = ClientContext { game: &mut slot, mode: client_mode, client_data: &mut client_data, manual_player_marking: false };
    let result = handler.handle_net_command_in(&mut client, net_command, mode);
    *game = slot.expect("the handler left no game");
    result
}
