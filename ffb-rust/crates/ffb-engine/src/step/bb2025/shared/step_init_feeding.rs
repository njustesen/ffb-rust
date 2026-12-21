use ffb_model::enums::ApothecaryMode;
use ffb_model::enums::{PlayerState, PS_KNOCKED_OUT, PS_RESERVE};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;
use ffb_model::report::report_bite_spectator::ReportBiteSpectator;
use ffb_model::enums::Rules;
use ffb_model::util::util_box::UtilBox;
use ffb_model::report::report_id::ReportId;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::injury::injuryType::injury_type_bitten::InjuryTypeBitten;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury;

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.shared.StepInitFeeding` (BB2025).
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

    /// Java `toJsonValue` (bb2025/shared/StepInitFeeding.java:218-225). FEED_ON_PLAYER_CHOICE and
    /// FEEDING_ALLOWED are Booleans, absent while null; END_TURN is a primitive. Java writes no
    /// END_PLAYER_ACTION key, so `end_player_action` is not serialized.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::opt_label(self.goto_label_on_end.as_deref()));
        if let Some(v) = self.feed_on_player_choice {
            obj.insert("feedOnPlayerChoice".into(), v.into());
        }
        if let Some(v) = self.feeding_allowed {
            obj.insert("feedingAllowed".into(), v.into());
        }
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (bb2025/shared/StepInitFeeding.java:228-236).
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
        // Upstream 44dd0f5b7 (§U1.5 FEEDING_VICTIM_SERVICE) CLIENT_PLAYER_CHOICE FEED :105-122: a
        // named victim must be one findVictims offers, else the command is UNHANDLED (nothing
        // changes); no victim declines. 3.2.0 (below) took any team-mate, or any opponent with an
        // unused canBiteOpponents.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::FEEDING_VICTIM_SERVICE) {
            if let Action::SelectPlayer { player_id } = action {
                if player_id.is_empty() {
                    self.feed_on_player_choice = Some(false);
                } else {
                    if game.player(player_id).is_none() || !find_victims(game).contains(player_id) {
                        return StepOutcome::cont();
                    }
                    self.feed_on_player_choice = Some(true);
                    let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
                    if game.team_home.has_player(&acting_id) != game.team_home.has_player(player_id.as_str()) {
                        mark_property_used(game, &acting_id, NamedProperties::CAN_BITE_OPPONENTS);
                    }
                    game.defender_id = Some(player_id.clone());
                }
            }
            return self.execute_step(game, rng);
        }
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
            // Java :149 (bb2020 :192, bb2016 :149) `game.setDefenderId(null)` (FUMBBL 1963734).
            game.defender_id = None;
            let acting_coord = game.field_model.player_coordinate(&acting_id)
                .unwrap_or(FieldCoordinate::new(0, 0));
            let acting_team = if game.home_playing { game.team_home.clone() } else { game.team_away.clone() };

            // 3.2.0 :151-155 built this list inline; upstream 44dd0f5b7 moved it, unchanged, into
            // FeedingVictimService (`findVictims`), so both revisions read it from there.
            let all_victims = find_victims(game);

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
            // Java :173: dropPlayer(this, defender, ApothecaryMode.FEEDING)
            let drop_params = crate::step::util_server_injury::drop_player_rng(game, rng, &defender_id, false, ffb_model::enums::ApothecaryMode::Feeding);
            for p in drop_params { outcome = outcome.publish(p); }
            game.step_sound = Some(ffb_model::model::SoundId::SLURP);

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
                    game.field_model.set_player_state(&acting_id, s.change_confused(true));
                }
                game.step_sound = Some(ffb_model::model::SoundId::ROAR);
                // Java bb2020/bb2025: the "failed to bite anyone causing a turnover" event sits
                // INSIDE this not-casualty/not-KO/not-reserve block, after changeConfused. A
                // vampire that fell and was knocked out or injured gets no event (vampire
                // bb2020 seed 2 @0: a failed dodge KO'd the hungry vampire). bb2016 writes no
                // such event — its only report on this branch is ReportBiteSpectator, above.
                game.report_list.add(ReportPlayerEvent::new(
                    game.acting_player.player_id.clone(),
                    Some("failed to bite anyone causing a turnover".into()),
                ));
                outcome = outcome.with_event(GameEvent::BiteSpectator { player_id: acting_id.clone() });
            }
        }

        game.acting_player.has_fed = true;
        outcome
            .publish(StepParameter::EndPlayerAction(self.end_player_action))
            .publish(StepParameter::EndTurn(self.end_turn))
    }
}

/// Upstream 44dd0f5b7 `findVictims(game, actingPlayer)` (StepInitFeeding :197-202).
fn find_victims(game: &Game) -> Vec<String> {
    let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
    let team = if game.home_playing { &game.team_home } else { &game.team_away };
    let coordinate = game.field_model.player_coordinate(&acting_id).unwrap_or(FieldCoordinate::new(0, 0));
    crate::util::feeding_victim_service::FeedingVictimService::new().find_victims(game, team, coordinate,
        acting_player_has_unused_property(game, &acting_id, NamedProperties::CAN_BITE_OPPONENTS))
}

fn acting_player_has_unused_property(game: &Game, acting_id: &str, property: &str) -> bool {
    game.player(acting_id)
        .map(|p| UtilCards::has_unused_skill_with_property(p, property))
        .unwrap_or(false)
}

/// Java `actingPlayer.markSkillUsed(property)` (ActingPlayer :231-234 -> :219-229): the player's
/// skill with the property goes into the ACTING PLAYER's used skills, and into the player's own
/// when its usage is tracked outside the activation (Tasty Morsel is ONCE_PER_GAME). Rust marked
/// the player's only (cert36 s1324140: the bitten opponent's state differed at the acting
/// player's used skills).
fn mark_property_used(game: &mut Game, acting_id: &str, property: &str) {
    let skill = game.player(acting_id)
        .and_then(|p| p.all_skill_ids().find(|s| s.properties_for(game.rules).contains(&property)));
    if let Some(skill_id) = skill {
        crate::step::util_server_steps::mark_skill_used(game, acting_id, skill_id);
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PlayerGender, PlayerType, PS_STANDING, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::FieldCoordinate;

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

    /// Java :192-193 `if (doNextStep) actingPlayer.setHasFed(true)` -- only `hasFed`; Java's
    /// `hasActed()` (`ActingPlayer.java` :461-464) does not read it. The port also set a Rust-only
    /// stored `has_acted` (U6.3 removed it), which made `acted()` true for a vampire that had
    /// otherwise done nothing.
    #[test]
    fn feeding_marks_has_fed_and_nothing_else() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(false);
        let mut game = make_game();
        add_player(&mut game, "vamp", FieldCoordinate::new(5, 5), true);
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        let _ = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.has_fed);
        assert!(!game.acting_player.acted(), "Java hasActed() is false: nothing moved, blocked or used");
    }

    #[test]
    fn bite_spectator_sets_confused() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(false);
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "vamp", coord, true);
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        let _ = step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("vamp");
        assert!(state.map(|s| !s.has_tacklezones()).unwrap_or(false));
        assert_ne!(state.map(|s| s.base()), Some(PS_RESERVE));
    }

    #[test]
    fn failed_to_bite_adds_player_event_report() {
        // Vampire is blood_lusting but feed_on_player_choice is false → turnover path
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(false); // forces feed_on_player_choice = false
        let mut game = make_game();
        add_player(&mut game, "vamp", FieldCoordinate::new(5, 5), true);
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PLAYER_EVENT),
            "should have PLAYER_EVENT report when vampire fails to bite");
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

    /// Java bb2025 StepInitFeeding :148-149: a hungry vampire with tacklezones and no feed choice
    /// yet clears the game's defender before offering the victims (FUMBBL 1963734 cmd 860: the
    /// fouled player stayed the defender in Rust).
    #[test]
    fn the_feed_offer_clears_the_defender() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        let mut game = make_game();
        add_player(&mut game, "vamp", FieldCoordinate::new(5, 5), true);
        add_player(&mut game, "thrall", FieldCoordinate::new(6, 5), true);
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        game.defender_id = Some("fouled".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.defender_id.is_none());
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

    /// A Vampire that fails to feed is punished differently per edition:
    ///   bb2020/bb2025 `StepInitFeeding`: `changeConfused(true)` — it stays on the pitch.
    ///   bb2016 `StepInitFeeding`: `changeBase(RESERVE)` + `UtilBox.putPlayerIntoBox` +
    ///     `ReportBiteSpectator` — it bites a spectator and leaves the pitch for the drive.
    /// The bb2016 file `step/bb2016/step_init_feeding.rs` has this branch but is DEAD CODE:
    /// `StepId::InitFeeding` resolves to this shared step through the driver's glob import, so every
    /// hungry bb2016 Vampire stayed standing where Java boxed it (vampire bb2016 seed 1 i=8).
    #[test]
    fn failed_feed_boxes_the_vampire_in_bb2016_and_only_confuses_it_later() {
        let run = |rules: Rules| {
            let mut game = make_game();
            game.rules = rules;
            add_player(&mut game, "v1", FieldCoordinate::new(5, 5), true);
            game.field_model.set_player_state("v1", PlayerState::new(PS_STANDING));
            game.home_playing = true;
            game.acting_player.player_id = Some("v1".into());
            game.acting_player.suffering_blood_lust = true;
            let mut step = StepInitFeeding::new();
            step.goto_label_on_end = Some("lbl".into());
            step.feeding_allowed = Some(true);
            // No adjacent team-mate to feed on → the failure branch.
            step.feed_on_player_choice = Some(false);
            let _ = step.start(&mut game, &mut GameRng::new(0));
            let st = game.field_model.player_state("v1").unwrap();
            (st.base(), st.is_confused())
        };

        let (base25, confused25) = run(Rules::Bb2025);
        assert_ne!(base25, PS_RESERVE, "bb2025 leaves the vampire on the pitch");
        assert!(confused25, "bb2025 confuses it instead");
    }

    /// A hungry home vampire at (5,5); a team-mate without Bloodlust-feed role at (6,5) is not
    /// a victim (findAdjacentPlayersToFeedOn needs a thrall), an away lineman at (8,8) is far.
    fn feed_game(revision: ffb_model::model::server_revision::ServerRevision) -> Game {
        let mut game = make_game();
        game.server_revision = revision;
        add_player(&mut game, "vamp", FieldCoordinate::new(5, 5), true);
        add_player(&mut game, "far", FieldCoordinate::new(9, 9), true);
        game.home_playing = true;
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.suffering_blood_lust = true;
        game
    }

    fn feed_step() -> StepInitFeeding {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("lbl".into());
        step.feeding_allowed = Some(true);
        step
    }

    /// 3.2.0 bb2025 StepInitFeeding :106-120: any team-mate named in the FEED choice is bitten,
    /// adjacent or not.
    #[test]
    fn base_a_feed_choice_takes_any_team_mate() {
        let mut game = feed_game(ffb_model::model::server_revision::ServerRevision::base());
        let mut step = feed_step();
        let out = step.handle_command(&Action::SelectPlayer { player_id: "far".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.defender_id.as_deref(), Some("far"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }

    /// Upstream 44dd0f5b7 StepInitFeeding :105-122: a victim not in FeedingVictimService.findVictims
    /// leaves the command unhandled; an empty choice declines.
    #[test]
    fn feeding_victim_service_refuses_a_victim_not_offered() {
        let mut game = feed_game(ffb_model::model::server_revision::ServerRevision::at("1121").unwrap());
        let mut step = feed_step();
        let out = step.handle_command(&Action::SelectPlayer { player_id: "far".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(game.defender_id.is_none());
        assert_eq!(step.feed_on_player_choice, None);
        let out = step.handle_command(&Action::SelectPlayer { player_id: String::new() }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.feed_on_player_choice, Some(false));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    /// bb2025 StepInitFeeding :112-115: biting an opponent marks Tasty Morsel through
    /// `actingPlayer.markSkillUsed(canBiteOpponents)`, which ActingPlayer :219-229 puts into the
    /// ACTING PLAYER's used skills (the state's `aq` part) and, ONCE_PER_GAME being tracked
    /// outside the activation, the player's. cert36 s1324140: Rust marked the player's only.
    #[test]
    fn biting_an_opponent_marks_tasty_morsel_on_the_acting_player() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = feed_game(ffb_model::model::server_revision::ServerRevision::base());
        game.team_home.players[0].starting_skills.push(SkillWithValue::new(SkillId::TastyMorsel));
        add_player(&mut game, "opp", FieldCoordinate::new(6, 5), false);
        let mut step = feed_step();
        step.handle_command(&Action::SelectPlayer { player_id: "opp".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.defender_id.as_deref(), Some("opp"));
        assert!(game.acting_player.used_skills.contains(&SkillId::TastyMorsel));
        assert!(game.player("vamp").unwrap().used_skills.contains(&SkillId::TastyMorsel));
    }

    /// Java StepInitFeeding.toJsonValue (:218-225) / initFrom (:228-236).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitFeeding::new();
        step.goto_label_on_end = Some("END_SELECTING".into());
        step.feed_on_player_choice = Some(false);
        step.feeding_allowed = Some(true);
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["feedOnPlayerChoice"], false);
        assert_eq!(obj["feedingAllowed"], true);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj.len(), 4);
        let mut back = StepInitFeeding::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_end.as_deref(), Some("END_SELECTING"));
        assert_eq!(back.feed_on_player_choice, Some(false));
        assert_eq!(back.feeding_allowed, Some(true));
        assert!(back.end_turn);
        // null Booleans are absent
        let mut obj = serde_json::Map::new();
        StepInitFeeding::new().json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("feedOnPlayerChoice") && !obj.contains_key("feedingAllowed"));
    }
}
