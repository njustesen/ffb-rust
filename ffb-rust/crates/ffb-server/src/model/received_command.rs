/// 1:1 translation of com.fumbbl.ffb.server.net.ReceivedCommand.
use ffb_protocol::commands::any_client_command::AnyClientCommand;
use crate::net::commands::any_internal_server_command::AnyInternalServerCommand;

/// Identifier for a connected WebSocket session.
pub type SessionId = u64;

/// Java: `ReceivedCommand.fCommand` is a `NetCommand`, which is either a `ClientCommand` or
/// an `InternalServerCommand` (Java: `isClientCommand()`/`isInternalCommand()`). This enum is
/// the Rust equivalent of that union — see `AnyInternalServerCommand`'s doc comment.
pub enum ReceivedNetCommand {
    Client(AnyClientCommand),
    Internal(AnyInternalServerCommand),
}

impl ReceivedNetCommand {
    /// Java: `ReceivedCommand.isClientCommand()`.
    pub fn is_client_command(&self) -> bool {
        matches!(self, ReceivedNetCommand::Client(_))
    }

    /// Java: `ReceivedCommand.isInternalCommand()`.
    pub fn is_internal_command(&self) -> bool {
        matches!(self, ReceivedNetCommand::Internal(_))
    }
}

/// A command received from a client session, including its session origin.
pub struct ReceivedCommand {
    /// Java: `fCommand`
    pub command: ReceivedNetCommand,
    /// Java: `fSession` (we use an opaque ID instead of a Jetty Session reference)
    pub session_id: SessionId,
}

impl ReceivedCommand {
    pub fn new(command: AnyClientCommand, session_id: SessionId) -> Self {
        Self { command: ReceivedNetCommand::Client(command), session_id }
    }

    /// Java: `new ReceivedCommand(InternalServerCommand, Session)`.
    pub fn new_internal(command: AnyInternalServerCommand, session_id: SessionId) -> Self {
        Self { command: ReceivedNetCommand::Internal(command), session_id }
    }

    /// Java: `getCommand()`.
    pub fn get_command(&self) -> &ReceivedNetCommand {
        &self.command
    }

    /// Java: `getSession()`.
    pub fn get_session(&self) -> SessionId {
        self.session_id
    }

    /// Java: `getId()` -- `getCommand().getId()`.
    pub fn get_id(&self) -> Option<ffb_model::enums::NetCommandId> {
        use ffb_protocol::net_command::NetCommand;
        match &self.command {
            ReceivedNetCommand::Client(c) => Some(c.get_id()),
            ReceivedNetCommand::Internal(c) => ffb_model::enums::NetCommandId::from_name(c.get_id()),
        }
    }

    /// Java: `isInternalCommand()`.
    pub fn is_internal_command(&self) -> bool {
        self.command.is_internal_command()
    }

    /// Java: `isClientCommand()`.
    pub fn is_client_command(&self) -> bool {
        self.command.is_client_command()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_protocol::commands::client_command_end_turn::ClientCommandEndTurn;

    #[test]
    fn stores_command_and_session() {
        let cmd = ReceivedCommand::new(AnyClientCommand::ClientEndTurn(ClientCommandEndTurn::default()), 7);
        assert_eq!(cmd.session_id, 7);
    }

    #[test]
    fn client_command_is_client_not_internal() {
        let cmd = ReceivedCommand::new(AnyClientCommand::ClientEndTurn(ClientCommandEndTurn::default()), 1);
        assert!(cmd.command.is_client_command());
        assert!(!cmd.command.is_internal_command());
    }

    #[test]
    fn internal_command_is_internal_not_client() {
        use crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame;
        let cmd = ReceivedCommand::new_internal(
            AnyInternalServerCommand::CloseGame(InternalServerCommandCloseGame::new(1)),
            2,
        );
        assert!(cmd.command.is_internal_command());
        assert!(!cmd.command.is_client_command());
    }

    /// Java ReceivedCommand: getSession, getId (the command's id), isInternalCommand,
    /// isClientCommand.
    #[test]
    fn java_accessors() {
        let cmd = ReceivedCommand::new(AnyClientCommand::ClientEndTurn(ClientCommandEndTurn::default()), 4);
        assert_eq!(cmd.get_session(), 4);
        assert_eq!(cmd.get_id(), Some(ffb_model::enums::NetCommandId::ClientEndTurn));
        assert!(cmd.is_client_command() && !cmd.is_internal_command());
        use crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame;
        let internal = ReceivedCommand::new_internal(
            AnyInternalServerCommand::CloseGame(InternalServerCommandCloseGame::new(1)), 2);
        assert!(internal.get_id().is_some());
        assert!(internal.is_internal_command());
    }
}
