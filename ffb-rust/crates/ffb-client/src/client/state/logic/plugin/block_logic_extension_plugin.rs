//! 1:1 translation of `com.fumbbl.ffb.client.state.logic.plugin.BlockLogicExtensionPlugin`.
//!
//! Java's abstract class implements `LogicPlugin` (with a concrete `getType()` returning
//! `Type.BLOCK`) and declares further abstract methods taking the client's
//! `BlockLogicExtension`. The plugins use the module for its availability checks
//! (`isChompAvailable`, `isThenIStartedBlastinAvailable`), which read the game, and for `block(..)`,
//! which is `communication.sendBlock(..)`; so the game is passed in the module's place and the
//! block is sent through the communication. `getType()` is repeated in each concrete impl's
//! `LogicPlugin` implementation (see `base_logic_plugin.rs`).

use std::collections::HashSet;

use ffb_model::enums::Rules;
use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::player_state::PlayerState;

use crate::client::net::client_communication::ClientCommunication;
use crate::client::state::logic::client_action::ClientAction;
use crate::client::state::logic::interaction::ActionContext;

use super::logic_plugin::LogicPlugin;

/// 1:1 translation of the `BlockLogicExtensionPlugin` abstract class.
pub trait BlockLogicExtensionPlugin: LogicPlugin {
    fn available_actions(&self) -> HashSet<ClientAction>;

    fn perform_available_action(
        &self,
        action: ClientAction,
        acting_player: &ActingPlayer,
        game: &Game,
        communication: &mut ClientCommunication,
        defender: &Player,
    );

    fn action_context(&self, acting_player: &ActingPlayer, action_context: ActionContext, game: &Game) -> ActionContext;

    fn player_can_not_move(&self, player_state: PlayerState) -> bool;

    fn block_action_context(
        &self,
        acting_player: &ActingPlayer,
        multi_block: bool,
        action_context: ActionContext,
        game: &Game,
    ) -> ActionContext;
}

/// Java `LogicPluginFactory.forType(LogicPlugin.Type.BLOCK)` for a game of `rules`: the bb2025
/// plugin, or the mixed one (`@RulesCollection` BB2020 + BB2016), as `initialize` selects.
pub fn block_plugin_for(rules: Rules) -> &'static dyn BlockLogicExtensionPlugin {
    if rules == Rules::Bb2025 {
        &super::bb2025::BlockLogicExtensionPlugin
    } else {
        &super::mixed::BlockLogicExtensionPlugin
    }
}
