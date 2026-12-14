/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepInitThrowTeamMate`.
///
/// Initialises the Throw Team-Mate sequence:
/// - EndTurn / EndPlayerAction → publish + goto end label.
/// - First `ThrowTeamMate` with no target → selects the thrown player and publishes its state.
/// - Second `ThrowTeamMate` with target → sets pass coordinate.
///   (Java uses the range ruler only as a null check: NEXT when in TTM range, else wait.)
///
/// Init parameters: GOTO_LABEL_ON_END (mandatory), TARGET_COORDINATE (opt), THROWN_PLAYER_ID (opt).
use ffb_model::enums::{PlayerAction, PS_PICKED_UP};
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_mechanics::bb2016::pass_mechanic::PassMechanic as Bb2016PassMechanic;
use ffb_mechanics::pass_mechanic::PassMechanic as PassMechanicTrait;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepInitThrowTeamMate` (bb2016/ttm).
pub struct StepInitThrowTeamMate {
    /// Java: `fGotoLabelOnEnd` — init param (mandatory).
    goto_label_on_end: String,
    /// Java: `fThrownPlayerId`
    thrown_player_id: Option<String>,
    /// Java: `fTargetCoordinate`
    target_coordinate: Option<FieldCoordinate>,
    /// Java: `fEndTurn`
    end_turn: bool,
    /// Java: `fEndPlayerAction`
    end_player_action: bool,
}

impl StepInitThrowTeamMate {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            thrown_player_id: None,
            target_coordinate: None,
            end_turn: false,
            end_player_action: false,
        }
    }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        if self.end_turn {
            return StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndTurn(true));
        }
        if self.end_player_action {
            return StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndPlayerAction(true));
        }

        if let Some(thrown_id) = &self.thrown_player_id {
            if let Some(target) = self.target_coordinate {
                // Phase 2: target chosen → set pass coordinate. Java's createRangeRuler returns non-null
                // only when the target is a legal TTM distance (findPassingDistance succeeds) → NEXT_STEP;
                // else it waits (Continue). Mirror the bb2025 step's in-range gate.
                game.pass_coordinate = Some(target);
                let thrower_coord = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.field_model.player_coordinate(id));
                let in_range = Bb2016PassMechanic::new()
                    .find_passing_distance(game, thrower_coord, Some(target), true)
                    .is_some();
                if in_range {
                    return StepOutcome::next();
                }
                return StepOutcome::cont();
            } else {
                // Phase 1: player chosen — set up defender, publish parameters, and EMIT the
                // ThrowTeamMateTarget prompt so the (headless) agent supplies the target square.
                // Without this AgentPrompt bridge the step returned NEXT with no target, so
                // pass_coordinate stayed None and StepThrowTeamMate bailed at find_passing_distance →
                // the thrown player never scattered/landed (renegades/underworld bb2016). Mirror the
                // bb2025 StepInitThrowTeamMate bridge; the engine waits (Continue) for
                // Action::ThrowTeamMate{coord}. The agent (random_agent) already answers this prompt.
                let thrown_id = thrown_id.clone();
                if game.player(&thrown_id).is_some() {
                    game.defender_id = Some(thrown_id.clone());
                    let state = game.field_model.player_state(&thrown_id).unwrap_or_default();
                    let coord = game.field_model.player_coordinate(&thrown_id);

                    let has_ball = coord
                        .zip(game.field_model.ball_coordinate)
                        .map(|(pc, bc)| pc == bc && !game.field_model.ball_moving)
                        .unwrap_or(false);

                    game.field_model.set_player_state(&thrown_id, state.change_base(PS_PICKED_UP));
                    // Java bb2016 :169 UtilServerSteps.changePlayerAction(this, id, THROW_TEAM_MATE,
                    // false): the action plus its move-square refresh and dice decorations.
                    let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
                    crate::step::util_server_steps::change_player_action(game, &acting_id, PlayerAction::ThrowTeamMate, false);

                    let thrower_id = game.acting_player.player_id.clone().unwrap_or_default();
                    let mut outcome = StepOutcome::cont()
                        .with_prompt(AgentPrompt::ThrowTeamMateTarget {
                            thrower_id,
                            thrown_player_id: thrown_id.clone(),
                        })
                        .publish(StepParameter::ThrownPlayerId(Some(thrown_id)))
                        .publish(StepParameter::ThrownPlayerState(state))
                        .publish(StepParameter::OldDefenderState(state))
                        .publish(StepParameter::ThrownPlayerHasBall(has_ball));
                    if let Some(c) = coord {
                        outcome = outcome.publish(StepParameter::ThrownPlayerCoordinate(Some(c)));
                    }
                    return outcome;
                }
            }
        }
        StepOutcome::next()
    }
}

impl Default for StepInitThrowTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitThrowTeamMate {
    fn id(&self) -> StepId { StepId::InitThrowTeamMate }

