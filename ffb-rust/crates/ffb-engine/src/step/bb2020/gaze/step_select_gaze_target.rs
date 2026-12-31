/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.gaze.StepSelectGazeTarget` (BB2020).
///
/// Prompts the active coach to select a Hypnotic Gaze target, handles cancellation, and
/// dispatches skill sub-sequences (Treacherous, RaidingParty, BalefulHex, LookIntoMyEyes,
/// BlackInk, ThenIStartedBlastin, CatchOfTheDay) when the coach uses a matching skill.
///
/// headless items:
///  - client-only: DialogSelectGazeTargetParameter / DialogConfirmEndActionParameter
///  - no-op: stack clear before EndPlayerAction — driver handles stack management at sequence boundary.
///  - SkillUse GameEvent wired for GAIN_FRENZY_FOR_BLITZ path.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2020.gaze.StepSelectGazeTarget`.
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::enums::TurnMode;
use ffb_model::enums::PlayerState;
use ffb_model::model::property::NamedProperties;
use ffb_model::model::target_selection_state::TargetSelectionState;
use ffb_model::report::mixed::report_select_gaze_target::ReportSelectGazeTarget;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2020::EndPlayerAction;
use crate::step::generator::bb2020::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2020::{
    Treacherous, treacherous::TreacherousParams,
    RaidingParty, raiding_party::RaidingPartyParams,
    BalefulHex, baleful_hex::BalefulHexParams,
    LookIntoMyEyes, look_into_my_eyes::LookIntoMyEyesParams,
    BlackInk, black_ink::BlackInkParams,
    ThenIStartedBlastin,
    CatchOfTheDay, catch_of_the_day::CatchOfTheDayParams,
};
use crate::step::generator::sequence::{SequenceStep, labels};

pub struct StepSelectGazeTarget {
    pub goto_label_on_end: String,
    pub selected_player_id: Option<String>,
    pub confirmed: bool,
    pub end_player_action: bool,
    pub end_turn: bool,
    /// Skill name used (from a UseSkill action that triggered a skill sub-sequence).
    pub used_skill: Option<ffb_model::enums::SkillId>,
}

impl StepSelectGazeTarget {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            selected_player_id: None,
            confirmed: false,
            end_player_action: false,
            end_turn: false,
            used_skill: None,
        }
    }
}

impl Default for StepSelectGazeTarget {
    fn default() -> Self { Self::new() }
}

impl Step for StepSelectGazeTarget {
    fn id(&self) -> StepId { StepId::SelectGazeTarget }

