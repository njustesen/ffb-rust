/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.bb2025.StepPlaceCarriedPlayer` (after
/// 3.2.0; §U1.5 switch ILL_CARRY_YOU, as it ships at the 0909 oracle point b53c6823).
///
/// Head of the bb2025 EndPlayerAction sequence: puts the partner the carrier picked up with I'll
/// Carry You back on the pitch next to the carrier. One free square: placed there. Several: the
/// coach picks one (MoveSquares, turn mode PLACE_CARRIED_PLAYER). An occupied square chosen (no
/// free square left): the partner lands on that player as a thrown team-mate would. No free
/// square at the edge: the partner is pushed into the crowd. With the game option
/// CARRIED_PLAYER_BOUNCES_FROM_CARRIER the partner scatters from the carrier's square when the
/// carrier is down or boxed in.
///
/// Command: CLIENT_FIELD_COORDINATE.
use std::sync::Arc;
use ffb_model::enums::{ApothecaryMode, PlayerState, TurnMode, PS_PICKED_UP};
use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id::{CARRIED_PLAYER_BOUNCES_FROM_CARRIER, END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM};
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds, MoveSquare};
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::drop_player_context::SteadyFootingContext;
use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
use crate::injury::injuryType::injury_type_ttm_hit_player::InjuryTypeTTMHitPlayer;
use crate::step::bb2025::command::{DropPlayerCommand, HitPlayerTurnOverCommand};
use crate::step::framework::{DeferredCommand, Step, StepId, StepOutcome, StepParameter};
use crate::step::generator::bb2025::carried_player_scatter::CarriedPlayerScatter;
use crate::step::generator::bb2025::scatter_player::{ScatterPlayer, ScatterPlayerParams};
use crate::step::util_server_injury;
use crate::util::util_server_dialog::UtilServerDialog;
use crate::util::util_server_game::UtilServerGame;

#[derive(Default)]
pub struct StepPlaceCarriedPlayer {
    /// Java: eligibleSquares.
    pub eligible_squares: Vec<FieldCoordinate>,
    /// Java: selectedCoordinate.
    pub selected_coordinate: Option<FieldCoordinate>,
    /// Java: savedTurnMode.
    pub saved_turn_mode: Option<TurnMode>,
}

impl StepPlaceCarriedPlayer {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Step for StepPlaceCarriedPlayer {
    fn id(&self) -> StepId { StepId::PlaceCarriedPlayer }

    /// Java `toJsonValue` (0909 StepPlaceCarriedPlayer.java:300-310).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        if let Some(c) = self.selected_coordinate {
            obj.insert("fieldCoordinate".into(), step_json::coordinate(Some(c)));
        }
        obj.insert("fieldCoordinates".into(), step_json::coordinates(&self.eligible_squares));
        obj.insert("oldTurnMode".into(), self.saved_turn_mode.map(|m| m.name()).into());
    }

    /// Java `initFrom` (:312-332).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.selected_coordinate = j.coordinate("fieldCoordinate");
        if j.has("fieldCoordinates") {
            self.eligible_squares = j.coordinates("fieldCoordinates");
        }
        self.saved_turn_mode = j.opt_str("oldTurnMode").and_then(|m| TurnMode::for_name_loaded(&m));
    }

    /// Java `start` (:80-84).
    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java `handleCommand` (:86-112): CLIENT_FIELD_COORDINATE keeps the square only when it is
    /// eligible, then executeStep. (Rust agents and the server bridge send the canonical board
    /// coordinate, so the away-coach transform is done before the action reaches the step.)
    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::PlaceCarriedPlayerSquare { coord } => {
                self.selected_coordinate = if self.eligible_squares.contains(coord) { Some(*coord) } else { None };
                self.execute_step(game, rng)
            }
            _ => StepOutcome::cont(),
        }
    }
}

impl StepPlaceCarriedPlayer {
    /// Java `executeStep` (:114-177).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let Some(carried) = game.field_model.carried_player.clone() else { return StepOutcome::next() };
        if carried.get_player_id().is_empty() {
            return StepOutcome::next();
        }
        let Some(carrier_id) = game.acting_player.player_id.clone() else { return StepOutcome::next() };
        let carried_id = carried.get_player_id().to_string();
        let Some(carrier_coordinate) = carried.get_carrier_coordinate() else { return StepOutcome::next() };
        let carrier_state = game.field_model.player_state(&carrier_id).unwrap_or_default();

        if !game.acting_player.has_acted_ignoring_negative_traits(game.rules, game.server_revision)
            && (carrier_state.is_confused() || !carrier_state.is_active())
        {
            let skill = game.player(&carrier_id)
                .and_then(|p| p.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER));
            if let Some(skill) = skill {
                UtilServerGame::undo_pick_up_partner(game, skill);
            }
            return StepOutcome::next();
        }

        let bounces_from_carrier = is_option_enabled(game, CARRIED_PLAYER_BOUNCES_FROM_CARRIER);

        if self.eligible_squares.is_empty() {
            let empty_squares = Self::find_empty_squares(game, carrier_coordinate);

            if bounces_from_carrier && (!carrier_state.is_standing() || empty_squares.is_empty()) {
                let outcome = self.scatter_carried_player(game, &carried_id, carrier_coordinate, StepOutcome::next());
                return self.leave(game, &carrier_id, outcome);
            }

            if !empty_squares.is_empty() {
                self.eligible_squares.extend(empty_squares);
            } else if FieldCoordinateBounds::ENDZONE_HOME.is_in_bounds(carrier_coordinate)
                || FieldCoordinateBounds::ENDZONE_AWAY.is_in_bounds(carrier_coordinate)
                || FieldCoordinateBounds::SIDELINE_UPPER.is_in_bounds(carrier_coordinate)
                || FieldCoordinateBounds::SIDELINE_LOWER.is_in_bounds(carrier_coordinate)
            {
                let outcome = self.push_carried_player_into_crowd(game, rng, &carried_id, carrier_coordinate);
                return self.leave(game, &carrier_id, outcome);
            } else {
                self.eligible_squares.extend(Self::adjacent_in_field(carrier_coordinate));
            }
        }

        if self.eligible_squares.len() == 1 {
            let square = self.eligible_squares[0];
            return self.place_player_on_empty_square(game, &carrier_id, &carried_id, square);
        }

        if let Some(selected) = self.selected_coordinate {
            let landed_upon = game.field_model.player_at(selected).cloned();
            return match landed_upon {
                Some(other) if other != carried_id =>
                    self.place_player_on_occupied_square(game, rng, &carrier_id, &carried_id, &other, selected),
                _ => self.place_player_on_empty_square(game, &carrier_id, &carried_id, selected),
            };
        }

        self.prepare_client_data(game, &carried_id)
    }

    /// Java `fieldModel.findAdjacentCoordinates(coordinate, FieldCoordinateBounds.FIELD, 1, false)`.
    fn adjacent_in_field(c: FieldCoordinate) -> Vec<FieldCoordinate> {
        let mut out = Vec::new();
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                if dx == 0 && dy == 0 { continue; }
                let n = FieldCoordinate::new(c.x + dx, c.y + dy);
                if FieldCoordinateBounds::FIELD.is_in_bounds(n) { out.push(n); }
            }
        }
        out
    }

    /// Java `findEmptySquares` (:179-184).
    fn find_empty_squares(game: &Game, carrier_coordinate: FieldCoordinate) -> Vec<FieldCoordinate> {
        Self::adjacent_in_field(carrier_coordinate)
            .into_iter()
            .filter(|c| game.field_model.player_at(*c).is_none())
            .collect()
    }

    /// Java `prepareClientData` (:186-200).
    fn prepare_client_data(&mut self, game: &mut Game, carried_id: &str) -> StepOutcome {
        game.field_model.clear_move_squares();
        for square in &self.eligible_squares {
            game.field_model.add_move_square(MoveSquare::new(*square, 0, 0));
        }
        if game.turn_mode != TurnMode::PlaceCarriedPlayer {
            self.saved_turn_mode = Some(game.turn_mode);
            game.set_turn_mode(TurnMode::PlaceCarriedPlayer);
        }
        UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::InformationOkay(
                ffb_model::dialog::dialog_information_okay_parameter::DialogInformationOkayParameter {
                    title: Some("I'll Carry You".to_string()),
                    messages: Some(vec![Some("Select a square to place carried player.".to_string())]),
                    confirm: false,
                },
            ),
            false,
        );
        StepOutcome::cont().with_prompt(AgentPrompt::PlaceCarriedPlayer {
            player_id: carried_id.to_string(),
            squares: self.eligible_squares.clone(),
        })
    }

    /// Java `placePlayerOnEmptySquare` (:202-215).
    fn place_player_on_empty_square(&mut self, game: &mut Game, carrier_id: &str, carried_id: &str,
                                    coordinate: FieldCoordinate) -> StepOutcome {
        let carried = game.field_model.carried_player.clone().expect("carried player");
        game.field_model.set_player_coordinate(carried_id, coordinate);
        game.field_model.set_player_state(carried_id, carried.get_old_state());
        let mut outcome = StepOutcome::next();
        if carried.has_ball() {
            game.field_model.ball_coordinate = Some(coordinate);
            game.field_model.ball_moving = false;
        } else if game.field_model.ball_moving && game.field_model.ball_coordinate == Some(coordinate) {
            outcome = outcome.publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall));
        }
        self.leave(game, carrier_id, outcome)
    }

    /// Java `placePlayerOnOccupiedSquare` (:217-241).
    fn place_player_on_occupied_square(&mut self, game: &mut Game, rng: &mut GameRng, carrier_id: &str,
                                       carried_id: &str, landed_upon: &str, coordinate: FieldCoordinate) -> StepOutcome {
        let mut hit_injury = InjuryTypeTTMHitPlayer::new();
        let injury_result = util_server_injury::handle_injury(
            game, rng, &mut hit_injury, None, landed_upon, coordinate, None, None, ApothecaryMode::HitPlayer);

        let always_turn_over = is_option_enabled(game, END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM);
        let own_team = if game.home_playing {
            game.team_home.has_player(landed_upon)
        } else {
            game.team_away.has_player(landed_upon)
        };
        let mut commands: Vec<Arc<dyn DeferredCommand>> = Vec::new();
        if always_turn_over || own_team {
            commands.push(Arc::new(HitPlayerTurnOverCommand));
        }
        commands.push(Arc::new(DropPlayerCommand::new(landed_upon.to_string(), ApothecaryMode::HitPlayer, true)));

        let outcome = self.scatter_carried_player(game, carried_id, coordinate, StepOutcome::next());

        game.report_list.add(ReportPlayerEvent::new(Some(landed_upon.to_string()), Some("was hit".to_string())));
        let sfc = SteadyFootingContext::from_injury_result_with_commands(injury_result, commands);
        let outcome = outcome.then_publish(StepParameter::SteadyFootingContext(Box::new(sfc)));

        self.leave(game, carrier_id, outcome)
    }

    /// Java `pushCarriedPlayerIntoCrowd` (:243-256).
    fn push_carried_player_into_crowd(&mut self, game: &mut Game, rng: &mut GameRng, carried_id: &str,
                                      carrier_coordinate: FieldCoordinate) -> StepOutcome {
        let mut crowd_push = InjuryTypeCrowdPush::new();
        let injury_result = util_server_injury::handle_injury(
            game, rng, &mut crowd_push, None, carried_id, carrier_coordinate, None, None, ApothecaryMode::CrowdPush);
        let mut outcome = StepOutcome::next().publish(StepParameter::InjuryResult(Box::new(injury_result)));
        if game.field_model.carried_player.as_ref().map(|c| c.has_ball()).unwrap_or(false) {
            game.field_model.ball_coordinate = None;
            outcome = outcome
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))
                .publish(StepParameter::ThrowInCoordinate(carrier_coordinate));
        }
        outcome.publish(StepParameter::EndTurn(true))
    }

    /// Java `scatterCarriedPlayer` (:258-283): CarriedPlayerScatter is pushed first, then the
    /// thrown-player parameters are published (they reach its steps), then ScatterPlayer is pushed
    /// on top, then OLD_DEFENDER_STATE / IS_CARRIED_PLAYER are published (they reach ScatterPlayer's
    /// steps first). The order is kept with `then_push` / `then_publish`.
    fn scatter_carried_player(&mut self, game: &mut Game, carried_id: &str, coordinate: FieldCoordinate,
                              outcome: StepOutcome) -> StepOutcome {
        let carried = game.field_model.carried_player.clone().expect("carried player");
        let old_state = carried.get_old_state();
        let thrown_player_state: PlayerState = old_state.change_base(PS_PICKED_UP);
        let has_ball = carried.has_ball();

        game.field_model.set_player_coordinate(carried_id, coordinate);
        game.field_model.set_player_state(carried_id, old_state);

        outcome
            .then_push(CarriedPlayerScatter::build_sequence())
            .then_publish(StepParameter::ThrownPlayerCoordinate(Some(coordinate)))
            .then_publish(StepParameter::ThrownPlayerId(Some(carried_id.to_string())))
            .then_publish(StepParameter::ThrownPlayerState(thrown_player_state))
            .then_publish(StepParameter::ThrownPlayerHasBall(has_ball))
            .then_push(ScatterPlayer::build_sequence(&ScatterPlayerParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                thrown_player_id: Some(carried_id.to_string()),
                thrown_player_state: Some(thrown_player_state),
                thrown_player_has_ball: has_ball,
                thrown_player_coordinate: Some(coordinate),
                has_swoop: false,
                throw_scatter: false,
                ..Default::default()
            }))
            .then_publish(StepParameter::OldDefenderState(old_state))
            .then_publish(StepParameter::IsCarriedPlayer(true))
    }

    /// Java `leave` (:285-298).
    fn leave(&mut self, game: &mut Game, carrier_id: &str, outcome: StepOutcome) -> StepOutcome {
        UtilServerDialog::hide_dialog(game);
        game.field_model.clear_move_squares();
        if game.turn_mode == TurnMode::PlaceCarriedPlayer {
            if let Some(saved) = self.saved_turn_mode {
                game.set_turn_mode(saved);
            }
        }
        let skill = game.player(carrier_id)
            .and_then(|p| p.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER));
        if let Some(skill) = skill {
            crate::step::util_server_steps::mark_skill_used(game, carrier_id, skill);
            let name = skill.category_and_name_for(game.rules).1;
            if let Some(p) = game.player_mut(carrier_id) {
                p.remove_enhancements(name);
            }
        }
        game.field_model.carried_player = None;
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, Rules, SkillId, PS_STANDING};
    use ffb_model::model::carried_player::CarriedPlayer;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn icy(id: &str, variant: &str) -> Player {
        let mut p = Player::default();
        p.id = id.into();
        p.starting_skills.push(SkillWithValue { skill_id: SkillId::IllCarryYou, value: Some(variant.into()) });
        p
    }

    /// Grak carried Crumbleberry from (11,7) and walked to `carrier_at`.
    fn game(carrier_at: FieldCoordinate) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(icy("grak", "carrier"));
        home.players.push(icy("crumble", "carried"));
        let mut g = Game::new(home, test_team("away", 0), Rules::Bb2025);
        g.home_playing = true;
        g.field_model.set_player_coordinate("grak", FieldCoordinate::new(10, 7));
        g.field_model.set_player_state("grak", PlayerState::new(PS_STANDING).change_active(true));
        g.acting_player.set_player("grak".into(), ffb_model::enums::PlayerAction::Move);
        let standing = PlayerState::new(PS_STANDING).change_active(true);
        g.field_model.set_player_state("crumble", standing.change_base(PS_PICKED_UP));
        g.field_model.carried_player = Some(CarriedPlayer::new(
            "crumble".into(), standing, Some(FieldCoordinate::new(11, 7)), true,
            Some(FieldCoordinate::new(10, 7)), "grak".into()));
        g.acting_player.has_moved = true;
        g.field_model.set_player_coordinate("grak", carrier_at);
        g
    }

    /// executeStep :176: several free squares -> MoveSquares, PLACE_CARRIED_PLAYER, CONTINUE.
    #[test]
    fn several_free_squares_ask_for_one() {
        let mut g = game(FieldCoordinate::new(12, 8));
        g.set_turn_mode(TurnMode::Regular);
        let mut step = StepPlaceCarriedPlayer::new();
        let out = step.start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(step.eligible_squares.len(), 8);
        assert_eq!(g.turn_mode, TurnMode::PlaceCarriedPlayer);
        assert!(matches!(out.prompt, Some(AgentPrompt::PlaceCarriedPlayer { .. })));
        assert_eq!(g.field_model.move_squares.len(), 8);
    }

    /// placePlayerOnEmptySquare :202-215 + leave :285-298: the partner stands on the chosen square
    /// with the ball, the turn mode and enhancements are restored, the skill is used.
    #[test]
    fn chosen_square_places_partner_with_ball() {
        let mut g = game(FieldCoordinate::new(12, 8));
        g.set_turn_mode(TurnMode::Regular);
        g.player_mut("grak").unwrap().add_skill_enhancement("I'll Carry You", &[SkillId::Dodge]);
        let mut step = StepPlaceCarriedPlayer::new();
        step.start(&mut g, &mut GameRng::new(0));
        let target = FieldCoordinate::new(13, 9);
        let out = step.handle_command(&Action::PlaceCarriedPlayerSquare { coord: target }, &mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(g.field_model.player_coordinate("crumble"), Some(target));
        assert_eq!(g.field_model.player_state("crumble").unwrap().base(), PS_STANDING);
        assert_eq!(g.field_model.ball_coordinate, Some(target));
        assert_eq!(g.turn_mode, TurnMode::Regular);
        assert!(g.field_model.carried_player.is_none());
        assert!(g.acting_player.used_skills.contains(&SkillId::IllCarryYou));
        assert!(!g.player("grak").unwrap().has_skill(SkillId::Dodge));
    }

    /// :105 an ineligible square is ignored: the step keeps waiting.
    #[test]
    fn ineligible_square_keeps_waiting() {
        let mut g = game(FieldCoordinate::new(12, 8));
        let mut step = StepPlaceCarriedPlayer::new();
        step.start(&mut g, &mut GameRng::new(0));
        let out = step.handle_command(&Action::PlaceCarriedPlayerSquare { coord: FieldCoordinate::new(20, 2) }, &mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    /// executeStep :127-134: a carrier that has not acted and is no longer active (e.g. failed
    /// Bone Head) undoes the pick-up.
    #[test]
    fn inactive_carrier_that_has_not_acted_undoes_the_pick_up() {
        let mut g = game(FieldCoordinate::new(10, 7));
        g.acting_player.has_moved = false;
        g.field_model.set_player_state("grak", PlayerState::new(PS_STANDING));
        let out = StepPlaceCarriedPlayer::new().start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(g.field_model.player_coordinate("crumble"), Some(FieldCoordinate::new(11, 7)));
        assert!(g.field_model.carried_player.is_none());
    }

    /// :162-165 exactly one free square: placed without asking.
    #[test]
    fn single_free_square_places_directly() {
        let mut g = game(FieldCoordinate::new(1, 1));
        let adj = StepPlaceCarriedPlayer::adjacent_in_field(FieldCoordinate::new(1, 1));
        for (i, c) in adj.iter().enumerate().skip(1) {
            let id = format!("blocker{i}");
            let mut p = Player::default();
            p.id = id.clone();
            g.team_away.players.push(p);
            g.field_model.set_player_coordinate(&id, *c);
        }
        let out = StepPlaceCarriedPlayer::new().start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(g.field_model.player_coordinate("crumble"), Some(adj[0]));
    }

    /// scatterCarriedPlayer :258-283: CarriedPlayerScatter is pushed before ScatterPlayer, and
    /// IS_CARRIED_PLAYER(true) is published after both.
    #[test]
    fn scatter_orders_pushes_and_publishes() {
        let mut g = game(FieldCoordinate::new(12, 8));
        let out = StepPlaceCarriedPlayer::new()
            .scatter_carried_player(&mut g, "crumble", FieldCoordinate::new(12, 8), StepOutcome::next());
        use crate::step::framework::OrderedEffect;
        let kinds: Vec<&str> = out.ordered.iter().map(|e| match e {
            OrderedEffect::Push(s) if s[0].step_id == StepId::SteadyFooting => "carriedScatter",
            OrderedEffect::Push(_) => "scatter",
            OrderedEffect::Publish(StepParameter::IsCarriedPlayer(true)) => "isCarried",
            OrderedEffect::Publish(_) => "param",
        }).collect();
        assert_eq!(kinds, vec!["carriedScatter", "param", "param", "param", "param", "scatter", "param", "isCarried"]);
    }

    /// toJsonValue / initFrom (:300-332).
    #[test]
    fn json_round_trip() {
        let mut step = StepPlaceCarriedPlayer::new();
        step.selected_coordinate = Some(FieldCoordinate::new(3, 4));
        step.eligible_squares = vec![FieldCoordinate::new(3, 4), FieldCoordinate::new(3, 5)];
        step.saved_turn_mode = Some(TurnMode::Regular);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepPlaceCarriedPlayer::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.selected_coordinate, step.selected_coordinate);
        assert_eq!(back.eligible_squares, step.eligible_squares);
        assert_eq!(back.saved_turn_mode, Some(TurnMode::Regular));
    }
}
