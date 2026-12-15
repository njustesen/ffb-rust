use std::collections::HashSet;
use ffb_model::enums::PassingDistance;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::{Game, Player, TurnData};
use ffb_model::model::property::named_properties::NamedProperties;
use crate::mechanic::{Mechanic, MechanicType};
use crate::modifiers::PassModifier;
use crate::ttm_mechanic::TtmMechanic as TtmMechanicTrait;

/// 1:1 translation of com.fumbbl.ffb.mechanics.bb2025.TtmMechanic.
pub struct TtmMechanic;

impl TtmMechanic {
    pub fn new() -> Self { Self }
}

impl Default for TtmMechanic {
    fn default() -> Self { Self::new() }
}

impl Mechanic for TtmMechanic {
    fn get_type(&self) -> MechanicType { MechanicType::TTM }
}

impl TtmMechanicTrait for TtmMechanic {
    fn find_throwable_team_mates<'a>(&self, game: &'a Game, thrower: &Player) -> Vec<&'a Player> {
        let thrower_coord = match game.field_model.player_coordinate(&thrower.id) {
            Some(c) => c,
            None => return Vec::new(),
        };
        thrower_coord.neighbours().iter()
            .filter_map(|&adj| game.field_model.player_at(adj))
            .filter_map(|id| game.player(id))
            .filter(|p| self.can_be_thrown(game, p))
            .collect()
    }

    fn can_be_thrown(&self, game: &Game, player: &Player) -> bool {
        let player_state = game.field_model.player_state(&player.id).unwrap_or_default();
        player.can_be_thrown(game.rules)
            && !player_state.is_pinned()
            && game.is_active_team_player(&player.id)
    }

    fn can_be_kicked(&self, game: &Game, player: &Player) -> bool {
        let player_state = game.field_model.player_state(&player.id).unwrap_or_default();
        player.can_be_thrown(game.rules)
            && !player_state.is_pinned()
            && game.is_active_team_player(&player.id)
    }

    fn minimum_roll(&self, distance: PassingDistance, modifiers: &HashSet<PassModifier>) -> i32 {
        2 + self.modifier_sum(distance, modifiers)
    }

    fn modifier_sum(&self, distance: PassingDistance, modifiers: &HashSet<PassModifier>) -> i32 {
        let modifier_total: i32 = modifiers.iter().map(|m| m.get_modifier()).sum();
        modifier_total + distance.modifier_2020()
    }

    fn is_valid_end_scatter_coordinate(&self, _game: &Game, _coordinate: FieldCoordinate) -> bool {
        true
    }

    fn handle_kick_like_throw(&self) -> bool {
        true
    }

    fn is_ktm_available(&self, turn_data: &TurnData) -> bool {
        !turn_data.ktm_used
    }

    fn can_throw(&self, game: &Game, player: &Player) -> bool {
        let player_state = game.field_model.player_state(&player.id).unwrap_or_default();
        let can_declare = !player_state.is_prone()
            || game.options.is_enabled("allowSpecialActionsFromProne");
        can_declare
            && player.has_skill_property(NamedProperties::CAN_THROW_TEAM_MATES)
            // §U1.5 TTM_NO_STRENGTH_REQUIREMENT (upstream 88a18c1c8, master 07-24): 0909
            // `TtmMechanic.java:83` drops the ST >= 5 test; 3.2.0 :83 has it.
            && (game.server_revision.is_on(ffb_model::model::server_revision::sw::TTM_NO_STRENGTH_REQUIREMENT)
                || player.strength_with_modifiers() >= 5)
    }

    fn is_ttm_available(&self, turn_data: &TurnData) -> bool {
        !turn_data.ttm_used
    }

    fn find_kickable_team_mates<'a>(&self, game: &'a Game, kicker: &Player) -> Vec<&'a Player> {
        let kicker_coord = match game.field_model.player_coordinate(&kicker.id) {
            Some(c) => c,
            None => return Vec::new(),
        };
        kicker_coord.neighbours().iter()
            .filter_map(|&adj| game.field_model.player_at(adj))
            .filter_map(|id| game.player(id))
            .filter(|p| self.can_be_kicked(game, p))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use ffb_model::enums::PassingDistance;
    use ffb_model::model::TurnData;
    use crate::ttm_mechanic::TtmMechanic as TtmTrait;

    #[test]
    fn minimum_roll_quick_pass_no_modifiers() {
        // QuickPass modifier_2020=0, modifier_sum=0, min=2
        assert_eq!(TtmMechanic.minimum_roll(PassingDistance::QuickPass, &HashSet::new()), 2);
    }

    #[test]
    fn minimum_roll_long_bomb_no_modifiers() {
        // LongBomb modifier_2020=3, modifier_sum=3, min=5
        assert_eq!(TtmMechanic.minimum_roll(PassingDistance::LongBomb, &HashSet::new()), 5);
    }

    #[test]
    fn handle_kick_like_throw_is_true() {
        assert!(TtmMechanic.handle_kick_like_throw());
    }

    #[test]
    fn is_ttm_available_when_ttm_not_used() {
        assert!(TtmMechanic.is_ttm_available(&TurnData::new()));
    }

    #[test]
    fn is_ttm_not_available_when_ttm_used() {
        let mut td = TurnData::new();
        td.ttm_used = true;
        assert!(!TtmMechanic.is_ttm_available(&td));
    }

    #[test]
    fn is_ktm_available_when_ktm_not_used() {
        assert!(TtmMechanic.is_ktm_available(&TurnData::new()));
    }

    #[test]
    fn is_ktm_not_available_when_ktm_used() {
        let mut td = TurnData::new();
        td.ktm_used = true;
        assert!(!TtmMechanic.is_ktm_available(&td));
    }

    /// §U1.5 TTM_NO_STRENGTH_REQUIREMENT. A standing ST 4 player with Throw Team-Mate: 3.2.0
    /// bb2025 `TtmMechanic.java:83` `... && getStrengthWithModifiers() >= 5` refuses him; 0909
    /// `:83` (upstream 88a18c1c8) lets him throw. ST 5 throws on both sides.
    #[test]
    fn a_strength_four_thrower_can_throw_from_the_switch_on() {
        use ffb_model::enums::{PlayerState, Rules, SkillId, PS_STANDING};
        use ffb_model::model::{Game, Player, Team};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::server_revision::ServerRevision;
        let team = |id: &str| Team {
            id: id.into(), name: id.into(), race: "ogre".into(), roster_id: "ogre".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0, prayers_to_nuffle: 0,
            bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0, assistant_coaches: 0,
            fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        };
        for (rev, st4) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            for (strength, want) in [(4, st4), (5, true)] {
                let mut game = Game::new(team("h"), team("a"), Rules::Bb2025);
                game.server_revision = rev;
                let p = Player {
                    id: "t".into(), name: "t".into(), nr: 1, position_id: "p".into(), strength,
                    starting_skills: vec![SkillWithValue::new(SkillId::ThrowTeamMate)],
                    ..Default::default()
                };
                game.field_model.set_player_state("t", PlayerState::new(PS_STANDING));
                assert_eq!(TtmMechanic.can_throw(&game, &p), want, "{rev:?} ST {strength}");
            }
        }
    }
}
