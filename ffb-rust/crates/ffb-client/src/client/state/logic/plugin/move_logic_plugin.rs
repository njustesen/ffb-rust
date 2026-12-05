//! 1:1 translation of `com.fumbbl.ffb.client.state.logic.plugin.MoveLogicPlugin`.
//!
//! Java's abstract class implements `LogicPlugin` (no `getType()` override — each concrete
//! subclass provides its own) and declares three abstract methods taking the client's
//! `MoveLogicModule`. The plugins use the module only for its availability checks
//! (`isIncorporealAvailable`, `isThenIStartedBlastinAvailable`), which read the game; the Rust
//! checks are free functions over `&Game` (`logic_module.rs`), so the game is passed in the
//! module's place.

use std::collections::HashSet;

use ffb_model::enums::Rules;
use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;

use crate::client::net::client_communication::ClientCommunication;
use crate::client::state::logic::client_action::ClientAction;
use crate::client::state::logic::interaction::ActionContext;

use super::logic_plugin::LogicPlugin;

/// 1:1 translation of the `MoveLogicPlugin` abstract class.
pub trait MoveLogicPlugin: LogicPlugin {
    fn available_actions(&self) -> HashSet<ClientAction>;

    fn perform_available_action(
        &self,
        action: ClientAction,
        acting_player: &ActingPlayer,
        game: &Game,
        communication: &mut ClientCommunication,
    );

    fn action_context(&self, acting_player: &ActingPlayer, action_context: ActionContext, game: &Game) -> ActionContext;
}

/// Java `LogicPluginFactory.forType(LogicPlugin.Type.MOVE)` for a game of `rules`: the bb2025
/// plugin, or the mixed one (`@RulesCollection` BB2020 + BB2016), as `initialize` selects.
pub fn move_plugin_for(rules: Rules) -> &'static dyn MoveLogicPlugin {
    if rules == Rules::Bb2025 {
        &super::bb2025::MoveLogicPlugin
    } else {
        &super::mixed::MoveLogicPlugin
    }
}
