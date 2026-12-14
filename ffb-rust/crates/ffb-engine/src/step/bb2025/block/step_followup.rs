use ffb_model::types::FieldCoordinate;
use ffb_model::enums::{PlayerAction, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_mechanics::skills::SkillId;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::UtilServerPlayerMove;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepFollowup.
/// Handles optional attacker follow-up after a block. Fend (preventOpponentFollowingUp) and
/// Taunt (forceOpponentToFollowUp) skill dialogs require TODO stubs; movement and
/// updatePlayerAndBallPosition + PlayerEnteringSquare are wired.
pub struct StepFollowup {
    pub coordinate_from: Option<FieldCoordinate>,
    pub defender_position: Option<FieldCoordinate>,
    /// Java: usingSkillPreventingFollowUp (Boolean — tristate: null/true/false)
    pub using_skill_preventing_follow_up: Option<bool>,
    pub followup_choice: Option<bool>,
    pub old_defender_state: Option<PlayerState>,
    /// Java: usingSkillForcingFollowUp (Boolean — tristate: null/true/false)
    pub using_skill_forcing_follow_up: Option<bool>,
    /// Set when CLIENT_FOLLOWUP_CHOICE answered the dialog, so the next `execute_step` republishes
    /// it to the rest of the stack — see the note in `handle_command`.
    pending_choice_publish: Option<bool>,
}

impl StepFollowup {
    pub fn new() -> Self {
        Self {
            coordinate_from: None,
            defender_position: None,
            using_skill_preventing_follow_up: None,
            followup_choice: None,
            old_defender_state: None,
            using_skill_forcing_follow_up: None,
            pending_choice_publish: None,
        }
    }
}

impl Default for StepFollowup {
    fn default() -> Self { Self::new() }
}

impl Step for StepFollowup {
    fn id(&self) -> StepId { StepId::Followup }

    /// Java `toJsonValue` (:217-226): COORDINATE_FROM, DEFENDER_POSITION, USING_FEND,
    /// FOLLOWUP_CHOICE, OLD_DEFENDER_STATE, USING_TAUNT (the three Booleans absent while null).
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
        if let Some(v) = self.using_skill_forcing_follow_up {
            obj.insert("usingTaunt".into(), v.into());
        }
    }

    /// Java `bb2025.block.StepFollowup.initFrom`: COORDINATE_FROM, DEFENDER_POSITION,
    /// USING_FEND, FOLLOWUP_CHOICE, OLD_DEFENDER_STATE, USING_TAUNT.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.coordinate_from = j.coordinate("coordinateFrom");
        self.defender_position = j.coordinate("defenderPosition");
        self.using_skill_preventing_follow_up = j.opt_bool("usingFend");
        self.followup_choice = j.opt_bool("followupChoice");
        self.old_defender_state = j.player_state("oldDefenderState");
        self.using_skill_forcing_follow_up = j.opt_bool("usingTaunt");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseSkill { skill_id, use_skill } => {
                // Java handleCommand keys off the command skill's property (preventOpponentFollowingUp
                // → Fend decision; forceOpponentToFollowUp → Taunt decision). The parity agent answers
                // a generic SkillUse with a PLACEHOLDER skill_id (no reliable u16→SkillId map), so also
                // disambiguate by which decision is still pending: the Fend dialog is shown before the
                // Taunt dialog, so the first UseSkill answers Fend, the next answers Taunt.
                if *skill_id == SkillId::Fend || self.using_skill_preventing_follow_up.is_none() {
                    self.using_skill_preventing_follow_up = Some(*use_skill);
                } else if *skill_id == SkillId::Taunt || self.using_skill_forcing_follow_up.is_none() {
                    self.using_skill_forcing_follow_up = Some(*use_skill);
                }
            }
            Action::FollowUp { follow_up } => {
                // Java `StepFollowup.handleCommand` CLIENT_FOLLOWUP_CHOICE:
                //   publishParameter(new StepParameter(FOLLOWUP_CHOICE, cmd.isChoiceFollowup()))
                // The publish matters beyond this step: `StepPickUp.setParameter` turns
                // FOLLOWUP_CHOICE into its `ignore` flag, so a DECLINED follow-up disables the
                // pick-up that BB2020's Block/BlitzBlock sequences run right after FOLLOWUP.
                // Only setting the local field left that pick-up armed.
                self.followup_choice = Some(*follow_up);
                self.pending_choice_publish = Some(*follow_up);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            StepParameter::DefenderPosition(v) => { self.defender_position = Some(*v); true }
            StepParameter::FollowupChoice(v) => { self.followup_choice = Some(*v); true }
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            _ => false,
        }
    }
}

