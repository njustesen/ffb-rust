/// 1:1 translation of `com.fumbbl.ffb.server.inducements.bb2025.prayers.IronManHandler`.
/// Extends mixed IronManHandler with a BB2025 IronManPlayerSelector (own team RESERVE,
/// filtered to players with armour < 11 — Java's private inner `IronManPlayerSelector`).
/// Selects 1 random eligible player on the praying team, marks prayer, and grants +1 AV.
use ffb_model::util::java_random::JavaRandom;
use ffb_model::enums::{PS_RESERVE, PlayerType, SkillId};
use ffb_model::model::animation_type::AnimationType;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::inducements::bb2025::prayers::player_selector::PlayerSelector;
use crate::inducements::mixed::prayers::iron_man_handler::{self, PRAYER_NAME};
use crate::inducements::mixed::prayers::player_selector::PlayerSelector as PlayerSelectorTrait;
use crate::inducements::mixed::prayers::prayer_handler::PrayerHandler;
use crate::prayer_state::PrayerState;

pub struct IronManHandler;

impl IronManHandler {
    pub fn new() -> Self { Self }
}

impl Default for IronManHandler {
    fn default() -> Self { Self::new() }
}

/// Java: private static class IronManPlayerSelector extends PlayerSelector —
/// same eligibility as the base BB2025 PlayerSelector but additionally filters
/// out players whose armour is already 11 or higher.
struct IronManPlayerSelector;

impl PlayerSelectorTrait for IronManPlayerSelector {
    /// Java `IronManPlayerSelector.eligiblePlayers`: the base bb2025 eligibility, armour < 11.
    fn eligible_players(&self, game: &Game, team_id: &str, added_skills: &[SkillId]) -> Vec<String> {
        PlayerSelector::new().eligible_players(game, team_id, added_skills).into_iter()
            .filter(|id| game.player(id).map_or(false, |p| p.armour < 11))
            .collect()
    }

    fn select_players(&self, game: &Game, team_id: &str, nr_of_players: i32, collections_rng: &mut JavaRandom, added_skills: &[SkillId]) -> Vec<String> {
        let team = if game.team_home.id == team_id {
            &game.team_home
        } else {
            &game.team_away
        };

        let mut eligible: Vec<&str> = team.players.iter()
            .filter(|p| {
                game.field_model.player_state(&p.id)
                    .map_or(false, |s| s.base() == PS_RESERVE)
            })
            .filter(|p| p.player_type != PlayerType::Star)
            .filter(|p| added_skills.is_empty() || !added_skills.iter().all(|s| p.has_skill(*s)))
            .filter(|p| p.armour < 11)
            .map(|p| p.id.as_str())
            .collect();

        // Java: shuffle then remove first for each slot — Fisher-Yates shuffle.
        // Java `PlayerSelector.selectPlayers`, exactly:
        //     for (int i = 0; i < Math.min(amount, available.size()); i++) {
        //         Collections.shuffle(available);
        //         selected.add(available.remove(0));
        //     }
        // Collections.shuffle draws from java.util.Collections' shared Random, NOT the DiceRoller,
        // so this consumes ZERO game dice; and Java re-shuffles the WHOLE remaining list once per
        // pick, which is a different permutation sequence from shuffling once and truncating.
        let mut selected: Vec<String> = Vec::new();
        // Java's bound is `i < Math.min(amount, available.size())` with `available` SHRINKING in
        // the loop (see bb2020 player_selector.rs).
        let mut i = 0usize;
        while i < (nr_of_players as usize).min(eligible.len()) {
            ffb_model::util::java_random::collections_shuffle(&mut eligible, collections_rng);
            selected.push(eligible.remove(0).to_string());
            i += 1;
        }
        selected
    }
}

impl PrayerHandler for IronManHandler {
    fn handled_prayer_name(&self) -> &'static str { PRAYER_NAME }
    fn animation_type(&self) -> AnimationType { AnimationType::PRAYER_IRON_MAN }
    fn get_name(&self) -> &'static str { "IronManHandler" }

    /// Java: the mixed IronManHandler is a `SelectPlayerPrayerHandler` -- the coach chooses among
    /// the eligible players (bb2025 `IronManPlayerSelector`: armour < 11) in a dialog; +1 AV comes
    /// with `applySelection`; an empty list reports the prayer wasted (§Q2.8: this ran as a random
    /// pick, which Java never does).
    fn init_effect(&self, _prayer_state: &mut PrayerState, game: &mut Game, _rng: &mut GameRng, team_id: &str) -> bool {
        let players = self.eligible_dialog_players(game, team_id);
        let wasted = players.is_empty();
        if wasted {
            let display = ffb_model::inducement::bb2025::prayer::Prayer::for_enum_name(PRAYER_NAME)
                .map(|p| p.get_name().to_string());
            game.report_list.add(ffb_model::report::mixed::report_prayer_wasted::ReportPrayerWasted::new(display, None));
        } else {
            crate::inducements::mixed::prayers::select_player_prayer_handler::create_dialog(game, team_id,
                ffb_model::model::player_choice_mode::PlayerChoiceMode::IRON_MAN, players);
        }
        wasted
    }

