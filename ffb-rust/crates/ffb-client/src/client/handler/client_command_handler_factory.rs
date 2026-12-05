//! 1:1 translation of `com.fumbbl.ffb.client.handler.ClientCommandHandlerFactory`.
//!
//! Java's constructor registers 22 handlers against a live `FantasyFootballClient`.
//! `FantasyFootballClient` is still a GUI-side stub (see
//! `crates/ffb-client/src/client/FantasyFootballClient.rs`), so handlers here are
//! constructed with no client argument (each concrete `ClientCommandHandler*`
//! constructor already documents its own missing-client deviations). All are registered in
//! Java's order except ZapPlayer / UnzapPlayer / UpdateLocalPlayerMarkers, whose game logic is
//! ported (`client_command_handler_zap_player.rs`, ...) but which have no
//! `impl ClientCommandHandler` yet (FINISH_BACKLOG R4.6e2).

use std::collections::HashMap;

use ffb_model::enums::NetCommandId;
use ffb_protocol::commands::any_server_command::AnyServerCommand;
use ffb_protocol::net_command::NetCommand;

use crate::client::handler::client_command_handler::ClientCommandHandler;
use crate::client::handler::client_command_handler_add_player::ClientCommandHandlerAddPlayer;
use crate::client::handler::client_command_handler_add_sketches::ClientCommandHandlerAddSketches;
use crate::client::handler::client_command_handler_admin_message::ClientCommandHandlerAdminMessage;
use crate::client::handler::client_command_handler_clear_sketches::ClientCommandHandlerClearSketches;
use crate::client::handler::client_command_handler_game_state::ClientCommandHandlerGameState;
use crate::client::handler::client_command_handler_game_time::ClientCommandHandlerGameTime;
use crate::client::handler::client_command_handler_remove_sketches::ClientCommandHandlerRemoveSketches;
use crate::client::handler::client_command_handler_sketch_add_coordinate::ClientCommandHandlerSketchAddCoordinate;
use crate::client::handler::client_command_handler_sketch_set_color::ClientCommandHandlerSketchSetColor;
use crate::client::handler::client_command_handler_sketch_set_label::ClientCommandHandlerSketchSetLabel;
use crate::client::handler::client_command_handler_socket_closed::ClientCommandHandlerSocketClosed;
use crate::client::handler::client_command_handler_sound::ClientCommandHandlerSound;
use crate::client::handler::client_command_handler_join::ClientCommandHandlerJoin;
use crate::client::handler::client_command_handler_leave::ClientCommandHandlerLeave;
use crate::client::handler::client_command_handler_mode::ClientCommandHandlerMode;
use crate::client::handler::client_command_handler_model_sync::ClientCommandHandlerModelSync;
use crate::client::handler::client_command_handler_remove_player::ClientCommandHandlerRemovePlayer;
use crate::client::handler::client_command_handler_set_prevent_sketching::ClientCommandHandlerSetPreventSketching;
use crate::client::handler::client_command_handler_talk::ClientCommandHandlerTalk;
use crate::client::handler::client_command_handler_user_settings::ClientCommandHandlerUserSettings;

/// Java: `private final Map<NetCommandId, ClientCommandHandler> fCommandHandlerById;`.
pub struct ClientCommandHandlerFactory {
    command_handler_by_id: HashMap<NetCommandId, Box<dyn ClientCommandHandler>>,
}

impl ClientCommandHandlerFactory {
    /// Java: `public ClientCommandHandlerFactory(FantasyFootballClient pClient)`.
    pub fn new() -> Self {
        let mut factory = Self { command_handler_by_id: HashMap::new() };

        factory.register(Box::new(ClientCommandHandlerJoin::new()));
        factory.register(Box::new(ClientCommandHandlerLeave::new()));
        factory.register(Box::new(ClientCommandHandlerTalk::new()));
        factory.register(Box::new(ClientCommandHandlerGameState::new()));
        factory.register(Box::new(ClientCommandHandlerSound::new()));
        factory.register(Box::new(ClientCommandHandlerUserSettings::new()));
        factory.register(Box::new(ClientCommandHandlerAdminMessage::new()));
        factory.register(Box::new(ClientCommandHandlerModelSync::new()));
        factory.register(Box::new(ClientCommandHandlerSocketClosed::new()));
        factory.register(Box::new(ClientCommandHandlerAddPlayer::new()));
        factory.register(Box::new(ClientCommandHandlerRemovePlayer::new()));
        factory.register(Box::new(ClientCommandHandlerGameTime::new()));
        // java: register(new ClientCommandHandlerZapPlayer(getClient())); -- R4.6e2
        // java: register(new ClientCommandHandlerUnzapPlayer(getClient())); -- R4.6e2
        // java: register(new ClientCommandHandlerUpdateLocalPlayerMarkers(getClient())); -- R4.6e2
        factory.register(Box::new(ClientCommandHandlerAddSketches::new()));
        factory.register(Box::new(ClientCommandHandlerRemoveSketches::new()));
        factory.register(Box::new(ClientCommandHandlerClearSketches::new()));
        factory.register(Box::new(ClientCommandHandlerSketchAddCoordinate::new()));
        factory.register(Box::new(ClientCommandHandlerSketchSetColor::new()));
        factory.register(Box::new(ClientCommandHandlerSketchSetLabel::new()));
        factory.register(Box::new(ClientCommandHandlerSetPreventSketching::new()));

        factory
    }