impl StepFollowup {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let acting_player_id = game.acting_player.player_id.clone();
        let player_action = game.acting_player.player_action;
        let attacker_state = acting_player_id.as_deref()
            .and_then(|id| game.field_model.player_state(id))
            .unwrap_or_default();
        // Java local var: SkillId skillPreventingFollowUp = UtilCards.getSkillWithProperty(pGame.getDefender(), preventOpponentFollowingUp)
        let fend_skill_id = game.defender_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.all_skill_ids().find(|id| id.properties().contains(&NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP)));
        // Java local var: SkillId skillCancelsSkillPreventingFollow = UtilCards.getSkillCancelling(attacker, skillPreventingFollowUp)
        let cancel_skill_id = acting_player_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| UtilCards::get_skill_cancelling_property_in(p, game.rules, NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP));
        let mut cancel_skill_used = false;

        // Local effective choice — mirrors Java's `publishParameter(FollowupChoice, ...)` which
        // immediately updates `followupChoice` on the current step via the stack walk.
        let mut effective_choice = self.followup_choice;
        let mut out_params: Vec<StepParameter> = Vec::new();
        if let Some(choice) = self.pending_choice_publish.take() {
            out_params.push(StepParameter::FollowupChoice(choice));
        }

        // Pinned or Vicious Vines: cannot follow up
        if attacker_state.is_pinned() || player_action == Some(PlayerAction::ViciousVines) {
            effective_choice = Some(false);
            out_params.push(StepParameter::FollowupChoice(false));
        }
        // Multiple Block: cannot follow up
        if player_action == Some(PlayerAction::MultipleBlock) {
            effective_choice = Some(false);
            out_params.push(StepParameter::FollowupChoice(false));
        }

        if effective_choice.is_none() {
            let defender_state = game.defender_id.as_deref()
                .and_then(|id| game.field_model.player_state(id))
                .unwrap_or_default();
            let old_defender_state = self.old_defender_state.unwrap_or_default();

            // Fend skill (preventOpponentFollowingUp): defender may prevent follow-up
            let defender_has_fend = game.defender_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::PREVENT_OPPONENT_FOLLOWING_UP))
                .unwrap_or(false);

            if defender_has_fend
                && !defender_state.is_prone_or_stunned()
                && !old_defender_state.is_prone_or_stunned()
            {
                // Java: check if attacker has a skill that cancels preventOpponentFollowingUp
                // (Juggernaut registers CancelSkillProperty(preventOpponentFollowingUp)).
                // Auto-cancel if action is BLITZ or (MOVE + blocksDuringMove) — Java line 130.
                let attacker_cancels_fend = acting_player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::CANCELS_PREVENT_OPPONENT_FOLLOWING_UP))
                    .unwrap_or(false);
                let action_allows_cancel = matches!(
                    game.acting_player.player_action,
                    Some(PlayerAction::Blitz)
                ) || (game.acting_player.player_action == Some(PlayerAction::Move)
                    && acting_player_id.as_deref()
                        .and_then(|id| game.player(id))
                        .map(|p| p.has_skill_property(NamedProperties::BLOCKS_DURING_MOVE))
                        .unwrap_or(false));

                // Java: `if (usingSkillPreventingFollowUp == null) { if (cancel condition) {...} }`
                // — the auto-cancel via Juggernaut only applies while no Fend decision has been
                // made yet. On a later re-entry (usingSkillPreventingFollowUp already set from a
                // prior round), this must be skipped entirely.
                if self.using_skill_preventing_follow_up.is_none()
                    && attacker_cancels_fend && action_allows_cancel
                {
                    self.using_skill_preventing_follow_up = Some(false);
                    cancel_skill_used = true;
                    // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skillCancelsSkillPreventingFollow, true, SkillUse.CANCEL_FEND))
                    if let (Some(ref aid), Some(csid)) = (&acting_player_id, cancel_skill_id) {
                        use ffb_model::model::skill_use::SkillUse;
                        use ffb_model::report::report_skill_use::ReportSkillUse;
                        game.report_list.add(ReportSkillUse::new(Some(aid.clone()), csid, true, SkillUse::CANCEL_FEND));
                    }
                }

                // Java: second, independent `if (usingSkillPreventingFollowUp == null) {...} else {...}`.
                // The two branches are mutually exclusive: the "still null" branch (dialog wait or
                // auto-fail for no tacklezones) never falls through to the publish-false/STAY_AWAY
                // reporting that only applies once a decision already exists.
                if self.using_skill_preventing_follow_up.is_none() {
                    if !old_defender_state.has_tacklezones() {
                        // Defender has no tacklezones — Fend fails automatically
                        self.using_skill_preventing_follow_up = Some(false);
                        // Java: getResult().addReport(new ReportSkillUse(game.getDefenderId(), skillPreventingFollowUp, false, SkillUse.NO_TACKLEZONE))
                        if let (Some(ref did), Some(fsid)) = (&game.defender_id.clone(), fend_skill_id) {
                            use ffb_model::model::skill_use::SkillUse;
                            use ffb_model::report::report_skill_use::ReportSkillUse;
                            game.report_list.add(ReportSkillUse::new(Some(did.clone()), fsid, false, SkillUse::NO_TACKLEZONE));
                        }
                    } else {
                        // Java: UtilServerDialog.showDialog(DialogSkillUseParameter(defenderId,
                        // skillPreventingFollowUp)). Surface it as AgentPrompt::SkillUse so the agent
                        // can answer — a bare cont() with no prompt stalls the headless driver (its
                        // loop breaks on current_prompt().is_none()), abandoning the whole game
                        // (goblin seed 21 i=99: a Fend-carrying defender). The parity agent + Parity
                        // Runner answer use=true (Fend is not in the SKILL_USE decline list) → Fend
                        // is used → follow-up prevented.
                        let (sk_id, sk_name) = fend_skill_id
                            .map(|s| (s as u16, s.class_name().to_string()))
                            .unwrap_or((SkillId::Fend as u16, "Fend".to_string()));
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
                    if let Some(true) = self.using_skill_preventing_follow_up {
                        effective_choice = Some(false);
                        out_params.push(StepParameter::FollowupChoice(false));
                    }
                    // Java: if (!cancelSkillUsed) getResult().addReport(new ReportSkillUse(defenderId, skillPreventingFollowUp, usingSkillPreventingFollowUp, SkillUse.STAY_AWAY_FROM_OPPONENT))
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

            // forceFollowup on attacker (e.g. Frenzy property): attacker must follow up
            if self.using_skill_preventing_follow_up == Some(false) {
                let attacker_force_followup = acting_player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::FORCE_FOLLOWUP))
                    .unwrap_or(false)
                    // Upstream a68cef3e7 (§U1.5 SQUIG_RAGE) :165-166, :217-220
                    // isBallAndChainBlockForcedBySquigRage: a Ball & Chain block forced by Squig
                    // Rage does not force the follow-up.
                    && !(game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE)
                        && acting_player_id.as_deref().and_then(|id| game.player(id))
                            .is_some_and(|p| p.has_skill_property(NamedProperties::MOVES_RANDOMLY))
                        && ffb_mechanics::bb2025::squig_rage_service::SquigRageService::new()
                            .is_block_action_forced_by_squig_rage(game));
                if attacker_force_followup {
                    effective_choice = Some(true);
                    out_params.push(StepParameter::FollowupChoice(true));
                }
            }

            // Taunt skill (forceOpponentToFollowUp): defender may force attacker to follow up
            let cannot_follow = attacker_state.is_pinned()
                || player_action == Some(PlayerAction::ViciousVines)
                || player_action == Some(PlayerAction::MultipleBlock);
            // Java local var: Skill skillForcesFollowup = game.getDefender().getSkillWithProperty(forceOpponentToFollowUp)
            let taunt_skill_id = game.defender_id.as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| p.all_skill_ids().find(|id| id.properties().contains(&NamedProperties::FORCE_OPPONENT_TO_FOLLOW_UP)));

            // §U1.5 TAUNT_NOT_WHEN_DISTRACTED (bf8e33160..f441545ba, end state master 08-02):
            // 0909 `bb2025/block/StepFollowup.java:169-170` adds `!defenderState.isDistracted()`
            // (the defender's current state, :125); 3.2.0 :169 asks a Confused or Hypnotized
            // defender too (tape 1966002).
            let taunt_distracted = game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::TAUNT_NOT_WHEN_DISTRACTED)
                && defender_state.is_distracted();
            if taunt_skill_id.is_some()
                && !taunt_distracted
                && effective_choice.is_none()
                && self.using_skill_preventing_follow_up == Some(false)
                && !cannot_follow
            {
                if self.using_skill_forcing_follow_up.is_none() {
                    // Java: UtilServerDialog.showDialog(DialogSkillUseParameter(defenderId,
                    // skillForcesFollowup)). Surface it as AgentPrompt::SkillUse — a bare cont() with
                    // no prompt stalls the headless driver, abandoning the game (goblin seed 21 i=99:
                    // a Taunt-carrying defender forcing the blitzer to follow up). The parity agent +
                    // ParityRunner answer use=true (Taunt is not in the SKILL_USE decline list) → the
                    // attacker is forced to follow up.
                    let (sk_id, sk_name) = taunt_skill_id
                        .map(|s| (s as u16, s.class_name().to_string()))
                        .unwrap_or((SkillId::Taunt as u16, "Taunt".to_string()));
                    let defender_id = game.defender_id.clone();
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: defender_id,
                                skill: taunt_skill_id,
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
                if let Some(true) = self.using_skill_forcing_follow_up {
                    effective_choice = Some(true);
                    out_params.push(StepParameter::FollowupChoice(true));
                }
                // Java: getResult().addReport(new ReportSkillUse(game.getDefenderId(), skillForcesFollowup, usingSkillForcingFollowUp, SkillUse.FORCE_FOLLOW_UP))
                if let (Some(ref did), Some(tsid)) = (&game.defender_id.clone(), taunt_skill_id) {
                    use ffb_model::model::skill_use::SkillUse;
                    use ffb_model::report::report_skill_use::ReportSkillUse;
                    game.report_list.add(ReportSkillUse::new(
                        Some(did.clone()), tsid,
                        self.using_skill_forcing_follow_up.unwrap_or(false),
                        SkillUse::FORCE_FOLLOW_UP,
                    ));
                }
            } else if self.using_skill_forcing_follow_up.is_none() {
                self.using_skill_forcing_follow_up = Some(false);
            }

            // No automated choice — show followup choice dialog
            if effective_choice.is_none()
                && self.using_skill_preventing_follow_up.is_some()
                && self.using_skill_forcing_follow_up != Some(true)
            {
                // Java: UtilServerDialog.showDialog(DialogFollowupChoiceParameter) — emit the
                // prompt so the agent can answer with Action::FollowUp.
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

        if let Some(choice) = effective_choice {
            let mut outcome = StepOutcome::next();
            for p in out_params {
                outcome = outcome.publish(p);
            }
            if choice {
                // Move attacker to defender's old position
                if let Some(ref attacker_id) = acting_player_id {
                    let current_coord = game.field_model.player_coordinate(attacker_id);
                    if let Some(followup_coord) = self.defender_position {
                        outcome = outcome.publish(StepParameter::CoordinateFrom(current_coord));
                        // Java AbstractStep.publishParameter :185 sets the parameter on the
                        // publishing step at once, so the TrackNumber below uses THIS coordinate
                        // (the Rust driver applies it only after the step returns; FUMBBL replay
                        // tape 1897800 cmd 151: no track number on the blitzer's follow-up).
                        self.coordinate_from = current_coord;
                        // Java: updatePlayerAndBallPosition — ball follows if carried
                        if !game.field_model.ball_moving {
                            if let (Some(old), Some(ball)) = (current_coord, game.field_model.ball_coordinate) {
                                if old == ball {
                                    game.field_model.ball_coordinate = Some(followup_coord);
                                }
                            }
                        }
                        game.field_model.set_player_coordinate(attacker_id, followup_coord);
                        UtilServerPlayerMove::update_move_squares(game, false);
                        outcome = outcome.publish(StepParameter::PlayerEnteringSquare(attacker_id.clone()));
                        // Java: if (BLITZ == playerAction) fieldModel.add(new TrackNumber(coordinateFrom,
                        // currentMove - 1)) -- coordinateFrom as just published (see above).
                        if game.acting_player.player_action == Some(PlayerAction::Blitz) {
                            if let Some(from) = self.coordinate_from {
                                game.field_model.add_track_number(ffb_model::model::track_number::TrackNumber::new(
                                    from, game.acting_player.current_move - 1));
                            }
                        }
                        game.step_sound = Some(ffb_model::model::SoundId::STEP);
                    }
                }
            } else {
                outcome = outcome.publish(StepParameter::CoordinateFrom(None));
            }
            // Publish updated defender position
            let defender_pos = game.defender_id.as_deref()
                .and_then(|id| game.field_model.player_coordinate(id));
            if let Some(pos) = defender_pos {
                outcome = outcome.publish(StepParameter::DefenderPosition(pos));
            }
            outcome
        } else {
            build_outcome(out_params, StepOutcome::cont())
        }
    }
}

