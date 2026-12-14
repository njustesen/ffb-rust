use std::collections::HashSet;
use ffb_model::enums::{TurnMode, Weather};
use ffb_model::model::{Game, Player, PlayerStats, Roster, RosterPosition, Team, TeamResult};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;
use crate::mechanic::{Mechanic, MechanicType};
use crate::game_mechanic::GameMechanic as GameMechanicTrait;

/// 1:1 translation of com.fumbbl.ffb.mechanics.bb2025.GameMechanic.
pub struct GameMechanic;

impl Default for GameMechanic {
    fn default() -> Self { GameMechanic }
}

impl Mechanic for GameMechanic {
    fn get_type(&self) -> MechanicType { MechanicType::GAME }
}

struct ZappedStats;
impl PlayerStats for ZappedStats {
    fn move_stat(&self) -> i32 { 5 }
    fn strength(&self) -> i32 { 1 }
    fn agility(&self) -> i32 { 2 }
    fn passing(&self) -> i32 { 0 }
    fn armour(&self) -> i32 { 5 }
}

impl GameMechanicTrait for GameMechanic {
    fn concession_dialog_messages(&self, legal_concession: bool) -> Vec<String> {
        if legal_concession {
            vec![
                "Do you want to concede this game?".into(),
                "The concession will have no negative consequences at this point.".into(),
            ]
        } else {
            vec![
                "Do you want to concede this game?".into(),
                "You will lose D3 dedicated fans (to a minimum of 1).".into(),
                "You will lose your player award and all your winnings.".into(),
                "Some valuable players (3 or more advancements) may decide to leave your team.".into(),
                "You will loose all SPP earned during this game".into(),
            ]
        }
    }

    fn is_foul_action_allowed(&self, turn_mode: TurnMode) -> bool {
        TurnMode::Blitz != turn_mode
    }

    fn is_bomb_action_allowed(&self, turn_mode: TurnMode) -> bool {
        TurnMode::Blitz != turn_mode
    }

    fn is_gaze_action_allowed(&self, game: &Game, player: &Player) -> bool {
        let player_state = game.field_model.player_state(&player.id).unwrap_or_default();
        let can_declare = !player_state.is_prone()
            || game.options.is_enabled("allowSpecialActionsFromProne");
        can_declare && TurnMode::Blitz != game.turn_mode
    }

    fn declare_gaze_action_at_start(&self) -> bool { true }

    fn is_kick_team_mate_action_allowed(&self, _turn_mode: TurnMode) -> bool { true }

    fn is_block_action_allowed(&self, turn_mode: TurnMode) -> bool {
        TurnMode::Blitz != turn_mode
    }

    /// Upstream head bb2025/GameMechanic.java:200-202 (§U1.5 SQUIG_RAGE).
    fn is_activation_without_declared_action(&self, player_action: Option<ffb_model::enums::PlayerAction>) -> bool {
        player_action == Some(ffb_model::enums::PlayerAction::SquigRage)
    }

    /// Upstream head bb2025/GameMechanic.java:205-207.
    fn remains_prone_when_deactivated(&self, game: &Game) -> bool {
        crate::bb2025::squig_rage_service::SquigRageService::new().is_only_activated_while_prone(game)
    }

    /// Upstream head bb2025/GameMechanic.java:210-213.
    fn action_for_changing_declared_action(&self, game: &Game) -> Option<ffb_model::enums::PlayerAction> {
        crate::bb2025::squig_rage_service::SquigRageService::new().can_change_declared_action(game)
            .then_some(ffb_model::enums::PlayerAction::SquigRage)
    }

    fn zapped_player_stats(&self) -> Box<dyn PlayerStats> { Box::new(ZappedStats) }

    fn touchdown_ends_game(&self, game: &Game) -> bool {
        game.half == 3 && game.options.is_enabled("overtimeGoldenGoal")
    }

    /// Java: the 12/16-quantity non-IRREGULAR positions, `Collections.shuffle`d, the first one
    /// (§Q3.7: Rust took the first unshuffled, and drew nothing from the shared Random).
    fn riotous_rookies_position(&self, roster: &Roster, shuffle_rng: &mut ffb_model::util::java_random::JavaRandom) -> Option<RosterPosition> {
        use ffb_model::enums::PlayerType;
        let mut candidates: Vec<&RosterPosition> = roster.positions.iter()
            .filter(|pos| pos.quantity == 12 || pos.quantity == 16)
            .filter(|pos| pos.player_type != PlayerType::Irregular)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        ffb_model::util::java_random::collections_shuffle(&mut candidates, shuffle_rng);
        Some(candidates[0].clone())
    }

