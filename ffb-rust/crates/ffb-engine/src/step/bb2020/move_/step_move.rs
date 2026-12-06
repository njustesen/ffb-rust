use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::UtilServerPlayerMove;
use crate::util::server_util_block::ServerUtilBlock;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.move.StepMove.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.move.StepMove` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
///
/// Physically moves the acting player one square: updates the field model,
/// increments currentMove (×2 for jumping), optionally moves the ball if carried,
/// publishes PLAYER_ENTERING_SQUARE.
///
/// Expects: COORDINATE_FROM, COORDINATE_TO, MOVE_STACK (size only) set by preceding step.
///
/// client-only: field_model.add(trackNumber) — TrackNumber animation is client-side display only.
/// client-only: SoundId assignment for DODGE/STEP — sound playback is client-only.
pub struct StepMove {
    /// Java: fCoordinateFrom
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: fCoordinateTo
    pub coordinate_to: Option<FieldCoordinate>,
    /// Java: fMoveStackSize — size of remaining move stack (0 = last step)
    pub move_stack_size: i32,
}

impl StepMove {
    pub fn new() -> Self {
        Self { coordinate_from: None, coordinate_to: None, move_stack_size: 0 }
    }
}

impl Default for StepMove {
    fn default() -> Self { Self::new() }
}

impl Step for StepMove {
    fn id(&self) -> StepId { StepId::Move }

    /// Java bb2020.move.StepMove `toJsonValue` (:141-147): COORDINATE_FROM, COORDINATE_TO,
    /// MOVE_STACK_SIZE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
        obj.insert("moveStackSize".into(), self.move_stack_size.into());
    }

    /// Java bb2020.move.StepMove `initFrom` (:150-157): COORDINATE_FROM, COORDINATE_TO,
    /// MOVE_STACK_SIZE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.coordinate_to = j.coordinate("coordinateTo");
        self.move_stack_size = j.i32("moveStackSize") as _;
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v) => { self.coordinate_to = Some(*v); true }
            StepParameter::MoveStack(v) => { self.move_stack_size = v.len() as i32; true }
            _ => false,
        }
    }
}

impl StepMove {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let Some(ref attacker_id) = game.acting_player.player_id.clone() else {
            // No acting player → NEXT_STEP (matches Java: skips body, falls to setNextAction)
            return StepOutcome::next();
        };

        // Java bb2020 StepMove: `if (!playerState.isRooted())` (bb2025: `isPinned()`, rooted or
        // chomped; the one difference between the two classes).
        let is_pinned = game.field_model.player_state(attacker_id)
            .map(|s| s.is_rooted())
            .unwrap_or(false);
        if is_pinned {
            return StepOutcome::next();
        }

        let Some(to) = self.coordinate_to else {
            return StepOutcome::next();
        };

        // Java: TrackNumber trackNumber = new TrackNumber(fCoordinateFrom, actingPlayer.getCurrentMove())
        let track_number = self.coordinate_from
            .map(|from| ffb_model::model::track_number::TrackNumber::new(from, game.acting_player.current_move));
        // Java: actingPlayer.setCurrentMove(currentMove + (jumping ? 2 : 1))
        let jump_inc = if game.acting_player.jumping { 2 } else { 1 };
        game.acting_player.current_move += jump_inc;

        // Java: possibleFreeRushes = 2 + (canMakeAnExtraGfi ? 1 : 0)
        // Java: if currentMove > movementWithModifiers + possibleFreeRushes && extraGfiOnceSkill.isPresent()
        let extra_gfi_once_skill = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_MAKE_AN_EXTRA_GFI_ONCE));
        if let Some(skill_id) = extra_gfi_once_skill {
            let possible_free_rushes = 2 + if game.acting_player.player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::CAN_MAKE_AN_EXTRA_GFI))
                .unwrap_or(false) { 1 } else { 0 };
            let movement = game.acting_player.player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.movement_with_modifiers())
                .unwrap_or(0);
            if game.acting_player.current_move > movement + possible_free_rushes {
                // Java: actingPlayer.markSkillUsed(extraGfiOnceSkill.get())
                if let Some(pid) = game.acting_player.player_id.clone() {
                    crate::step::util_server_steps::mark_skill_used(game, &pid, skill_id);
                }
                game.report_list.add(ReportSkillUse::new(
                    game.acting_player.player_id.clone(),
                    skill_id,
                    true,
                    SkillUse::RUSH_ADDITIONAL_SQUARE_ONCE,
                ));
            }
        }

        // Java: game.getFieldModel().add(trackNumber)
        if let Some(tn) = track_number {
            game.field_model.add_track_number(tn);
        }
        // Java: updatePlayerAndBallPosition(actingPlayer.getPlayer(), fCoordinateTo)
        // If player is carrying ball (not moving), move ball to new square first.
        let old_pos = game.field_model.player_coordinate(attacker_id);
        let ball_position_updated = !game.field_model.ball_moving
            && old_pos.is_some()
            && old_pos == game.field_model.ball_coordinate;
        if ball_position_updated {
            game.field_model.ball_coordinate = Some(to);
        }
        game.field_model.set_player_coordinate(attacker_id, to);
        if ball_position_updated {
            if let Some(old) = old_pos {
                let delta_x = if game.home_playing { to.x - old.x } else { old.x - to.x };
                let is_home = game.team_home.has_player(attacker_id);
                let team_result = if is_home { &mut game.game_result.home } else { &mut game.game_result.away };
                let pr = team_result.player_results.entry(attacker_id.to_string()).or_default();
                pr.rushing += delta_x;
            }
        }
        game.acting_player.goes_for_it = UtilPlayer::is_next_move_going_for_it(game);
        if self.move_stack_size == 0 {
            UtilServerPlayerMove::update_move_squares(game, false);
        }
        ServerUtilBlock::update_dice_decorations(game);
        // client-only: SoundId DODGE/STEP — sound playback is client-only

        StepOutcome::next()
            // Monolith parity: PlayerMoved fired once per square entered, right where
            // the field-model position was applied.
            .with_event(ffb_model::events::GameEvent::PlayerMoved {
                player_id: attacker_id.clone(),
                coord: to,
            })
            .publish(StepParameter::PlayerEnteringSquare(attacker_id.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepParameter;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn no_acting_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepMove::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
    }

    #[test]
    fn moves_player_to_coordinate_to() {
        let mut game = make_game();
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(6, 5);
        game.field_model.set_player_coordinate("p1", from);
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepMove::new();
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("p1"), Some(to));
    }

    #[test]
    fn publishes_player_entering_square() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepMove::new();
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        let has = out.published.iter().any(|p| matches!(p, StepParameter::PlayerEnteringSquare(id) if id == "p1"));
        assert!(has, "PlayerEnteringSquare must be published");
    }

    #[test]
    fn increments_current_move_by_one_for_non_jumping() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.current_move = 2;
        game.acting_player.jumping = false;
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepMove::new();
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.current_move, 3);
    }

    #[test]
    fn increments_current_move_by_two_for_jumping() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.current_move = 2;
        game.acting_player.jumping = true;
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepMove::new();
        step.coordinate_to = Some(FieldCoordinate::new(7, 5));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.current_move, 4);
    }

    #[test]
    fn rooted_player_does_not_move() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        let mut game = make_game();
        let from = FieldCoordinate::new(5, 5);
        game.acting_player.player_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", from);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING).change_rooted(true));
        let mut step = StepMove::new();
        step.coordinate_to = Some(FieldCoordinate::new(6, 5));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("p1"), Some(from));
    }

    #[test]
    fn ball_moves_with_carrier() {
        let mut game = make_game();
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(6, 5);
        game.acting_player.player_id = Some("p1".into());
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", from);
        game.field_model.ball_coordinate = Some(from);
        game.field_model.ball_moving = false;
        let mut step = StepMove::new();
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, Some(to));
    }

    #[test]
    fn no_coordinate_to_returns_next_step() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepMove::new();
        // No coordinate_to set
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
    }

    #[test]
    fn rushing_stat_updated_when_ball_moves_with_player_home_playing() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(7, 5);
        game.acting_player.player_id = Some("p1".into());
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", from);
        game.field_model.ball_coordinate = Some(from);
        game.field_model.ball_moving = false;
        let mut step = StepMove::new();
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        let rushing = game.game_result.home.player_results.get("p1").map(|pr| pr.rushing).unwrap_or(0);
        assert_eq!(rushing, 2); // to.x(7) - from.x(5) = 2
    }

    #[test]
    fn rushing_stat_not_updated_when_not_carrying_ball() {
        let mut game = make_game();
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(7, 5);
        game.acting_player.player_id = Some("p1".into());
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", from);
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(10, 10)); // ball elsewhere
        game.field_model.ball_moving = false;
        let mut step = StepMove::new();
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.game_result.home.player_results.get("p1").map(|pr| pr.rushing).unwrap_or(0) == 0);
    }

    #[test]
    fn extra_gfi_once_skill_used_adds_skill_use_report() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            // Burst of Speed is the one skill with canMakeAnExtraGfiOnce (Sure Feet has no property)
            starting_skills: vec![SkillWithValue::new(SkillId::BurstOfSpeed)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(6, 5);
        game.acting_player.player_id = Some("p1".into());
        // movement=6, possibleFreeRushes=2, threshold=8; set current_move=8 so after +1=9 > 8
        game.acting_player.current_move = 8;
        game.field_model.set_player_coordinate("p1", from);
        let mut step = StepMove::new();
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_USE), "ReportSkillUse(RUSH_ADDITIONAL_SQUARE_ONCE) must be added");
    }

    #[test]
    fn extra_gfi_once_not_triggered_within_free_rushes() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::BurstOfSpeed)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let from = FieldCoordinate::new(5, 5);
        let to = FieldCoordinate::new(6, 5);
        game.acting_player.player_id = Some("p1".into());
        // movement=6, possibleFreeRushes=2, threshold=8; current_move=7 -> after +1=8 which is NOT > 8
        game.acting_player.current_move = 7;
        game.field_model.set_player_coordinate("p1", from);
        let mut step = StepMove::new();
        step.coordinate_from = Some(from);
        step.coordinate_to = Some(to);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::SKILL_USE), "no report when within free rushes");
    }
}
