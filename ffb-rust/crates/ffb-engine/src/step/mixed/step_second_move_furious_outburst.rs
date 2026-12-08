/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepSecondMoveFuriousOutburst`.
///
/// Second teleport move in the Furious Outburst sequence (after the attack).
/// Needs `GOTO_LABEL_ON_END` init parameter.
///
/// Java logic (executeStep):
///   - CONTINUE by default.
///   - If `end_turn` or `end_player_action` → GOTO goto_label_on_end.
///   - If `coordinate` not set:
///     - Clear selectedStabTarget flag on previously selected player.
///     - Check `stayInEndzone` (if touching down).
///     - Compute eligible squares (up to 3 away, empty, filtered by endzone if needed).
///     - Add MoveSquares, record `with_ball`.
///   - If `coordinate` is set:
///     - Animate TRICKSTER, teleport player.
///     - If `with_ball`: move ball.
///     - → NEXT_STEP + bounceBall().
///
/// Java fields: `eligibleSquares`, `endPlayerAction`, `endTurn`, `withBall`,
///              `goToLabelOnEnd`, `coordinate`.
use std::collections::HashSet;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds, MoveSquare};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter, CatchScatterThrowInMode};
use crate::step::util_server_steps::check_touchdown;

/// Java: `StepSecondMoveFuriousOutburst` (mixed, BB2020 + BB2025).
pub struct StepSecondMoveFuriousOutburst {
    /// Java: `eligibleSquares`
    pub eligible_squares: HashSet<FieldCoordinate>,
    /// Java: `endPlayerAction`
    pub end_player_action: bool,
    /// Java: `endTurn`
    pub end_turn: bool,
    /// Java: `withBall`
    pub with_ball: bool,
    /// Java: `goToLabelOnEnd`
    pub goto_label_on_end: String,
    /// Java: `coordinate`
    pub coordinate: Option<FieldCoordinate>,
}

impl StepSecondMoveFuriousOutburst {
    pub fn new(goto_label_on_end: impl Into<String>) -> Self {
        Self {
            eligible_squares: HashSet::new(),
            end_player_action: false,
            end_turn: false,
            with_ball: false,
            goto_label_on_end: goto_label_on_end.into(),
            coordinate: None,
        }
    }

    fn bounce_ball(&self, game: &Game) -> Option<StepParameter> {
        let coord = self.coordinate?;
        if !self.with_ball && game.field_model.ball_coordinate == Some(coord) && game.field_model.ball_moving {
            Some(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))
        } else {
            None
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        if self.end_turn || self.end_player_action {
            return StepOutcome::goto(&self.goto_label_on_end);
        }

        if self.coordinate.is_none() {
            // Java: clear selectedStabTarget on the previously selected player
            let selected_id = game.field_model.target_selection_state.as_ref()
                .and_then(|ts| ts.get_selected_player_id().cloned());
            if let Some(ref sid) = selected_id {
                let old = game.field_model.player_state(sid).unwrap_or_default();
                game.field_model.set_player_state(sid, old.change_selected_stab_target(false));
            }
            // Java: stayInEndzone = UtilServerSteps.checkTouchdown — if scoring, restrict to opponent endzone
            let stay_in_endzone = check_touchdown(game);
            let opponent_endzone = if game.home_playing {
                FieldCoordinateBounds::ENDZONE_AWAY
            } else {
                FieldCoordinateBounds::ENDZONE_HOME
            };
            // Java: find adjacent coordinates within radius 3 (empty squares on pitch)
            if let Some(pid) = game.acting_player.player_id.as_deref() {
                if let Some(origin) = game.field_model.player_coordinate(pid) {
                    let adj: Vec<FieldCoordinate> = {
                        let mut v = Vec::new();
                        for dx in -3_i32..=3 {
                            for dy in -3_i32..=3 {
                                if dx == 0 && dy == 0 { continue; }
                                let c = FieldCoordinate::new(origin.x + dx, origin.y + dy);
                                if c.is_on_pitch() && game.field_model.player_at(c).is_none() {
                                    if !stay_in_endzone || opponent_endzone.is_in_bounds(c) {
                                        v.push(c);
                                    }
                                }
                            }
                        }
                        v
                    };
                    self.eligible_squares = adj.iter().cloned().collect();
                    for c in &adj {
                        game.field_model.move_squares.insert(*c, MoveSquare::new(*c, 0, 0));
                    }
                }
            }
            self.with_ball = game.acting_player.player_id.as_deref()
                .map(|pid| game.field_model.ball_coordinate == game.field_model.player_coordinate(pid))
                .unwrap_or(false);
            // Java: getResult().setNextAction(StepAction.CONTINUE) with the eligible squares
            // published as MoveSquares — the step waits for a CLIENT_FIELD_COORDINATE naming one.
            // There is NO dialog, so the wait must be carried by an explicit prompt: a bare
            // `cont()` here is the driver's stall shape and the sequence would hang.
            let squares: Vec<FieldCoordinate> = {
                let mut v: Vec<FieldCoordinate> = self.eligible_squares.iter().cloned().collect();
                v.sort_by_key(|c| (c.x, c.y));
                v
            };
            return StepOutcome::cont().with_prompt(
                ffb_model::prompts::AgentPrompt::FuriousOutburstSquare {
                    player_id: game.acting_player.player_id.clone().unwrap_or_default(),
                    squares,
                });
        }

        let coord = self.coordinate.unwrap();
        let acting_id = game.acting_player.player_id.clone();
        if let Some(ref pid) = acting_id {
            // Java :165: new Animation(TRICKSTER, player's square, coordinate, player.getId()).
            game.step_animation = Some(ffb_model::model::animation::Animation::moving(
                ffb_model::model::animation_type::AnimationType::TRICKSTER,
                game.field_model.player_coordinate(pid), Some(coord), Some(pid.clone())));
            game.field_model.set_player_coordinate(pid, coord);
            if self.with_ball {
                game.field_model.ball_coordinate = Some(coord);
            }
        }

        let mut outcome = StepOutcome::next();
        if let Some(scatter_param) = self.bounce_ball(game) {
            outcome = outcome.publish(scatter_param);
        }
        outcome
    }

}

impl Default for StepSecondMoveFuriousOutburst {
    fn default() -> Self { Self::new("") }
}

impl Step for StepSecondMoveFuriousOutburst {
    fn id(&self) -> StepId { StepId::SecondMoveFuriousOutburst }

    /// Java `toJsonValue` (StepSecondMoveFuriousOutburst.java:183-194): END_TURN,
    /// END_PLAYER_ACTION, GOTO_LABEL_ON_END, FIELD_COORDINATES (eligibleSquares), COORDINATE,
    /// WITH_BALL. Java's eligibleSquares is a hash set; Rust writes it sorted by (x, y).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        let mut squares: Vec<FieldCoordinate> = self.eligible_squares.iter().copied().collect();
        squares.sort_by_key(|c| (c.x, c.y));
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("fieldCoordinates".into(), step_json::coordinates(&squares));
        obj.insert("coordinate".into(), step_json::coordinate(self.coordinate));
        obj.insert("withBall".into(), self.with_ball.into());
    }

    /// Java `initFrom` (StepSecondMoveFuriousOutburst.java:197-211): END_PLAYER_ACTION, END_TURN,
    /// GOTO_LABEL_ON_END, FIELD_COORDINATES (replaces eligibleSquares when present), COORDINATE,
    /// WITH_BALL.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        if j.has("fieldCoordinates") {
            self.eligible_squares = j.coordinates("fieldCoordinates").into_iter().collect();
        }
        self.coordinate = j.coordinate("coordinate");
        self.with_ball = j.bool("withBall");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::FuriousOutburstSquare { coord: fo_coord } => {
                {
                    let coord = *fo_coord;
                    if self.eligible_squares.contains(&coord) {
                        self.coordinate = Some(coord);
                    }
                }
            }
            Action::EndTurn => { self.end_turn = true; }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerAction};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn json_round_trip_fields() {
        // Java StepSecondMoveFuriousOutburst.toJsonValue :185-192.
        let mut step = StepSecondMoveFuriousOutburst::new("END_SELECTING");
        step.end_turn = true;
        step.eligible_squares.insert(FieldCoordinate::new(9, 1));
        step.eligible_squares.insert(FieldCoordinate::new(2, 5));
        step.coordinate = Some(FieldCoordinate::new(9, 1));
        step.with_ball = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(false));
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endSelecting"));
        assert_eq!(obj["fieldCoordinates"], serde_json::json!([[2, 5], [9, 1]]));
        assert_eq!(obj["coordinate"], serde_json::json!([9, 1]));
        assert_eq!(obj["withBall"], serde_json::json!(true));
        // Java initFrom :200-209.
        let mut back = StepSecondMoveFuriousOutburst::new("");
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_turn);
        assert!(!back.end_player_action);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.eligible_squares, step.eligible_squares);
        assert_eq!(back.coordinate, Some(FieldCoordinate::new(9, 1)));
        assert!(back.with_ball);
    }

    fn add_player(game: &mut Game, id: &str, state: u32) {
        let pos = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(state));
        game.acting_player.set_player(id.into(), PlayerAction::Block);
    }

    #[test]
    fn no_coordinate_continues() {
        let mut step = StepSecondMoveFuriousOutburst::new("end");
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn end_turn_goes_to_label() {
        let mut step = StepSecondMoveFuriousOutburst::new("end_label");
        step.end_turn = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label, Some("end_label".into()));
    }

    #[test]
    fn coordinate_set_teleports_and_next_steps() {
        let mut step = StepSecondMoveFuriousOutburst::new("end");
        step.coordinate = Some(FieldCoordinate::new(8, 8));
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("att"), Some(FieldCoordinate::new(8, 8)));
    }

    #[test]
    fn set_parameter_accepts_expected_keys() {
        let mut step = StepSecondMoveFuriousOutburst::new("x");
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("y".into())));
        assert!(!step.set_parameter(&StepParameter::HomeTeam(false)));
    }

    #[test]
    fn no_coordinate_clears_selected_stab_target() {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        use ffb_model::enums::PlayerState;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        add_player(&mut game, "target", PS_STANDING);
        // Mark "target" as selected stab target
        let old = game.field_model.player_state("target").unwrap();
        game.field_model.set_player_state("target", old.change_selected_stab_target(true));
        assert!(game.field_model.player_state("target").unwrap().is_selected_stab_target());
        // Set TargetSelectionState with "target" selected
        let mut ts = TargetSelectionState::new("target");
        ts.select();
        game.field_model.target_selection_state = Some(ts);
        let mut step = StepSecondMoveFuriousOutburst::new("end");
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        // selectedStabTarget should be cleared
        let after = game.field_model.player_state("target").unwrap();
        assert!(!after.is_selected_stab_target());
    }
}