    fn is_legal_concession(&self, game: &Game, team: &Team) -> bool {
        game.turn_mode == TurnMode::Setup
            && team.players.iter()
                .filter(|p| game.field_model.player_state(&p.id)
                    .map(|s| s.can_be_set_up_next_drive())
                    .unwrap_or(false))
                .count() < 3
    }

    fn fan_modification_name(&self) -> String { "Dedicated Fans".into() }

    fn fan_modification(&self, team_result: &TeamResult) -> i32 {
        team_result.dedicated_fans_modifier
    }

    fn fans(&self, team: &Team) -> i32 { team.dedicated_fans }

    fn audience_name(&self) -> String { "Fan Factor".into() }

    fn audience(&self, team_result: &TeamResult) -> i32 { team_result.fan_factor }

    fn weather_description(&self, weather: Weather) -> String {
        match weather {
            Weather::SwelteringHeat => "D3 random players from each team on the pitch will suffer from heat exhaustion before the next kick-off.".into(),
            Weather::VerySunny => "A -1 modifier applies to all passing rolls.".into(),
            Weather::Nice => "Perfect Fantasy Football weather.".into(),
            Weather::PouringRain => "A -1 modifier applies to all catch, intercept, or pick-up rolls.".into(),
            Weather::Blizzard => "Rushes fail on a roll of 1 or 2 and only quick or short passes can be attempted.".into(),
            _ => "No weather at all, but the intro screen shown by the client.".into(),
        }
    }

    fn enhancements_to_remove_at_end_of_turn(&self) -> HashSet<String> {
        // Java: {WisdomOfTheWhiteDwarf} mapped via `Skill::enhancementSourceName`, NOT getName():
        //   .map(skillFactory::forClass).map(Skill::enhancementSourceName)
        // The two enhancement families key differently and the difference is load-bearing —
        // `FieldModel.addWisdomSkill` tags the grant with `wisdomSkill.enhancementSourceName()`
        // ("Granted by Wisdom of the White Dwarf") while `addSkillEnhancements` (Baleful Hex)
        // tags with `skill.getName()`. Using the plain skill name here matched nothing, so a
        // granted Break Tackle/Dauntless/Mighty Blow/Sure Feet NEVER EXPIRED: it survived every
        // later turn and silently changed dodge targets (dwarf bb2025 seed 14 i=184 — Java failed
        // the dodge on a 5, Rust passed it three turns after the grant).
        let mut set = HashSet::new();
        set.insert("Granted by Wisdom of the White Dwarf".to_string());
        set
    }

    fn enhancements_to_remove_at_end_of_turn_when_not_setting_active(&self) -> HashSet<String> {
        // Java: Constant.getEnhancementSkillsToRemoveAtEndOfTurnWhenNotSettingActive = {BalefulHex}
        let mut set = HashSet::new();
        set.insert("Baleful Hex".to_string());
        set
    }

    fn roll_for_chef_at_start_of_half(&self) -> bool { false }

    fn allow_movement_in_end_zone(&self) -> bool { false }

    fn players_for_go_activations(&self, game: &Game) -> bool {
        // Java GameMechanic :228 UtilGameOption.isOptionEnabled: an unset option reads its
        // factory default (GameOptionFactory :268, true).
        ffb_model::option::util_game_option::is_option_enabled(game, "enableStallingCheck")
    }

    fn is_wisdom_available(&self, game: &Game, player: &Player) -> bool {
        // Java: check hasUnusedSkillWithProperty(canGrantSkillsToTeamMates) first.
        if !UtilCards::has_unused_skill_with_property(player, NamedProperties::CAN_GRANT_SKILLS_TO_TEAM_MATES) {
            return false;
        }
        // Java: find team-mates within 2 squares (not stunned, active) that lack a grantable skill.
        let coord = match game.field_model.player_coordinate(&player.id) {
            Some(c) => c,
            None => return false,
        };
        let is_home = game.team_home.has_player(&player.id);
        let team = if is_home { &game.team_home } else { &game.team_away };
        let team_mates = UtilPlayer::find_standing_or_prone_players(game, team, coord, 2);
        // Java: an active team-mate that lacks one of Constant.getGrantAbleSkills (§Q3.6: the
        // grantable-skill half was missing, so a mate owning all four still counted).
        let grantable = ffb_model::constant::grant_able_skills();
        team_mates.iter().any(|tm| {
            game.field_model.player_state(&tm.id)
                .map(|s| s.is_active())
                .unwrap_or(false)
                && grantable.iter().any(|(skill, _)| !tm.all_skill_ids().any(|owned| owned == *skill))
        })
    }
}

impl GameMechanic {
    pub fn new() -> Self { GameMechanic }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Weather;
    use ffb_model::model::Team;
    use crate::game_mechanic::GameMechanic as GameTrait;
    use ffb_model::util::java_random::JavaRandom;

