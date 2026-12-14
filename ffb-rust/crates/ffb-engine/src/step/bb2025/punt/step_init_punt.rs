use ffb_model::enums::PlayerAction;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Initializes the punt action: waits for a target coordinate or end-turn, then validates
/// that the acting player has an unused punt skill and sets up scatter parameters.
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.punt.StepInitPunt`.
pub struct StepInitPunt {
    pub goto_label_on_end: String,
    pub coordinate_to: Option<FieldCoordinate>,
    pub end_turn: bool,
    pub end_player_action: bool,
    pub punt_to_crowd: Option<bool>,
}

impl StepInitPunt {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            coordinate_to: None,
            end_turn: false,
            end_player_action: false,
            punt_to_crowd: None,
        }
    }
}

impl Step for StepInitPunt {
    fn id(&self) -> StepId { StepId::InitPunt }

    /// Java `toJsonValue` (bb2025/punt/StepInitPunt.java:192-199): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_END, COORDINATE_TO. Java does not write `puntToCrowd`.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.coordinate_to));
    }

    /// Java `initFrom` (bb2025/punt/StepInitPunt.java:202-210).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.coordinate_to = j.coordinate("coordinateTo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Upstream 55c538e13 (§U1.5 SQUIG_RAGE) :88-94 CLIENT_ACTING_PLAYER: after rolling for
        // Squig Rage the punt may be changed into a different action before choosing a direction.
        if let Action::ChangePlayerAction { player_id, player_action, .. }
            | Action::DeclarePlayer { player_id, player_action, .. } = action
        {
            use crate::step::bb2025::shared::declared_action_change::{applies, DeclaredActionChange};
            if applies(game) && DeclaredActionChange::is_requested(game, Some(player_id), Some(*player_action)) {
                return DeclaredActionChange::return_to_action_selection(game);
            }
        }
        match action {
            Action::EndTurn => { self.end_turn = true; }
            // Java CLIENT_ACTING_PLAYER :82-91: with a player id `changePlayerAction(id, action,
            // isJumping())`, without one `endPlayerAction = true`; EXECUTE_STEP.
            Action::ChangePlayerAction { player_id, player_action, jumping } => {
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT): SKIP_STEP when the action is not
                // available this turn.
                if !crate::util::turn_action_limit_service::TurnActionLimitService::allows(game, Some(player_id), Some(*player_action)) {
                    return StepOutcome::cont();
                }
                crate::step::util_server_steps::change_player_action(game, player_id, *player_action, *jumping);
            }
            Action::EndPlayerAction => { self.end_player_action = true; }
            // Java CLIENT_PUNT_TO_CROWD: `puntToCrowd = command.isPuntToCrowd()`.
            Action::PuntToCrowd { punt_to_crowd } => { self.punt_to_crowd = Some(*punt_to_crowd); }
            Action::Punt { coord } => {
                // Java: `checkCommandIsFromHomePlayer ? coord : coord.transform()` — an away
                // coach's CLIENT_FIELD_COORDINATE arrives in HIS mirrored view and the server
                // un-transforms it. The Rust agent mirrors the away coordinate exactly like
                // Java's comm (agent contract), so consuming it RAW handed StepPuntDirection a
                // foreign square — transform((19,5)) = (6,5), a 13-square diagonal whose
                // direction template panicked the throw-in mechanic (dark_elf bb2025 seeds
                // 6/7/10: `Unable to determine throwInDirection`).
                let from_home = game.acting_player.player_id.as_deref()
                    .map(|id| game.team_home.has_player(id))
                    .unwrap_or(true);
                self.coordinate_to = Some(if from_home { *coord } else { coord.transform() });
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        // Java init(): GOTO_LABEL_ON_END
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }
}

impl StepInitPunt {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let label = self.goto_label_on_end.clone();

