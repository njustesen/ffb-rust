/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepBlackInk (BB2020): the bb2025 class
/// with the target HYPNOTISED (bb2025: confused), SkillUse.REMOVE_TACKLEZONE in the reports
/// (bb2025: DISTRACT_OPPONENT) and distracted opponents still eligible. Rebuilt from the bb2025
/// port plus that Java diff (FINISH_BACKLOG §R4.2); the description below is the bb2025 file's.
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
}

impl StepBlackInk {
    pub fn new() -> Self {
        Self {
            end_player_action: false,
            end_turn: false,
            goto_label_on_failure: String::new(),
            old_player_state: None,
            player_id: None,
        }
    }
}

impl Default for StepBlackInk {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlackInk {
    fn id(&self) -> StepId { StepId::BlackInk }

    /// Java bb2020 `StepBlackInk.toJsonValue` (:195-205): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_FAILURE, PLAYER_ID, MOVE_SQUARE_ARRAY (Java always writes a fresh empty
    /// array), PLAYER_STATE_OLD.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("moveSquareArray".into(), serde_json::Value::Array(Vec::new()));
        obj.insert("playerStateOld".into(), step_json::player_state(self.old_player_state));
    }

    /// Java bb2020 `StepBlackInk.initFrom` (:208-217): END_PLAYER_ACTION, END_TURN,
    /// GOTO_LABEL_ON_FAILURE, PLAYER_ID, PLAYER_STATE_OLD (MOVE_SQUARE_ARRAY is not read).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.player_id = j.opt_str("playerId");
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
                // Java bb2020 StepBlackInk.java:164-166 shows DialogPlayerChoiceParameter(BLACK_INK, …)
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

        // Java: player = game.getPlayerById(playerId); confuse + mark skill used
        if let Some(ref target_id) = self.player_id.clone() {
            // Java bb2025: changeConfused(true); bb2020/StepBlackInk: changeHypnotized(true).
            if let Some(state) = game.field_model.player_state(target_id) {
                let gazed = state.change_hypnotized(true);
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
        // Java bb2020 StepBlackInk: SkillUse.REMOVE_TACKLEZONE.
        SkillUse::REMOVE_TACKLEZONE
    }

    /// Java: findPlayers — adjacent standing-or-prone opponents; bb2025 also drops distracted
    /// ones, bb2020/StepBlackInk.findPlayers does not.
    fn find_adjacent_opponents(game: &Game, actor_id: &str) -> Vec<String> {
        let actor_coord = match game.field_model.player_coordinate(actor_id) {
            Some(c) => c,
            None => return vec![],
        };
        // Java bb2020 `findPlayers`: every adjacent standing-or-prone opponent, distracted or not.
        let bb2020 = true;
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

    /// Java bb2020 `StepBlackInk.toJsonValue` (:195-205) and `initFrom` (:208-217).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepBlackInk::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.goto_label_on_failure = "END_BLACK_INK".into();
        step.player_id = Some("v2".into());
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnFailure"], "endBlackInk");
        assert_eq!(obj["playerId"], "v2");
        assert_eq!(obj["moveSquareArray"], serde_json::json!([]));
        assert_eq!(obj["playerStateOld"], PlayerState::new(PS_STANDING).0);
        let mut back = StepBlackInk::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_failure, "END_BLACK_INK");
        assert_eq!(back.player_id.as_deref(), Some("v2"));
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_STANDING)));
    }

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
        let mut game = Game::new(home, away, Rules::Bb2020);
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

    /// Java bb2020 StepBlackInk.java:156-167: a non-empty target list -- even ONE target --
    /// shows DialogPlayerChoiceParameter(BLACK_INK, targets, max 1) and waits (cert25 star
    /// snotling_vs_wood_elf bb2020 seed 1202847: Java asked, Rust picked the lone target).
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
        let out = step.handle_command(&Action::SelectPlayer { player_id: target_id.clone() },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);

        let state = game.field_model.player_state(&target_id).unwrap();
        assert!(state.is_hypnotized() && !state.is_confused(), "bb2020: target is hypnotised, not confused");
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::BlackInk));
    }

    /// Java bb2020/StepBlackInk: changeHypnotized (not changeConfused), SkillUse.REMOVE_TACKLEZONE,
    /// and no distracted filter (Kiroth Krakeneye, elf vs chaos_dwarf bb2020 seed 1).
    #[test]
    fn bb2020_hypnotizes_and_reports_remove_tacklezone() {
        let (mut game, _actor_id) = make_game_with_black_ink();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        game.field_model.set_player_coordinate(&target_id, FieldCoordinate::new(11, 7));
        game.field_model.set_player_state(&target_id,
            PlayerState::new(PS_STANDING).change_active(true).change_confused(true));
        assert_eq!(StepBlackInk::find_adjacent_opponents(&game, "actor"), vec![target_id.clone()]);
        assert_eq!(StepBlackInk::skill_use(&game), SkillUse::REMOVE_TACKLEZONE);

        let mut step = StepBlackInk::new();
        step.player_id = Some(target_id.clone());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.player_state(&target_id).unwrap().is_hypnotized());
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
}
