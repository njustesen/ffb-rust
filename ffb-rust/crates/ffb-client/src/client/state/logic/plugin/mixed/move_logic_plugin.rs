//! 1:1 translation of `com.fumbbl.ffb.client.state.logic.plugin.mixed.MoveLogicPlugin`.
//! java: `@RulesCollection(RulesCollection.Rules.BB2020)` `@RulesCollection(RulesCollection.Rules.BB2016)`

use std::collections::HashSet;

use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;

use crate::client::net::client_communication::ClientCommunication;
use crate::client::state::logic::client_action::ClientAction;
use crate::client::state::logic::interaction::ActionContext;
use crate::client::state::logic::logic_module;
use crate::client::state::logic::plugin::logic_plugin::{LogicPlugin, LogicPluginType};
use crate::client::state::logic::plugin::move_logic_plugin::MoveLogicPlugin as MoveLogicPluginTrait;

/// 1:1 translation of `mixed.MoveLogicPlugin`.
pub struct MoveLogicPlugin;

impl LogicPlugin for MoveLogicPlugin {
    fn get_type(&self) -> LogicPluginType {
        LogicPluginType::MOVE
    }
}

impl MoveLogicPluginTrait for MoveLogicPlugin {
    fn available_actions(&self) -> HashSet<ClientAction> {
        HashSet::from([ClientAction::THEN_I_STARTED_BLASTIN])
    }

    fn perform_available_action(
        &self,
        action: ClientAction,
        acting_player: &ActingPlayer,
        game: &Game,
        communication: &mut ClientCommunication,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn available_actions_is_then_i_started_blastin_only() {
        assert_eq!(MoveLogicPlugin.available_actions(), HashSet::from([ClientAction::THEN_I_STARTED_BLASTIN]));
    }
}
