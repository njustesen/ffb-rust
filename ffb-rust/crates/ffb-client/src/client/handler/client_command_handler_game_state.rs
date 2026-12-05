//! 1:1 translation of `com.fumbbl.ffb.client.handler.ClientCommandHandlerGameState`.
//!
//! Java's `handleNetCommand` is mostly icon preloading (`IconCache`,
//! `PlayerIconFactory`, a `ForkJoinPool` of `LoadTask`s) and a Swing UI refresh —
//! all GUI/network-coupled with no Rust equivalent. The one piece of real game
//! logic (`subHandler.handleNetCommand(...)`, i.e. `SubHandlerGameStateMarking`)
//! is delegated to and exposed via `apply_game_state` for direct testing.

use ffb_model::enums::NetCommandId;
use ffb_model::model::client_mode::ClientMode;
use ffb_model::model::game::Game;
use ffb_protocol::commands::any_server_command::AnyServerCommand;

use crate::client::handler::client_command_handler::{handle_without_client, ClientCommandHandler, ClientContext};
use ffb_model::model::team::Team;
use crate::client::handler::client_command_handler_mode::ClientCommandHandlerMode;
use crate::client::handler::sub_handler_game_state_marking::SubHandlerGameStateMarking;

#[derive(Default)]
pub struct ClientCommandHandlerGameState {
    sub_handler: SubHandlerGameStateMarking,
}

impl ClientCommandHandlerGameState {
    pub fn new() -> Self {
        Self { sub_handler: SubHandlerGameStateMarking::new() }
    }

    /// Java: `Game game = subHandler.handleNetCommand(gameStateCommand);` plus
    /// `getClient().initRulesDependentMembers();`. Icon downloading/preloading and
    /// the `SwingUtilities.invokeAndWait` UI refresh block (only run when
    /// `pMode == PLAYING`) have no Rust equivalent and are left as `// java:` notes.
    pub fn apply_game_state(
        &self,
        existing_game: &Game,
        incoming_game: Game,
        client_mode: ClientMode,
        is_manual_marking: bool,
    ) -> Game {
        let game = self.sub_handler.handle_net_command(existing_game, incoming_game, client_mode, is_manual_marking);

        // java: IconCache iconCache = getClient().getUserInterface().getIconCache();
        // java: Set<String> iconUrls = new HashSet<>(); addIconUrl(...) for team logos, roster
        // java: portraits/iconsets, players, zapped-player icon, and pitch urls; download any
        // java: not already cached via a ForkJoinPool of LoadTask callables.
        // java: UtilClientThrowTeamMate.updateThrownPlayer(getClient());
        // java: if (pMode == PLAYING) { SwingUtilities.invokeAndWait(() -> {
        // java:     userInterface.init(game.getOptions()); getClient().updateClientState();
        // java:     userInterface.getDialogManager().updateDialog();
        // java:     userInterface.getGameMenuBar().updateMissingPlayers(); ...updateInducements();
        // java:     userInterface.getChat().requestChatInputFocus();
        // java: }); }
        // java: getClient().initRulesDependentMembers();

        game
    }

    /// Java: `dialogClosed(IDialog pDialog)`.
    pub fn dialog_closed(&self) {
        // java: getClient().exitClient();
    }
}

