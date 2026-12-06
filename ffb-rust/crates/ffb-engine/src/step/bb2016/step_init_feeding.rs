use ffb_model::enums::{ApothecaryMode, PlayerType};
use ffb_model::enums::{PlayerState, PS_KNOCKED_OUT, PS_RESERVE};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::report_bite_spectator::ReportBiteSpectator;
use ffb_model::util::util_box::UtilBox;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::injury::injuryType::injury_type_bitten::InjuryTypeBitten;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury;

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepInitFeeding` (BB2025).
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.shared.StepInitFeeding` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
///
/// Identical to BB2020 except no BlitzTurnState activation block.
///
/// Init: mandatory GOTO_LABEL_ON_END, FEEDING_ALLOWED.
///       optional END_PLAYER_ACTION, END_TURN.
pub struct StepInitFeeding {
    pub goto_label_on_end: Option<String>,
    pub feed_on_player_choice: Option<bool>,
    pub feeding_allowed: Option<bool>,
    pub end_player_action: bool,
    pub end_turn: bool,
}

impl StepInitFeeding {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: None,
            feed_on_player_choice: None,
            feeding_allowed: None,
            end_player_action: false,
            end_turn: false,
        }
    }
}

impl Default for StepInitFeeding {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitFeeding {
    fn id(&self) -> StepId { StepId::InitFeeding }

    /// Java `bb2016.StepInitFeeding.toJsonValue` (:197-204): GOTO_LABEL_ON_END,
    /// FEED_ON_PLAYER_CHOICE and FEEDING_ALLOWED (`Boolean`s, absent while null), END_TURN.
    /// fEndPlayerAction is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::opt_label(self.goto_label_on_end.as_deref()));
        if let Some(v) = self.feed_on_player_choice {
            obj.insert("feedOnPlayerChoice".into(), v.into());
        }
        if let Some(v) = self.feeding_allowed {
            obj.insert("feedingAllowed".into(), v.into());
        }
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (:207-215), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.opt_label("gotoLabelOnEnd");
        self.feed_on_player_choice = j.opt_bool("feedOnPlayerChoice");
        self.feeding_allowed = j.opt_bool("feedingAllowed");
        self.end_turn = j.bool("endTurn");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::SelectPlayer { player_id } = action {
            let provided = !player_id.is_empty();
            self.feed_on_player_choice = Some(provided);
            if provided {
                let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
                let acting_is_home = game.team_home.has_player(&acting_id);
                let victim_is_home = game.team_home.has_player(player_id.as_str());
                let victim_on_same_team = acting_is_home == victim_is_home;
                let can_bite = victim_on_same_team || acting_player_has_unused_property(game, &acting_id, NamedProperties::CAN_BITE_OPPONENTS);
                if can_bite {
                    if !victim_on_same_team {
                        mark_property_used(game, &acting_id, NamedProperties::CAN_BITE_OPPONENTS);
                    }
                    game.defender_id = Some(player_id.clone());
                } else {
                    self.feed_on_player_choice = None;
                }
            }
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = Some(v.clone()); true }
            StepParameter::FeedingAllowed(v) => { self.feeding_allowed = Some(*v); true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }
}

impl StepInitFeeding {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let goto_label = match &self.goto_label_on_end {
            Some(l) => l.clone(),
            None => return StepOutcome::next(),
        };

        let player_exists = game.acting_player.player_id.is_some();
        let is_blood_lusting = game.acting_player.suffering_blood_lust;
        let has_fed = game.acting_player.has_fed;

        if !player_exists || !is_blood_lusting || has_fed {
            return StepOutcome::goto(&goto_label)
                .publish(StepParameter::EndPlayerAction(self.end_player_action))
                .publish(StepParameter::EndTurn(self.end_turn));
        }

        if self.feeding_allowed == Some(false) {
            self.feed_on_player_choice = Some(false);
        }

        let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
        let player_state: Option<PlayerState> = game.field_model.player_state(&acting_id);
        let has_tackle_zones = player_state.map(|s| s.has_tacklezones()).unwrap_or(false);

