/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.AnimalSavageryBehaviour.
///
/// The mixed StepAnimalSavagery holds the state and calls the hooks; the roll, the lash-out and
/// the cancelled action are this class. `bb2020.AnimalSavageryBehaviour` runs the same body with
/// `is_bb2025 = false` (its injury mode, inline end-turn handling, ThrowTeamMate's pass flag and
/// no LASH_OUT_ENDS_ACTIVATION option).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::mixed::shared::step_animal_savagery::StepAnimalSavageryHookState;
use std::collections::HashSet;
use std::sync::Arc;
use ffb_model::enums::{ApothecaryMode, PlayerAction, ReRollSource, SkillId, PS_PRONE, PS_STANDING};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::team::Team;
use ffb_model::option::game_option_id::ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::mixed::report_animal_savagery::ReportAnimalSavagery;
use ffb_model::report::report_confusion_roll::ReportConfusionRoll;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::mechanics::minimum_roll_confusion;
use crate::drop_player_context::{DropPlayerContext, SteadyFootingContext, VictimStateKey};
use crate::injury::InjuryResult;
use crate::injury::injuryType::injury_type_block::{BlockMode, InjuryTypeBlock};
use crate::model::drop_player_context_builder::DropPlayerContextBuilder;
use crate::step::bb2025::command::{AnimalSavageryCancelActionCommand, AnimalSavageryControlCommand, StandingUpCommand};
use crate::step::framework::{DeferredCommand, StepOutcome, StepId, StepParameter};
use crate::step::util_server_injury::handle_injury;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use crate::util::UtilServerPlayerMove;

pub struct AnimalSavageryBehaviour;

impl AnimalSavageryBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(AnimalSavageryStepModifier));
        registry.register(SkillId::AnimalSavagery, sb);
    }
}

impl Default for AnimalSavageryBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct AnimalSavageryStepModifier;

impl crate::model::step_modifier::StepModifierTrait for AnimalSavageryStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::AnimalSavagery }

    fn priority(&self) -> i32 { 0 }

    /// Java: AnimalSavageryBehaviour.handleExecuteStepHook(StepAnimalSavagery step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepAnimalSavageryHookState>().expect("StepAnimalSavageryHookState");
        hs.outcome = Some(hs.execute_hook(game, rng, true));
        false
    }
}

