//! 1:1 translation of `com.fumbbl.ffb.client.state.logic.plugin.mixed.BlockLogicExtensionPlugin`.
//! java: `@RulesCollection(RulesCollection.Rules.BB2020)` `@RulesCollection(RulesCollection.Rules.BB2016)`

use std::collections::HashSet;

use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::player_state::PlayerState;
use ffb_model::model::property::NamedProperties;

use crate::client::net::client_communication::ClientCommunication;
use crate::client::state::logic::client_action::ClientAction;
use crate::client::state::logic::interaction::ActionContext;
use crate::client::state::logic::logic_module;
use crate::client::state::logic::plugin::block_logic_extension_plugin::BlockLogicExtensionPlugin as BlockLogicExtensionPluginTrait;
use crate::client::state::logic::plugin::logic_plugin::{LogicPlugin, LogicPluginType};

/// 1:1 translation of `mixed.BlockLogicExtensionPlugin`.
pub struct BlockLogicExtensionPlugin;

impl LogicPlugin for BlockLogicExtensionPlugin {
    fn get_type(&self) -> LogicPluginType {
        LogicPluginType::BLOCK
    }
}

impl BlockLogicExtensionPluginTrait for BlockLogicExtensionPlugin {
    fn available_actions(&self) -> HashSet<ClientAction> {
        HashSet::from([ClientAction::THEN_I_STARTED_BLASTIN])
    }

    fn perform_available_action(
        &self,
        action: ClientAction,
        acting_player: &ActingPlayer,
        game: &Game,
        communication: &mut ClientCommunication,
        _defender: &Player,
    ) {
        if action == ClientAction::THEN_I_STARTED_BLASTIN
            && logic_module::is_then_i_started_blastin_available_ap(game, acting_player)
        {
            let player = acting_player.player_id.as_deref().and_then(|id| game.player(id));
            if let Some(skill_id) = player.and_then(|p| p.skill_id_with_property(NamedProperties::CAN_BLAST_REMOTE_PLAYER)) {
                let skill =
                    ffb_model::model::skill::skill::Skill::new(skill_id.class_name(), ffb_model::enums::SkillCategory::General);
                communication.send_use_skill(&skill, true, acting_player.player_id.clone().unwrap_or_default());
            }
        }
    }

    fn action_context(&self, acting_player: &ActingPlayer, mut action_context: ActionContext, game: &Game) -> ActionContext {
        if logic_module::is_then_i_started_blastin_available_ap(game, acting_player) {
            action_context.add_action(ClientAction::THEN_I_STARTED_BLASTIN);
        }
        action_context
    }

    fn player_can_not_move(&self, player_state: PlayerState) -> bool {
        player_state.is_rooted()
    }

    fn block_action_context(
        &self,
        _acting_player: &ActingPlayer,
        _multi_block: bool,
        action_context: ActionContext,
        _game: &Game,
    ) -> ActionContext {
        // java: `return actionContext;`
        action_context
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::PS_STANDING;

    #[test]
    fn available_actions_is_then_i_started_blastin_only() {
        let plugin = BlockLogicExtensionPlugin;
        assert_eq!(
            plugin.available_actions(),
            HashSet::from([ClientAction::THEN_I_STARTED_BLASTIN])
        );
    }

    #[test]
    fn player_can_not_move_when_rooted() {
        let plugin = BlockLogicExtensionPlugin;
        let rooted = PlayerState::new(PS_STANDING).change_rooted(true);
        assert!(plugin.player_can_not_move(rooted));
    }

    #[test]
    fn player_can_move_when_not_rooted() {
        let plugin = BlockLogicExtensionPlugin;
        let standing = PlayerState::new(PS_STANDING);
        assert!(!plugin.player_can_not_move(standing));
    }
}