        if self.end_turn {
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CheckForgo(true));
        }
        if self.end_player_action {
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndPlayerAction(true));
        }

        let player_action = game.acting_player.player_action;

        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::goto(&label),
        };

        // Java: UtilCards.getUnusedSkillWithProperty(actingPlayer, NamedProperties.canPunt)
        let has_punt_skill = game
            .team_home
            .player(&player_id)
            .or_else(|| game.team_away.player(&player_id))
            .map(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_PUNT).is_some())
            .unwrap_or(false);

        // Java: actingPlayer.getPlayerAction() == PlayerAction.PUNT && skill != null
        if player_action != Some(PlayerAction::Punt) || !has_punt_skill {
            return StepOutcome::goto(&label);
        }

        let player_coord = match game.field_model.player_coordinate(&player_id) {
            Some(c) => c,
            None => return StepOutcome::goto(&label),
        };

        // Determine punt-to-crowd: auto-false when not on a sideline or endzone.
        // Java: !SIDELINE_LOWER.isInBounds && !SIDELINE_UPPER.isInBounds && !ENDZONE_AWAY && !ENDZONE_HOME.
        // FieldCoordinate bounds: x in [0,25], y in [0,14]; sidelines are y==0 or y==14; endzones x==0 or x==25.
        if self.punt_to_crowd.is_none() {
            let on_boundary = player_coord.y == 0 || player_coord.y == 14
                || player_coord.x == 0 || player_coord.x == 25;
            if !on_boundary {
                self.punt_to_crowd = Some(false);
            }
        }
        if self.punt_to_crowd.is_none() {
            // Java: showDialog(new DialogPuntToCrowdParameter(), false); CONTINUE. The parity agents
            // decline (ParityRunner's PUNT_TO_CROWD case), zero draws (dark_elf bb2025 seed 1
            // i=64: the (0,13) end-zone punter).
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PuntToCrowd(Default::default()), false);
            return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::PuntToCrowd { player_id });
        }

        if self.punt_to_crowd == Some(true) {
            return StepOutcome::next()
                .publish(StepParameter::Touchback(true));
        }

        if let Some(coord) = self.coordinate_to {
            let from = player_coord;
            game.field_model.clear_move_squares();
            return StepOutcome::next()
                .publish(StepParameter::CoordinateTo(coord))
                .publish(StepParameter::CoordinateFrom(Some(from)));
        }

        // Java: findPuntSquares(playerCoordinate).map(MoveSquare::new).forEach(fieldModel::add);
        // CONTINUE — waits for CLIENT_PUNT (coordinate) or CLIENT_END_TURN. The punt targets
        // are the 4 orthogonally adjacent on-pitch squares.
        game.field_model.clear_move_squares();
        let squares = Self::find_punt_squares(player_coord);
        for c in &squares {
            game.field_model.add_move_square(ffb_model::model::move_square::MoveSquare::new(*c, 0, 0));
        }
        // Surface the wait as a prompt (a bare cont() reads as a stall to the parity
        // harness). Java's ParityRunner has NO handler for INIT_PUNT (UNHANDLED_STEP) —
        // its default injects ClientCommandEndTurn with ZERO rng draws, aborting the punt
        // (dark_elf seed 16 i=261: home8's PUNT ends home turn 8; the game plays on).
        // The Rust agent's PuntTarget arm answers EndTurn to mirror that exactly.
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::PuntTarget {
            player_id: game.acting_player.player_id.clone().unwrap_or_default(),
            squares,
        })
    }

    /// Java: `findPuntSquares(playerCoordinate)` — the 4 orthogonal neighbours in FIELD bounds.
    fn find_punt_squares(player_coord: ffb_model::types::FieldCoordinate) -> Vec<ffb_model::types::FieldCoordinate> {
        let mut coordinates = Vec::new();
        for delta in [1i32, -1] {
            for (dx, dy) in [(delta, 0), (0, delta)] {
                let c = ffb_model::types::FieldCoordinate::new(player_coord.x + dx, player_coord.y + dy);
                if (0..=25).contains(&c.x) && (0..=14).contains(&c.y) {
                    coordinates.push(c);
                }
            }
        }
        coordinates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PlayerAction};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    // Java :87-90: CLIENT_ACTING_PLAYER without a player id -> endPlayerAction, EXECUTE_STEP.
    #[test]
    fn a_deselect_ends_the_player_action() {
        let mut game = make_game();
        let mut step = StepInitPunt::new("endLabel".into());
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("endLabel"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    // 1. EndTurn command → GotoLabel + EndTurn + CheckForgo published
    #[test]
    fn end_turn_goto_label() {
        let mut game = make_game();
        let mut step = StepInitPunt::new("endLabel".into());
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("endLabel"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    // 2. PlayerAction != Punt → GotoLabel (skip)
    #[test]
    fn wrong_player_action_goto_end() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepInitPunt::new("endLabel".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    /// Regression (dark_elf seed 16 i=261): the interior-square coordinate wait must
    /// surface as an AgentPrompt::PuntTarget with the 4 orthogonal on-pitch squares —
    /// a bare Continue with no prompt stalls the parity harness (NO_PROGRESS → the game
    /// ended 9 steps early). Java: findPuntSquares(playerCoordinate) + CONTINUE; the
    /// parity agents then answer EndTurn (ParityRunner UNHANDLED_STEP: INIT_PUNT).
    #[test]
    fn seed16_punt_wait_emits_punt_target_prompt_with_orthogonal_squares() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let player = Player {
            id: "punter".into(), name: "punter".into(), nr: 1,
            position_id: "runner".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 7, strength: 3, agility: 2, passing: 3, armour: 8,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Punt)],
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("punter", FieldCoordinate::new(10, 7));
        game.acting_player.player_id = Some("punter".into());
        game.acting_player.player_action = Some(PlayerAction::Punt);

        let mut step = StepInitPunt::new("endLabel".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::PuntTarget { ref player_id, ref squares }) => {
                assert_eq!(player_id, "punter");
                let mut sq: Vec<(i32, i32)> = squares.iter().map(|c| (c.x, c.y)).collect();
                sq.sort();
                assert_eq!(sq, vec![(9, 7), (10, 6), (10, 8), (11, 7)],
                    "punt squares = the 4 orthogonal neighbours (Java findPuntSquares)");
            }
            ref other => panic!("expected PuntTarget prompt, got {other:?}"),
        }
        // The agent's EndTurn abort then routes to the end label with END_TURN published.
        let out2 = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out2.action, StepAction::GotoLabel);
        assert!(out2.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    // 3. Punt action with player off-boundary → puntToCrowd auto-false, Continue waiting for coord
    #[test]
    fn punt_action_interior_waits_for_coord() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;

        let mut game = make_game();
        // Place a player on an interior square (not on boundary)
        let player = Player {
            id: "punter".into(), name: "punter".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Punt)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        let coord = FieldCoordinate::new(12, 7); // interior
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("punter", coord);
        game.acting_player.player_id = Some("punter".into());
        game.acting_player.player_action = Some(PlayerAction::Punt);

        let mut step = StepInitPunt::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        // punt_to_crowd auto-set to false; no coord provided → Continue
        assert_eq!(out.action, StepAction::Continue);
    }

    // 4. Punt with punt_to_crowd = true → NextStep + Touchback published
    #[test]
    fn punt_to_crowd_publishes_touchback() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;

        let mut game = make_game();
        let player = Player {
            id: "punter2".into(), name: "p".into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Punt)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("punter2", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("punter2".into());
        game.acting_player.player_action = Some(PlayerAction::Punt);

        let mut step = StepInitPunt::new("end".into());
        step.punt_to_crowd = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(true))));
    }

    // 5. Punt coord provided → NextStep + CoordinateTo + CoordinateFrom published
    #[test]
    fn with_coord_publishes_coordinate_to_and_from() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;

        let mut game = make_game();
        let player = Player {
            id: "punter3".into(), name: "p".into(), nr: 3,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Punt)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        let from = FieldCoordinate::new(8, 7);
        let to = FieldCoordinate::new(9, 7);
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("punter3", from);
        game.acting_player.player_id = Some("punter3".into());
        game.acting_player.player_action = Some(PlayerAction::Punt);

        let mut step = StepInitPunt::new("end".into());
        step.punt_to_crowd = Some(false);
        step.coordinate_to = Some(to);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateTo(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(_))));
    }

    // 6. Java: `actingPlayer.getPlayerAction() == PlayerAction.PUNT && skill != null` — a player
    // with PlayerAction::Punt but WITHOUT the Punt skill (canPunt property) must fall through
    // to the goto-label branch, not be allowed to proceed with the punt.
    #[test]
    fn punt_action_without_punt_skill_goes_to_label() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;

        let mut game = make_game();
        let player = Player {
            id: "punter_noskill".into(), name: "p".into(), nr: 4,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("punter_noskill", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("punter_noskill".into());
        game.acting_player.player_action = Some(PlayerAction::Punt);

        let mut step = StepInitPunt::new("endLabel".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("endLabel"));
    }

    /// Java: a punter on a sideline / in an end zone is asked (DialogPuntToCrowdParameter); a
    /// decline goes on to the punt target squares, an accept is a touchback.
    #[test]
    fn boundary_punter_is_asked_to_punt_to_the_crowd() {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        for accept in [false, true] {
            let mut game = make_game();
            game.team_home.players.push(Player {
                id: "punter3".into(), name: "p".into(), nr: 3,
                position_id: "lineman".into(), player_type: PlayerType::Regular,
                gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
                starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Punt)],
                ..Default::default()
            });
            game.field_model.set_player_coordinate("punter3", FieldCoordinate::new(5, 0));
            game.acting_player.player_id = Some("punter3".into());
            game.acting_player.player_action = Some(PlayerAction::Punt);
            let mut step = StepInitPunt::new("end".into());
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PuntToCrowd { .. })));
            let out = step.handle_command(&Action::PuntToCrowd { punt_to_crowd: accept }, &mut game, &mut GameRng::new(0));
            if accept {
                assert!(out.published.iter().any(|p| matches!(p, StepParameter::Touchback(true))));
            } else {
                assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PuntTarget { .. })));
            }
        }
    }

    /// Java StepInitPunt.toJsonValue (:192-199) / initFrom (:202-210).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitPunt::new("END_SELECTING".into());
        step.end_turn = true;
        step.end_player_action = true;
        step.coordinate_to = Some(FieldCoordinate::new(3, 4));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["coordinateTo"], serde_json::json!([3, 4]));
        let mut back = StepInitPunt::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.coordinate_to, Some(FieldCoordinate::new(3, 4)));
    }
}