        if has_tackle_zones && self.feed_on_player_choice.is_none() {
            let acting_coord = game.field_model.player_coordinate(&acting_id)
                .unwrap_or(FieldCoordinate::new(0, 0));
            let acting_team = if game.home_playing { game.team_home.clone() } else { game.team_away.clone() };

            let mut all_victims: Vec<String> = UtilPlayer::find_adjacent_players_to_feed_on(game, &acting_team, acting_coord)
                .into_iter()
                .map(|id| id.clone())
                .collect();

            if acting_player_has_unused_property(game, &acting_id, NamedProperties::CAN_BITE_OPPONENTS) {
                let opponents = find_opponents_to_feed_on(game, &acting_team, acting_coord);
                all_victims.extend(opponents);
            }

            if !all_victims.is_empty() {
                // Java: UtilServerDialog.showDialog(DialogPlayerChoiceParameter(FEED, victims,…)).
                // Emit the PlayerChoice prompt so the agent can respond; the random agent (and Java's
                // ParityRunner) DECLINE every PlayerChoice with an empty selection → no feed/bite. The
                // previous bare cont() carried no prompt, so the feed choice was resolved another way and
                // Rust bit a thrall Java never bit (vampire seed 1 i=43: an extra InjuryTypeBitten roll).
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
                //   team.getId(), PlayerChoiceMode.FEED, victimIds, null, 1, 0), false)
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(acting_team.id.clone()),
                            player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::FEED.get_name().to_string()),
                            player_ids: all_victims.clone(),
                            descriptions: vec![],
                            max_selects: 1,
                            min_selects: 0,
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::PlayerChoice {
                    eligible_players: all_victims,
                    reason: "FEED".to_string(),
                    descriptions: vec![],
                });
            } else {
                self.feed_on_player_choice = Some(false);
            }
        }

        let mut outcome = StepOutcome::next();

        if self.feed_on_player_choice == Some(true) && game.defender_id.is_some() {
            let defender_id = game.defender_id.clone().unwrap_or_default();
            let defender_coord = game.field_model.player_coordinate(&defender_id)
                .unwrap_or(FieldCoordinate::new(0, 0));
            let acting_player_obj = game.player(&acting_id).map(|p| p.id.clone());

            let mut injury_type = InjuryTypeBitten::new();
            let injury_result = handle_injury(
                game, rng, &mut injury_type,
                acting_player_obj.as_deref(), &defender_id,
                defender_coord, None, None, ApothecaryMode::Feeding,
            );

            let acting_is_home = game.team_home.has_player(&acting_id);
            let defender_is_home = game.team_home.has_player(&defender_id);
            if acting_is_home == defender_is_home {
                self.end_turn |= UtilPlayer::has_ball(game, &defender_id);
            }

            outcome = outcome.publish(StepParameter::InjuryResult(Box::new(injury_result)));
            // Java :166: dropPlayer(this, defender, ApothecaryMode.FEEDING)
            let drop_params = crate::step::util_server_injury::drop_player_rng(game, rng, &defender_id, false, ffb_model::enums::ApothecaryMode::Feeding);
            for p in drop_params { outcome = outcome.publish(p); }

            game.acting_player.suffering_blood_lust = false;
        } else {
            self.end_turn = true;

            let is_eligible = player_state.map(|s| {
                !s.is_casualty() && s.base() != PS_KNOCKED_OUT && s.base() != PS_RESERVE
            }).unwrap_or(false);

            if is_eligible {
                let player_coord = game.field_model.player_coordinate(&acting_id);
                let ball_coord = game.field_model.ball_coordinate;

                if player_coord.is_some() && player_coord == ball_coord {
                    game.field_model.ball_moving = true;
                    outcome = outcome.publish(StepParameter::CatchScatterThrowInMode(
                        CatchScatterThrowInMode::ScatterBall,
                    ));
                }

                // EDITION-SPECIFIC. The vampire that fails to feed is punished differently:
                //   bb2020/bb2025 `StepInitFeeding`: `changeConfused(true)` — it stays on the pitch.
                //   bb2016 `StepInitFeeding`:
                //       game.getFieldModel().setPlayerState(actingPlayer.getPlayer(),
                //           playerState.changeBase(PlayerState.RESERVE));
                //       UtilBox.putPlayerIntoBox(game, actingPlayer.getPlayer());
                //       getResult().addReport(new ReportBiteSpectator(actingPlayer.getPlayerId()));
                //   — it bites a spectator and leaves the pitch for the rest of the drive.
                // The bb2016 file `step/bb2016/step_init_feeding.rs` has this branch but is dead
                // code: `StepId::InitFeeding` resolves here through the driver's glob import. Rust
                // therefore left every hungry bb2016 Vampire standing where Java boxed it
                // (vampire bb2016 seed 1 i=8: Java `h00:-1,-1,Reserve` vs Rust `h00:12,7,Standing`).
                if let Some(s) = player_state {
                    game.field_model.set_player_state(&acting_id, s.change_base(PS_RESERVE));
                }
                UtilBox::put_player_into_box(game, &acting_id);
                game.report_list.add(ReportBiteSpectator::new(acting_id.clone()));
                outcome = outcome.with_event(GameEvent::BiteSpectator { player_id: acting_id.clone() });
            }
        }

        game.acting_player.has_fed = true;
        game.acting_player.has_acted = true;
        outcome
            .publish(StepParameter::EndPlayerAction(self.end_player_action))
            .publish(StepParameter::EndTurn(self.end_turn))
    }
}

fn find_opponents_to_feed_on(game: &Game, acting_team: &ffb_model::model::team::Team, coord: FieldCoordinate) -> Vec<String> {
    let mut result = Vec::new();
    for adj in game.field_model.adjacent_on_pitch(coord) {
        if let Some(id) = game.field_model.player_at(adj) {
            if acting_team.has_player(id) { continue; }
            if let Some(player) = game.player(id) {
                if player.player_type != PlayerType::Star && player.strength_with_modifiers() <= 3 {
                    result.push(id.to_string());
                }
            }
        }
    }
    result
}

fn acting_player_has_unused_property(game: &Game, acting_id: &str, property: &str) -> bool {
    game.player(acting_id)
        .map(|p| UtilCards::has_unused_skill_with_property(p, property))
        .unwrap_or(false)
}

