//! 1:1 translation of `com.fumbbl.ffb.client.state.logic.plugin.bb2025.MoveLogicPlugin`.
//! java: `@RulesCollection(RulesCollection.Rules.BB2025)`

use std::collections::HashSet;

use ffb_model::enums::PlayerAction;
use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;

use crate::client::net::client_communication::ClientCommunication;
use crate::client::state::logic::client_action::ClientAction;
use crate::client::state::logic::influences::Influences;
use crate::client::state::logic::interaction::ActionContext;
use crate::client::state::logic::logic_module;
use crate::client::state::logic::plugin::logic_plugin::{LogicPlugin, LogicPluginType};
use crate::client::state::logic::plugin::move_logic_plugin::MoveLogicPlugin as MoveLogicPluginTrait;

/// 1:1 translation of `bb2025.MoveLogicPlugin`.
pub struct MoveLogicPlugin;

impl LogicPlugin for MoveLogicPlugin {
    fn get_type(&self) -> LogicPluginType {
        LogicPluginType::MOVE
    }
}

/// Java `player.hasActiveEnhancement(NamedProperties.canAvoidDodging)`.
fn incorporeal_active(game: &Game, player: &ffb_model::model::player::Player) -> bool {
    logic_module::has_active_enhancement_with_property(game.rules, player, NamedProperties::CAN_AVOID_DODGING)
}

impl MoveLogicPluginTrait for MoveLogicPlugin {
    fn available_actions(&self) -> HashSet<ClientAction> {
        HashSet::from([ClientAction::INCORPOREAL])
    }

    fn perform_available_action(
        &self,
        action: ClientAction,
        acting_player: &ActingPlayer,
        game: &Game,
        communication: &mut ClientCommunication,
    ) {
        let player = acting_player.player_id.as_deref().and_then(|id| game.player(id));
        match action {
            ClientAction::INCORPOREAL => {
                if logic_module::is_incorporeal_available_ap(game, acting_player) {
                    if let Some(player) = player {
                        if let Some(skill_id) = player.skill_id_with_property(NamedProperties::CAN_AVOID_DODGING) {
                            let skill = ffb_model::model::skill::skill::Skill::new(
                                skill_id.class_name(),
                                ffb_model::enums::SkillCategory::General,
                            );
                            communication.send_use_skill(&skill, !incorporeal_active(game, player), player.id.clone());
                        }
                    }
                }
            }
            ClientAction::MOVE => {
                if acting_player.player_action == Some(PlayerAction::Punt) {
                    communication.send_acting_player(player, PlayerAction::PuntMove, acting_player.jumping);
                }
            }
            _ => {}
        }
    }

    fn action_context(&self, acting_player: &ActingPlayer, mut action_context: ActionContext, game: &Game) -> ActionContext {
        if logic_module::is_incorporeal_available_ap(game, acting_player) {
            action_context.add_action(ClientAction::INCORPOREAL);
            if acting_player.player_id.as_deref().and_then(|id| game.player(id)).is_some_and(|p| incorporeal_active(game, p)) {
                action_context.add_influence(Influences::INCORPOREAL_ACTIVE);
            }
        }
        action_context
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn available_actions_is_incorporeal_only() {
        assert_eq!(MoveLogicPlugin.available_actions(), HashSet::from([ClientAction::INCORPOREAL]));
    }
}
