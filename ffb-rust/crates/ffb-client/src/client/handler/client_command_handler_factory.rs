//! 1:1 translation of `com.fumbbl.ffb.client.handler.ClientCommandHandlerFactory`.
//!
//! Java's constructor registers 22 handlers against a live `FantasyFootballClient`.
//! `FantasyFootballClient` is still a GUI-side stub (see
//! `crates/ffb-client/src/client/FantasyFootballClient.rs`), so handlers here are
//! constructed with no client argument (each concrete `ClientCommandHandler*`
//! constructor already documents its own missing-client deviations). All 22 are registered in
//! Java's order. The game Java's handlers reach through `getClient().getGame()` is passed to
//! `handle_net_command` by the client that owns the factory.

use std::collections::HashMap;

use ffb_model::enums::NetCommandId;
use ffb_protocol::commands::any_server_command::AnyServerCommand;
use ffb_protocol::net_command::NetCommand;

use crate::client::handler::client_command_handler::{ClientCommandHandler, ClientContext};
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
use crate::client::handler::client_command_handler_unzap_player::ClientCommandHandlerUnzapPlayer;
use crate::client::handler::client_command_handler_update_local_player_markers::ClientCommandHandlerUpdateLocalPlayerMarkers;
use crate::client::handler::client_command_handler_user_settings::ClientCommandHandlerUserSettings;
use crate::client::handler::client_command_handler_zap_player::ClientCommandHandlerZapPlayer;
use ffb_model::model::game::Game;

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
        factory.register(Box::new(ClientCommandHandlerZapPlayer::new()));
        factory.register(Box::new(ClientCommandHandlerUnzapPlayer::new()));
        factory.register(Box::new(ClientCommandHandlerUpdateLocalPlayerMarkers::new()));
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
    /// instead of blocking. `client` is what the handlers reach through `getClient()`.
    pub fn handle_net_command(
        &mut self,
        client: &mut ClientContext<'_>,
        net_command: &AnyServerCommand,
        mode: ClientCommandHandlerMode,
    ) -> bool {
        match self.command_handler_by_id.get_mut(&net_command.get_id()) {
            Some(handler) => handler.handle_net_command_in(client, net_command, mode),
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

    /// Java `ClientCommandHandlerFactory` constructor (ClientCommandHandlerFactory.java:22-44):
    /// 22 registrations.
    #[test]
    fn registers_javas_handlers() {
        let factory = ClientCommandHandlerFactory::new();
        assert_eq!(factory.command_handler_by_id.len(), 22);
        for id in [
            NetCommandId::ServerZapPlayer, NetCommandId::ServerUnzapPlayer,
            NetCommandId::ServerUpdateLocalPlayerMarkers,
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
    fn handle_net_command_dispatches_to_the_registered_handler() {
        let mut factory = ClientCommandHandlerFactory::new();
        let mut game = None;
        let mut client_data = crate::client::client_data::ClientData::new();
        let mut client = ClientContext { game: &mut game, mode: None, client_data: &mut client_data, manual_player_marking: false };
        let cmd = AnyServerCommand::ServerAdminMessage(ServerCommandAdminMessage::new(vec!["hi".into()]));
        assert!(factory.handle_net_command(&mut client, &cmd, ClientCommandHandlerMode::PLAYING));
        let cmd = AnyServerCommand::ServerSound(ServerCommandSound::new(SoundId::TOUCHDOWN));
        assert!(factory.handle_net_command(&mut client, &cmd, ClientCommandHandlerMode::PLAYING));
    }

    /// Java `ClientCommandHandlerFactory.handleNetCommand` -> the registered
    /// `ClientCommandHandlerZapPlayer` (:24-36), on the client's game.
    #[test]
    fn handle_net_command_reaches_the_game_through_the_zap_handler() {
        use ffb_model::enums::Rules;
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        let team = |id: &str, player: &str| Team {
            id: id.into(), name: id.into(), race: String::new(), roster_id: String::new(),
            coach: String::new(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![],
            players: vec![Player { id: player.into(), position_id: "lineman".into(), ..Default::default() }],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        };
        let mut game = Some(Game::new(team("home", "home_01"), team("away", "away_01"), Rules::Bb2025));
        let mut client_data = crate::client::client_data::ClientData::new();
        let mut client = ClientContext { game: &mut game, mode: None, client_data: &mut client_data, manual_player_marking: false };
        let mut factory = ClientCommandHandlerFactory::new();
        let cmd = AnyServerCommand::ServerZapPlayer(
            ffb_protocol::commands::server_command_zap_player::ServerCommandZapPlayer::new("home", "home_01"));
        assert!(factory.handle_net_command(&mut client, &cmd, ClientCommandHandlerMode::PLAYING));
        assert!(client.game.as_ref().unwrap().is_zapped_player("home_01"));
        let cmd = AnyServerCommand::ServerUnzapPlayer(
            ffb_protocol::commands::server_command_unzap_player::ServerCommandUnzapPlayer::new("home", "home_01"));
        assert!(factory.handle_net_command(&mut client, &cmd, ClientCommandHandlerMode::PLAYING));
        assert!(!game.unwrap().is_zapped_player("home_01"));
    }

    #[test]
    fn default_constructs_a_factory_with_handlers_registered() {
        let factory = ClientCommandHandlerFactory::default();
        assert!(factory.get_command_handler(NetCommandId::ServerJoin).is_some());
    }
}
