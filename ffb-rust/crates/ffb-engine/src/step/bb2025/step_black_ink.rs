/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.StepBlackInk (BB2025).
///
/// Applies the Black Ink skill: gaze at an adjacent opponent to distract them (confuse).
///
/// Init params: GOTO_LABEL_ON_FAILURE.
/// Runtime params: END_TURN, END_PLAYER_ACTION.
/// Commands: CLIENT_PLAYER_CHOICE (player selection or decline), CLIENT_END_TURN.
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_skill_use::ReportSkillUse;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::{ServerUtilBlock, UtilServerPlayerMove};

pub struct StepBlackInk {
    /// Java: endPlayerAction — set by END_PLAYER_ACTION parameter.
    pub end_player_action: bool,
    /// Java: endTurn — set by END_TURN parameter.
    pub end_turn: bool,
    /// Java: goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
    /// Java: oldPlayerState — OLD_PLAYER_STATE init parameter (restored on a decline when the
    /// acting player has not acted).
    pub old_player_state: Option<ffb_model::enums::PlayerState>,
    /// Java: playerId — set from CLIENT_PLAYER_CHOICE command.
    pub player_id: Option<String>,
    /// Head `tricksterHandled` (§U1.5 TRICKSTER_GAZE, n410 3251a6f1f; StepBlackInk.java:48): the
    /// target was offered Trickster once already.
    pub trickster_handled: bool,
}

impl StepBlackInk {
    pub fn new() -> Self {
        Self {
            end_player_action: false,
            end_turn: false,
            goto_label_on_failure: String::new(),
            old_player_state: None,
            player_id: None,
            trickster_handled: false,
        }
    }
}

impl Default for StepBlackInk {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlackInk {
    fn id(&self) -> StepId { StepId::BlackInk }

    /// Java `toJsonValue` (bb2025/StepBlackInk.java:197-207): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_FAILURE, PLAYER_ID, MOVE_SQUARE_ARRAY (always Java's fresh empty array),
    /// PLAYER_STATE_OLD (the int id, null when unset).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        // Head TRICKSTER_HANDLED (StepBlackInk.java:211, n410), in data of a revision that has it only.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::TRICKSTER_GAZE)
        {
            obj.insert("tricksterHandled".into(), self.trickster_handled.into());
        }
        obj.insert("moveSquareArray".into(), serde_json::Value::Array(Vec::new()));
        obj.insert("playerStateOld".into(), step_json::player_state(self.old_player_state));
    }

    /// Java `initFrom` (bb2025/StepBlackInk.java:210-219). MOVE_SQUARE_ARRAY is not read.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.player_id = j.opt_str("playerId");
        // Head :226 `toPrimitive(TRICKSTER_HANDLED)`: absent is false.
        self.trickster_handled = j.bool("tricksterHandled");
        self.old_player_state = j.player_state("playerStateOld");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_PLAYER_CHOICE — player selected or declined (empty id → SKIP_STEP)
        // Java: CLIENT_END_TURN → endTurn = true, EXECUTE_STEP
        match action {
            Action::SelectPlayer { player_id } => {
                if player_id.is_empty() {
                    // Java: addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, false, SkillUse.DISTRACT_OPPONENT));
                    if let Some(ref pid) = game.acting_player.player_id.clone() {
                        let skill_use = Self::skill_use(game);
                        game.report_list.add(ReportSkillUse::new(
                            Some(pid.clone()),
                            SkillId::BlackInk,
                            false,
                            skill_use,
                        ));
                    }
                    // Java :96-98: if (!actingPlayer.hasActed()) setPlayerState(player, oldPlayerState)
                    if !game.acting_player.acted() {
                        if let (Some(pid), Some(state)) = (game.acting_player.player_id.clone(), self.old_player_state) {
                            game.field_model.set_player_state(&pid, state);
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
            StepParameter::EndPlayerAction(v)       => { self.end_player_action = *v; true }
            StepParameter::GotoLabelOnFailure(v)    => { self.goto_label_on_failure = v.clone(); true }
            // Java init(): OLD_PLAYER_STATE
            StepParameter::OldPlayerState(v)        => { self.old_player_state = Some(*v); true }
            _ => false,
        }
    }
}

impl StepBlackInk {
    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        // Java: skill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canGazeAutomatically)
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let has_skill = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::BlackInk) && !p.used_skills.contains(&SkillId::BlackInk))
            .unwrap_or(false);

        if !has_skill {
            return StepOutcome::next();
        }

        // Java: if (endTurn || endPlayerAction || actingPlayer.isStandingUp()) → GOTO_LABEL
        if self.end_turn || self.end_player_action || game.acting_player.standing_up {
            return StepOutcome::goto(&self.goto_label_on_failure);
        }

        // Java: if (!StringTool.isProvided(playerId)) → find eligible opponents
        if self.player_id.is_none() {
            let eligibles = Self::find_adjacent_opponents(game, &player_id);
            if eligibles.is_empty() {
                return StepOutcome::next();
            }
            // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, SkillUse.DISTRACT_OPPONENT));
            let skill_use = Self::skill_use(game);
            game.report_list.add(ReportSkillUse::new(
                Some(player_id.clone()),
                SkillId::BlackInk,
                true,
                skill_use,
            ));
            {
                // Java bb2025 StepBlackInk.java:165-168 shows DialogPlayerChoiceParameter(BLACK_INK, …)
                // for ANY non-empty list -- one target too (Rust picked a lone target itself;
                // cert25 star, U6.2 ACTIONS). The harness contract answers with the MANDATORY
                // min-(x,y) pick (ANIMAL_SAVAGERY rule) on both sides.
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
                //   game.getActingTeam().getId(), PlayerChoiceMode.BLACK_INK, eligiblePlayers, null, 1), false)
                let dialog_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(dialog_team_id),
                            player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::BLACK_INK.get_name().to_string()),
                            player_ids: eligibles.clone(),
                            descriptions: vec![],
                            max_selects: 1,
                            min_selects: 0,
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(
                    ffb_model::prompts::AgentPrompt::PlayerChoice {
                        eligible_players: eligibles,
                        reason: "BLACK_INK".into(),
                        descriptions: vec![],
                    });
            }
        }

