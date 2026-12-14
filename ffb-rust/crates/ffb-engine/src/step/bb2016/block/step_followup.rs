/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.block.StepFollowup`.
///
/// Step in block sequence to handle followup.
///
/// Expects stepParameter DEFENDER_POSITION to be set by a preceding step.
/// Expects stepParameter FOLLOWUP_CHOICE to be set by a preceding step.
/// Expects stepParameter OLD_DEFENDER_STATE to be set by a preceding step.
///
/// Sets stepParameter COORDINATE_FROM for all steps on the stack.
/// Sets stepParameter FOLLOWUP_CHOICE for all steps on the stack.
use ffb_model::enums::{PlayerAction, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_mechanics::skills::SkillId;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::util::UtilServerPlayerMove;

/// Java: `StepFollowup` (bb2016/block).
pub struct StepFollowup {
    /// Java: `coordinateFrom`
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: `defenderPosition`
    pub defender_position: Option<FieldCoordinate>,
    /// Java: `usingSkillPreventingFollowUp` (Boolean — tristate: null/true/false)
    pub using_skill_preventing_follow_up: Option<bool>,
    /// Java: `followupChoice` (Boolean — tristate: null/true/false)
    pub followup_choice: Option<bool>,
    /// Java: `oldDefenderState`
    pub old_defender_state: Option<PlayerState>,
}

impl StepFollowup {
    pub fn new() -> Self {
        Self {
            coordinate_from: None,
            defender_position: None,
            using_skill_preventing_follow_up: None,
            followup_choice: None,
            old_defender_state: None,
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        let acting_player_id = game.acting_player.player_id.clone();
        let player_action = game.acting_player.player_action;
        let attacker_state = acting_player_id.as_deref()
            .and_then(|id| game.field_model.player_state(id))
            .unwrap_or_default();

        let mut out_params: Vec<StepParameter> = Vec::new();

        // Java: if (attackerState.isRooted()) publishParameter(FOLLOWUP_CHOICE, false)
        if attacker_state.is_rooted() {
            self.followup_choice = Some(false);
            out_params.push(StepParameter::FollowupChoice(false));
        }
        // Java: if (actingPlayer.getPlayerAction() == MULTIPLE_BLOCK)
        //   publishParameter(FOLLOWUP_CHOICE, false)
        if player_action == Some(PlayerAction::MultipleBlock) {
            self.followup_choice = Some(false);
            out_params.push(StepParameter::FollowupChoice(false));
        }

        if self.followup_choice.is_none() {
            let defender_state = game.defender_id.as_deref()
                .and_then(|id| game.field_model.player_state(id))
                .unwrap_or_default();
            let old_defender_state = self.old_defender_state.unwrap_or_default();

            // Java: Skill skillPreventsFollowingUp =
            //   game.getDefender().getSkillWithProperty(NamedProperties.preventOpponentFollowingUp)
            let defender_has_fend = game.defender_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP))
                .unwrap_or(false);
            let fend_skill_id = game.defender_id.as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| p.all_skill_ids().find(|id| id.properties().contains(&NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP)));

            // Java: if (skillPreventsFollowingUp != null && !defenderState.isProneOrStunned()
            //   && !((oldDefenderState != null) && oldDefenderState.isProneOrStunned()))
            if defender_has_fend
                && !defender_state.is_prone_or_stunned()
                && !old_defender_state.is_prone_or_stunned()
            {
                // Java: Skill skillCancelsSkillPreventingFollow = UtilCards.getSkillCancelling(actingPlayer, fendSkill)
                // Check if attacker has a skill (e.g. Juggernaut) that cancels the fend property.
                let attacker_cancels_fend = acting_player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| UtilCards::has_skill_to_cancel_property_in(p, game.rules, NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP))
                    .unwrap_or(false);
                let cancel_skill_id = if attacker_cancels_fend {
                    acting_player_id.as_deref()
                        .and_then(|id| game.player(id))
                        .and_then(|p| UtilCards::get_skill_cancelling_property_in(p, game.rules, NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP))
                } else {
                    None
                };
                let mut cancel_skill_used = false;
                if self.using_skill_preventing_follow_up.is_none() && attacker_cancels_fend {
                    let action = game.acting_player.player_action.unwrap_or(PlayerAction::Block);
                    // Java: PlayerAction.BLITZ == actingPlayer.getPlayerAction()
                    //   || (PlayerAction.MOVE == actingPlayer.getPlayerAction() && hasSkillProperty(blocksDuringMove))
                    // Note: BLITZ_MOVE is NOT included in the Java condition.
                    let is_blitz_or_blocks_during_move = action == PlayerAction::Blitz
                        || (action == PlayerAction::Move && acting_player_id.as_deref()
                            .and_then(|id| game.player(id))
                            .map(|p| p.has_skill_property(NamedProperties::BLOCKS_DURING_MOVE))
                            .unwrap_or(false));
                    if is_blitz_or_blocks_during_move {
                        self.using_skill_preventing_follow_up = Some(false);
                        cancel_skill_used = true;
                        // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skillCancelsSkillPreventingFollow, true, SkillUse.CANCEL_FEND))
                        if let (Some(ref aid), Some(csid)) = (&acting_player_id, cancel_skill_id) {
                            use ffb_model::model::skill_use::SkillUse;
                            use ffb_model::report::report_skill_use::ReportSkillUse;
                            game.report_list.add(ReportSkillUse::new(
                                Some(aid.clone()), csid, true, SkillUse::CANCEL_FEND,
                            ));
                        }
                    }
                }

                // Java: boolean defenderHasTacklezones = oldDefenderState.hasTacklezones()
                let defender_had_tacklezones = old_defender_state.has_tacklezones();

                if self.using_skill_preventing_follow_up.is_none() {
                    if !defender_had_tacklezones {
                        // Java: getResult().addReport(new ReportSkillUse(game.getDefenderId(), skillPreventsFollowingUp, false, SkillUse.NO_TACKLEZONE))
                        if let (Some(ref did), Some(fsid)) = (&game.defender_id.clone(), fend_skill_id) {
                            use ffb_model::model::skill_use::SkillUse;
                            use ffb_model::report::report_skill_use::ReportSkillUse;
                            game.report_list.add(ReportSkillUse::new(
                                Some(did.clone()), fsid, false, SkillUse::NO_TACKLEZONE,
                            ));
                        }
                        self.using_skill_preventing_follow_up = Some(false);
                    } else {
                        // Java: UtilServerDialog.showDialog(... DialogSkillUseParameter(defenderId, skill, 0) ...) → CONTINUE
                        // Emit the SkillUse prompt (same bridge as bb2025): a bare cont() waited
                        // forever -- the bb2016 Fend stall (star tier: Quetzal Leap, slann vs norse).
                        let (sk_id, sk_name) = fend_skill_id
                            .map(|s| (s as u16, s.class_name().to_string()))
                            .unwrap_or((SkillId::Fend as u16, "Fend".to_string()));
                        // Java bb2016 StepFollowup :140-141: showDialog(new
                        // DialogSkillUseParameter(defenderId, skillPreventsFollowingUp, 0), true).
                        let defender_id = game.defender_id.clone();
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                    player_id: defender_id,
                                    skill: fend_skill_id,
                                    minimum_roll: 0,
                                    ..Default::default()
                                },
                            ),
                            true,
                        );
                        let prompt = ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: game.defender_id.clone().unwrap_or_default(),
                            skill_id: sk_id,
                            skill_name: sk_name,
                        };
                        return build_outcome(out_params, StepOutcome::cont().with_prompt(prompt));
                    }
                } else {
                    if self.using_skill_preventing_follow_up == Some(true) {
                        // Java: publishParameter(FOLLOWUP_CHOICE, false)
                        self.followup_choice = Some(false);
                        out_params.push(StepParameter::FollowupChoice(false));
                    }
                    // Java: if (!cancelSkillUsed) getResult().addReport(new ReportSkillUse(game.getDefenderId(), skillPreventsFollowingUp, usingSkillPreventingFollowUp, SkillUse.STAY_AWAY_FROM_OPPONENT))
                    if !cancel_skill_used {
                        if let (Some(ref did), Some(fsid)) = (&game.defender_id.clone(), fend_skill_id) {
                            use ffb_model::model::skill_use::SkillUse;
                            use ffb_model::report::report_skill_use::ReportSkillUse;
                            game.report_list.add(ReportSkillUse::new(
                                Some(did.clone()), fsid,
                                self.using_skill_preventing_follow_up.unwrap_or(false),
                                SkillUse::STAY_AWAY_FROM_OPPONENT,
                            ));
                        }
                    }
                }
            } else {
                self.using_skill_preventing_follow_up = Some(false);
            }

            // Java: if (usingSkillPreventingFollowUp != null && !usingSkillPreventingFollowUp
            //   && activePlayer.hasSkillProperty(forceFollowup))
            //   publishParameter(FOLLOWUP_CHOICE, true)
            if self.using_skill_preventing_follow_up == Some(false) {
                let attacker_force_followup = acting_player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::FORCE_FOLLOWUP))
                    .unwrap_or(false);
                if attacker_force_followup {
                    self.followup_choice = Some(true);
                    out_params.push(StepParameter::FollowupChoice(true));
                }
            }

            // Java: if ((followupChoice == null) && (usingSkillPreventingFollowUp != null))
            //   UtilServerDialog.showDialog(DialogFollowupChoiceParameter) → CONTINUE. Emit the
            //   AgentPrompt::FollowUp so the agent can answer with Action::FollowUp (same bridge as
            //   bb2025; a bare cont() waited forever — bb2016 block-sequence stall).
            if self.followup_choice.is_none() && self.using_skill_preventing_follow_up.is_some() {
                // Java bb2016 StepFollowup :163: showDialog(new DialogFollowupChoiceParameter(), false);
                // its handler answers the owner of the acting player (U6.2 also found it missing).
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::FollowupChoice(Default::default()),
                    false,
                );
                let prompt = ffb_model::prompts::AgentPrompt::FollowUp {
                    attacker_id: acting_player_id.clone().unwrap_or_default(),
                    target_coord: self.defender_position.unwrap_or(FieldCoordinate::new(0, 0)),
                };
                return build_outcome(out_params, StepOutcome::cont().with_prompt(prompt));
            }
        }

        // Java: if (followupChoice != null) { ... }
        if let Some(choice) = self.followup_choice {
            let mut outcome = StepOutcome::next();
            for p in out_params {
                outcome = outcome.publish(p);
            }

            if choice {
                // Java: followupCoordinate = defenderPosition
                // Java: publishParameter(COORDINATE_FROM, playerCoordinate(actingPlayer))
                // Java: updatePlayerAndBallPosition(actingPlayer, followupCoordinate)
                // Java: publishParameter(PLAYER_ENTERING_SQUARE, actingPlayerId)
                // Java: updateMoveSquares(gameState, false)
                // Java: if (BLITZ) { trackNumber = new TrackNumber(coordinateFrom, currentMove - 1); add }
                // Java: getResult().setSound(SoundId.STEP)
                if let (Some(ref attacker_id), Some(followup_coord)) =
                    (acting_player_id.clone(), self.defender_position)
                {
                    let current_coord = game.field_model.player_coordinate(attacker_id)
                        .unwrap_or(FieldCoordinate::new(0, 0));
                    outcome = outcome.publish(StepParameter::CoordinateFrom(Some(current_coord)));
                    // Java AbstractStep.publishParameter :185 sets the parameter on the
                    // publishing step at once, so the TrackNumber below uses THIS coordinate.
                    self.coordinate_from = Some(current_coord);

                    // Java: updatePlayerAndBallPosition — ball follows if carried
                    if !game.field_model.ball_moving {
                        if let (Some(ball), Some(old_pos)) = (game.field_model.ball_coordinate, Some(current_coord)) {
                            if ball == old_pos {
                                game.field_model.ball_coordinate = Some(followup_coord);
                            }
                        }
                    }
                    game.field_model.set_player_coordinate(attacker_id, followup_coord);
                    UtilServerPlayerMove::update_move_squares(game, false);
                    outcome = outcome.publish(StepParameter::PlayerEnteringSquare(attacker_id.clone()));
                    if game.acting_player.player_action == Some(PlayerAction::Blitz) {
                        if let Some(from) = self.coordinate_from {
                            game.field_model.add_track_number(ffb_model::model::track_number::TrackNumber::new(
                                from, game.acting_player.current_move - 1));
                        }
                    }
                }
            } else {
                // Java: publishParameter(COORDINATE_FROM, null) → null/zero coord
                outcome = outcome.publish(StepParameter::CoordinateFrom(None));
            }

            // Java: publishParameter(DEFENDER_POSITION,
            //   game.getFieldModel().getPlayerCoordinate(game.getDefender()))
            let defender_pos = game.defender_id.as_deref()
                .and_then(|id| game.field_model.player_coordinate(id));
            if let Some(pos) = defender_pos {
                outcome = outcome.publish(StepParameter::DefenderPosition(pos));
            }
            // Java: getResult().setNextAction(StepAction.NEXT_STEP)
            return outcome;
        }

        build_outcome(out_params, StepOutcome::cont())
    }
}

fn build_outcome(params: Vec<StepParameter>, mut base: StepOutcome) -> StepOutcome {
    for p in params {
        base = base.publish(p);
    }
    base
}

impl Default for StepFollowup {
    fn default() -> Self { Self::new() }
}

impl Step for StepFollowup {
    fn id(&self) -> StepId { StepId::Followup }

    /// Java bb2016 `StepFollowup.toJsonValue` (:193-201); `usingFend` (usingSkillPreventingFollowUp)
    /// and `followupChoice` are Java `Boolean`s (:42-43), absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.coordinate_from));
        obj.insert("defenderPosition".into(), step_json::coordinate(self.defender_position));
        if let Some(v) = self.using_skill_preventing_follow_up {
            obj.insert("usingFend".into(), v.into());
        }
        if let Some(v) = self.followup_choice {
            obj.insert("followupChoice".into(), v.into());
        }
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_defender_state));
    }

    /// Java bb2016 `StepFollowup.initFrom` (:204-...): COORDINATE_FROM, DEFENDER_POSITION,
    /// USING_FEND (Boolean), FOLLOWUP_CHOICE (Boolean), OLD_DEFENDER_STATE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.defender_position = j.coordinate("defenderPosition");
        self.using_skill_preventing_follow_up = j.opt_bool("usingFend");
        self.followup_choice = j.opt_bool("followupChoice");
        self.old_defender_state = j.player_state("oldDefenderState");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: if (commandStatus == UNHANDLED_COMMAND) {
        //   case CLIENT_USE_SKILL: if (skill.hasProperty(preventOpponentFollowingUp))
        //     usingSkillPreventingFollowUp = isSkillUsed
        //   case CLIENT_FOLLOWUP_CHOICE:
        //     publishParameter(FOLLOWUP_CHOICE, isChoiceFollowup) }
        match action {
            Action::UseSkill { skill_id, use_skill } => {
                // Java: useSkillCommand.getSkill().hasSkillProperty(preventOpponentFollowingUp)
                if *skill_id == SkillId::Fend {
                    self.using_skill_preventing_follow_up = Some(*use_skill);
                }
            }
            Action::FollowUp { follow_up } => {
                // Java: publishParameter(FOLLOWUP_CHOICE, followupChoiceCommand.isChoiceFollowup())
                // The publish updates our own followupChoice via the set_parameter path.
                self.followup_choice = Some(*follow_up);
            }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: COORDINATE_FROM
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            // Java: DEFENDER_POSITION
            StepParameter::DefenderPosition(v) => { self.defender_position = Some(*v); true }
            // Java: FOLLOWUP_CHOICE
            StepParameter::FollowupChoice(v) => { self.followup_choice = Some(*v); true }
            // Java: OLD_DEFENDER_STATE
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    /// Java bb2016 StepFollowup :171-178 publishes COORDINATE_FROM (the attacker's square before
    /// the follow-up) and AbstractStep.publishParameter :185 sets it on the step itself, so a
    /// blitzer's TrackNumber lands on the square he left, numbered currentMove - 1.
    #[test]
    fn a_blitz_follow_up_leaves_a_track_number_on_the_square_left() {
        use ffb_model::enums::{PlayerAction, PlayerState};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "att".into(), name: "att".into(), nr: 1,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default() });
        game.acting_player.set_player("att".into(), PlayerAction::Blitz);
        game.acting_player.current_move = 4;
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(4, 5));
        game.field_model.set_player_state("att", PlayerState::new(ffb_model::enums::PS_MOVING));
        let mut step = StepFollowup::new();
        step.followup_choice = Some(true);
        step.defender_position = Some(FieldCoordinate::new(5, 5));
        step.using_skill_preventing_follow_up = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("att"), Some(FieldCoordinate::new(5, 5)));
        let tn: Vec<_> = game.field_model.track_numbers.iter().map(|t| (t.coordinate, t.number)).collect();
        assert_eq!(tn, vec![(Some(FieldCoordinate::new(4, 5)), 3)]);
    }

    #[test]
    fn followup_false_publishes_coordinate_from_and_next() {
        // Java: followupChoice = false → publishParameter(COORDINATE_FROM, null) → NEXT_STEP
        let mut step = StepFollowup::new();
        step.followup_choice = Some(false);
        step.using_skill_preventing_follow_up = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(_))));
    }

    /// Java StepFollowup :162-163 (bb2016): no choice yet -> DialogFollowupChoiceParameter on the game.
    #[test]
    fn the_followup_dialog_is_put_on_the_game() {
        let mut step = StepFollowup::new();
        step.using_skill_preventing_follow_up = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::FollowupChoice(_))),
            "{:?}", game.dialog_parameter);
    }

    #[test]
    fn no_choice_no_defender_stays_cont() {
        // Java: when no followupChoice and no fend skill dialog needed → CONTINUE (show dialog)
        let mut step = StepFollowup::new();
        step.using_skill_preventing_follow_up = Some(false);
        // No followupChoice set yet
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Should wait for followup dialog → CONTINUE
        assert_eq!(out.action, StepAction::Continue);
        // Java bb2016 StepFollowup :163: the DialogFollowupChoiceParameter is up, so its handler
        // (the acting player's coach) answers (FUMBBL 1964239 tape command 166).
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::FollowupChoice(_))));
    }

    #[test]
    fn set_parameter_accepted() {
        let mut step = StepFollowup::new();
        let coord = FieldCoordinate::new(3, 7);
        assert!(step.set_parameter(&StepParameter::DefenderPosition(coord)));
        assert!(step.set_parameter(&StepParameter::FollowupChoice(true)));
        assert!(step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING))));
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(coord))));
        assert_eq!(step.defender_position, Some(coord));
        assert_eq!(step.followup_choice, Some(true));
        assert!(step.old_defender_state.is_some());
        assert!(step.coordinate_from.is_some());
    }

    #[test]
    fn multiple_block_forces_no_followup() {
        // Java: if (playerAction == MULTIPLE_BLOCK) publishParameter(FOLLOWUP_CHOICE, false)
        let mut step = StepFollowup::new();
        step.using_skill_preventing_follow_up = Some(false);
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::MultipleBlock);
        let out = step.start(&mut game, &mut GameRng::new(0));
        // followupChoice forced to false → NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn followup_true_returns_next_step() {
        // Java: followupChoice = true → NEXT_STEP (no acting player set → skips move)
        let mut step = StepFollowup::new();
        step.followup_choice = Some(true);
        step.defender_position = Some(FieldCoordinate::new(6, 5));
        step.using_skill_preventing_follow_up = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn fend_no_tacklezone_emits_no_tacklezone_report() {
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        // Setup: defender has Fend, old state has no tacklezones (prone)
        let mut step = StepFollowup::new();
        // Use PS_FALLING: not prone/stunned (so fend applies), no tacklezones (so NO_TACKLEZONE fires)
        step.old_defender_state = Some(PlayerState::new(ffb_model::enums::PS_FALLING));
        let mut game = make_game();
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Fend, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_USE), "NO_TACKLEZONE must emit ReportSkillUse");
    }

    /// Java: a Fend defender that HAD tackle zones gets DialogSkillUseParameter and the step waits.
    /// Rust returned a bare cont() -- no prompt, the game stalled (star tier: bb2016 slann vs norse).
    #[test]
    fn fend_with_tacklezones_prompts_the_defender() {
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut step = StepFollowup::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        let mut game = make_game();
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Fend, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { ref player_id, .. }) if player_id == "def"),
            "{:?}", out.prompt);
        // Java StepFollowup :140-141 (bb2016): the dialog is on the game.
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(ref p))
                if p.player_id.as_deref() == Some("def") && p.skill == Some(SkillId::Fend)),
            "{:?}", game.dialog_parameter);
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Fend, use_skill: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "Fend used -> no follow-up, step completes");
    }

    #[test]
    fn juggernaut_cancels_fend_on_blitz() {
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        // Setup: defender has Fend, attacker has Juggernaut on a Blitz action.
        let mut step = StepFollowup::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING)); // PS_STANDING has tacklezones
        let mut game = make_game();
        // Add attacker with Juggernaut
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Juggernaut, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        // Add defender with Fend
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Fend, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        // Juggernaut should auto-cancel Fend → using_skill_preventing_follow_up = Some(false)
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.using_skill_preventing_follow_up, Some(false));
    }

    #[test]
    fn juggernaut_does_not_cancel_fend_on_blitz_move() {
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        // Java: the auto-cancel condition only checks BLITZ or (MOVE && blocksDuringMove) —
        // BLITZ_MOVE is deliberately excluded. On a BLITZ_MOVE action, Juggernaut must NOT
        // auto-cancel Fend; the step should instead fall through to showing the Fend dialog
        // (using_skill_preventing_follow_up stays None, action = Continue).
        let mut step = StepFollowup::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING)); // has tacklezones
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Juggernaut, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::BlitzMove);
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Fend, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.using_skill_preventing_follow_up, None,
            "BLITZ_MOVE must not trigger Juggernaut auto-cancel of Fend (Java only checks BLITZ / MOVE+blocksDuringMove)");
        assert_eq!(out.action, StepAction::Continue);
    }
}
