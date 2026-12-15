/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.StepAutoGazeZoat (BB2025).
///
/// Applies the Zoat's automatic gaze to an adjacent opponent (within 3 squares).
///
/// Java `executeStep()`:
///   - skill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canGazeAutomaticallyThreeSquaresAway)
///   - if skill present:
///     - if endTurn || endPlayerAction || actingPlayer.isStandingUp() -> GOTO_LABEL(goToLabelOnFailure)
///     - if playerId not chosen: find opposing players with tackle zones within 3 squares of the
///       acting player; none -> NEXT_STEP; else report skill use and show
///       DialogPlayerChoiceParameter(AUTO_GAZE_ZOAT), then CONTINUE.
///     - if playerId chosen: play HYPNO sound (client-only, dropped), set the target's PlayerState
///       to confused, mark the skill used, update move squares + dice decorations.
///   - CLIENT_PLAYER_CHOICE with an empty player id declines: report skill use (false), NEXT_STEP,
///     and restore oldPlayerState if the acting player has not yet acted.
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::{ServerUtilBlock, UtilServerPlayerMove};

pub struct StepAutoGazeZoat {
    /// Java: endPlayerAction — set by END_PLAYER_ACTION parameter.
    pub end_player_action: bool,
    /// Java: endTurn — set by END_TURN parameter.
    pub end_turn: bool,
    /// Java: goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
    /// Java: playerId — set from CLIENT_PLAYER_CHOICE command.
    pub player_id: Option<String>,
    /// Java: oldPlayerState — OLD_PLAYER_STATE init parameter, restored on decline if the
    /// acting player has not yet acted.
    pub old_player_state: Option<ffb_model::enums::PlayerState>,
    /// Head `tricksterHandled` (§U1.5 TRICKSTER_GAZE, n410 3251a6f1f; StepAutoGazeZoat.java:48):
    /// the target was offered Trickster once already.
    pub trickster_handled: bool,
}

impl StepAutoGazeZoat {
    pub fn new() -> Self {
        Self {
            end_player_action: false,
            end_turn: false,
            goto_label_on_failure: String::new(),
            player_id: None,
            old_player_state: None,
            trickster_handled: false,
        }
    }
}

impl Default for StepAutoGazeZoat {
    fn default() -> Self { Self::new() }
}

impl Step for StepAutoGazeZoat {
    fn id(&self) -> StepId { StepId::AutoGazeZoat }

    /// Java `toJsonValue` (bb2025/StepAutoGazeZoat.java:196-206): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_FAILURE, PLAYER_ID, MOVE_SQUARE_ARRAY (always Java's fresh empty array),
    /// PLAYER_STATE_OLD (the int id, null when unset).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        // Head TRICKSTER_HANDLED (StepAutoGazeZoat.java:210, n410), in data of a revision that has it only.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::TRICKSTER_GAZE)
        {
            obj.insert("tricksterHandled".into(), self.trickster_handled.into());
        }
        obj.insert("moveSquareArray".into(), serde_json::Value::Array(Vec::new()));
        obj.insert("playerStateOld".into(), step_json::player_state(self.old_player_state));
    }

    /// Java `initFrom` (bb2025/StepAutoGazeZoat.java:209-218). MOVE_SQUARE_ARRAY is not read.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.player_id = j.opt_str("playerId");
        // Head :225 `toPrimitive(TRICKSTER_HANDLED)`: absent is false.
        self.trickster_handled = j.bool("tricksterHandled");
        self.old_player_state = j.player_state("playerStateOld");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_PLAYER_CHOICE — set playerId or decline (empty id → SKIP_STEP / NEXT_STEP)
        // Java: CLIENT_END_TURN → set endTurn + EXECUTE_STEP
        match action {
            Action::SelectPlayer { player_id } => {
                if player_id.is_empty() {
                    // Declined: Java SKIP_STEP path — report skill not used, NEXT_STEP, and
                    // restore oldPlayerState if the acting player has not yet acted.
                    let acting_id = game.acting_player.player_id.clone();
                    let skill = acting_id.as_deref()
                        .and_then(|id| game.player(id))
                        .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY));
                    if let Some(skill) = skill {
                        game.report_list.add(ReportSkillUse::new(acting_id.clone(), skill, false, SkillUse::DISTRACT_OPPONENT));
                    }
                    if !game.acting_player.acted() {
                        if let (Some(id), Some(state)) = (acting_id.as_deref(), self.old_player_state) {
                            game.field_model.set_player_state(id, state);
                        }
                    }
                    return StepOutcome::next();
                }
                self.player_id = Some(player_id.clone());
            }
            Action::EndTurn => { self.end_turn = true; }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v)               => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v)        => { self.end_player_action = *v; true }
            StepParameter::GotoLabelOnFailure(v)     => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::OldPlayerState(v)         => { self.old_player_state = Some(*v); true }
            _ => false,
        }
    }
}