impl StepAnimalSavageryHookState {
    /// Java: `AnimalSavageryBehaviour.handleExecuteStepHook`, bb2025 and bb2020 (`is_bb2025`).
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng, is_bb2025: bool) -> StepOutcome {
        // Java: if (StringTool.isProvided(state.playerId)) { lashOut(...); return false; }
        if let Some(target_id) = self.state.player_id.clone() {
            return self.lash_out(game, rng, target_id, is_bb2025);
        }

        // Java: if (!game.getTurnMode().checkNegatraits()) → NEXT_STEP
        if !game.turn_mode.check_negatraits() {
            return StepOutcome::next();
        }

        let acting_player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let mut outcome = StepOutcome::next();
        let mut status_failure;

        let has_skill = game
            .player(&acting_player_id)
            .map(|p| p.has_skill(SkillId::AnimalSavagery))
            .unwrap_or(false);

        if has_skill && self.state.attack_opponent.is_none() {
            status_failure = false;
            let re_rolled = self.re_rolled_action.as_deref() == Some("ANIMAL_SAVAGERY");
            let mut do_roll = true;

            // Java: reRolledAction handling (ReRolledActionFactory not ported — matches the
            // Dauntless/UnchannelledFury convention of a plain string tag).
            if re_rolled {
                if let Some(source_name) = self.re_roll_source.clone() {
                    let source = ReRollSource::new(source_name.as_str());
                    if !use_reroll(game, &source, &acting_player_id, rng) {
                        do_roll = false;
                        status_failure = true;
                    }
                } else {
                    do_roll = false;
                    status_failure = true;
                }
            } else {
                // Java: doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill)
                do_roll = game
                    .player(&acting_player_id)
                    .map(|p| p.has_skill(SkillId::AnimalSavagery)
                        && !crate::step::util_server_steps::acting_skill_used(game, &p.id, SkillId::AnimalSavagery))
                    .unwrap_or(false);
            }

            if do_roll {
                // Java: step.commitTargetSelection()
                if let Some(ts) = &mut game.field_model.target_selection_state {
                    ts.commit();
                }
                let roll = rng.d6();
                let player_action = game.acting_player.player_action;
                let good_conditions = good_conditions_for_savagery(player_action);
                let min_roll = minimum_roll_confusion(good_conditions);
                // Java `AnimalSavageryBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);
                mark_skill_used(game, &acting_player_id, SkillId::AnimalSavagery);

                let mut waiting_prompt = None;
                if !successful {
                    status_failure = true;
                    if !re_rolled {
                        if let Some(prompt) = ask_for_reroll_if_available(game, "ANIMAL_SAVAGERY", min_roll, false) {
                            self.re_rolled_action = Some("ANIMAL_SAVAGERY".into());
                            self.re_roll_source = Some("TRR".into());
                            waiting_prompt = Some(prompt);
                        }
                    }
                } else {
                    status_failure = false;
                }

                // Java: reRolled = (reRolledAction != null && reRolledAction == step.getReRolledAction()
                //                    && step.getReRollSource() != null)
                // do_roll stayed true only if !re_rolled, or re_rolled && useReRoll() succeeded
                // (which requires a source) — so within this block, `re_rolled` alone is
                // equivalent to Java's tri-part condition.
                let reported_rerolled = re_rolled;
                game.report_list.add(ReportConfusionRoll::new(
                    Some(acting_player_id.clone()),
                    successful,
                    roll,
                    min_roll,
                    reported_rerolled,
                    // The Skill serialises as its display NAME ("Animal Savagery").
                    Some(SkillId::AnimalSavagery.category_and_name_for(game.rules).1.to_string()),
                ));
                let event = GameEvent::AnimalSavagery {
                    player_id: acting_player_id.clone(),
                    roll,
                    success: successful,
                };

                if let Some(prompt) = waiting_prompt {
                    return StepOutcome::cont().with_event(event).with_prompt(prompt);
                }
                outcome = outcome.with_event(event);
            }
        } else if self.state.attack_opponent.is_some() {
            status_failure = true;
        } else {
            status_failure = false;
        }

        if !status_failure {
            return outcome;
        }

        // ── Failure branch ────────────────────────────────────────────────────
        // Java: Team team = game.getActingTeam(); Team opponentTeam = game.getOtherTeam(team);
        let home_active = game.home_playing;
        let player_coordinate = game
            .field_model
            .player_coordinate(&acting_player_id)
            .unwrap_or(FieldCoordinate::new(0, 0));

        if self.state.attack_opponent.is_none() {
            // Java: UtilCards.hasUnusedSkillWithProperty(actingPlayer, canLashOutAgainstOpponents)
            let lash_out_skill = game
                .player(&acting_player_id)
                .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_LASH_OUT_AGAINST_OPPONENTS));
            if let Some(skill_id) = lash_out_skill {
                let has_unused = crate::step::util_server_steps::acting_unused_skill_with_property(
                    game, &acting_player_id, NamedProperties::CAN_LASH_OUT_AGAINST_OPPONENTS).is_some();
                if has_unused {
                    let opponent_team: &Team = if home_active { &game.team_away } else { &game.team_home };
                    let adjacent = adjacent_targets(game, opponent_team, player_coordinate);
                    if !adjacent.is_empty() {
                        // Java: UtilServerDialog.showDialog(step.getGameState(), new DialogSkillUseParameter(
                        //   actingPlayer.getPlayerId(), player.getSkillWithProperty(canLashOutAgainstOpponents), 0), false)
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                    player_id: Some(acting_player_id.clone()),
                                    skill: Some(skill_id),
                                    minimum_roll: 0,
                                    ..Default::default()
                                },
                            ),
                            false,
                        );
                        return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                            player_id: acting_player_id.clone(),
                            skill_id: skill_id as u16,
                            skill_name: skill_id.class_name().to_string(),
                        });
                    }
                }
            }
            self.state.attack_opponent = Some(false);
        }

        let team_ref: &Team = if self.state.attack_opponent == Some(true) {
            if home_active { &game.team_away } else { &game.team_home }
        } else if home_active {
            &game.team_home
        } else {
            &game.team_away
        };
        let mut players = adjacent_targets(game, team_ref, player_coordinate);
        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RASFAIL pid={acting_player_id} at={player_coordinate:?} attack_opp={:?} targets={players:?}",
                self.state.attack_opponent);
        }

        if let Some(thrown_id) = self.state.thrown_player_id.clone() {
            if !thrown_id.is_empty() {
                players.insert(thrown_id);
            }
        }

        if players.is_empty() {
            // Java: cancelPlayerAction(step, false) [bb2020] / new AnimalSavageryCancelActionCommand()
            // .execute(step) + manual player-state change [bb2025]
            if is_bb2025 {
                AnimalSavageryCancelActionCommand.execute(game, rng);
                if let Some(state) = game.field_model.player_state(&acting_player_id) {
                    // Java: standing up -> PRONE + inactive; else STANDING + inactive + CONFUSED (the
                    // confused bit only on the standing branch). From STAND_UP_CONFUSION (upstream
                    // 8d971ca81, 0909 :171-173) the standing-up branch is confused as well.
                    let confused_standing_up = game.server_revision
                        .is_on(ffb_model::model::server_revision::sw::STAND_UP_CONFUSION);
                    let new_state = if game.acting_player.standing_up {
                        let prone = state.change_base(PS_PRONE);
                        let prone = if confused_standing_up { prone.change_confused(true) } else { prone };
                        prone.change_active(false)
                    } else {
                        state.change_base(PS_STANDING).change_active(false).change_confused(true)
                    };
                    game.field_model.set_player_state(&acting_player_id, new_state);
                }
                // Java: step.getResult().setSound(SoundId.ROAR).
                game.step_sound = Some(ffb_model::model::SoundId::ROAR);
            } else {
                cancel_player_action_bb2020(game, &acting_player_id, false);
            }
            if let Some(ts) = &mut game.field_model.target_selection_state {
                ts.failed();
            }
            game.report_list.add(ReportAnimalSavagery::new(Some(acting_player_id.clone()), None));
            return StepOutcome::goto(&self.state.goto_label_on_failure)
                .publish(StepParameter::EndPlayerAction(true));
        }

        if players.len() == 1 {
            let only = players.into_iter().next().unwrap();
            self.lash_out(game, rng, only, is_bb2025)
        } else {
            self.state.player_ids = players.clone();
            // Java: UtilServerDialog.showDialog(step.getGameState(), new DialogPlayerChoiceParameter(
            //   game.getActingTeam().getId(), ANIMAL_SAVAGERY, state.playerIds, null, 1, 1), false)
            // DEVIATION: Java's id order is its HashSet iteration order; Rust's is its own set order.
            let dialog_team_id = if home_active { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                        team_id: Some(dialog_team_id),
                        player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::ANIMAL_SAVAGERY.get_name().to_string()),
                        player_ids: players.iter().cloned().collect(),
                        descriptions: vec![],
                        max_selects: 1,
                        min_selects: 1,
                    },
                ),
                false,
            );
            StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                eligible_players: players.into_iter().collect(),
                reason: "ANIMAL_SAVAGERY".into(),
                descriptions: vec![],
            })
        }
    }

    /// Java: `AnimalSavageryBehaviour.lashOut` (bb2020/bb2025).
    pub(crate) fn lash_out(&mut self, game: &mut Game, rng: &mut GameRng, target_id: String, is_bb2025: bool) -> StepOutcome {
        let mut outcome = StepOutcome::next();

        // Java: if (StringTool.isProvided(game.getDefenderId())) publish GAZE_VICTIM_ID
        let old_defender_id = game.defender_id.clone();
        if old_defender_id.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
            outcome = outcome.publish(StepParameter::GazeVictimId(old_defender_id.clone()));
        }

        let acting_player_id = game.acting_player.player_id.clone().unwrap_or_default();
        game.defender_id = Some(target_id.clone());
        game.report_list.add(ReportAnimalSavagery::new(
            Some(acting_player_id.clone()),
            Some(target_id.clone()),
        ));

        let player_coordinate = game
            .field_model
            .player_coordinate(&target_id)
            .unwrap_or(FieldCoordinate::new(0, 0));

        let acting_home = game.team_home.has_player(&acting_player_id);
        let target_home = game.team_home.has_player(&target_id);
        let lashed_out_against_opponent = acting_home != target_home;

        // Java: InjuryTypeBlock.Mode mode = ... (bb2020: standing-up-or-different-teams →
        // DO_NOT_USE_MODIFIERS, else USE_MODIFIERS_AGAINST_TEAM_MATES; bb2025: always
        // USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES).
        let mode = if is_bb2025 {
            BlockMode::UseArmourModifiersOnlyAgainstTeamMates
        } else if game.acting_player.standing_up || lashed_out_against_opponent {
            BlockMode::DoNotUseModifiers
        } else {
            BlockMode::UseModifiersAgainstTeamMates
        };

        let mut injury_type = InjuryTypeBlock::new(mode, true);
        let injury_result = handle_injury(
            game,
            rng,
            &mut injury_type,
            Some(acting_player_id.as_str()),
            &target_id,
            player_coordinate,
            None,
            None,
            ApothecaryMode::AnimalSavagery,
        );

        let end_turn = UtilPlayer::has_ball(game, &target_id) && !lashed_out_against_opponent;

        let mut victim_state_key: Option<VictimStateKey> = None;
        let mut label: Option<String> = None;
        let mut additional_keys: Vec<VictimStateKey> = Vec::new();
        let mut deferred_commands: Vec<Arc<dyn DeferredCommand>> = Vec::new();

        if end_turn {
            if is_bb2025 {
                deferred_commands = vec![
                    Arc::new(StandingUpCommand),
                    Arc::new(AnimalSavageryCancelActionCommand),
                    Arc::new(AnimalSavageryControlCommand),
                ];
            } else {
                game.acting_player.standing_up = false;
                cancel_player_action_bb2020(game, &acting_player_id, true);
                outcome = outcome
                    .publish(StepParameter::EndPlayerAction(true))
                    .publish(StepParameter::UseAlternateLabel(true))
                    .publish(StepParameter::ThrownPlayerCoordinate(None));
            }
        } else if is_bb2025 && is_option_enabled(game, ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION) {
            AnimalSavageryCancelActionCommand.execute(game, rng);
            outcome = outcome
                .publish(StepParameter::EndPlayerAction(true))
                .publish(StepParameter::UseAlternateLabel(true));
            if let Some(state) = game.field_model.player_state(&acting_player_id) {
                let base = if game.acting_player.standing_up { PS_PRONE } else { PS_STANDING };
                let new_state = state.change_base(base).change_active(false);
                game.field_model.set_player_state(&acting_player_id, new_state);
            }
            if let Some(ts) = &mut game.field_model.target_selection_state {
                ts.failed();
            }
        } else {
            let hit_target_team_mate = Some(target_id.as_str()) == self.state.thrown_player_id.as_deref()
                || Some(target_id.as_str()) == self.state.catcher_id.as_deref();
            let (action, extra_params) = fallback_action(
                game,
                game.acting_player.player_action,
                &injury_result,
                self.state.block_defender_id.as_deref(),
                hit_target_team_mate,
                is_bb2025,
            );
            for p in extra_params {
                outcome = outcome.publish(p);
            }

            let block_and_not_opponent =
                action.map(|a| a.is_block_action()).unwrap_or(false) && !lashed_out_against_opponent;
            if block_and_not_opponent {
                label = Some(self.state.goto_label_on_failure.clone());
            } else if action.is_some() && hit_target_team_mate {
                outcome = outcome
                    .publish(StepParameter::ResetPlayerAction(action.unwrap()))
                    .publish(StepParameter::UseAlternateLabel(true))
                    .publish(StepParameter::ThrownPlayerCoordinate(None));
            } else if action.is_none() && Some(target_id.as_str()) == self.state.thrown_player_id.as_deref() {
                victim_state_key = Some(VictimStateKey::ThrownPlayerState);
                additional_keys = vec![VictimStateKey::OldDefenderState];
            } else if lashed_out_against_opponent
                && !(game
                    .acting_player
                    .player_action
                    .map(|a| a.is_block_action())
                    .unwrap_or(false)
                    && action.is_none())
            {
                UtilServerPlayerMove::update_move_squares(game, false);
                outcome = outcome
                    .publish(StepParameter::MoveStack(vec![]))
                    .publish(StepParameter::UseAlternateLabel(true));
            }
        }

        if is_bb2025 {
            let mut builder = DropPlayerContextBuilder::builder()
                .injury_result(injury_result)
                .end_turn(end_turn)
                .eligible_for_safe_pair_of_hands(true)
                .apothecary_mode(ApothecaryMode::AnimalSavagery)
                .player_id(target_id.clone());
            if let Some(l) = label {
                builder = builder.label(l);
            }
            if let Some(k) = victim_state_key {
                builder = builder.victim_state_key(k);
            }
            if !additional_keys.is_empty() {
                builder = builder.additional_victim_state_keys(additional_keys);
            }
            let dpc = builder.build();
            let ctx = SteadyFootingContext::from_drop_player_with_commands(dpc, deferred_commands);
            outcome.publish(StepParameter::SteadyFootingContext(Box::new(ctx)))
        } else {
            let mut builder = DropPlayerContextBuilder::builder()
                .injury_result(injury_result)
                .end_turn(end_turn)
                .eligible_for_safe_pair_of_hands(true)
                .apothecary_mode(ApothecaryMode::AnimalSavagery)
                .player_id(target_id.clone());
            if let Some(l) = label {
                builder = builder.label(l);
            }
            if let Some(k) = victim_state_key {
                builder = builder.victim_state_key(k);
            }
            if !additional_keys.is_empty() {
                builder = builder.additional_victim_state_keys(additional_keys);
            }
            let dpc: DropPlayerContext = builder.build();
            outcome.publish(StepParameter::DropPlayerContext(Box::new(dpc)))
        }
    }
}

