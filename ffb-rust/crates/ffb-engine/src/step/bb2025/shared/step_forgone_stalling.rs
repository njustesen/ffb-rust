/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.shared.StepForgoneStalling`.
///
/// Checks and handles the Stalling rule (deliberate time-wasting near the end-zone).
/// Runs during end-of-turn when the active player may have forgone scoring.
///
/// Gates (Java `start()`):
///   1. Turn mode must be REGULAR.
///   2. `check_forgo` parameter must be true (set by INIT_FOULING via CHECK_FORGO parameter).
///   3. Game option `enableStallingCheck` must be enabled.
///   4. An active ball-carrier must exist on the field.
///   5. `StallingExtension.is_considered_stalling()` must return true.
///
/// If all gates pass, logs the event and delegates to `StallingExtension.handle_staller()`.
use ffb_model::enums::TurnMode;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use super::stalling_extension::StallingExtension;

use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;
use ffb_model::report::report_id::ReportId;

pub struct StepForgoneStalling {
    /// Java: checkForgo
    pub check_forgo: bool,
    stalling_extension: StallingExtension,
}

impl StepForgoneStalling {
    pub fn new() -> Self {
        Self { check_forgo: false, stalling_extension: StallingExtension::new() }
    }
}

impl Default for StepForgoneStalling {
    fn default() -> Self { Self::new() }
}

impl Step for StepForgoneStalling {
    fn id(&self) -> StepId { StepId::ForgoneStalling }

    /// Java `toJsonValue` (bb2025/shared/StepForgoneStalling.java:73-79): CHECK_FORGO, a primitive.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("checkForgo".into(), self.check_forgo.into());
    }

    /// Java `initFrom` (bb2025/shared/StepForgoneStalling.java:82-88).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.check_forgo = crate::step::step_json::JsonIn(obj).bool("checkForgo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            _ => false,
        }
    }
}

impl StepForgoneStalling {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: game.getTurnMode() == TurnMode.REGULAR && checkForgo &&
        //       UtilGameOption.isOptionEnabled(game, GameOptionId.ENABLE_STALLING_CHECK)
        if game.turn_mode != TurnMode::Regular
            || !self.check_forgo
            // Java UtilGameOption.isOptionEnabled: an unset option reads its factory default
            // (GameOptionFactory :268, true).
            || !ffb_model::option::util_game_option::is_option_enabled(game, "enableStallingCheck")
        {
            return StepOutcome::next();
        }

        // Java: Arrays.stream(game.getActingTeam().getPlayers())
        //   .filter(pl -> UtilPlayer.hasBall(game, pl) && game.getFieldModel().getPlayerState(pl).isActive())
        //   .findFirst()
        //   .ifPresent(player -> { if (stallingExtension.isConsideredStalling(game, player)) { ... } });
        let active_team = game.active_team().clone();
        let stalling_player_id: Option<String> = active_team.players.iter().find(|pl| {
            UtilPlayer::has_ball(game, &pl.id)
                && game.field_model.player_state(&pl.id)
                    .map(|s| s.is_active())
                    .unwrap_or(false)
        }).map(|pl| pl.id.clone());

        if let Some(player_id) = stalling_player_id {
            if self.stalling_extension.is_considered_stalling(game, &player_id) {
                // Java order: addReport(ReportPlayerEvent(id, "is stalling")) THEN handleStaller
                // (which writes ReportThrowAtStallingPlayer) — underworld_vs_renegades bb2025 s2.
                game.report_list.add(ReportPlayerEvent::new(Some(player_id.clone()), Some("is stalling".into())));
                let turn_nr = game.turn_data().turn_nr;
                // The parameter handleStaller publishes for a connecting rock:
                // STEADY_FOOTING_CONTEXT, or DROP_PLAYER_CONTEXT from
                // STEADY_FOOTING_OWN_ACTIVATION on (head StallingExtension.java:141).
                let (stalling_ev, published) =
                    self.stalling_extension.handle_staller(game, &player_id, turn_nr, rng);
                let out = StepOutcome::next()
                    .with_event(stalling_ev)
                    .with_event(GameEvent::PlayerNote { player_id, note: "is stalling".into() });
                return match published {
                    Some(param) => out.publish(param),
                    None => out,
                };
            }
        }

        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_default() {
        let mut game = make_game();
        let mut step = StepForgoneStalling::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_check_forgo_accepted() {
        let mut step = StepForgoneStalling::new();
        assert!(step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(step.check_forgo);
    }

    #[test]
    fn set_parameter_other_rejected() {
        let mut step = StepForgoneStalling::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    #[test]
    fn not_regular_turn_mode_skips() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Blitz);
        game.options.set("enableStallingCheck", "true");
        let mut step = StepForgoneStalling::new();
        step.check_forgo = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // stalling not triggered — team result remains unchanged
        assert!(!game.game_result.home.stalled);
    }

    #[test]
    fn check_forgo_false_skips() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.options.set("enableStallingCheck", "true");
        let mut step = StepForgoneStalling::new();
        step.check_forgo = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn option_disabled_skips() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        // set to false explicitly: unset reads the factory default, true
        game.options.set("enableStallingCheck", "false");
        let mut step = StepForgoneStalling::new();
        step.check_forgo = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_ball_carrier_skips_without_panic() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.options.set("enableStallingCheck", "true");
        let mut step = StepForgoneStalling::new();
        step.check_forgo = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_player_event_report_when_skipped() {
        let mut game = make_game();
        let mut step = StepForgoneStalling::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PLAYER_EVENT));
    }

    #[test]
    fn no_player_event_report_when_option_disabled() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let mut step = StepForgoneStalling::new();
        step.check_forgo = true;
        // set to false explicitly: unset reads the factory default, true
        game.options.set("enableStallingCheck", "false");
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PLAYER_EVENT));
    }

    /// Java StepForgoneStalling.toJsonValue (:73-79) / initFrom (:82-88).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepForgoneStalling::new();
        step.check_forgo = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["checkForgo"], true);
        let mut back = StepForgoneStalling::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.check_forgo);
    }
}