        // §U1.5 TRICKSTER_GAZE (n410 3251a6f1f; head StepBlackInk.java:175-180): once, a Trickster
        // target may move away first; this step runs again after StepTrickster.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::TRICKSTER_GAZE) && !self.trickster_handled {
            self.trickster_handled = true;
            if let Some(outcome) = crate::util::trickster_service::TricksterService::new()
                .push_trickster_for_star_player_rule(game, self.player_id.as_deref())
            {
                return outcome;
            }
        }

        // Java: player = game.getPlayerById(playerId); confuse + mark skill used
        if let Some(ref target_id) = self.player_id.clone() {
            game.step_sound = Some(ffb_model::model::SoundId::HYPNO);
            // Java bb2025: changeConfused(true); bb2020/StepBlackInk: changeHypnotized(true).
            if let Some(state) = game.field_model.player_state(target_id) {
                let gazed = state.change_confused(true);
                game.field_model.set_player_state(target_id, gazed);
            }
            // Java: actingPlayer.markSkillUsed(skill)
            // Java: actingPlayer.markSkillUsed(skill) — acting-player mark (a hasActed() term,
            // retiring the gazer STANDING+inactive at the deselect) plus the Player-level mark for
            // OncePerGame tracking. The raw Player insert left the gazer re-activatable
            // (dark_elf bb2020 seed 1 i=6 — the Estelle/Baleful-Hex fault pattern again).
            crate::step::util_server_steps::mark_skill_used(game, &player_id, SkillId::BlackInk);
            // Java: UtilServerPlayerMove.updateMoveSquares(getGameState(), game.getActingPlayer().isJumping());
            //       ServerUtilBlock.updateDiceDecorations(getGameState());
            let jumping = game.acting_player.jumping;
            UtilServerPlayerMove::update_move_squares(game, jumping);
            ServerUtilBlock::update_dice_decorations(game);
        }

        StepOutcome::next()
    }

    /// Java bb2025 reports SkillUse.DISTRACT_OPPONENT; bb2020/StepBlackInk reports
    /// SkillUse.REMOVE_TACKLEZONE (bb2020 is routed to this file by the driver).
    fn skill_use(_game: &Game) -> SkillUse {
        // Java bb2025 StepBlackInk: SkillUse.DISTRACT_OPPONENT (bb2020's class is its own file
        // since §R4.2).
        SkillUse::DISTRACT_OPPONENT
    }

    /// Java: findPlayers — adjacent standing-or-prone opponents; bb2025 also drops distracted
    /// ones, bb2020/StepBlackInk.findPlayers does not.
    fn find_adjacent_opponents(game: &Game, actor_id: &str) -> Vec<String> {
        let actor_coord = match game.field_model.player_coordinate(actor_id) {
            Some(c) => c,
            None => return vec![],
        };
        // Java bb2025 `findPlayers` drops distracted opponents (bb2020's does not).
        let bb2020 = false;
        game.inactive_team().players.iter()
            .filter(|p| {
                let state = game.field_model.player_state(&p.id);
                let coord = game.field_model.player_coordinate(&p.id);
                match (state, coord) {
                    (Some(s), Some(c)) => {
                        (s.is_standing() || s.is_prone())
                            && (bb2020 || !s.is_distracted())
                            && c.is_adjacent(actor_coord)
                    }
                    _ => false,
                }
            })
            .map(|p| p.id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PlayerState, PS_STANDING, PlayerAction, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn make_player(id: &str, skill: Option<SkillId>) -> Player {
        Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "pos".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skill.map(|s| vec![SkillWithValue { skill_id: s, value: None }])
                .unwrap_or_default(),
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_game_with_black_ink() -> (Game, String) {
        let pid = "actor".to_string();
        let mut home = test_team("home", 0);
        home.players.push(make_player(&pid, Some(SkillId::BlackInk)));
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(10, 7));
        (game, pid)
    }

    #[test]
    fn no_skill_returns_next_step() {
        let (mut game, _) = make_game_with_black_ink();
        game.team_home.players[0].starting_skills.clear();
        let mut step = StepBlackInk::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_goes_to_label() {
        let (mut game, _) = make_game_with_black_ink();
        let mut step = StepBlackInk::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("FAIL"));
    }

    #[test]
    fn end_player_action_goes_to_label() {
        let (mut game, _) = make_game_with_black_ink();
        let mut step = StepBlackInk::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn no_eligible_opponents_returns_next_step() {
        let (mut game, _) = make_game_with_black_ink();
        let mut step = StepBlackInk::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2025 StepBlackInk.java:157-168: a non-empty target list -- even ONE target --
    /// shows DialogPlayerChoiceParameter(BLACK_INK, targets, max 1) and waits; the chosen
    /// target is confused at :175-180. (cert25 star elf_vs_imperial_nobility bb2025 seed
    /// 1201154: Java asked with playerIds=[A8], Rust picked A8 itself.)
    #[test]
    fn confuses_auto_selected_target() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let (mut game, actor_id) = make_game_with_black_ink();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&target_id, adj);
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepBlackInk::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "one target still asks");
        assert!(matches!(&game.dialog_parameter,
            Some(DialogParameter::PlayerChoice(p)) if p.player_ids == vec![target_id.clone()] && p.max_selects == 1));
        assert!(!game.field_model.player_state(&target_id).unwrap().is_confused());
        let out = step.handle_command(&Action::SelectPlayer { player_id: target_id.clone() },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);

        let state = game.field_model.player_state(&target_id).unwrap();
        assert!(state.is_confused(), "target should be confused");
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::BlackInk));
    }

    /// Java bb2025 StepBlackInk: a distracted (already confused) opponent is not a target, and
    /// the report says SkillUse.DISTRACT_OPPONENT. (bb2020's class: `bb2020/step_black_ink.rs`.)
    #[test]
    fn a_distracted_opponent_is_not_a_target_and_the_use_is_distract_opponent() {
        let (mut game, _actor_id) = make_game_with_black_ink();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        game.field_model.set_player_coordinate(&target_id, FieldCoordinate::new(11, 7));
        game.field_model.set_player_state(&target_id,
            PlayerState::new(PS_STANDING).change_active(true).change_confused(true));
        assert!(StepBlackInk::find_adjacent_opponents(&game, "actor").is_empty());
        assert_eq!(StepBlackInk::skill_use(&game), SkillUse::DISTRACT_OPPONENT);
    }

    #[test]
    fn set_parameter_wiring() {
        let mut step = StepBlackInk::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("X".into())));
        assert_eq!(step.goto_label_on_failure, "X");
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

    // ── report wiring ─────────────────────────────────────────────────────────

    #[test]
    fn skill_use_report_added_when_eligible_target_found() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _actor_id) = make_game_with_black_ink();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&target_id, adj);
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepBlackInk::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_USE),
            "SKILL_USE report must be added when eligible target found");
    }

    #[test]
    fn skill_use_report_not_used_when_player_declines() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game_with_black_ink();
        // Pre-set player_id to empty to simulate dialog decline
        let mut step = StepBlackInk::new();
        step.handle_command(
            &Action::SelectPlayer { player_id: "".to_string() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(game.report_list.has_report(ReportId::SKILL_USE),
            "SKILL_USE(used=false) report must be added when player declines");
    }

    /// Java StepBlackInk:96-98: a decline by a player who has not acted restores oldPlayerState.
    #[test]
    fn declining_restores_the_old_state_when_not_acted() {
        use ffb_model::enums::PS_PRONE;
        let (mut game, pid) = make_game_with_black_ink();
        let mut step = StepBlackInk::new();
        step.old_player_state = Some(PlayerState::new(PS_PRONE));
        step.handle_command(&Action::SelectPlayer { player_id: String::new() }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_state(&pid).unwrap().base(), PS_PRONE);
    }

    // ── Bug fix regression test ────────────────────────────────────────────
    // Previously the confuse-and-mark-used branch never called
    // UtilServerPlayerMove::update_move_squares / ServerUtilBlock::update_dice_decorations,
    // unlike the Java `StepBlackInk.executeStep()`, which calls both after confusing the
    // target. This left FieldModel.move_squares stale after using Black Ink.
    #[test]
    fn confusing_target_recomputes_move_squares() {
        let (mut game, _actor_id) = make_game_with_black_ink();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&target_id, adj);
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        assert!(game.field_model.move_squares.is_empty());

        let mut step = StepBlackInk::new();
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(&Action::SelectPlayer { player_id: target_id.clone() },
            &mut game, &mut GameRng::new(0));

        assert!(
            !game.field_model.move_squares.is_empty(),
            "update_move_squares should populate FieldModel.move_squares after confusing the target"
        );
    }

    /// §U1.5 TRICKSTER_GAZE (n410 3251a6f1f; head StepBlackInk.java:175-180 + TricksterService
    /// :26-37): a chosen Trickster target first gets a TRICKSTER(STAR_PLAYER_RULE, target) step
    /// pushed over this one (which NEXT_STEPs without confusing); started again it confuses the
    /// target and asks no second time. Base: confused at once.
    #[test]
    fn a_trickster_target_may_move_before_the_ink_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use crate::step::bb2025::block::trickster_trigger::TricksterTrigger;
        for (rev, on) in [(ServerRevision::base(), false), (ServerRevision::at("u14head").unwrap(), true)] {
            let (mut game, _actor_id) = make_game_with_black_ink();
            game.server_revision = rev;
            game.team_away.players.push(make_player("opp1", Some(SkillId::Trickster)));
            game.field_model.set_player_coordinate("opp1", FieldCoordinate::new(11, 7));
            game.field_model.set_player_state("opp1", PlayerState::new(PS_STANDING).change_active(true));
            let mut step = StepBlackInk::new();
            step.start(&mut game, &mut GameRng::new(0));
            let out = step.handle_command(&Action::SelectPlayer { player_id: "opp1".into() }, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert_eq!(out.push_self, on);
            assert_eq!(game.field_model.player_state("opp1").unwrap().is_confused(), !on);
            if !on {
                continue;
            }
            let t = &out.pushes[0][0];
            assert_eq!(t.step_id, StepId::Trickster);
            assert!(t.params.iter().any(|p| matches!(p, StepParameter::TricksterTrigger(TricksterTrigger::STAR_PLAYER_RULE))));
            assert!(t.params.iter().any(|p| matches!(p, StepParameter::TargetPlayerId(Some(id)) if id == "opp1")));
            // Started again after StepTrickster: tricksterHandled, so the ink lands.
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert!(!out.push_self && out.pushes.is_empty());
            assert!(game.field_model.player_state("opp1").unwrap().is_confused());
        }
    }

    /// Java StepBlackInk.toJsonValue (:197-207) / initFrom (:210-219).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepBlackInk::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.goto_label_on_failure = "END_SELECTING".into();
        step.player_id = Some("p1".into());
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnFailure"], "endSelecting");
        assert_eq!(obj["playerId"], "p1");
        assert_eq!(obj["moveSquareArray"], serde_json::json!([]));
        assert_eq!(obj["playerStateOld"], PlayerState::new(PS_STANDING).0);
        let mut back = StepBlackInk::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_failure, "END_SELECTING");
        assert_eq!(back.player_id.as_deref(), Some("p1"));
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_STANDING)));
    }
}