/// Java: `AnimalSavageryBehaviour.adjacentTargets` (bb2020/bb2025, identical).
pub(crate) fn adjacent_targets(game: &Game, team: &Team, player_coordinate: FieldCoordinate) -> HashSet<String> {
    let mut set: HashSet<String> = UtilPlayer::find_adjacent_blockable_players(game, team, player_coordinate)
        .into_iter()
        .cloned()
        .collect();
    // Java's `game.getDefender()` is NULL during a pass or hand-over: the receiver travels in the
    // command (`ClientCommandHandOver(playerId, receiverId)`), never in the game state. Rust's
    // harness bridge instead parks the agent's activation-time target in `game.defender_id` and
    // leaves it there, because the pass sequence reads it downstream. Without this guard that
    // bridging value reaches Java's `adjacentTargets` defender branch and a confused thrower lashes
    // out at its own RECEIVER instead of losing the action — chaos_dwarf vs chaos_pact seed 16
    // step 82, Rust players={away_03} against Java {}. The receiver there is PRONE, so
    // find_adjacent_blockable_players had already (correctly) excluded it; the defender branch was
    // the only way in. Scoped to this read rather than clearing defender_id at dispatch: that was
    // measured and took goblin from 100/100 to 4/100, since the pass path needs the value.
    // The DECLARED forms count too. `PlayerAction::HandOver`/`Pass` are what the action becomes
    // once the give is actually attempted; what the agent activates is `HAND_OVER_MOVE` /
    // `PASS_MOVE`, and a negatrait rolled at the START of the activation sees that declared form.
    // Java has no defender for either, so all four must be excluded -- renegades_37733 bb2025
    // seed 23 i=63, where a HAND_OVER_MOVE Rat Ogre failed Animal Savagery and lashed out at its
    // own PRONE receiver: 2 dice Java never rolled, which shifted the NEXT player's Bone Head
    // from die 98 (=1, fail) to die 100 (=2, pass) and cost the turnover.
    let action_has_no_java_defender = matches!(
        game.acting_player.player_action,
        Some(PlayerAction::Pass)
            | Some(PlayerAction::PassMove)
            | Some(PlayerAction::HandOver)
            | Some(PlayerAction::HandOverMove)
    );
    if action_has_no_java_defender {
        return set;
    }
    if let Some(defender_id) = game.defender_id.clone() {
        if team.has_player(&defender_id) {
            if let Some(defender_coord) = game.field_model.player_coordinate(&defender_id) {
                if player_coordinate.is_adjacent(defender_coord) {
                    set.insert(defender_id);
                }
            }
        }
    }
    set
}