    fn roster_of(quantities: &[i32]) -> Roster {
        Roster {
            positions: quantities.iter().enumerate().map(|(i, q)| RosterPosition {
                id: format!("pos{i}"), quantity: *q, ..Default::default()
            }).collect(),
            ..Default::default()
        }
    }

    /// §Q3.7 Java `Collections.shuffle(rosterPositions); get(0)` on the shared Random: two
    /// candidates draw one `nextInt(2)` (swap index 1 with it), one candidate draws nothing.
    #[test]
    fn riotous_rookies_position_shuffles_on_the_collections_random() {
        for seed in 0..8i64 {
            let mut rng = JavaRandom::new(seed);
            let pos = GameMechanic.riotous_rookies_position(&roster_of(&[12, 4, 16]), &mut rng).unwrap();
            let mut expected_rng = JavaRandom::new(seed);
            let j = expected_rng.next_int(2);
            let expected = if j == 0 { "pos2" } else { "pos0" };
            assert_eq!(pos.id, expected, "seed {seed}");
            assert_eq!(rng.next_int(1000), expected_rng.next_int(1000), "seed {seed}: one draw only");
        }
        let mut rng = JavaRandom::new(5);
        let pos = GameMechanic.riotous_rookies_position(&roster_of(&[16, 4]), &mut rng).unwrap();
        assert_eq!(pos.id, "pos0");
        assert_eq!(rng.next_int(1000), JavaRandom::new(5).next_int(1000), "a single candidate draws nothing");
    }

    fn bare_team(id: &str) -> Team {
        Team {
            id: id.into(), name: id.into(), race: "human".into(), roster_id: "human".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0, prayers_to_nuffle: 0,
            bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0, assistant_coaches: 0,
            fan_factor: 4, dedicated_fans: 9, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    #[test]
    fn is_foul_not_allowed_during_blitz() {
        assert!(!GameMechanic.is_foul_action_allowed(TurnMode::Blitz));
    }

    #[test]
    fn is_foul_allowed_during_regular() {
        assert!(GameMechanic.is_foul_action_allowed(TurnMode::Regular));
    }

    #[test]
    fn is_ktm_allowed_during_blitz() {
        // bb2025: KTM is allowed even during blitz (unlike bb2020)
        assert!(GameMechanic.is_kick_team_mate_action_allowed(TurnMode::Blitz));
    }

    #[test]
    fn fan_modification_name_is_dedicated_fans() {
        assert_eq!(GameMechanic.fan_modification_name(), "Dedicated Fans");
    }

    #[test]
    fn fans_returns_dedicated_fans() {
        let team = bare_team("home");
        assert_eq!(GameMechanic.fans(&team), 9);
    }

    #[test]
    fn roll_for_chef_is_false() {
        assert!(!GameMechanic.roll_for_chef_at_start_of_half());
    }

    #[test]
    fn concession_dialog_illegal_has_five_messages_in_bb2025() {
        // bb2025 adds "You will loose all SPP earned during this game"
        let msgs = GameMechanic.concession_dialog_messages(false);
        assert_eq!(msgs.len(), 5);
    }
}

#[cfg(test)]
mod wisdom_enhancement_key_tests {
    use super::*;
    use crate::game_mechanic::GameMechanic as _;

    /// Java maps this set with `Skill::enhancementSourceName`, NOT `Skill::getName`, and the two
    /// enhancement families genuinely key differently: `FieldModel.addWisdomSkill` tags the grant
    /// with `enhancementSourceName()` while `addSkillEnhancements` (Baleful Hex) tags with
    /// `getName()`. Holding the plain skill name here matched nothing, so a granted skill NEVER
    /// EXPIRED and kept altering dodge targets turns later (dwarf bb2025 seed 14 i=184).
    #[test]
    fn end_of_turn_removal_uses_the_enhancement_source_name() {
        let set = GameMechanic.enhancements_to_remove_at_end_of_turn();
        assert!(set.contains("Granted by Wisdom of the White Dwarf"),
            "must key on Skill::enhancementSourceName");
        assert!(!set.contains("Wisdom of the White Dwarf"),
            "the plain skill name is NOT the tag addWisdomSkill uses");
    }

    /// Baleful Hex is the other direction: Java's Constant set maps with `Skill::getName`, which
    /// is what `addSkillEnhancements` tags with. Pinned so the two are never "unified" by mistake.
    #[test]
    fn when_not_setting_active_removal_uses_the_plain_skill_name() {
        let set = GameMechanic.enhancements_to_remove_at_end_of_turn_when_not_setting_active();
        assert!(set.contains("Baleful Hex"));
    }
}