impl ClientCommandHandler for ClientCommandHandlerGameState {
    /// Java: `getId()`.
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ServerGameState
    }

    /// Java: `handleNetCommand(NetCommand, ClientCommandHandlerMode)` with no client behind it.
    fn handle_net_command(&mut self, net_command: &AnyServerCommand, mode: ClientCommandHandlerMode) -> bool {
        handle_without_client(self, net_command, mode)
    }

    /// Java: `handleNetCommand` (ClientCommandHandlerGameState.java:50-158): the sub-handler
    /// merges the markers and the client adopts the incoming game (`client.setGame`,
    /// SubHandlerGameStateMarking.java:36); the rest is icons and Swing.
    fn handle_net_command_in(
        &mut self,
        client: &mut ClientContext<'_>,
        net_command: &AnyServerCommand,
        _mode: ClientCommandHandlerMode,
    ) -> bool {
        if let AnyServerCommand::ServerGameState(command) = net_command {
            if let Some(incoming) = command.game.as_deref() {
                let Some(client_mode) = client.mode else { return true };
                // Before its first game state the Java client holds the game its constructor
                // made (FantasyFootballClient.java:67): id 0, no markers.
                let existing = client.game.take().unwrap_or_else(|| {
                    Game::new(Team::default(), Team::default(), incoming.rules)
                });
                let game = self.apply_game_state(&existing, incoming.clone(), client_mode, client.manual_player_marking);
                client.set_game(game);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;
    use ffb_model::marking::player_marker::PlayerMarker;
    use ffb_model::model::SoundId;
    use ffb_model::model::team::Team;
    use ffb_protocol::commands::server_command_game_state::ServerCommandGameState;
    use ffb_protocol::commands::server_command_sound::ServerCommandSound;

    fn make_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: "Team".into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "Coach".into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0,
            bloodweiser_kegs: 0,
            riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn make_game() -> Game {
        Game::new(make_team("home"), make_team("away"), Rules::Bb2020)
    }

    #[test]
    fn apply_game_state_keeps_existing_player_markers_on_initial_state() {
        let mut existing = make_game();
        existing.id = 0;
        existing.field_model.player_markers.push(PlayerMarker::with_player_id("p1"));
        let incoming = make_game();

        let handler = ClientCommandHandlerGameState::new();
        let result = handler.apply_game_state(&existing, incoming, ClientMode::PLAYER, false);
        assert_eq!(result.field_model.player_markers.len(), 1);
    }

    #[test]
    fn handle_net_command_returns_true_for_matching_command() {
        let mut handler = ClientCommandHandlerGameState::new();
        let cmd = AnyServerCommand::ServerGameState(ServerCommandGameState::new(Some(make_game())));
        assert!(handler.handle_net_command(&cmd, ClientCommandHandlerMode::PLAYING));
    }

    #[test]
    fn handle_net_command_is_a_no_op_for_a_mismatched_command_type() {
        let mut handler = ClientCommandHandlerGameState::new();
        let cmd = AnyServerCommand::ServerSound(ServerCommandSound::new(SoundId::TOUCHDOWN));
        assert!(handler.handle_net_command(&cmd, ClientCommandHandlerMode::PLAYING));
    }

    /// ClientCommandHandlerGameState.java:54 -> SubHandlerGameStateMarking.java:25-59: the
    /// client adopts the incoming game (`setGame`, which clears the client data) and, in the
    /// initial state, keeps the markers it had.
    #[test]
    fn handle_net_command_in_sets_the_incoming_game_on_the_client() {
        use crate::client::client_data::ClientData;
        let mut existing = make_game();
        existing.field_model.player_markers.push(PlayerMarker::with_player_id("p1"));
        let mut incoming = make_game();
        incoming.half = 2;
        let mut slot = Some(existing);
        let mut client_data = ClientData::new();
        client_data.set_end_turn_button_hidden(true);
        let mut client = ClientContext {
            game: &mut slot, mode: Some(ClientMode::PLAYER), client_data: &mut client_data,
            manual_player_marking: false,
        };
        let mut handler = ClientCommandHandlerGameState::new();
        let cmd = AnyServerCommand::ServerGameState(ServerCommandGameState::new(Some(incoming)));
        assert!(handler.handle_net_command_in(&mut client, &cmd, ClientCommandHandlerMode::PLAYING));
        let game = slot.unwrap();
        assert_eq!(game.half, 2);
        assert_eq!(game.field_model.player_markers.len(), 1);
        assert!(!client_data.is_end_turn_button_hidden());
    }

    /// FantasyFootballClient.java:67: before the first game state the client holds an empty
    /// game (id 0), so the first game state is the initial state.
    #[test]
    fn the_first_game_state_lands_on_a_client_without_a_game() {
        use crate::client::client_data::ClientData;
        let mut slot = None;
        let mut client_data = ClientData::new();
        let mut client = ClientContext {
            game: &mut slot, mode: Some(ClientMode::SPECTATOR), client_data: &mut client_data,
            manual_player_marking: false,
        };
        let mut incoming = make_game();
        incoming.field_model.player_markers.push(PlayerMarker::with_player_id("server"));
        let cmd = AnyServerCommand::ServerGameState(ServerCommandGameState::new(Some(incoming)));
        assert!(ClientCommandHandlerGameState::new().handle_net_command_in(&mut client, &cmd, ClientCommandHandlerMode::PLAYING));
        // The initial state keeps the (empty) existing markers, not the server's.
        assert!(slot.unwrap().field_model.player_markers.is_empty());
    }

    #[test]
    fn dialog_closed_does_not_panic() {
        ClientCommandHandlerGameState::new().dialog_closed();
    }
}
