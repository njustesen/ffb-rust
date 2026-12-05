/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.SwoopBehaviour, the hook of
/// the mixed StepSwoop in bb2016: the swoop itself, square by square.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::mixed::ttm::step_swoop::{StepSwoopHookState, StepSwoopState};
use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
use crate::injury::injuryType::injury_type_ttm_hit_player::InjuryTypeTTMHitPlayer;
use crate::step::framework::CatchScatterThrowInMode;
use crate::step::util_server_injury;
use crate::util::util_server_player_swoop::UtilServerPlayerSwoop;
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_FALLING};
use ffb_model::report::bb2016::report_swoop_player::ReportSwoopPlayer;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;

pub struct SwoopBehaviour;

impl SwoopBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SwoopStepModifier));
        registry.register(SkillId::Swoop, sb);
    }
}

impl Default for SwoopBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct SwoopStepModifier;

impl StepModifierTrait for SwoopStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Swoop }

    fn priority(&self) -> i32 { 0 }

    /// Java: SwoopBehaviour.handleExecuteStepHook(StepSwoop step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepSwoopHookState>().expect("StepSwoopHookState");
        hs.outcome = execute(game, rng, &mut hs.state);
        false
    }
}

use crate::skill_behaviour::bb2020::swoop_behaviour::roll_swoop_direction;