    /// Java bb2020 `StepSelectGazeTarget.toJsonValue` (:249-258): GOTO_LABEL_ON_END, PLAYER_ID
    /// (selectedPlayerId), END_PLAYER_ACTION, END_TURN, SKILL (usedSkill, the edition's name),
    /// CONFIRMED.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("playerId".into(), self.selected_player_id.as_deref().into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("skill".into(), step_json::skill(rules, self.used_skill));
        obj.insert("confirmed".into(), self.confirmed.into());
    }

    /// Java bb2020 `StepSelectGazeTarget.initFrom` (:261-271): the same keys back.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.selected_player_id = j.opt_str("playerId");
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.used_skill = j.skill(rules, "skill");
        self.confirmed = j.bool("confirmed");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::SelectPlayer {player_id } => {
                // Java CLIENT_TARGET_SELECTED: set selectedPlayerId, EXECUTE_STEP
                self.selected_player_id = Some(player_id.clone());
            }
            Action::EndTurn => {
                // Java CLIENT_END_TURN (checkCommandIsFromCurrentPlayer omitted): set endTurn, EXECUTE_STEP
                self.end_turn = true;
            }
            Action::UseSkill { skill_id, use_skill } if *use_skill => {
                // Java CLIENT_USE_SKILL (isSkillUsed = true): push current step + route to sub-sequence.
                // Java: getGameState().pushCurrentStepOnStack() + push generator sequence + NEXT_STEP.
                // Rust: push a fresh SelectGazeTarget (labeled SELECT, same goto_label_on_end) below
                //       the sub-sequence so the driver returns here after the sub-sequence finishes.
                let self_return_seq = vec![SequenceStep { push_log: None,
                    step_id: StepId::SelectGazeTarget,
                    label: Some(labels::SELECT.to_string()),
                    params: vec![StepParameter::GotoLabelOnEnd(self.goto_label_on_end.clone())],
                }];

                let props = skill_id.properties();
                let sub_seq = if props.contains(&NamedProperties::CAN_STAB_TEAM_MATE_FOR_BALL) {
                    // Java: Treacherous generator, failureLabel = SELECT
                    Some(Treacherous::build_sequence(&TreacherousParams { failure_label: labels::SELECT.into() }))
                } else if props.contains(&NamedProperties::CAN_MOVE_OPEN_TEAM_MATE) {
                    // Java: RaidingParty generator, failureLabel = SELECT, successLabel = SELECT
                    Some(RaidingParty::build_sequence(&RaidingPartyParams {
                        failure_label: labels::SELECT.into(),
                        success_label: labels::SELECT.into(),
                    }))
                } else if props.contains(&NamedProperties::CAN_MAKE_OPPONENT_MISS_TURN) {
                    // Java: BalefulHex generator, failureLabel = SELECT
                    Some(BalefulHex::build_sequence(&BalefulHexParams { failure_label: labels::SELECT.into() }))
                } else if props.contains(&NamedProperties::CAN_STEAL_BALL_FROM_OPPONENT) {
                    // Java: LookIntoMyEyes generator, push_select = false, goto_on_end = goto_label_on_end
                    Some(LookIntoMyEyes::build_sequence(&LookIntoMyEyesParams {
                        push_select: false,
                        goto_on_end: self.goto_label_on_end.clone(),
                    }))
                } else if props.contains(&NamedProperties::CAN_GAZE_AUTOMATICALLY) {
                    // Java: BlackInk generator, failureLabel = goto_label_on_end, old_player_state = acting player state
                    let old_state = game.acting_player.player_id.as_deref()
                        .and_then(|pid| game.field_model.player_state(pid));
                    Some(BlackInk::build_sequence(&BlackInkParams {
                        failure_label: self.goto_label_on_end.clone(),
                        old_player_state: old_state,
                        ..Default::default()
}))
                } else if props.contains(&NamedProperties::CAN_BLAST_REMOTE_PLAYER) {
                    // Java: ThenIStartedBlastin generator (no params)
                    Some(ThenIStartedBlastin::build_sequence())
                } else if props.contains(&NamedProperties::CAN_GET_BALL_ON_GROUND) {
                    // Java: CatchOfTheDay generator, failureLabel = goto_label_on_end
                    Some(CatchOfTheDay::build_sequence(&CatchOfTheDayParams {
                        failure_label: self.goto_label_on_end.clone(),
                    }))
                } else {
                    // Unknown skill property — store name for debugging, no sub-sequence
                    self.used_skill = Some(*skill_id);
                    None
                };

                // No SkillUse event of its own: the event stream follows the reports, which the
                // driver bridges (FINISH_BACKLOG R2.2b).
                if let Some(seq) = sub_seq {
                    // Push self-return first (goes below sub-sequence), then sub-sequence on top.
                    // This mirrors Java's pushCurrentStepOnStack() + pushSequence() + NEXT_STEP.
                    return StepOutcome::next()
                        .push_seq(self_return_seq)
                        .push_seq(seq);
                }
                // No sub-sequence (e.g. GAIN_FRENZY_FOR_BLITZ): skill used, proceed directly.
                return self.execute_step(game, rng);
            }
            Action::UseSkill { .. } => {
                // use_skill = false: skill not used, just execute step
            }
            Action::Acknowledge => {
                // Java CLIENT_CONFIRM: set confirmed = true, EXECUTE_STEP
                self.confirmed = true;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (END_TURN is set without consuming).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::EndPlayerAction(_))
    }
}

impl StepSelectGazeTarget {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: result.setNextAction(StepAction.CONTINUE)  (default)

        // Case 1: end player action or end turn triggered
        // Java: game.setTurnMode(game.getLastTurnMode()); clearStepStack(); push EndPlayerAction; NEXT_STEP
        // Headless: clearStepStack() is skipped — the EndPlayerAction sequence is pushed on top and
        // runs first (LIFO), then the driver continues from whatever remains on the stack.
        if self.end_player_action || self.end_turn {
            game.set_turn_mode(game.last_turn_mode.unwrap_or(game.turn_mode));
            let params = EndPlayerActionParams {
                feeding_allowed: false,
                end_player_action: true,
                end_turn: self.end_turn,
            };
            let seq = EndPlayerAction::build_sequence(&params);
            return StepOutcome::next().push_seq(seq);
        }