fn mark_property_used(game: &mut Game, acting_id: &str, property: &str) {
    if let Some(player) = game.player(acting_id) {
        if let Some(skill_id) = UtilCards::get_unused_skill_with_property(player, property) {
            game.mark_skill_used(acting_id, skill_id);
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PlayerGender, PS_STANDING, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2016 StepInitFeeding.toJsonValue :197-204 (Booleans absent while null),
    /// initFrom :207-215.
    #[test]
    fn json_round_trip() {
        let mut obj = serde_json::Map::new();
        StepInitFeeding::new().json_fields(Rules::Bb2016, &mut obj);
        assert!(!obj.contains_key("feedOnPlayerChoice") && !obj.contains_key("feedingAllowed"));
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("END_FEEDING".into());
        step.feed_on_player_choice = Some(true);
        step.feeding_allowed = Some(false);
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endFeeding"));
        assert_eq!(obj["feedOnPlayerChoice"], serde_json::json!(true));
        assert_eq!(obj["feedingAllowed"], serde_json::json!(false));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        let mut back = StepInitFeeding::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.goto_label_on_end.as_deref(), Some("END_FEEDING"));
        assert_eq!(back.feed_on_player_choice, Some(true));
        assert_eq!(back.feeding_allowed, Some(false));
        assert!(back.end_turn);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, id: &str, coord: FieldCoordinate, is_home: bool) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        };
        if is_home { game.team_home.players.push(player); } else { game.team_away.players.push(player); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepInitFeeding`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::InitFeeding, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_init_feeding::"));
    }

    /// Java bb2016 StepInitFeeding: a Vampire that fails to feed bites a spectator --
    /// `changeBase(RESERVE)`, `UtilBox.putPlayerIntoBox`, `ReportBiteSpectator` -- and leaves the
    /// pitch; it is not confused (the later editions confuse it and leave it standing).
    /// vampire bb2016 seed 1 i=8.
    #[test]
    fn a_failed_feed_boxes_the_vampire_and_does_not_confuse_it() {
        use ffb_model::enums::PS_RESERVE;
        let mut game = make_game();
        game.rules = Rules::Bb2016;
        add_player(&mut game, "v1", FieldCoordinate::new(5, 5), true);
        game.home_playing = true;
        game.acting_player.player_id = Some("v1".into());
        game.acting_player.suffering_blood_lust = true;
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        // No adjacent team-mate to feed on: the failure branch.
        step.feed_on_player_choice = Some(false);
        let _ = step.start(&mut game, &mut GameRng::new(0));
        let st = game.field_model.player_state("v1").unwrap();
        assert_eq!(st.base(), PS_RESERVE);
        assert!(!st.is_confused());
    }

    #[test]
    fn set_parameter_feeding_allowed() {
        let mut step = StepInitFeeding::new();
        assert!(step.set_parameter(&StepParameter::FeedingAllowed(true)));
        assert_eq!(step.feeding_allowed, Some(true));
    }

    #[test]
    fn set_parameter_end_turn() {
        let mut step = StepInitFeeding::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(false)));
        assert!(!step.end_turn);
    }

    #[test]
    fn no_acting_player_goes_to_label() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        let mut game = make_game();
        game.acting_player.player_id = None;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn not_blood_lusting_goes_to_label() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.suffering_blood_lust = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn already_fed_goes_to_label() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.suffering_blood_lust = true;
        game.acting_player.has_fed = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn feeding_not_allowed_bites_spectator_and_ends_turn() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(false);
        let mut game = make_game();
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    /// Java writes "failed to bite anyone causing a turnover" only inside the
    /// not-casualty/not-KO/not-reserve block (vampire bb2020 seed 2: a hungry vampire KO'd by a
    /// failed dodge gets no event).
    #[test]
    fn knocked_out_vampire_gets_no_failed_to_bite_event() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(false);
        let mut game = make_game();
        add_player(&mut game, "vamp", FieldCoordinate::new(5, 5), true);
        game.field_model.set_player_state("vamp", PlayerState::new(PS_KNOCKED_OUT));
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PLAYER_EVENT),
            "a knocked-out vampire writes no failed-to-bite event");
    }

    #[test]
    fn player_event_not_added_when_feeding_succeeds() {
        // Vampire successfully feeds → no turnover player event
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        step.feed_on_player_choice = Some(true);
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        let vcoord = FieldCoordinate::new(6, 5);
        add_player(&mut game, "vamp", coord, true);
        add_player(&mut game, "thrall", vcoord, true);
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        game.defender_id = Some("thrall".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::PLAYER_EVENT),
            "no PLAYER_EVENT when vampire successfully feeds");
    }

    #[test]
    fn feed_on_player_clears_blood_lust_and_publishes_injury() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        step.feed_on_player_choice = Some(true);
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        let vcoord = FieldCoordinate::new(6, 5);
        add_player(&mut game, "vamp", coord, true);
        add_player(&mut game, "thrall", vcoord, true);
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        game.defender_id = Some("thrall".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.acting_player.suffering_blood_lust);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }

}