/// Java: `AnimalSavageryBehaviour.fallbackAction` (bb2020/bb2025; differ only in the
/// ThrowTeamMate turn-resource flag). Returns the fallback `PlayerAction` plus any extra
/// `StepParameter`s the Java method published as a side effect (`MULTIPLE_BLOCK` case).
pub(crate) fn fallback_action(
    game: &mut Game,
    player_action: Option<PlayerAction>,
    injury_result: &InjuryResult,
    old_defender_id: Option<&str>,
    hit_target_team_mate: bool,
    is_bb2025: bool,
) -> (Option<PlayerAction>, Vec<StepParameter>) {
    let mut params = Vec::new();
    let player_removed = injury_result.injury_context().is_casualty() || injury_result.injury_context().is_knocked_out();
    let defender_id = match game.defender_id.clone() {
        Some(d) => d,
        None => return (None, params),
    };

    let action = match player_action {
        Some(PlayerAction::KickTeamMate) | Some(PlayerAction::KickTeamMateMove) => {
            if hit_target_team_mate {
                game.turn_data_mut().ktm_used = true;
                game.pass_coordinate = None;
                game.field_model.range_ruler = None;
                Some(PlayerAction::KickTeamMateMove)
            } else {
                None
            }
        }
        Some(PlayerAction::HandOver) | Some(PlayerAction::HandOverMove) => {
            if hit_target_team_mate { Some(PlayerAction::HandOverMove) } else { None }
        }
        Some(PlayerAction::Pass) | Some(PlayerAction::PassMove) => {
            if hit_target_team_mate {
                game.pass_coordinate = None;
                game.acting_player.has_passed = false;
                game.field_model.range_ruler = None;
                Some(PlayerAction::Pass)
            } else {
                None
            }
        }
        Some(PlayerAction::ThrowTeamMate) | Some(PlayerAction::ThrowTeamMateMove) => {
            if player_removed && hit_target_team_mate {
                if is_bb2025 {
                    game.turn_data_mut().ttm_used = true;
                } else {
                    game.turn_data_mut().pass_used = true;
                }
                game.pass_coordinate = None;
                game.field_model.range_ruler = None;
                Some(PlayerAction::ThrowTeamMateMove)
            } else {
                None
            }
        }
        Some(PlayerAction::Blitz) | Some(PlayerAction::BlitzMove) => {
            if let Some(state) = game.field_model.player_state(&defender_id) {
                let new_state = state.remove_all_target_selections();
                game.field_model.set_player_state(&defender_id, new_state);
            }
            None
        }
        Some(a @ PlayerAction::Block) | Some(a @ PlayerAction::ViciousVines) => {
            if old_defender_id == Some(defender_id.as_str()) { Some(a) } else { None }
        }
        Some(PlayerAction::MultipleBlock) => {
            params.push(StepParameter::PlayerIdToRemove(defender_id.clone()));
            if let Some(state) = game.field_model.player_state(&defender_id) {
                let new_state = state.change_selected_block_target(false);
                game.field_model.set_player_state(&defender_id, new_state);
            }
            None
        }
        _ => None,
    };

    (action, params)
}