    /// Java `bb2016.ttm.StepInitThrowTeamMate.toJsonValue` (:178-186): END_TURN,
    /// END_PLAYER_ACTION, THROWN_PLAYER_ID, TARGET_COORDINATE, GOTO_LABEL_ON_END.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("targetCoordinate".into(), step_json::coordinate(self.target_coordinate));
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
    }

    /// Java `initFrom` (:189-198), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.target_coordinate = j.coordinate("targetCoordinate");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::EndTurn => {
                self.end_turn = true;
                self.execute_step(game)
            }
            Action::ThrowTeamMate { player_id, coord } => {
                // Java: first call sets player_id; second call (with player already set) sets target.
                // The parity agent sends the target in the ACTING team's mirrored client frame; Java's
                // client→server path un-mirrors for the away team. Mirror the bb2025 StepInitThrowTeamMate:
                // transform the coord when away is acting, else find_passing_distance sees an off-pitch/
                // out-of-range square → phase-2 waits forever (renegades bb2016 seed2 stall on away_04's TTM).
                if self.thrown_player_id.is_some() {
                    let target = if game.home_playing { *coord } else { coord.transform() };
                    self.target_coordinate = Some(target);
                } else {
                    self.thrown_player_id = Some(player_id.clone());
                    self.target_coordinate = None;
                }
                self.execute_step(game)
            }
            // Java bb2016 StepInitThrowTeamMate CLIENT_THROW_TEAM_MATE (:101-113) as the GUI sends
            // it: with a target and a thrown player already chosen the target is taken (un-mirrored
            // for the away team); otherwise the command's thrown player is taken and the target
            // cleared.
            Action::ThrowTeamMateCommand { thrown_player_id, target_coordinate, .. } => {
                match target_coordinate {
                    Some(c) if self.thrown_player_id.is_some() => {
                        self.target_coordinate = Some(if game.home_playing { *c } else { c.transform() });
                    }
                    _ => {
                        self.thrown_player_id = thrown_player_id.clone();
                        self.target_coordinate = None;
                    }
                }
                self.execute_step(game)
            }
            // Java bb2016 StepInitThrowTeamMate CLIENT_ACTING_PLAYER (:114-123) with a player id:
            // changePlayerAction(id, action, isJumping()), then EXECUTE_STEP.
            Action::ChangePlayerAction { player_id, player_action, jumping } => {
                crate::step::util_server_steps::change_player_action(game, player_id, *player_action, *jumping);
                self.execute_step(game)
            }
            // Java CLIENT_ACTING_PLAYER with no player id: fEndPlayerAction = true, EXECUTE_STEP
            // (same mapping as the bb2025 StepInitThrowTeamMate). It was missing, so a deselect
            // while the step waited for a target fell to `next()` and skipped the end-action goto.
            Action::Acknowledge => {
                self.end_player_action = true;
                self.execute_step(game)
            }
            _ => StepOutcome::next(),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(s)          => { self.goto_label_on_end = s.clone(); true }
            StepParameter::ThrownPlayerId(Some(id))   => { self.thrown_player_id = Some(id.clone()); true }
            StepParameter::ThrownPlayerId(None)       => { self.thrown_player_id = None; true }
            StepParameter::TargetCoordinate(c)        => { self.target_coordinate = Some(*c); true }
            StepParameter::EndTurn(v)                 => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v)         => { self.end_player_action = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2016 StepInitThrowTeamMate.toJsonValue :178-186, initFrom :189-198.
    #[test]
    fn json_round_trip() {
        let mut step = StepInitThrowTeamMate::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.thrown_player_id = Some("t".into());
        step.target_coordinate = Some(FieldCoordinate::new(10, 4));
        step.goto_label_on_end = "END_THROW_TEAM_MATE".into();
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["targetCoordinate"], serde_json::json!([10, 4]));
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endThrowTeamMate"));
        let mut back = StepInitThrowTeamMate::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t"));
        assert_eq!(back.target_coordinate, Some(FieldCoordinate::new(10, 4)));
        assert_eq!(back.goto_label_on_end, "END_THROW_TEAM_MATE");
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player(game: &mut Game, id: &str) {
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
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(PS_STANDING));
    }

    #[test]
    fn end_turn_publishes_and_gotos_label() {
        let mut step = StepInitThrowTeamMate::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::EndTurn(true));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::GotoLabel));
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn a_deselect_while_waiting_for_the_target_ends_the_player_action() {
        // Java CLIENT_ACTING_PLAYER(null) -> fEndPlayerAction -> END_PLAYER_ACTION + goto label.
        let mut step = StepInitThrowTeamMate::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let outcome = step.handle_command(&Action::Acknowledge, &mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::GotoLabel));
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn selecting_player_publishes_state_and_sets_blocked() {
        let mut step = StepInitThrowTeamMate::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        // Phase 1 (player selected, no target) now emits the ThrowTeamMateTarget prompt and WAITS.
        assert!(matches!(outcome.action, StepAction::Continue));
        assert!(matches!(outcome.prompt, Some(ffb_model::prompts::AgentPrompt::ThrowTeamMateTarget { .. })));
        let has_state = outcome.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerState(_)));
        assert!(has_state);
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), PS_PICKED_UP);
    }

    #[test]
    fn selecting_player_sets_defender_and_action() {
        let mut step = StepInitThrowTeamMate::new();
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
        let mut game = make_game();
        add_player(&mut game, "p1");
        add_player(&mut game, "thrower");
        // The step runs inside the thrower's activation (Java :169 reads actingPlayer.getPlayerId()).
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMateMove);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert_eq!(game.defender_id.as_deref(), Some("p1"));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::ThrowTeamMate));
    }

    /// Java bb2016 :169 picks through UtilServerSteps.changePlayerAction(this, id,
    /// THROW_TEAM_MATE, false), whose updateMoveSquares clears the THROW_TEAM_MATE_MOVE squares
    /// (THROW_TEAM_MATE is no moving action). Rust set the action field alone.
    #[test]
    fn the_pick_changes_the_action_through_change_player_action() {
        let mut step = StepInitThrowTeamMate::new();
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
        let mut game = make_game();
        add_player(&mut game, "p1");
        add_player(&mut game, "thrower");
        game.field_model.set_player_coordinate("thrower", FieldCoordinate::new(4, 5));
        game.field_model.set_player_state("thrower", ffb_model::enums::PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = true;
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMateMove);
        crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(&mut game, false);
        assert!(!game.field_model.move_squares.is_empty(), "the move action shows its squares");
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::ThrowTeamMate));
        assert!(game.field_model.move_squares.is_empty());
    }

    #[test]
    fn throw_action_command_selects_player() {
        let mut step = StepInitThrowTeamMate::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut rng = GameRng::new(0);
        let outcome = step.handle_command(
            &Action::ThrowTeamMate { player_id: "p1".into(), coord: FieldCoordinate::new(10, 7) },
            &mut game, &mut rng,
        );
        // First ThrowTeamMate command selects the player (phase 1) → emits the target prompt + waits.
        assert!(matches!(outcome.action, StepAction::Continue));
        assert!(matches!(outcome.prompt, Some(ffb_model::prompts::AgentPrompt::ThrowTeamMateTarget { .. })));
        assert_eq!(game.defender_id.as_deref(), Some("p1"));
    }

    /// Phase 2: when the AWAY team is acting, the agent's mirrored target coord must be un-mirrored
    /// (transform) into server-canonical space before it becomes pass_coordinate — else
    /// find_passing_distance sees an out-of-range/off-pitch square and the step waits forever
    /// (renegades bb2016 seed2 stall). Home acting = no transform.
    #[test]
    fn phase2_away_target_is_transformed() {
        use ffb_model::types::FieldCoordinate;
        let coord = FieldCoordinate::new(7, 5);
        for (home_playing, expected) in [(true, coord), (false, coord.transform())] {
            let mut step = StepInitThrowTeamMate::new();
            step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into())));
            let mut game = make_game();
            add_player(&mut game, "p1");
            game.home_playing = home_playing;
            let mut rng = GameRng::new(0);
            step.handle_command(&Action::ThrowTeamMate { player_id: "p1".into(), coord }, &mut game, &mut rng);
            assert_eq!(game.pass_coordinate, Some(expected),
                "home_playing={home_playing}: target must be {} transformed", if home_playing {"NOT"} else {"IS"});
        }
    }

    /// Java bb2016 StepInitThrowTeamMate CLIENT_THROW_TEAM_MATE (:101-113) as the GUI sends it:
    /// the first command names the thrown player (target null), the second the target, which is
    /// un-mirrored for the away team (:105-106) and becomes the pass coordinate (:150-151).
    /// FUMBBL 1964239 tape commands 193-194.
    #[test]
    fn the_gui_throw_team_mate_pair_picks_then_targets() {
        let coord = FieldCoordinate::new(7, 5);
        for (home_playing, expected) in [(true, coord), (false, coord.transform())] {
            let mut step = StepInitThrowTeamMate::new();
            let mut game = make_game();
            add_player(&mut game, "p1");
            game.home_playing = home_playing;
            let mut rng = GameRng::new(0);
            let out = step.handle_command(&Action::ThrowTeamMateCommand {
                thrown_player_id: Some("p1".into()), target_coordinate: None, kicked: false,
            }, &mut game, &mut rng);
            assert!(matches!(out.action, StepAction::Continue));
            assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
            assert_eq!(game.defender_id.as_deref(), Some("p1"));
            step.handle_command(&Action::ThrowTeamMateCommand {
                thrown_player_id: None, target_coordinate: Some(coord), kicked: false,
            }, &mut game, &mut rng);
            assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
            assert_eq!(game.pass_coordinate, Some(expected));
        }
    }

    /// Java bb2016 StepInitThrowTeamMate CLIENT_ACTING_PLAYER (:114-123): a player id runs
    /// changePlayerAction(id, action, isJumping()).
    #[test]
    fn a_gui_acting_player_command_changes_the_action() {
        let mut step = StepInitThrowTeamMate::new();
        let mut game = make_game();
        add_player(&mut game, "thrower");
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMateMove);
        step.handle_command(&Action::ChangePlayerAction {
            player_id: "thrower".into(), player_action: PlayerAction::Move, jumping: false,
        }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
    }

    #[test]
    fn no_thrown_player_returns_next() {
        let mut step = StepInitThrowTeamMate::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
    }
}