        // Case 2: no player selected yet
        // Java: game.setTurnMode(SELECT_GAZE_TARGET); showDialog(SelectGazeTarget); CONTINUE
        if self.selected_player_id.is_none() {
            // Java `Game.setTurnMode` records the mode it replaces; every exit below restores
            // `game.getLastTurnMode()`. Rust assigned the field bare, so the cancel / target paths
            // "restored" SELECT_GAZE_TARGET and the turn ran on in the wrong mode (§K bb2020 gaze).
            if game.turn_mode != TurnMode::SelectGazeTarget {
                game.last_turn_mode = Some(game.turn_mode);
                game.set_turn_mode(TurnMode::SelectGazeTarget);
            }
            // Java: showDialog(DialogSelectGazeTargetParameter) -- the agent's question. A bare
            // cont() here parked the step with nothing asked (BACKLOG §K bb2020 gaze).
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectGazeTarget(
                    ffb_model::dialog::dialog_select_gaze_target_parameter::DialogSelectGazeTargetParameter),
                false,
            );
            let attacker_id = game.acting_player.player_id.clone().unwrap_or_default();
            let gain_skill = if self.used_skill.is_none() {
                game.player(&attacker_id).and_then(|p| p.all_skill_ids().find(|id|
                    id.has_property_in(game.rules, NamedProperties::CAN_GAIN_GAZE)
                        && !p.used_skills.contains(id)))
            } else {
                None
            };
            return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::GazeTarget {
                attacker_id,
                gain_skill,
            });
        }

        let selected_id = self.selected_player_id.clone().unwrap();
        let acting_player_id = game.acting_player.player_id.clone().unwrap_or_default();

        // Case 3: acting player selected themselves (cancel gaze or confirm end action)
        // Java: if selectedPlayerId.equals(game.getActingPlayer().getPlayerId())
        if selected_id == acting_player_id {
            let has_acted = game.acting_player.acted();
            if has_acted && !self.confirmed {
                // Java: showDialog(new DialogConfirmEndActionParameter(actingTeamId, playerAction)); CONTINUE
                let team_id = game.active_team().id.clone();
                let parameter = ffb_model::dialog::dialog_confirm_end_action_parameter::DialogConfirmEndActionParameter {
                    team_id: Some(team_id.clone()),
                    player_action: game.acting_player.player_action,
                };
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConfirmEndAction(parameter),
                    false,
                );
                // The dialog is the agent's question (as in StepSelectBlitzTarget): a bare cont()
                // parks the step with nothing asked.
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::ConfirmEndAction { team_id });
            } else {
                // Java: game.setTurnMode(lastTurnMode); setTargetSelectionState(cancel()); GOTO_LABEL
                game.set_turn_mode(game.last_turn_mode.unwrap_or(game.turn_mode));
                game.field_model.target_selection_state =
                    Some({ let mut s = TargetSelectionState::default(); s.cancel(); s });
                if self.goto_label_on_end.is_empty() {
                    return StepOutcome::next();
                }
                return StepOutcome::goto(&self.goto_label_on_end);
            }
        }

        // Case 4: selected player is on the opponent team (not acting team)
        // Java: !game.getActingTeam().hasPlayer(game.getPlayerById(selectedPlayerId))
        let is_on_active_team = game.active_team().player(&selected_id).is_some();
        if !is_on_active_team {
            game.set_turn_mode(game.last_turn_mode.unwrap_or(game.turn_mode));

            // Java: PlayerState newState = getPlayerState(targetPlayer).changeSelectedGazeTarget(true);
            //       setPlayerState(targetPlayer, newState);
            if let Some(current_state) = game.field_model.player_state(&selected_id) {
                let new_state: PlayerState = current_state.change_selected_gaze_target(true);
                game.field_model.set_player_state(&selected_id, new_state);
            }

            // Java: TargetSelectionState targetSelectionState = new TargetSelectionState(selectedPlayerId);
            //   if (game.getActingPlayer().hasActed()) { targetSelectionState.commit(game); }
            //   setTargetSelectionState(targetSelectionState.select())
            let mut ts = TargetSelectionState::new(selected_id.clone());
            if game.acting_player.acted() {
                ts.commit();
            }
            ts.select();
            let attacker_id = game.acting_player.player_id.clone().unwrap_or_default();
            // Java: if (usedSkill != null) { targetSelectionState.addUsedSkill(usedSkill);
            //   if (usedSkill.getEnhancements() != null) { addSkillEnhancements(actingPlayer, usedSkill);
            //     addReport(new ReportSkillUse(actingPlayerId, usedSkill, true, GAIN_FRENZY_FOR_BLITZ)); } }
            // (the bb2020 Zoat's canGainGaze declaration: GAZE_MOVE + UseSkill grants Hypnotic Gaze)
            if let Some(skill) = self.used_skill {
                ts.add_used_skill(skill);
                if let Some(granted) = skill.enhancement_skills() {
                    let name = skill.category_and_name_for(game.rules).1;
                    if let Some(p) = game.player_mut(&attacker_id) {
                        p.add_skill_enhancement(name, granted);
                    }
                    game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                        Some(attacker_id.clone()), skill, true,
                        ffb_model::model::skill_use::SkillUse::GAIN_FRENZY_FOR_BLITZ));
                }
            }
            game.field_model.target_selection_state = Some(ts);

            // Java: getResult().addReport(new ReportSelectGazeTarget(actingPlayer.getId(), selectedId))
            game.report_list.add(ReportSelectGazeTarget::new(
                Some(attacker_id.clone()),
                Some(selected_id.clone()),
            ));
            return StepOutcome::next().with_event(GameEvent::SelectGazeTarget {
                attacker_id,
                defender_id: selected_id,
            });
        }

        // Case 5: selected player is on the acting team (own teammate, not self)
        // Java: game.setTurnMode(lastTurnMode); NEXT_STEP
        game.set_turn_mode(game.last_turn_mode.unwrap_or(game.turn_mode));
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    /// Java bb2020 `StepSelectGazeTarget.toJsonValue` (:249-258) and `initFrom` (:261-271).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepSelectGazeTarget::new();
        step.goto_label_on_end = "END_SELECTING".into();
        step.selected_player_id = Some("p3".into());
        step.end_player_action = true;
        step.end_turn = true;
        step.used_skill = Some(ffb_model::enums::SkillId::Treacherous);
        step.confirmed = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["playerId"], "p3");
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["skill"], "Treacherous");
        assert_eq!(obj["confirmed"], true);
        let mut back = StepSelectGazeTarget::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.selected_player_id.as_deref(), Some("p3"));
        assert!(back.end_player_action && back.end_turn && back.confirmed);
        assert_eq!(back.used_skill, Some(ffb_model::enums::SkillId::Treacherous));
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn start_no_player_selected_returns_continue() {
        let mut game = make_game();
        let mut step = StepSelectGazeTarget::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::SelectGazeTarget);
    }

    /// Java shows DialogSelectGazeTarget and `setTurnMode` remembers the mode it replaced; the
    /// cancel path restores it. Rust parked with no prompt and no remembered mode (§K).
    #[test]
    fn waiting_asks_the_agent_and_cancel_restores_the_turn_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.acting_player.player_id = Some("gazer".into());
        let mut step = StepSelectGazeTarget::new();
        step.goto_label_on_end = "END_SELECTING".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::GazeTarget { .. })),
            "{:?}", out.prompt);
        assert_eq!(game.last_turn_mode, Some(TurnMode::Regular));
        let out = step.handle_command(&Action::SelectPlayer { player_id: "gazer".into() },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(game.turn_mode, TurnMode::Regular, "the cancel restores the replaced mode");
    }

    #[test]
    fn end_turn_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepSelectGazeTarget::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
    }

    #[test]
    fn end_player_action_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepSelectGazeTarget::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
    }

    #[test]
    fn selecting_self_with_has_acted_returns_continue() {
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.has_triggered_effect = true;
        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some("actor".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        // has_acted=true, confirmed=false → show confirm dialog → Continue
        assert_eq!(out.action, StepAction::Continue);
    }

    /// NEVER_REACHED bb2020 dialog confirmEndAction. Java bb2020/gaze/StepSelectGazeTarget.java:
    /// the acting player selecting himself after having acted, before a confirm (:213), shows
    /// `DialogConfirmEndActionParameter(actingTeam, playerAction)` (:214) and waits; nothing is
    /// cancelled yet. CLIENT_CONFIRM (:159-160) sets `confirmed` and runs the step again: the
    /// selection is cancelled (:217) and the step goes to the end label (:218).
    #[test]
    fn deselecting_an_acted_gazer_asks_to_confirm_first() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::PlayerAction;
        let built = crate::step::driver::make_step_for(StepId::SelectGazeTarget, ffb_model::enums::Rules::Bb2020);
        assert!(built.type_name().contains("::bb2020::gaze::step_select_gaze_target::"), "{}", built.type_name());
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.player_action = Some(PlayerAction::Gaze);
        game.acting_player.has_moved = true;
        let mut step = StepSelectGazeTarget::new();
        step.goto_label_on_end = "END".into();
        let out = step.handle_command(&Action::SelectPlayer { player_id: "actor".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ConfirmEndAction { team_id: game.team_home.id.clone() }));
        match &game.dialog_parameter {
            Some(DialogParameter::ConfirmEndAction(d)) => {
                assert_eq!(d.team_id, Some(game.team_home.id.clone()));
                assert_eq!(d.player_action, Some(PlayerAction::Gaze));
            }
            other => panic!("no confirmEndAction dialog: {other:?}"),
        }
        assert_eq!(game.dialog_id, Some(DialogId::CONFIRM_END_ACTION));
        assert!(game.field_model.target_selection_state.is_none());

        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert!(step.confirmed);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("END"));
        assert!(game.field_model.target_selection_state.as_ref().is_some_and(|t| t.is_canceled()));
    }

    #[test]
    fn selecting_self_without_has_acted_returns_goto() {
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        let mut step = StepSelectGazeTarget::new();
        step.goto_label_on_end = "END".into();
        step.selected_player_id = Some("actor".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label, Some("END".into()));
    }

    #[test]
    fn selecting_opponent_returns_next() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};

        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("home_p1".into());

        // Add an away player as the target
        let pid = "away_p1".to_string();
        game.team_away.players.push(Player {
            id: pid.clone(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(10, 7));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));

        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some(pid.clone());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // The target should have the selected gaze target bit set
        let state = game.field_model.player_state(&pid).unwrap();
        assert!(state.is_selected_gaze_target());
    }

    #[test]
    fn selecting_opponent_without_having_acted_does_not_commit() {
        // Java: TargetSelectionState.commit(game) is only called when
        // game.getActingPlayer().hasActed() is true. If the acting player has not
        // yet acted this turn (gaze is their first/only action so far), the
        // resulting TargetSelectionState must remain uncommitted.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};

        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("home_p1".into());

        let pid = "away_p1".to_string();
        game.team_away.players.push(Player {
            id: pid.clone(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(10, 7));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));

        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some(pid.clone());
        step.start(&mut game, &mut GameRng::new(0));
        let tss = game.field_model.target_selection_state.as_ref().unwrap();
        assert!(!tss.is_committed(), "must not commit when acting player has not acted yet");
        assert!(tss.get_status() == ffb_model::model::target_selection_state::TargetSelectionStatus::SELECTED);
    }

    #[test]
    fn selecting_opponent_after_having_acted_commits() {
        // Java: hasActed() true → targetSelectionState.commit(game) is called.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};

        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("home_p1".into());
        game.acting_player.has_triggered_effect = true;

        let pid = "away_p2".to_string();
        game.team_away.players.push(Player {
            id: pid.clone(), name: "p2".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(11, 7));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING));

        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some(pid.clone());
        step.start(&mut game, &mut GameRng::new(0));
        let tss = game.field_model.target_selection_state.as_ref().unwrap();
        assert!(tss.is_committed(), "must commit when acting player has already acted");
    }

    #[test]
    fn selecting_own_teammate_returns_next() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};

        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("home_p1".into());

        // Add a home player (same team) as the target
        let pid = "home_p2".to_string();
        game.team_home.players.push(Player {
            id: pid.clone(), name: "p2".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });

        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some(pid.clone());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2020/gaze/StepSelectGazeTarget.java, the twin of StepSelectBlitzTarget's own
    /// team-mate case: a selected player of the acting team who is not the gazer fails :212 and
    /// :220, so the else at :240-243 puts the turn mode back (:241) and ends with NEXT_STEP
    /// (:242); no target selection state, no player marked.
    #[test]
    fn selecting_an_own_team_mate_restores_the_turn_mode_and_goes_on() {
        use ffb_model::model::player::Player;
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.acting_player.player_id = Some("home_p1".into());
        game.team_home.players.push(Player { id: "home_p2".into(), nr: 2, ..Default::default() });
        let mut step = StepSelectGazeTarget::new();
        step.goto_label_on_end = "END".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::SelectGazeTarget);
        let out = step.handle_command(&Action::SelectPlayer { player_id: "home_p2".into() },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, ":242 NEXT_STEP");
        assert!(out.prompt.is_none());
        assert_eq!(game.turn_mode, TurnMode::Regular, ":241 setTurnMode(getLastTurnMode())");
        assert!(game.field_model.target_selection_state.is_none());
    }

    #[test]
    fn set_parameter_goto_label_on_end() {
        let mut step = StepSelectGazeTarget::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("MY_LABEL".into())));
        assert_eq!(step.goto_label_on_end, "MY_LABEL");
    }

    #[test]
    fn set_parameter_end_player_action() {
        let mut step = StepSelectGazeTarget::new();
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

    #[test]
    fn set_parameter_end_turn() {
        let mut step = StepSelectGazeTarget::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn handle_select_player_sets_selected_id() {
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        let mut step = StepSelectGazeTarget::new();
        // SelectPlayer with an away player id — no away player registered so falls to teammate path
        let out = step.handle_command(
            &Action::SelectPlayer {player_id: "target_p".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.selected_player_id.as_deref(), Some("target_p"));
        // Not in any team → treated as active-team player → next
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_end_turn_sets_end_turn() {
        let mut game = make_game();
        let mut step = StepSelectGazeTarget::new();
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert!(step.end_turn);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_acknowledge_sets_confirmed() {
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.has_triggered_effect = true;
        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some("actor".into());
        // First call without confirm → Continue
        let out1 = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert!(step.confirmed);
        // After confirm and has_acted, goto_label_on_end is empty → NextStep
        assert_eq!(out1.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_sequence_starts_with_remove_target_selection_state() {
        let mut game = make_game();
        let mut step = StepSelectGazeTarget::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Verify the first sequence step is RemoveTargetSelectionState (from EndPlayerAction BB2020)
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn selecting_opponent_emits_select_gaze_target_event() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState};
        use std::collections::HashSet;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("gazer".into());
        game.team_away.players.push(Player {
            id: "target".into(), name: "Target".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("target", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("target", PlayerState::new(PS_STANDING));
        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some("target".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::SelectGazeTarget {
            defender_id, ..
        } if defender_id == "target")));
    }

    #[test]
    fn end_player_action_also_pushes_sequence() {
        let mut game = make_game();
        let mut step = StepSelectGazeTarget::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "EndPlayerAction sequence must be pushed");
    }

    #[test]
    fn end_player_action_restores_last_turn_mode() {
        use ffb_model::enums::TurnMode;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::SelectGazeTarget);
        game.last_turn_mode = Some(TurnMode::Regular);
        let mut step = StepSelectGazeTarget::new();
        step.end_turn = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn selecting_opponent_adds_select_gaze_target_report() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState};
        use ffb_model::report::report_id::ReportId;
        use std::collections::HashSet;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("gazer".into());
        game.team_away.players.push(Player {
            id: "target2".into(), name: "Target2".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("target2", FieldCoordinate::new(6, 6));
        game.field_model.set_player_state("target2", PlayerState::new(PS_STANDING));
        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some("target2".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SELECT_GAZE_TARGET),
            "selecting opponent must add SELECT_GAZE_TARGET report");
    }

    #[test]
    fn selecting_own_team_does_not_add_select_gaze_target_report() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("home_a".into());
        game.team_home.players.push(Player {
            id: "home_b".into(), name: "B".into(), nr: 3, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let mut step = StepSelectGazeTarget::new();
        step.selected_player_id = Some("home_b".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::SELECT_GAZE_TARGET),
            "selecting own team-mate must NOT add SELECT_GAZE_TARGET report");
    }
}
