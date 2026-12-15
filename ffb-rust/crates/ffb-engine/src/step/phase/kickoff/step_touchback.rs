/// 1:1 translation of com.fumbbl.ffb.server.step.phase.kickoff.StepTouchback.
///
/// Expects stepParameter TOUCHBACK to be set by a preceding step.
///
/// When touchback is true: waits for CLIENT_TOUCHBACK (Action::Touchback), then places the
/// ball at the chosen player's coordinate. Also sets TurnMode::KICKOFF after placement
/// (Java StepTouchback.java:123 — NOT REGULAR; the following CATCH_SCATTER_THROW_IN needs the
/// KICKOFF turn mode so a bouncing ball uses the receiving-half scatter bounds).
///
/// Sets stepParameter CATCH_SCATTER_THROW_IN_MODE when a player without PREVENT_HOLD_BALL
/// receives the ball at a position with tackle zones.
use ffb_model::enums::TurnMode;
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;
use ffb_model::prompts::AgentPrompt;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepId, StepOutcome, StepParameter};

pub struct StepTouchback {
    /// Java: fTouchback — whether a touchback was triggered.
    touchback: bool,
    /// Java: fTouchbackCoordinate — the coordinate chosen by the coach (None until chosen).
    touchback_coordinate: Option<FieldCoordinate>,
}

impl StepTouchback {
    pub fn new() -> Self {
        Self { touchback: false, touchback_coordinate: None }
    }
}

impl Default for StepTouchback {
    fn default() -> Self { Self::new() }
}

impl Step for StepTouchback {
    fn id(&self) -> StepId { StepId::Touchback }

    /// Java `toJsonValue` (:137-142): TOUCHBACK, TOUCHBACK_COORDINATE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("touchback".into(), self.touchback.into());
        obj.insert("touchbackCoordinate".into(), crate::step::step_json::coordinate(self.touchback_coordinate));
    }

    /// Java `initFrom` (:144-150): TOUCHBACK, TOUCHBACK_COORDINATE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.touchback = j.bool("touchback");
        self.touchback_coordinate = j.coordinate("touchbackCoordinate");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: case CLIENT_TOUCHBACK: fTouchbackCoordinate = touchbackCommand.getBallCoordinate()
        // In Rust, the client sends the player_id; we resolve the coordinate from field_model.
        if let Action::Touchback { player_id } = action {
            self.touchback_coordinate = game.field_model.player_coordinate(player_id);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::Touchback(v) => {
                self.touchback = *v;
                true
            }
            _ => false,
        }
    }
}

impl StepTouchback {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: boolean doNextStep = true;
        let mut do_next_step = true;