/// Java: `AnimalSavageryBehaviour.cancelPlayerAction` (bb2020 only — bb2025 delegates to the
/// already-ported `AnimalSavageryCancelActionCommand` for both the empty-players branch and the
/// end-turn deferred-command list).
pub(crate) fn cancel_player_action_bb2020(game: &mut Game, player_id: &str, lashed_out: bool) {
    match game.acting_player.player_action {
        Some(PlayerAction::Blitz) | Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz) => {
            game.turn_data_mut().blitz_used = true;
        }
        Some(PlayerAction::KickTeamMate) | Some(PlayerAction::KickTeamMateMove) => {
            game.turn_data_mut().ktm_used = true;
        }
        Some(PlayerAction::Pass)
        | Some(PlayerAction::PassMove)
        | Some(PlayerAction::ThrowTeamMate)
        | Some(PlayerAction::ThrowTeamMateMove) => {
            game.turn_data_mut().pass_used = true;
        }
        Some(PlayerAction::HandOver) | Some(PlayerAction::HandOverMove) => {
            game.turn_data_mut().hand_over_used = true;
        }
        Some(PlayerAction::Foul) | Some(PlayerAction::FoulMove) => {
            let allows_additional_foul = game
                .player(player_id)
                .map(|p| p.has_skill_property(NamedProperties::ALLOWS_ADDITIONAL_FOUL))
                .unwrap_or(false);
            if !allows_additional_foul {
                game.turn_data_mut().foul_used = true;
            }
        }
        _ => {}
    }

    if !lashed_out {
        if let Some(state) = game.field_model.player_state(player_id) {
            let new_state = if game.acting_player.standing_up {
                state.change_base(PS_PRONE).change_active(false)
            } else {
                state.change_base(PS_STANDING).change_active(false).change_confused(true)
            };
            game.field_model.set_player_state(player_id, new_state);
        }
        // Java: step.getResult().setSound(SoundId.ROAR).
        game.step_sound = Some(ffb_model::model::SoundId::ROAR);
    }

    game.pass_coordinate = None;
}