    /// Java: `private void register(ClientCommandHandler pCommandHandler)`.
    fn register(&mut self, handler: Box<dyn ClientCommandHandler>) {
        self.command_handler_by_id.insert(handler.get_id(), handler);
    }

    /// Java: `public ClientCommandHandler getCommandHandler(NetCommandId pType)`.
    pub fn get_command_handler(&self, id: NetCommandId) -> Option<&dyn ClientCommandHandler> {
        self.command_handler_by_id.get(&id).map(|handler| handler.as_ref())
    }

    /// Java: `public void handleNetCommand(NetCommand pNetCommand, ClientCommandHandlerMode pMode)`.
    ///
    /// Deviation: Java blocks the calling thread on `wait()` when the handler
    /// returns `false` while `pMode == PLAYING`, until another thread calls
    /// `updateClientState(...)` (`notifyAll()`). That cross-thread synchronization
    /// has no meaningful single-threaded Rust translation and is omitted; this
    /// returns the handler's own completion result (or `true`, matching Java's
    /// "no handler found" branch which calls `updateClientState` immediately)
    /// instead of blocking.
    pub fn handle_net_command(&mut self, net_command: &AnyServerCommand, mode: ClientCommandHandlerMode) -> bool {
        match self.command_handler_by_id.get_mut(&net_command.get_id()) {
            Some(handler) => handler.handle_net_command(net_command, mode),
            None => {
                // java: updateClientState(pNetCommand, false);
                true
            }
        }
    }
}

impl Default for ClientCommandHandlerFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::SoundId;
    use ffb_protocol::commands::server_command_admin_message::ServerCommandAdminMessage;
    use ffb_protocol::commands::server_command_sound::ServerCommandSound;

    /// Java `ClientCommandHandlerFactory` constructor: 22 registrations; all but the three
    /// Zap-family handlers (R4.6e2) are registered here.
    #[test]
    fn registers_javas_handlers() {
        let factory = ClientCommandHandlerFactory::new();
        for id in [
            NetCommandId::ServerJoin, NetCommandId::ServerLeave, NetCommandId::ServerTalk,
            NetCommandId::ServerGameState, NetCommandId::ServerSound, NetCommandId::ServerUserSettings,
            NetCommandId::ServerAdminMessage, NetCommandId::ServerModelSync, NetCommandId::InternalServerSocketClosed,
            NetCommandId::ServerAddPlayer, NetCommandId::ServerRemovePlayer, NetCommandId::ServerGameTime,
            NetCommandId::ServerAddSketches, NetCommandId::ServerRemoveSketches, NetCommandId::ServerClearSketches,
            NetCommandId::ServerSketchAddCoordinate, NetCommandId::ServerSketchSetColor,
            NetCommandId::ServerSketchSetLabel, NetCommandId::ServerSetPreventSketching,
        ] {
            assert!(factory.get_command_handler(id).is_some(), "{id:?}");
        }
    }

    #[test]
    fn the_zap_family_is_not_registered_yet() {
        let factory = ClientCommandHandlerFactory::new();
        assert!(factory.get_command_handler(NetCommandId::ServerZapPlayer).is_none());
    }

    #[test]
    fn handle_net_command_dispatches_to_the_registered_handler() {
        let mut factory = ClientCommandHandlerFactory::new();
        let cmd = AnyServerCommand::ServerAdminMessage(ServerCommandAdminMessage::new(vec!["hi".into()]));
        assert!(factory.handle_net_command(&cmd, ClientCommandHandlerMode::PLAYING));
    }

    #[test]
    fn handle_net_command_returns_true_when_no_handler_is_registered() {
        let mut factory = ClientCommandHandlerFactory::new();
        let cmd = AnyServerCommand::ServerZapPlayer(
            ffb_protocol::commands::server_command_zap_player::ServerCommandZapPlayer::new("home", "home_01"));
        assert!(factory.handle_net_command(&cmd, ClientCommandHandlerMode::PLAYING));
        // A registered handler (Sound) also answers.
        let cmd = AnyServerCommand::ServerSound(ServerCommandSound::new(SoundId::TOUCHDOWN));
        assert!(factory.handle_net_command(&cmd, ClientCommandHandlerMode::PLAYING));
    }

    #[test]
    fn default_constructs_a_factory_with_handlers_registered() {
        let factory = ClientCommandHandlerFactory::default();
        assert!(factory.get_command_handler(NetCommandId::ServerJoin).is_some());
    }
}