impl StepAutoGazeZoat {
    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        // Java: skill = UtilCards.getUnusedSkillWithProperty(actingPlayer,
        //           NamedProperties.canGazeAutomaticallyThreeSquaresAway)
        let Some(acting_id) = game.acting_player.player_id.clone() else {
            return StepOutcome::next();
        };
        let skill = game.player(&acting_id)
            .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY));

        let Some(skill) = skill else {
            return StepOutcome::next();
        };

        // Java: if (endTurn || endPlayerAction || actingPlayer.isStandingUp())
        if self.end_turn || self.end_player_action || game.acting_player.standing_up {
            return StepOutcome::goto(&self.goto_label_on_failure);
        }

        if self.player_id.is_none() {
            // Java: findPlayers(game, actingPlayer.getPlayer())
            let Some(coord) = game.field_model.player_coordinate(&acting_id) else {
                return StepOutcome::next();
            };
            let is_home = game.team_home.has_player(&acting_id);
            let other_team = if is_home { &game.team_away } else { &game.team_home };
            let eligible_players: Vec<String> = UtilPlayer::find_players_with_tackle_zones(game, other_team, coord, 3)
                .into_iter()
                .cloned()
                .collect();

            if eligible_players.is_empty() {
                return StepOutcome::next();
            }

            game.report_list.add(ReportSkillUse::new(Some(acting_id.clone()), skill, true, SkillUse::DISTRACT_OPPONENT));

            // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
            //   game.getActingTeam().getId(), PlayerChoiceMode.AUTO_GAZE_ZOAT, eligiblePlayers, null, 1), false)
            let dialog_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                        team_id: Some(dialog_team_id),
                        player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::AUTO_GAZE_ZOAT.get_name().to_string()),
                        player_ids: eligible_players.clone(),
                        descriptions: vec![],
                        max_selects: 1,
                        min_selects: 0,
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                eligible_players,
                reason: "AUTO_GAZE_ZOAT".into(),
                descriptions: vec![],
            });
        }

        // §U1.5 TRICKSTER_GAZE (n410 3251a6f1f; head StepAutoGazeZoat.java:175-180): once, a
        // Trickster target may move away first; this step runs again after StepTrickster.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::TRICKSTER_GAZE) && !self.trickster_handled {
            self.trickster_handled = true;
            if let Some(outcome) = crate::util::trickster_service::TricksterService::new()
                .push_trickster_for_star_player_rule(game, self.player_id.as_deref())
            {
                return outcome;
            }
        }

        // Java: FieldModel fieldModel = game.getFieldModel(); Player<?> player = game.getPlayerById(playerId);
        //       if (StringTool.isProvided(playerId)) { ... }
        if let Some(pid) = self.player_id.clone() {
            game.step_sound = Some(ffb_model::model::SoundId::HYPNO);
            if let Some(old_state) = game.field_model.player_state(&pid) {
                game.field_model.set_player_state(&pid, old_state.change_confused(true));
            }
            // Java: actingPlayer.markSkillUsed(skill) — the ACTING-player mark is a term of
            // hasActed(), which is what retires the gazer STANDING+inactive at the deselect.
            // Game::mark_skill_used wrote only Player.used_skills, so Rust's H2 came out of the
            // empty-move deselect still ACTIVE where Java's ended 1:i (dark_elf bb2025 seed 1
            // i=9 — the sixth copy of the Estelle/Baleful-Hex fault).
            crate::step::util_server_steps::mark_skill_used(game, &acting_id, skill);
            let jumping = game.acting_player.jumping;
            UtilServerPlayerMove::update_move_squares(game, jumping);
            ServerUtilBlock::update_dice_decorations(game);
        }

        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn add_zoat(game: &mut Game, id: &str, coord: FieldCoordinate) {
        let mut player = Player::default();
        player.id = id.into();
        player.starting_skills.push(SkillWithValue::new(ffb_model::enums::SkillId::ExcuseMeAreYouAZoat));
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate(id, coord);
        game.home_playing = true;
        game.acting_player.player_id = Some(id.into());
    }

    fn add_opponent(game: &mut Game, id: &str, coord: FieldCoordinate) {
        let mut player = Player::default();
        player.id = id.into();
        game.team_away.players.push(player);
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
    }

    #[test]
    fn start_returns_next_step_when_no_gaze_skill() {
        let mut game = make_game();
        let mut player = Player::default();
        player.id = "p1".into();
        game.team_home.players.push(player);
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepAutoGazeZoat::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_command_end_turn_returns_next_step() {
        let mut game = make_game();
        let mut step = StepAutoGazeZoat::new();
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_command_decline_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepAutoGazeZoat::new();
        let action = Action::SelectPlayer { player_id: String::new() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_end_turn() {
        let mut step = StepAutoGazeZoat::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_goto_label_on_failure() {
        let mut step = StepAutoGazeZoat::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("FAIL".into())));
        assert_eq!(step.goto_label_on_failure, "FAIL");
    }

    #[test]
    fn set_parameter_end_player_action() {
        let mut step = StepAutoGazeZoat::new();
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

    #[test]
    fn report_skill_use_not_added_by_no_skill() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut player = Player::default();
        player.id = "p1".into();
        game.team_home.players.push(player);
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepAutoGazeZoat::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::SKILL_USE));
    }

    // ── Bug fix regression tests ──────────────────────────────────────────
    // Previously this step was a stub that always returned NEXT_STEP regardless of the
    // NamedProperties.canGazeAutomaticallyThreeSquaresAway skill check — the entire Zoat
    // "Excuse Me, Are You a Zoat?" ability never triggered. All of its infra
    // (UtilCards::get_unused_skill_with_property, find_players_with_tackle_zones,
    // AgentPrompt::PlayerChoice, mark_skill_used, update_move_squares,
    // update_dice_decorations) already exists in the codebase, so the stub was stale.

    #[test]
    fn with_gaze_skill_and_eligible_opponent_shows_player_choice_dialog() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
        add_opponent(&mut game, "opp", FieldCoordinate::new(6, 5));

        let mut step = StepAutoGazeZoat::new();
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::PlayerChoice { .. })));
        assert!(game.report_list.has_report(ReportId::SKILL_USE));
    }

    #[test]
    fn no_eligible_opponents_returns_next_step() {
        let mut game = make_game();
        add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
        // Opponent far away (outside 3 squares)
        add_opponent(&mut game, "opp", FieldCoordinate::new(20, 20));

        let mut step = StepAutoGazeZoat::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_with_gaze_skill_goes_to_label_on_failure() {
        let mut game = make_game();
        add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
        add_opponent(&mut game, "opp", FieldCoordinate::new(6, 5));

        let mut step = StepAutoGazeZoat::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("FAIL"));
    }

    #[test]
    fn player_chosen_sets_confused_state_and_marks_skill_used() {
        let mut game = make_game();
        add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
        add_opponent(&mut game, "opp", FieldCoordinate::new(6, 5));

        let mut step = StepAutoGazeZoat::new();
        step.player_id = Some("opp".into());
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep);
        let state = game.field_model.player_state("opp").unwrap();
        assert!(state.is_confused());
        assert!(game.player("zoat").unwrap().used_skills.contains(&ffb_model::enums::SkillId::ExcuseMeAreYouAZoat));
    }

    #[test]
    fn decline_reports_skill_use_false_and_restores_old_state() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("zoat", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));

        let mut step = StepAutoGazeZoat::new();
        step.old_player_state = Some(ffb_model::enums::PlayerState::new(ffb_model::enums::PS_PRONE));

        let action = Action::SelectPlayer { player_id: String::new() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::SKILL_USE));
        let state = game.field_model.player_state("zoat").unwrap();
        assert_eq!(state, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_PRONE));
    }

    /// Java StepAutoGazeZoat:96 `if (!actingPlayer.hasActed())`: hasActed is derived, so a Zoat
    /// that has already moved keeps its current state on a decline even though no stored flag
    /// says it acted.
    #[test]
    fn decline_after_moving_keeps_the_current_state() {
        let mut game = make_game();
        add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("zoat".into());
        game.field_model.set_player_state("zoat", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        game.acting_player.has_moved = true;

        let mut step = StepAutoGazeZoat::new();
        step.old_player_state = Some(ffb_model::enums::PlayerState::new(ffb_model::enums::PS_PRONE));
        step.handle_command(&Action::SelectPlayer { player_id: String::new() }, &mut game, &mut GameRng::new(0));

        assert_eq!(game.field_model.player_state("zoat").unwrap().base(), ffb_model::enums::PS_STANDING);
    }

    /// §U1.5 TRICKSTER_GAZE (n410 3251a6f1f; head StepAutoGazeZoat.java:175-180 +
    /// TricksterService :26-37): a chosen Trickster target first gets a
    /// TRICKSTER(STAR_PLAYER_RULE, target) step pushed over this one; started again the gaze
    /// lands and asks no second time. Base: confused at once.
    #[test]
    fn a_trickster_target_may_move_before_the_zoat_gaze_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::skill_def::SkillWithValue;
        for (rev, on) in [(ServerRevision::base(), false), (ServerRevision::at("u14head").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            add_zoat(&mut game, "zoat", FieldCoordinate::new(5, 5));
            add_opponent(&mut game, "opp", FieldCoordinate::new(6, 5));
            game.team_away.players[0].starting_skills.push(SkillWithValue::new(ffb_model::enums::SkillId::Trickster));
            let mut step = StepAutoGazeZoat::new();
            step.start(&mut game, &mut GameRng::new(0));
            let out = step.handle_command(&Action::SelectPlayer { player_id: "opp".into() }, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert_eq!(out.push_self, on);
            assert_eq!(game.field_model.player_state("opp").unwrap().is_confused(), !on);
            if !on {
                continue;
            }
            assert_eq!(out.pushes[0][0].step_id, StepId::Trickster);
            assert!(out.pushes[0][0].params.iter().any(|p| matches!(p, StepParameter::TargetPlayerId(Some(id)) if id == "opp")));
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert!(!out.push_self && out.pushes.is_empty());
            assert!(game.field_model.player_state("opp").unwrap().is_confused());
        }
    }

    /// Head TRICKSTER_HANDLED (StepAutoGazeZoat.java:210 / :225), written for a revision with
    /// the switch only.
    #[test]
    fn trickster_handled_in_the_json_from_the_switch_on() {
        use ffb_model::model::server_revision::{LoadingRevision, ServerRevision};
        let mut step = StepAutoGazeZoat::new();
        step.trickster_handled = true;
        {
            let _at = LoadingRevision::set(ServerRevision::base());
            let mut obj = serde_json::Map::new();
            step.json_fields(Rules::Bb2025, &mut obj);
            assert!(!obj.contains_key("tricksterHandled"));
        }
        let _at = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["tricksterHandled"], true);
        let mut back = StepAutoGazeZoat::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.trickster_handled);
    }

    /// Java StepAutoGazeZoat.toJsonValue (:196-206) / initFrom (:209-218).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::{PlayerState, PS_PRONE};
        let mut step = StepAutoGazeZoat::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.goto_label_on_failure = "END_SELECTING".into();
        step.player_id = Some("p1".into());
        step.old_player_state = Some(PlayerState::new(PS_PRONE));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnFailure"], "endSelecting");
        assert_eq!(obj["playerId"], "p1");
        assert_eq!(obj["moveSquareArray"], serde_json::json!([]));
        assert_eq!(obj["playerStateOld"], PlayerState::new(PS_PRONE).0);
        let mut back = StepAutoGazeZoat::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_failure, "END_SELECTING");
        assert_eq!(back.player_id.as_deref(), Some("p1"));
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_PRONE)));
    }
}
