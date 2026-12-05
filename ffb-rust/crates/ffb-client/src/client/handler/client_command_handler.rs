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

    /// Java's handlers reach the game through `getClient().getGame()` and the client mode
    /// through `getClient().getMode()`; the factory is a field of the client, so both are
    /// passed down instead (`FantasyFootballClient::handle_net_command`). Handlers that change
    /// the game override this; the rest ignore it.
    fn handle_net_command_with_game(
        &mut self,
        _game: Option<&mut Game>,
        _client_mode: Option<ClientMode>,
        net_command: &AnyServerCommand,
        mode: ClientCommandHandlerMode,
    ) -> bool {
        self.handle_net_command(net_command, mode)
    }
}