/// Java: `goodConditions = BlitzMove | isKickingDowned | Blitz | isBlockAction | MultipleBlock | StandUpBlitz`
pub(crate) fn good_conditions_for_savagery(player_action: Option<PlayerAction>) -> bool {
    match player_action {
        Some(pa) => {
            pa == PlayerAction::BlitzMove
                || pa.is_kicking_downed()
                || pa == PlayerAction::Blitz
                || pa.is_block_action()
                || pa == PlayerAction::MultipleBlock
                || pa == PlayerAction::StandUpBlitz
        }
        None => false,
    }
}

/// Mark a skill as used for the given player.
///
/// Java calls `actingPlayer.markSkillUsed(skill)`, which adds to the ACTING PLAYER's used-skill set
/// (and only propagates to the Player when the usage type tracks outside the activation). That set
/// feeds `ActingPlayer.hasActed()`, so a FAILED negatrait counts as "acted": at the end of the
/// activation `changeActingPlayer` then writes STANDING+inactive instead of taking the
/// `isStandingUp() || wasProne()` branch back to PRONE. Rust marked only the Player, leaving
/// `acting_player.used_skills` empty — so a prone Rat Ogre whose Unchannelled Fury failed before the
/// stand-up ended the activation PRONE in Rust and STANDING in Java (skaven bb2025 seed 30 i=29).
/// The Player is marked only for a skill tracked outside the activation (`markSkillUsed` :226),
/// so a Regular negatrait never reaches the client-visible `Player.usedSkills`.
pub(crate) fn mark_skill_used(game: &mut Game, player_id: &str, skill: SkillId) {
    crate::step::util_server_steps::mark_skill_used(game, player_id, skill);
}