/// Java: handleExecuteStepHook. One CLIENT_SWOOP moves the swooping player one square in a
/// throw-in direction rolled against the chosen square's template; off the pitch he falls into the
/// crowd, otherwise he keeps swooping until his move reaches his MA and lands (crashing into a
/// player who is there).
fn execute(game: &mut Game, rng: &mut GameRng, state: &mut StepSwoopState) -> Option<StepOutcome> {
    // Java: Player<?> swoopingPlayer = actingPlayer.getPlayer();
    let swooping_id = game.acting_player.player_id.clone()?;
    let has_property = game.player(&swooping_id)
        .is_some_and(|p| p.has_skill_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION));
    if !has_property {
        return None;
    }
    // Java: state.coordinateFrom = fieldModel.getPlayerCoordinate(swoopingPlayer);
    let from = game.field_model.player_coordinate(&swooping_id)?;
    state.coordinate_from = Some(from);
    let target = state.coordinate_to?;
    let (player_scatter, scatter_roll) = roll_swoop_direction(game, rng, from, target);
    // Java: state.coordinateTo = UtilServerCatchScatterThrowIn.findScatterCoordinate(from, playerScatter, 1);
    let to = crate::util::util_server_catch_scatter_throw_in::UtilServerCatchScatterThrowIn::find_scatter_coordinate(
        from, player_scatter, 1);
    state.coordinate_to = Some(to);
    game.report_list.add(ReportSwoopPlayer::new(from, to, vec![player_scatter], vec![scatter_roll]));
    let mut outcome;
    if !to.is_on_pitch() {
        // Out of bounds
        game.field_model.set_player_state(&swooping_id, PlayerState::new(PS_FALLING));
        let injury_result_thrown_player = util_server_injury::handle_injury(
            game, rng, &mut InjuryTypeCrowdPush::new(), None, &swooping_id, from, None, None,
            ApothecaryMode::ThrownPlayer);
        outcome = StepOutcome::goto(&state.goto_label_on_fall_down)
            .publish(StepParameter::InjuryResult(Box::new(injury_result_thrown_player)));
        if state.thrown_player_has_ball {
            outcome = outcome
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))
                .publish(StepParameter::ThrowInCoordinate(from))
                .publish(StepParameter::EndTurn(true));
        }
        // end loop
        outcome = outcome.publish(StepParameter::ThrownPlayerCoordinate(None));
        return Some(outcome);
    }
    // Move player (Java: setSound(SoundId.SWOOP) is client-only)
    game.field_model.set_player_coordinate(&swooping_id, to);
    if state.thrown_player_has_ball {
        game.field_model.ball_coordinate = Some(to);
    }
    let current_move = game.acting_player.current_move + 1;
    game.acting_player.current_move = current_move;
    let movement = game.player(&swooping_id).map(|p| p.movement_with_modifiers()).unwrap_or(0);
    if current_move < movement {
        // Still swooping: Java sets no next action, the step waits for the next CLIENT_SWOOP.
        UtilServerPlayerSwoop::update_swoop_squares(game, &swooping_id);
        return None;
    }
    // Landing. Java: for (Player p : fieldModel.getPlayers(coordinateTo)) if (p != swoopingPlayer)
    outcome = StepOutcome::next();
    let mut in_square: Vec<String> = game.field_model.player_coordinates.iter()
        .filter(|(id, c)| **c == to && id.as_str() != swooping_id)
        .map(|(id, _)| id.clone())
        .collect();
    in_square.sort_by_key(|id| game.field_model.coordinate_arrival.get(id).copied().unwrap_or(0));
    if let Some(p) = in_square.into_iter().next() {
        // Landed on another player
        outcome = outcome.publish(StepParameter::DropThrownPlayer(true));
        let injury_result_hit_player = util_server_injury::handle_injury(
            game, rng, &mut InjuryTypeTTMHitPlayer::new(), None, &p, to, None, None, ApothecaryMode::HitPlayer);
        outcome = outcome.publish(StepParameter::InjuryResult(Box::new(injury_result_hit_player)));
        let own_team = if game.home_playing { game.team_home.has_player(&p) } else { game.team_away.has_player(&p) };
        if own_team {
            outcome = outcome.publish(StepParameter::EndTurn(true));
        }
        if state.thrown_player_has_ball {
            // Hide the ball from the play while scatters are dealt with.
            game.field_model.ball_coordinate = None;
        }
        for param in util_server_injury::drop_player_rng(game, rng, &p, true, ApothecaryMode::HitPlayer) {
            outcome = outcome.publish(param);
        }
        outcome = outcome
            .publish(StepParameter::ThrownPlayerId(state.thrown_player_id.clone()))
            .publish(StepParameter::ThrownPlayerState(state.thrown_player_state.unwrap_or_default()))
            .publish(StepParameter::ThrownPlayerHasBall(state.thrown_player_has_ball))
            .publish(StepParameter::ThrownPlayerCoordinate(Some(to)));
    }
    Some(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerAction, Rules, PS_MOVING, PS_STANDING};
    use ffb_model::model::skill_def::SkillWithValue;

    fn game_with_swooper(movement: i32, at: FieldCoordinate) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: "s".into(), name: "s".into(), nr: 1, position_id: "pos".into(),
            movement, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Swoop, value: None }],
            ..Default::default()
        });
        let mut away = test_team("away", 0);
        away.players.push(ffb_model::model::player::Player {
            id: "o".into(), name: "o".into(), nr: 2, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        });
        let mut game = Game::new(home, away, Rules::Bb2016);
        game.home_playing = true;
        game.field_model.set_player_coordinate("s", at);
        game.field_model.set_player_state("s", PlayerState::new(PS_MOVING).change_active(true));
        game.acting_player.set_player("s".into(), PlayerAction::Swoop);
        game
    }

    fn state_to(to: FieldCoordinate) -> StepSwoopState {
        StepSwoopState {
            thrown_player_id: Some("s".into()),
            thrown_player_state: Some(PlayerState::new(PS_STANDING)),
            coordinate_to: Some(to),
            goto_label_on_fall_down: "fall".into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(Rules::Bb2016);
        let name = reg.get(SkillId::Swoop).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::swoop_behaviour::"), "{name}");
    }

    /// Java bb2016 SwoopBehaviour:61-105: one square per CLIENT_SWOOP, currentMove + 1, and while
    /// currentMove < MA no next action (the step keeps waiting), a ReportSwoopPlayer per square.
    #[test]
    fn a_swoop_square_moves_one_square_and_keeps_waiting_below_the_ma() {
        let from = FieldCoordinate::new(10, 7);
        let mut game = game_with_swooper(6, from);
        game.acting_player.current_move = 2;
        let mut state = state_to(FieldCoordinate::new(14, 7));
        let out = execute(&mut game, &mut GameRng::new(3), &mut state);
        assert!(out.is_none(), "still swooping: no next action");
        assert_eq!(game.acting_player.current_move, 3);
        let at = game.field_model.player_coordinate("s").unwrap();
        assert_eq!((at.x - from.x).abs().max((at.y - from.y).abs()), 1, "one square: {at:?}");
        assert_eq!(state.coordinate_to, Some(at));
        assert_eq!(state.coordinate_from, Some(from));
        assert_eq!(game.report_list.size(), 1);
    }

    /// Java bb2016 SwoopBehaviour:106-146: the square that brings currentMove to the MA lands, NEXT_STEP.
    #[test]
    fn the_last_square_lands() {
        let mut game = game_with_swooper(6, FieldCoordinate::new(10, 7));
        game.acting_player.current_move = 5;
        let mut state = state_to(FieldCoordinate::new(14, 7));
        let out = execute(&mut game, &mut GameRng::new(3), &mut state).expect("landed");
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))));
    }

    /// Java bb2016 SwoopBehaviour:108-139: landing on an opponent drops him (TTM hit player
    /// injury) and publishes DROP_THROWN_PLAYER and THROWN_PLAYER_COORDINATE; not one's own
    /// player, so no END_TURN.
    #[test]
    fn landing_on_a_player_crashes() {
        let from = FieldCoordinate::new(10, 7);
        let mut game = game_with_swooper(6, from);
        game.acting_player.current_move = 5;
        // Find where the die sends him, then put the opponent there.
        let mut probe = game_with_swooper(6, from);
        probe.acting_player.current_move = 5;
        let mut ps = state_to(FieldCoordinate::new(14, 7));
        execute(&mut probe, &mut GameRng::new(3), &mut ps);
        let landing = ps.coordinate_to.unwrap();
        game.field_model.set_player_coordinate("o", landing);
        game.field_model.set_player_state("o", PlayerState::new(PS_STANDING));
        let mut state = state_to(FieldCoordinate::new(14, 7));
        let out = execute(&mut game, &mut GameRng::new(3), &mut state).expect("landed");
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(Some(c)) if *c == landing)));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    /// Java bb2016 SwoopBehaviour:79-93: off the pitch the swooper falls (crowd push injury from
    /// the square he left) and the step goes to the fall-down label.
    #[test]
    fn off_the_pitch_falls_into_the_crowd() {
        // On the sideline with every template direction pointing out: target north of row 0.
        let from = FieldCoordinate::new(10, 0);
        let mut game = game_with_swooper(6, from);
        let mut state = state_to(FieldCoordinate::new(10, -1));
        let out = execute(&mut game, &mut GameRng::new(3), &mut state).expect("fell");
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(game.field_model.player_state("s").unwrap().base(), PS_FALLING);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }
}