/// Prepend accumulated force-publish params onto an outcome.
fn build_outcome(params: Vec<StepParameter>, mut base: StepOutcome) -> StepOutcome {
    for p in params {
        base = base.publish(p);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PS_STANDING, PlayerAction};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn seed21_taunt_defender_emits_skill_use_prompt_then_forces_followup() {
        // goblin seed 21 i=99: a Taunt (forceOpponentToFollowUp) defender. Java shows a
        // DialogSkillUseParameter; Rust must surface it as AgentPrompt::SkillUse — the old bare
        // cont() stub had NO prompt and stalled the headless driver (game abandoned). The parity
        // agent + ParityRunner answer use=true (Taunt not in the SKILL_USE decline list) → the
        // blitzer is forced to follow up.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId, PlayerState};
        let mut game = make_game();
        let mk = |id: &str, skills: Vec<SkillId>| {
            let mut p = Player {
                id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                ..Default::default()
            };
            for s in skills { p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue::new(s)); }
            p
        };
        game.team_home.players.push(mk("att", vec![]));
        game.team_away.players.push(mk("def", vec![SkillId::Taunt]));
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.acting_player.set_player("att".into(), PlayerAction::Blitz);
        game.defender_id = Some("def".into());

        let mut step = StepFollowup::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Taunt"),
            "Taunt defender must surface a SkillUse(Taunt) prompt, got {:?}", out.prompt);

        // use=true → attacker forced to follow up (moves to defender's square).
        let out2 = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Taunt, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(out2.action, StepAction::NextStep);
    }

    /// §U1.5 TAUNT_NOT_WHEN_DISTRACTED (upstream bf8e33160..f441545ba, end state master 08-02;
    /// tape 1966002, a Confused Taunt defender knocked down by a blitz). 3.2.0
    /// `bb2025/block/StepFollowup.java:169` shows the Taunt dialog whatever the defender's state;
    /// 0909 :169-170 skips it when `defenderState.isDistracted()` (:125, the current state).
    #[test]
    fn a_distracted_defender_gets_no_taunt_dialog_from_the_switch_on() {
        use ffb_model::model::player::Player;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId, PlayerState, PS_FALLING};
        let run = |revision: ServerRevision, confused: bool| {
            let mut game = make_game();
            game.server_revision = revision;
            let mk = |id: &str, skills: Vec<SkillId>| {
                let mut p = Player {
                    id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
                    player_type: PlayerType::Regular, gender: PlayerGender::Male,
                    movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                    ..Default::default()
                };
                for s in skills { p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue::new(s)); }
                p
            };
            game.team_home.players.push(mk("att", vec![]));
            game.team_away.players.push(mk("def", vec![SkillId::Taunt]));
            game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
            game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
            game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
            game.field_model.set_player_state("def", PlayerState::new(PS_FALLING).change_confused(confused));
            game.acting_player.set_player("att".into(), PlayerAction::Blitz);
            game.defender_id = Some("def".into());
            let mut step = StepFollowup::new();
            step.old_defender_state = Some(PlayerState::new(PS_STANDING).change_confused(confused));
            let out = step.start(&mut game, &mut GameRng::new(0));
            matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Taunt")
        };
        assert!(run(ServerRevision::base(), true), "3.2.0: a Confused defender is asked for Taunt");
        assert!(!run(ServerRevision::at("0909").unwrap(), true), "0909: no Taunt for a Confused defender");
        assert!(run(ServerRevision::at("0909").unwrap(), false), "0909: a falling, not distracted defender still is");
    }

    #[test]
    fn no_followup_choice_with_no_defender_stays_cont() {
        // When there is no defender the Fend/Taunt/forceFollowup checks all fall through
        // and the step shows a dialog → CONTINUE
        let mut step = StepFollowup::new();
        step.using_skill_preventing_follow_up = Some(false);
        step.using_skill_forcing_follow_up = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // followup_choice is None, no conditions override → wait for choice dialog → CONTINUE
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn followup_true_moves_attacker_to_defender_position() {
        let mut step = StepFollowup::new();
        step.followup_choice = Some(true);
        step.defender_position = Some(FieldCoordinate::new(5, 5));
        step.using_skill_preventing_follow_up = Some(false);
        step.using_skill_forcing_follow_up = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java StepFollowup :193-201 publishes COORDINATE_FROM (the attacker's square before the
    /// follow-up) and AbstractStep.publishParameter :185 sets it on the step itself, so a blitzer's
    /// TrackNumber lands on the square he left, numbered currentMove - 1.
    #[test]
    fn a_blitz_follow_up_leaves_a_track_number_on_the_square_left() {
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
        step.using_skill_forcing_follow_up = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.player_coordinate("att"), Some(FieldCoordinate::new(5, 5)));
        let tn: Vec<_> = game.field_model.track_numbers.iter().map(|t| (t.coordinate, t.number)).collect();
        assert_eq!(tn, vec![(Some(FieldCoordinate::new(4, 5)), 3)]);
    }

    #[test]
    fn followup_false_publishes_coordinate_from_zero() {
        let mut step = StepFollowup::new();
        step.followup_choice = Some(false);
        step.using_skill_preventing_follow_up = Some(false);
        step.using_skill_forcing_follow_up = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Should publish CoordinateFrom(0,0) for no-followup path
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(_))));
    }

    /// Java `handleCommand` CLIENT_FOLLOWUP_CHOICE publishes FOLLOWUP_CHOICE to the whole stack,
    /// not just to this step. `StepPickUp.setParameter` turns it into its `ignore` flag, so a
    /// declined follow-up must disable the pick-up BB2020's Block sequence runs right after
    /// FOLLOWUP. Rust only set the local field, leaving that pick-up armed and rolling a d6 Java
    /// never rolls (goblin bb2020 seed 50).
    #[test]
    fn answering_the_followup_dialog_republishes_the_choice() {
        for choice in [false, true] {
            let mut step = StepFollowup::new();
            step.using_skill_preventing_follow_up = Some(false);
            step.using_skill_forcing_follow_up = Some(false);
            let mut game = make_game();
            let out = step.handle_command(
                &Action::FollowUp { follow_up: choice },
                &mut game,
                &mut GameRng::new(0),
            );
            assert!(
                out.published.iter().any(|p| matches!(p, StepParameter::FollowupChoice(v) if *v == choice)),
                "choice {choice} not republished: {:?}", out.published);
        }
    }

    #[test]
    fn vicious_vines_forces_no_followup() {
        let mut step = StepFollowup::new();
        step.using_skill_preventing_follow_up = Some(false);
        step.using_skill_forcing_follow_up = Some(false);
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::ViciousVines);
        // Should automatically set followup to false, then proceed
        let out = step.start(&mut game, &mut GameRng::new(0));
        // ViciousVines forces false → NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn multiple_block_forces_no_followup() {
        let mut step = StepFollowup::new();
        step.using_skill_preventing_follow_up = Some(false);
        step.using_skill_forcing_follow_up = Some(false);
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::MultipleBlock);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_defender_position_accepted() {
        let mut step = StepFollowup::new();
        let coord = FieldCoordinate::new(3, 7);
        step.set_parameter(&StepParameter::DefenderPosition(coord));
        assert_eq!(step.defender_position, Some(coord));
    }

    #[test]
    fn fend_no_tacklezone_emits_no_tacklezone_report() {
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId, PS_FALLING};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "attacker".into(), name: "attacker".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 4, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.team_away.players.push(Player {
            id: "defender".into(), name: "defender".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Fend, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let falling_state = PlayerState::new(PS_FALLING);
        game.field_model.set_player_state("defender", falling_state);
        game.acting_player.player_id = Some("attacker".into());
        game.defender_id = Some("defender".into());
        let mut step = StepFollowup::new();
        step.old_defender_state = Some(PlayerState::new(PS_FALLING));
        step.using_skill_forcing_follow_up = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_USE), "Fend no-tacklezone path must emit ReportSkillUse");
    }

    #[test]
    fn fend_no_tacklezone_emits_exactly_one_report() {
        // Java: the "usingSkillPreventingFollowUp == null" branch (dialog-wait / auto-fail for
        // no tacklezones) and the "already decided" branch (publish false + STAY_AWAY report) are
        // mutually exclusive `if`/`else` — a single executeStep() call must never emit both a
        // NO_TACKLEZONE report and a STAY_AWAY_FROM_OPPONENT report.
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId, PS_FALLING};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "attacker".into(), name: "attacker".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 4, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.team_away.players.push(Player {
            id: "defender".into(), name: "defender".into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Fend, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let falling_state = PlayerState::new(PS_FALLING);
        game.field_model.set_player_state("defender", falling_state);
        game.acting_player.player_id = Some("attacker".into());
        game.defender_id = Some("defender".into());
        let mut step = StepFollowup::new();
        step.old_defender_state = Some(PlayerState::new(PS_FALLING));
        step.using_skill_forcing_follow_up = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        let count = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::SKILL_USE)
            .count();
        assert_eq!(count, 1,
            "expected exactly one SKILL_USE report (NO_TACKLEZONE only), got {count} — \
             the null/already-decided branches must be mutually exclusive as in Java");
    }
}