    fn dialog_choice_mode(&self) -> Option<&'static str> { Some("IRON_MAN") }

    fn eligible_dialog_players(&self, game: &Game, team_id: &str) -> Vec<String> {
        crate::inducements::mixed::prayers::select_player_prayer_handler::eligible_players_for_dialog(
            game, team_id, &[], &IronManPlayerSelector)
    }

    fn apply_selection(&self, _prayer_state: &mut PrayerState, game: &mut Game, player_id: &str) {
        crate::inducements::mixed::prayers::select_player_prayer_handler::apply_selection_select_player(game, player_id, PRAYER_NAME);
    }

    fn remove_effect_internal(&self, _prayer_state: &mut PrayerState, game: &mut Game, team_id: &str) {
        iron_man_handler::remove_effect_internal(game, team_id, &PlayerSelector::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, PS_RESERVE, PlayerState};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::util::rng::GameRng;
    use crate::step::framework::test_team;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_reserve_player(game: &mut Game, id: &str, armour: i32) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            player_status: ffb_model::model::player_status::PlayerStatus::ACTIVE,
            ..Default::default()
        });
        game.field_model.set_player_state(id, PlayerState::new(PS_RESERVE));
    }

    #[test]
    fn handles_prayer_iron_man() {
        let h = IronManHandler;
        assert!(h.handles_prayer("IRON_MAN"));
        assert!(!h.handles_prayer("OTHER"));
    }

    #[test]
    fn init_effect_returns_true() {
        let h = IronManHandler;
        let mut state = PrayerState::new();
        let mut game = make_game();
        assert!(h.init_effect(&mut state, &mut game, &mut GameRng::new(0), "home"));
    }

    #[test]
    fn init_effect_grants_av_bonus_to_reserve_player() {
        let h = IronManHandler;
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "h1", 8);
        // Java SelectPlayerPrayerHandler: initEffect opens the dialog, applySelection grants.
        assert!(!h.init_effect(&mut state, &mut game, &mut GameRng::new(0), "home"));
        assert_eq!(game.player("h1").unwrap().armour_with_modifiers(), 8);
        h.apply_selection(&mut state, &mut game, "h1");
        assert_eq!(game.player("h1").unwrap().armour_with_modifiers(), 9);
        assert!(game.field_model.has_prayer_enhancement("h1", PRAYER_NAME));
    }

    #[test]
    fn animation_type_is_correct() {
        let h = IronManHandler;
        assert_eq!(h.animation_type(), AnimationType::PRAYER_IRON_MAN);
    }
    #[test]
    fn does_not_handle_other_prayers() {
        let h = IronManHandler;
        assert!(!h.handles_prayer("PERFECT_PASSING"));
        assert!(!h.handles_prayer(""));
    }

    /// Regression: Java's IronManHandler uses a private IronManPlayerSelector that filters
    /// out players whose armour is already 11 or higher. A player with armour 11 must never
    /// be selected (and thus never receives the enhancement or the +1 AV bonus).
    #[test]
    fn init_effect_excludes_players_with_armour_already_at_11() {
        let h = IronManHandler;
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "maxed", 11);
        h.init_effect(&mut state, &mut game, &mut GameRng::new(0), "home");
        assert!(!game.field_model.has_prayer_enhancement("maxed", PRAYER_NAME));
        assert_eq!(game.player("maxed").unwrap().armour_with_modifiers(), 11);
    }

    /// Regression: with a mix of an armour-11 player and an eligible player, only the
    /// eligible (armour < 11) player should ever be selected.
    #[test]
    fn init_effect_selects_only_eligible_armour_player_from_mixed_pool() {
        let h = IronManHandler;
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "maxed", 11);
        add_reserve_player(&mut game, "eligible", 8);
        // The dialog offers only the armour < 11 player (Java IronManPlayerSelector).
        assert_eq!(h.eligible_dialog_players(&game, "home"), vec!["eligible".to_string()]);
        assert!(!h.init_effect(&mut state, &mut game, &mut GameRng::new(0), "home"));
        assert!(!game.field_model.has_prayer_enhancement("maxed", PRAYER_NAME));
    }
}