// ── Tests ─────────────────────────────────────────────────────────────────────


#[cfg(test)]
mod registration_tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2025);
        let name = reg.get(SkillId::AnimalSavagery).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2025::animal_savagery_behaviour::"), "{name}");
    }

    /// 3.2.0 AnimalSavageryBehaviour :171-173: with no one to lash out at, a player who was
    /// standing up goes back Prone, not confused; 0909 (upstream 8d971ca81, switch
    /// STAND_UP_CONFUSION) adds `changeConfused(true)`.
    #[test]
    fn a_standing_up_savage_with_no_target_is_confused_from_the_switch_on() {
        use crate::step::mixed::shared::step_animal_savagery::{AnimalSavageryState, StepAnimalSavageryHookState};
        use ffb_model::enums::{PlayerState, Rules, PS_PRONE};
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, confused) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = Game::new(crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0), Rules::Bb2025);
            game.server_revision = rev;
            game.home_playing = true;
            game.team_home.players.push(ffb_model::model::player::Player { id: "p1".into(), ..Default::default() });
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.standing_up = true;
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE).change_active(true));
            // Java: `else if (state.attackOpponent != null) status = FAILURE` -- no lash-out target.
            let mut hs = StepAnimalSavageryHookState {
                state: AnimalSavageryState { attack_opponent: Some(false), ..Default::default() },
                re_rolled_action: None, re_roll_source: None, outcome: None,
            };
            hs.execute_hook(&mut game, &mut GameRng::new(0), true);
            let state = game.field_model.player_state("p1").unwrap();
            assert_eq!(state.base(), PS_PRONE, "{rev:?}");
            assert_eq!(state.is_confused(), confused, "{rev:?}");
            assert!(!state.is_active());
        }
    }
}
