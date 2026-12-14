/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.shared.StepPickMeUp`.
///
/// Handles the "Pick Me Up" skill (BB2020+/Mixed): players with this skill (on pitch, with
/// tackle zones) can stand up adjacent prone team-mates (within 3 steps) after activation.
/// The coach selects which prone players to attempt to stand up; each rolls a D6 and succeeds
/// on 5+.
///
/// Flow:
///   `start()` / first run:
///     - Skip entirely on touchdown or final turn (both turn-nrs == 8).
///     - Collect prone players within 3 steps of any Pick-Me-Up player on the opposing team.
///     - Show a dialog asking which of them to attempt.
///     - Set `first_run = false`.
///   Subsequent runs (after `CLIENT_PLAYER_CHOICE(PICK_ME_UP)` command):
///     - Roll D6 for each selected player; succeed on 5+ → change state to STANDING.
///     - If more players remain, show dialog again; else NEXT_STEP.
///
/// Java: `com.fumbbl.ffb.server.step.mixed.shared.StepPickMeUp` extends `AbstractStep`.
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::enums::{PS_STANDING, PS_PRONE};
use ffb_model::report::mixed::report_pick_me_up::ReportPickMeUp;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::util_server_steps::check_touchdown;

/// Java: `StepPickMeUp` (mixed/shared, BB2020 + BB2025).
pub struct StepPickMeUp {
    /// Java: `playerIds` — prone player IDs eligible for Pick Me Up attempts
    pub player_ids: Vec<String>,
    /// Java: `playerIdsSelected` — player IDs chosen by coach in the current dialog round
    pub player_ids_selected: Vec<String>,
    /// Java: `firstRun`
    pub first_run: bool,
}

impl StepPickMeUp {
    pub fn new() -> Self {
        Self {
            player_ids: Vec::new(),
            player_ids_selected: Vec::new(),
            first_run: true,
        }
    }

    /// Java: `interpretPickMeUp(roll)` — success on D6 >= 5
    fn interpret_pick_me_up(roll: i32) -> bool {
        roll >= 5
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Every roll of this run carries its event, on whichever outcome the run ends with: the
        // re-shown dialog (players still left, Java :103-112) as well as NEXT_STEP. BC set cert25
        // seed 1202044: a partial pick dropped its rolls' events (rust 15, java reports 16).
        let mut events: Vec<GameEvent> = vec![];
        let out = self.execute_step_inner(game, rng, &mut events);
        events.into_iter().fold(out, |o, ev| o.with_event(ev))
    }

    fn execute_step_inner(&mut self, game: &mut Game, rng: &mut GameRng, events: &mut Vec<GameEvent>) -> StepOutcome {
        if self.first_run {
            // Java: if (checkTouchdown || (turnHome==8 && turnAway==8)) → NEXT_STEP
            let last_turn = game.turn_data_home.turn_nr == 8 && game.turn_data_away.turn_nr == 8;
            if check_touchdown(game) || last_turn {
                return StepOutcome::next();
            }

            // Java: UtilServerDialog.hideDialog(getGameState())
            crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
            // Java: hideDialog; find opposing team; find pick-me-up players on pitch with tacklezones
            // For each pick-me-up player (canStandUpTeamMates): find prone team-mates within 3 steps.
            let player_ids_on_other_team: Vec<String> = {
                let team = game.inactive_team();
                team.players.iter().map(|p| p.id.clone()).collect()
            };
            let mut eligible: std::collections::HashSet<String> = std::collections::HashSet::new();
            for picker_id in &player_ids_on_other_team {
                let picker_state = game.field_model.player_state(picker_id);
                let picker_coord = game.field_model.player_coordinate(picker_id);
                let has_skill = game.player(picker_id)
                    .map(|p| p.has_skill_property(NamedProperties::CAN_STAND_UP_TEAM_MATES))
                    .unwrap_or(false);
                if let (Some(state), Some(coord)) = (picker_state, picker_coord) {
                    if !state.has_tacklezones() || !has_skill { continue; }
                    // Find prone teammates within 3 steps
                    for teammate_id in &player_ids_on_other_team {
                        if teammate_id == picker_id { continue; }
                        let tm_coord = game.field_model.player_coordinate(teammate_id);
                        let tm_state = game.field_model.player_state(teammate_id);
                        if let (Some(tc), Some(ts)) = (tm_coord, tm_state) {
                            if !tc.is_box_coordinate()
                                && ts.base() == PS_PRONE
                                && coord.distance_in_steps(tc) <= 3
                            {
                                eligible.insert(teammate_id.clone());
                            }
                        }
                    }
                }
            }
            self.player_ids = eligible.into_iter().collect();
            self.first_run = false;
        } else {
            // Java: UtilServerDialog.hideDialog(getGameState()) (runs before the roll on re-entry too)
            crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
            // Java: for each selected player: roll D6; success → STANDING; add report
            for id in self.player_ids_selected.drain(..).collect::<Vec<_>>() {
                let roll = rng.d6();
                let success = Self::interpret_pick_me_up(roll);
                if success {
                    if let Some(current_state) = game.field_model.player_state(&id) {
                        game.field_model.set_player_state(
                            &id,
                            current_state.change_base(PS_STANDING),
                        );
                    }
                }
                // Java: addReport(new ReportPickMeUp(player.getId(), roll, success))
                game.report_list.add(ReportPickMeUp::new(Some(id.clone()), roll, success));
                events.push(GameEvent::PickMeUpRoll { player_id: id, roll, success });
            }

            if self.player_ids.is_empty() {
                return StepOutcome::next();
            }
        }

        if self.player_ids.is_empty() {
            return StepOutcome::next();
        }

        // Java: showDialog(DialogPlayerChoiceParameter(team, PICK_ME_UP, playerIds, null, size, 0)).
        // Emit the PlayerChoice prompt so the agent can answer the dialog. Java's ParityRunner
        // declines every PLAYER_CHOICE dialog with an empty selection (0 dice); the Rust random
        // agent mirrors that (a non-ANIMAL_SAVAGERY AgentPrompt::PlayerChoice → the empty
        // Action::SelectPlayer{""}), which this step's handle_command routes to NEXT_STEP. Without
        // the prompt the drive STALLED (cont() with no prompt) whenever a Pick-me-up player sat
        // within 3 squares of a prone team-mate at turn-end — norse seed 13 i=8: away_01's
        // no-target blitz turnover left the home Beer Boar (Pick-me-up) beside prone home_00/01/02.
        // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(team.getId(),
        //   PICK_ME_UP, playerIds, null, playerIds.size(), 0), false) -- team = other team of the acting team
        let team_id = game.inactive_team().id.clone();
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                    team_id: Some(team_id),
                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::PICK_ME_UP.get_name().to_string()),
                    player_ids: self.player_ids.clone(),
                    descriptions: vec![],
                    max_selects: self.player_ids.len() as i32,
                    min_selects: 0,
                },
            ),
            false,
        );
        let prompt = ffb_model::prompts::AgentPrompt::PlayerChoice {
            eligible_players: self.player_ids.clone(),
            reason: "PICK_ME_UP".into(),
            descriptions: vec![],
        };
        StepOutcome::cont().with_prompt(prompt)
    }
}

impl Default for StepPickMeUp {
    fn default() -> Self { Self::new() }
}

impl Step for StepPickMeUp {
    fn id(&self) -> StepId { StepId::PickMeUp }

    /// Java `toJsonValue` (StepPickMeUp.java:132-138): PLAYER_IDS, PLAYER_IDS_SELECTED,
    /// FIRST_RUN.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("playerIds".into(), step_json::strings(Some(&self.player_ids)));
        obj.insert("playerIdsSelected".into(), step_json::strings(Some(&self.player_ids_selected)));
        obj.insert("firstRun".into(), self.first_run.into());
    }

    /// Java `initFrom` (StepPickMeUp.java:141-148): PLAYER_IDS and PLAYER_IDS_SELECTED appended
    /// (`addAll`), FIRST_RUN.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.player_ids.extend(j.strings("playerIds").unwrap_or_default());
        self.player_ids_selected.extend(j.strings("playerIdsSelected").unwrap_or_default());
        self.first_run = j.bool("firstRun");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_PLAYER_CHOICE →
        //   if selected is non-empty: playerIdsSelected += selected; playerIds -= selected
        //   else: playerIds.clear()
        //   → EXECUTE_STEP
        match action {
            Action::PlayerChoice { player_ids, mode, .. } if mode == "PICK_ME_UP" => {
                if player_ids.is_empty() {
                    // Java: ArrayTool.isProvided([]) → false → clear
                    self.player_ids.clear();
                } else {
                    self.player_ids_selected.extend(player_ids.iter().cloned());
                    self.player_ids.retain(|id| !self.player_ids_selected.contains(id));
                }
                self.execute_step(game, rng)
            }
            _ => StepOutcome::next(),
        }
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn json_round_trip_fields() {
        // Java StepPickMeUp.toJsonValue :134-136.
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["a".into()];
        step.player_ids_selected = vec!["b".into(), "c".into()];
        step.first_run = false;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["playerIds"], serde_json::json!(["a"]));
        assert_eq!(obj["playerIdsSelected"], serde_json::json!(["b", "c"]));
        assert_eq!(obj["firstRun"], serde_json::json!(false));
        // Java initFrom :144-146.
        let mut back = StepPickMeUp::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.player_ids, vec!["a"]);
        assert_eq!(back.player_ids_selected, vec!["b", "c"]);
        assert!(!back.first_run);
    }

    #[test]
    fn start_returns_next_when_no_eligible_players() {
        let mut step = StepPickMeUp::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        // No players on field → no eligible → next step
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn touchdown_condition_skips_pick_me_up() {
        // Java: checkTouchdown(gameState) is ORed with the last-turn check; a standing ball
        // carrier in the opposing end zone must short-circuit to NEXT_STEP even on turn 1.
        use ffb_model::types::FieldCoordinate;
        let mut step = StepPickMeUp::new();
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "carrier".into(),
            ..Default::default()
        });
        let ball_pos = FieldCoordinate::new(25, 7); // ENDZONE_AWAY
        game.field_model.set_player_coordinate("carrier", ball_pos);
        game.field_model.set_player_state("carrier", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        game.field_model.ball_coordinate = Some(ball_pos);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep, "touchdown condition must short-circuit to NEXT_STEP");
    }

    #[test]
    fn last_turn_skips_pick_me_up() {
        let mut step = StepPickMeUp::new();
        let mut game = make_game();
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn first_run_false_after_start() {
        let mut step = StepPickMeUp::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!step.first_run);
    }

    #[test]
    fn eligible_players_emit_player_choice_prompt_not_bare_cont() {
        // norse seed 13 i=8: a Pick-me-up player (Beer Boar) within 3 squares of a prone
        // team-mate made StepPickMeUp find an eligible player. Java shows a PICK_ME_UP dialog
        // that the harness declines (0 dice); Rust must EMIT the prompt (so the agent can decline
        // via Action::SelectPlayer{""} → NEXT_STEP) rather than return a bare cont() with no
        // prompt, which stalled the drive after a turnover.
        use ffb_model::prompts::AgentPrompt;
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["prone_mate".into()];
        step.first_run = false; // skip first-run scan; exercise the dialog branch directly
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.execute_step(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue, "must wait for the dialog response");
        assert!(
            matches!(out.prompt, Some(AgentPrompt::PlayerChoice { ref reason, .. }) if reason == "PICK_ME_UP"),
            "must emit a PICK_ME_UP PlayerChoice prompt, got {:?}", out.prompt
        );
    }

    #[test]
    fn interpret_pick_me_up_threshold() {
        assert!(!StepPickMeUp::interpret_pick_me_up(4));
        assert!(StepPickMeUp::interpret_pick_me_up(5));
        assert!(StepPickMeUp::interpret_pick_me_up(6));
    }

    #[test]
    fn player_choice_empty_clears_list() {
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["p1".into(), "p2".into()];
        step.first_run = false; // skip first-run logic
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::PlayerChoice {
                player_id: None,
                player_ids: vec![],
                mode: "PICK_ME_UP".into(),
            },
            &mut game,
            &mut rng,
        );
        assert!(step.player_ids.is_empty());
    }

    #[test]
    fn player_choice_selected_moves_to_selected_list() {
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["p1".into(), "p2".into()];
        step.first_run = false;
        let mut game = make_game();
        let mut rng = GameRng::new(42);
        // Use deterministic seed: with no players on field, after second round player_ids empty
        step.handle_command(
            &Action::PlayerChoice {
                player_id: None,
                player_ids: vec!["p1".into()],
                mode: "PICK_ME_UP".into(),
            },
            &mut game,
            &mut rng,
        );
        // p1 was selected and processed; p2 remains
        assert!(!step.player_ids.contains(&"p1".to_string()));
    }

    #[test]
    fn pick_me_up_roll_adds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["p2".into()];
        step.first_run = false;
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        // Select p2 for processing
        step.handle_command(
            &Action::PlayerChoice {
                player_id: None,
                player_ids: vec!["p2".into()],
                mode: "PICK_ME_UP".into(),
            },
            &mut game,
            &mut rng,
        );
        assert!(game.report_list.has_report(ReportId::PICK_ME_UP),
            "should add a PICK_ME_UP report for each roll");
    }

    #[test]
    fn a_partial_pick_keeps_its_roll_events_when_the_dialog_is_shown_again() {
        // Java StepPickMeUp.executeStep :95-112: the selected players roll (one report each),
        // then, with players left, the dialog is shown again. Each roll's report must have its
        // event on that outcome too (BC set cert25 seed 1202044: rust events 15, java reports 16).
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["p1".into(), "p2".into()];
        step.first_run = false;
        let mut game = make_game();
        let mut rng = GameRng::new(7);
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: None, player_ids: vec!["p1".into()], mode: "PICK_ME_UP".into() },
            &mut game,
            &mut rng,
        );
        assert_eq!(out.action, StepAction::Continue, "p2 is left: the dialog is shown again");
        let rolls = out.events.iter().filter(|e| matches!(e, GameEvent::PickMeUpRoll { .. })).count();
        assert_eq!(rolls, 1, "the roll of p1 carries its event");
    }

    #[test]
    fn pick_me_up_no_selection_no_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepPickMeUp::new();
        step.player_ids = vec!["p3".into()];
        step.first_run = false;
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        // Empty selection — clears list, no rolls
        step.handle_command(
            &Action::PlayerChoice {
                player_id: None,
                player_ids: vec![],
                mode: "PICK_ME_UP".into(),
            },
            &mut game,
            &mut rng,
        );
        assert!(!game.report_list.has_report(ReportId::PICK_ME_UP),
            "empty selection should not add any PICK_ME_UP report");
    }
}
