/// 1:1 translation of `com.fumbbl.ffb.server.inducements.mixed.prayers.PrayerHandler`.
/// Abstract base for all prayer handlers. Each concrete handler is responsible for one prayer type.
///
/// In Java, GameState bundles Game + PrayerState. The Rust engine's state is the driver's
/// (`DriverGameState`), which hands the two to the handlers separately.
use ffb_model::model::animation_type::AnimationType;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::prayer_state::PrayerState;

/// Java PrayerHandler (:51-54, :63-66, :80-83): after the effect of a prayer whose
/// `isChangingPlayer()` (handled, a selection applied, or removed),
/// `gameState.updatePlayerMarkings()` -- the server's part, raised on the game.
pub fn update_player_markings_if_changing(game: &mut Game, prayer_name: &str) {
    let changing = match game.rules {
        ffb_model::enums::Rules::Bb2020 => ffb_model::inducement::bb2020::prayer::Prayer::for_enum_name(prayer_name)
            .is_some_and(|p| p.is_changing_player()),
        ffb_model::enums::Rules::Bb2016 => false,
        _ => ffb_model::inducement::bb2025::prayer::Prayer::for_enum_name(prayer_name)
            .is_some_and(|p| p.is_changing_player()),
    };
    if changing {
        game.player_markings_update_pending = true;
    }
}

pub trait PrayerHandler: Send + Sync {
    /// Java: handledPrayer() — the prayer this handler is responsible for (by name).
    fn handled_prayer_name(&self) -> &'static str;

    /// Java: animationType() — the animation to play when this prayer is activated.
    fn animation_type(&self) -> AnimationType;

    /// Java: getName() — class simple name.
    fn get_name(&self) -> &'static str;

    /// Java: handles(Prayer) — true if this handler processes the given prayer.
    fn handles_prayer(&self, prayer_name: &str) -> bool {
        prayer_name == self.handled_prayer_name()
    }

    /// Java: initEffect(GameState, Team) — apply the prayer effect.
    /// Returns true if the effect was fully applied (no dialog needed).
    fn init_effect(&self, prayer_state: &mut PrayerState, game: &mut Game, rng: &mut GameRng, team_id: &str) -> bool;

    /// Java: removeEffectInternal(GameState, Team) — reverse the prayer effect.
    fn remove_effect_internal(&self, prayer_state: &mut PrayerState, game: &mut Game, team_id: &str);

    /// Java: removeEffect(GameState, Team) — called from driver; delegates to removeEffectInternal.
    fn remove_effect(&self, prayer_state: &mut PrayerState, game: &mut Game, team_id: &str) {
        self.remove_effect_internal(prayer_state, game, team_id);
    }

    /// Java: applySelection(Game, PrayerDialogSelection) — called after the coach dialog with the
    /// CHOSEN PLAYER's id. Default: no-op (only dialog-based handlers override this).
    fn apply_selection(&self, _prayer_state: &mut PrayerState, _game: &mut Game, _player_id: &str) {}

    /// Java: `SelectPlayerPrayerHandler.choiceMode()` — the `PlayerChoiceMode` its
    /// `DialogPlayerChoiceParameter` carries. `None` for handlers that show no dialog
    /// (`RandomSelectionPrayerHandler` and the plain `PrayerHandler` subclasses).
    fn dialog_choice_mode(&self) -> Option<&'static str> { None }

    /// Java: `IntensiveTrainingHandler.createDialog` -> `DialogSelectSkillParameter(playerId,
    /// skills, INTENSIVE_TRAINING)` — a SKILL dialog for one already-chosen player, as opposed to
    /// the PLAYER dialog `dialog_choice_mode` describes. `None` for every other handler.
    fn skill_dialog(&self, _game: &Game) -> Option<(String, Vec<ffb_model::enums::SkillId>)> { None }

    /// Java: `applySelection(Game, PrayerDialogSelection)` for the skill-dialog handlers, where the
    /// selection carries a skill as well as the player. Default: no-op.
    fn apply_skill_selection(&self, _prayer_state: &mut PrayerState, _game: &mut Game, _player_id: &str, _skill_id: ffb_model::enums::SkillId) {}

    /// Java: `DialogPrayerHandler.initEffect` -> `selector().eligiblePlayers(...)` — the players the
    /// dialog offers. Only meaningful when `dialog_choice_mode()` is `Some`.
    fn eligible_dialog_players(&self, _game: &Game, _team_id: &str) -> Vec<String> { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_game() -> Game {
        use ffb_model::enums::Rules;
        use crate::step::framework::test_team;
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    struct TestPrayerHandler;
    impl PrayerHandler for TestPrayerHandler {
        fn handled_prayer_name(&self) -> &'static str { "FOULING_FRENZY" }
        fn animation_type(&self) -> AnimationType { AnimationType::PRAYER_FOULING_FRENZY }
        fn get_name(&self) -> &'static str { "TestPrayerHandler" }
        fn init_effect(&self, _: &mut PrayerState, _: &mut Game, _: &mut GameRng, _: &str) -> bool { true }
        fn remove_effect_internal(&self, _: &mut PrayerState, _: &mut Game, _: &str) {}
    }

    #[test]
    fn handles_prayer_matches_by_name() {
        let h = TestPrayerHandler;
        assert!(h.handles_prayer("FOULING_FRENZY"));
        assert!(!h.handles_prayer("FRIENDS_WITH_THE_REF"));
    }

    #[test]
    fn default_apply_selection_is_noop() {
        let h = TestPrayerHandler;
        let mut state = PrayerState::new();
        let mut game = make_game();
        h.apply_selection(&mut state, &mut game, "team1");
    }

    #[test]
    fn get_name_returns_handler_name() {
        let h = TestPrayerHandler;
        assert_eq!(h.get_name(), "TestPrayerHandler");
    }

    // NOTE (test equalization): `handled_prayer_name_returned` and `animation_type_returned`
    // pruned - accessor tautologies of the test double itself (they assert the stub's own
    // hardcoded overrides; no production logic involved).


    #[test]
    fn remove_effect_delegates_to_internal() {
        // Create a handler whose remove_effect_internal records a call via PrayerState mutation
        struct TrackingHandler;
        impl PrayerHandler for TrackingHandler {
            fn handled_prayer_name(&self) -> &'static str { "TRACKING" }
            fn animation_type(&self) -> AnimationType { AnimationType::PRAYER_FOULING_FRENZY }
            fn get_name(&self) -> &'static str { "Tracking" }
            fn init_effect(&self, _: &mut PrayerState, _: &mut Game, _: &mut GameRng, _: &str) -> bool { false }
            fn remove_effect_internal(&self, state: &mut PrayerState, _: &mut Game, team_id: &str) {
                state.add_fouling_frenzy(team_id); // use as side-effect marker
            }
        }
        let mut state = PrayerState::new();
        let mut game = make_game();
        TrackingHandler.remove_effect(&mut state, &mut game, "home");
        assert!(state.has_fouling_frenzy("home"));
    }
}