        if self.touchback {
            if self.touchback_coordinate.is_none() {
                // Java: game.getFieldModel().setBallCoordinate(null)
                game.field_model.ball_coordinate = None;
                // Java: game.setTurnMode(TurnMode.TOUCHBACK)
                game.set_turn_mode(TurnMode::Touchback);
                // Java: game.setDialogParameter(new DialogTouchbackParameter())
                // → in Rust: build eligible-players list and return cont() with prompt
                // (show_dialog with stop_turn_timer=false is exactly game.setDialogParameter)
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::Touchback(Default::default()),
                    false,
                );
                do_next_step = false;
                let receiving_team = if game.home_playing { &game.team_away } else { &game.team_home };
                let eligible: Vec<(String, FieldCoordinate)> = receiving_team
                    .players
                    .iter()
                    .filter_map(|p| {
                        let coord = game.field_model.player_coordinate(&p.id)?;
                        if !coord.is_on_pitch() { return None; }
                        let ps = game.field_model.player_state(&p.id)?;
                        if !ps.has_tacklezones() { return None; }
                        Some((p.id.clone(), coord))
                    })
                    .collect();
                let receiving_team_id = receiving_team.id.clone();
                return StepOutcome::cont()
                    .with_event(ffb_model::events::GameEvent::Touchback { team_id: receiving_team_id })
                    .with_prompt(AgentPrompt::Touchback { eligible_players: eligible });
            } else {
                let coord = self.touchback_coordinate.unwrap();
                // Java: game.getFieldModel().setOutOfBounds(false)
                game.field_model.out_of_bounds = false;
                // Java: UtilServerDialog.hideDialog(getGameState())
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                // Java: game.getFieldModel().setBallCoordinate(fTouchbackCoordinate)
                game.field_model.ball_coordinate = Some(coord);
                // Java: Player<?> player = game.getFieldModel().getPlayer(fTouchbackCoordinate)
                // Java falls through to `game.setTurnMode(TurnMode.KICKOFF)` after this block (NOT
                // REGULAR — StepTouchback.java:123), regardless of which sub-branch ran;
                // publishParameter() is a plain statement in Java, not an early return, so it must
                // not skip the turn-mode set. Keeping KICKOFF here is essential: the following
                // CATCH_SCATTER_THROW_IN resolves the ball with the receiving-half scatter bounds
                // (StepCatchScatterThrowIn: turnMode==KICKOFF → HALF_AWAY/HOME), so a ball bouncing
                // out of the receiving half correctly touchbacks. Wrongly setting REGULAR here made
                // that step use FIELD bounds, so a Changing-Weather kickoff bounce kept bouncing
                // (necromantic seed 37: 2 extra dice, ball settled on a kicking-half player instead
                // of touching back). The turn-mode → REGULAR transition happens later (EndKickoff /
                // the receiving team's turn start), not in StepTouchback.
                // 3.2.0 `:115-123`: `(player != null) && ... ? catch : publish CATCH_KICKOFF`, so an
                // empty square publishes too. TOUCHBACK_NO_PLAYER_NO_BOUNCE (n22 e571c04ed, 04-03):
                // `if (player != null) { if (...) catch else publish }`, an empty square keeps
                // the ball where it was placed.
                let rev = game.server_revision;
                let mut publish_catch_scatter = game.field_model.player_at(coord).is_none()
                    && !rev.is_on(ffb_model::model::server_revision::sw::TOUCHBACK_NO_PLAYER_NO_BOUNCE);
                if let Some(player_id) = game.field_model.player_at(coord).cloned() {
                    // Java: PlayerState playerState = game.getFieldModel().getPlayerState(player)
                    let player_state = game.field_model.player_state(&player_id);
                    // Java: find the player object to call hasSkillProperty
                    let prevents_hold = game.team_home.players.iter()
                        .chain(game.team_away.players.iter())
                        .find(|p| p.id == player_id)
                        .map(|p| p.has_skill_property(NamedProperties::PREVENT_HOLD_BALL))
                        .unwrap_or(false);
                    let has_tz = player_state.map(|ps| ps.has_tacklezones()).unwrap_or(false);
                    if !prevents_hold && has_tz {
                        // Java: game.getFieldModel().setBallMoving(false)
                        game.field_model.ball_moving = false;
                        game.step_sound = Some(ffb_model::model::SoundId::CATCH);
                    } else {
                        // Java: publishParameter(CATCH_SCATTER_THROW_IN_MODE, CATCH_KICKOFF)
                        publish_catch_scatter = true;
                    }
                }
                // Java 3.2.0: game.setTurnMode(TurnMode.KICKOFF). n22 (e571c04ed, 04-03) sets
                // REGULAR in every edition; n168 (8f648efa4, 07-25) splits the step: the bb2025
                // copy (`bb2025/kickoff/StepTouchback.java:125`) is back to KICKOFF, the bb2016 /
                // bb2020 copy (`mixed/kickoff/StepTouchback.java:122`) keeps REGULAR.
                use ffb_model::model::server_revision::sw;
                let regular = rev.is_on(sw::TOUCHBACK_NO_PLAYER_NO_BOUNCE)
                    && !(game.rules == ffb_model::enums::Rules::Bb2025 && rev.is_on(sw::TOUCHBACK_KICKOFF_BB2025));
                game.set_turn_mode(if regular { TurnMode::Regular } else { TurnMode::Kickoff });
                if publish_catch_scatter {
                    return StepOutcome::next().publish(StepParameter::CatchScatterThrowInMode(
                        CatchScatterThrowInMode::CatchKickoff,
                    ));
                }
            }
        }

        if do_next_step {
            StepOutcome::next()
        } else {
            // Already returned cont() above
            unreachable!()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn no_touchback_returns_next_step_immediately() {
        let mut game = make_game();
        let mut step = StepTouchback::new();
        // touchback = false: no dialog needed, proceed
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn touchback_true_without_coordinate_returns_cont() {
        let mut game = make_game();
        let mut step = StepTouchback::new();
        step.set_parameter(&StepParameter::Touchback(true));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "should wait for player choice");
        // Java: game.setTurnMode(TurnMode.TOUCHBACK)
        assert_eq!(game.turn_mode, TurnMode::Touchback);
        // Java: game.getFieldModel().setBallCoordinate(null)
        assert!(game.field_model.ball_coordinate.is_none());
    }

    #[test]
    fn set_parameter_touchback_accepted() {
        let mut step = StepTouchback::new();
        assert!(step.set_parameter(&StepParameter::Touchback(true)));
        assert!(step.touchback);
    }

    #[test]
    fn set_parameter_unrecognized_returns_false() {
        let mut step = StepTouchback::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    /// Java StepTouchback.java:123 sets `TurnMode.KICKOFF` (NOT REGULAR) after placing the
    /// touchback ball, so the following CATCH_SCATTER_THROW_IN resolves the ball with the
    /// receiving-half scatter bounds (necromantic seed 37: a Changing-Weather kickoff bounce
    /// must touchback the moment it leaves the receiving half, not keep bouncing under FIELD bounds).
    #[test]
    fn touchback_with_coordinate_resolves_turn_mode_kickoff() {
        let mut game = make_game();
        let mut step = StepTouchback::new();
        step.set_parameter(&StepParameter::Touchback(true));
        // Inject a coordinate directly to simulate that the command was received
        let coord = FieldCoordinate::new(5, 8);
        step.touchback_coordinate = Some(coord);
        game.field_model.out_of_bounds = true;
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Java: game.setTurnMode(TurnMode.KICKOFF)
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        // Java: game.getFieldModel().setOutOfBounds(false)
        assert!(!game.field_model.out_of_bounds);
        // Java: game.getFieldModel().setBallCoordinate(fTouchbackCoordinate)
        assert_eq!(game.field_model.ball_coordinate, Some(coord));
    }

    /// Java: `publishParameter(CATCH_SCATTER_THROW_IN_MODE, ...)` is a plain statement,
    /// followed unconditionally by `game.setTurnMode(TurnMode.KICKOFF)` — the turn mode
    /// must still be set to KICKOFF even when the ball lands on a player without
    /// tacklezones (triggering the catch-scatter-throw-in branch instead of a catch).
    #[test]
    fn touchback_catch_scatter_branch_still_sets_turn_mode_kickoff() {
        use ffb_model::enums::{PS_PRONE, PlayerState};

        let mut game = make_game();
        let mut step = StepTouchback::new();
        step.set_parameter(&StepParameter::Touchback(true));

        let coord = FieldCoordinate::new(5, 8);
        step.touchback_coordinate = Some(coord);

        // Place a prone player (no tacklezones) at the touchback coordinate so the
        // "else" branch (publish CatchScatterThrowInMode) is taken instead of the catch.
        let mut player = ffb_model::model::player::Player::default();
        player.id = "p1".into();
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE));

        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // The catch-scatter-throw-in mode should be published...
        let published_catch_scatter = out.published.iter().any(|p| {
            matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchKickoff))
        });
        assert!(published_catch_scatter, "should publish CatchScatterThrowInMode::CatchKickoff");
        // ...but turn mode must still become KICKOFF (Java always runs this afterward).
        assert_eq!(game.turn_mode, TurnMode::Kickoff, "turn mode must be KICKOFF even on the catch-scatter branch");
    }

    fn place_on_empty_square(rules: Rules, rev: &str) -> (Game, StepOutcome) {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
        let mut step = StepTouchback::new();
        step.set_parameter(&StepParameter::Touchback(true));
        step.touchback_coordinate = Some(FieldCoordinate::new(5, 8));
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        (game, out)
    }

    fn publishes_catch_kickoff(out: &StepOutcome) -> bool {
        out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchKickoff)))
    }

    /// 3.2.0 StepTouchback.java:115-123: an empty touchback square publishes CATCH_KICKOFF (the
    /// ball bounces); n22 (e571c04ed) `if (player != null) {..}`: it stays, and the turn mode is
    /// REGULAR in bb2016 / bb2020 (mixed/kickoff/StepTouchback.java:122 from n168).
    #[test]
    fn an_empty_touchback_square_keeps_the_ball_from_the_switch_on() {
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            let (game, out) = place_on_empty_square(rules, "base");
            assert!(publishes_catch_kickoff(&out), "{rules:?} base");
            assert_eq!(game.turn_mode, TurnMode::Kickoff);
            let (game, out) = place_on_empty_square(rules, "0909");
            assert!(!publishes_catch_kickoff(&out), "{rules:?} 0909");
            let want = if rules == Rules::Bb2025 { TurnMode::Kickoff } else { TurnMode::Regular };
            assert_eq!(game.turn_mode, want, "{rules:?} 0909");
        }
    }

    /// n168 (8f648efa4, 07-25): between n22 and n168 bb2025 set REGULAR too; the bb2025 copy
    /// (bb2025/kickoff/StepTouchback.java:125) is KICKOFF again from n168 on.
    #[test]
    fn bb2025_touchback_is_kickoff_again_from_the_split_switch_on() {
        let (game, _) = place_on_empty_square(Rules::Bb2025, "e571c04ed");
        assert_eq!(game.turn_mode, TurnMode::Regular);
        let (game, _) = place_on_empty_square(Rules::Bb2025, "8f648efa4");
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }

}
