/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.multiblock.StepBlockRollMultiple`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.mutliblock.StepBlockRollMultiple` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
///
/// Rolls block dice for each target in a multiple-block action and manages the
/// per-target re-roll / die-selection dialogs.
///
/// Differences from BB2020:
///   - Uses `BlockRollProperties` internally (Java BB2025), modelled with the same `BlockRoll`
///     struct since the fields are identical; `ReRollProperty` enum replaces `ReRollSource` objects.
///   - Supports `CLIENT_USE_HATRED` (Hatred skill re-roll) in addition to Brawler.
///   - Dialog parameters are `DialogReRollBlockForTargetsPropertiesParameter` /
///     `DialogOpponentBlockSelectionPropertiesParameter` instead of the BB2020 variants.
///   - Mascot re-roll (CONDITIONAL_REROLL inducement) is checked.
///   - `addReRollData(game, mechanic, roll)` replaces individual re-roll source adds.
///
/// First-run executeStep:
///   clearDiceDecorations; for each roll: findNrOfBlockDice; roll; addReRollData;
///   setSound(BLOCK); removeAdditionalAssist; syncGameModel → decideNextStep
///
/// Subsequent executeStep (after command):
///   if selectedTarget set: apply re-roll (Brawler / Hatred / general);
///   re-add re-roll data for remaining rolls → decideNextStep
///
/// decideNextStep:
///   unselected = rolls that still need selection
///   if empty → nextStep
///   if attackerTeamSelects && (any ownChoice || anyReRollLeft):
///     showDialog(DialogReRollBlockForTargetsPropertiesParameter) → Continue
///   else if defender has unselected → showDialog(DialogOpponentBlockSelectionPropertiesParameter)
///   else → nextStep
///
/// nextStep:
///   reverse blockRolls; for each: generateBlockEvaluationSequence → push to stack; NEXT_STEP
use ffb_model::enums::{BlockResult, ReRollSource};
use ffb_model::model::block_roll::BlockRoll;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::mixed::report_block_re_roll::ReportBlockReRoll;
use ffb_model::report::report_block::ReportBlock;
use ffb_model::report::report_block_roll::ReportBlockRoll;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{SequenceStep, Step, StepId, StepOutcome, StepParameter};
use crate::step::generator::sequence::{Sequence, labels};
use crate::step::util_server_re_roll::use_reroll;
use crate::util::server_util_block::ServerUtilBlock;
use crate::util::util_server_re_roll::UtilServerReRoll;
use ffb_mechanics::mechanics::block_result_for_roll;

/// Java: bb2020 `StepBlockRollMultiple.generateBlockEvaluationSequence(BlockRoll)`.
///
/// Builds the per-target block evaluation step sequence and returns the sequence steps plus
/// the parameters to publish. No STEADY_FOOTING steps: those are the bb2025 class's.
pub fn generate_block_evaluation_sequence(roll: &BlockRoll, params_to_consume: &[std::mem::Discriminant<StepParameter>]) -> (Vec<SequenceStep>, Vec<StepParameter>) {
    let mut seq = Sequence::new();

    seq.add(StepId::SetDefender, vec![
        StepParameter::BlockDefenderId(roll.target_id.clone().unwrap_or_default()),
    ]);

    seq.add(StepId::BlockChoice, vec![
        StepParameter::GotoLabelOnDodge(labels::DODGE_BLOCK.into()),
        StepParameter::GotoLabelOnJuggernaut(labels::BOTH_DOWN.into()),
        StepParameter::GotoLabelOnPushback(labels::PUSHBACK.into()),
        StepParameter::SuppressExtraEffectHandling(true),
        StepParameter::BlockRollId(roll.get_id()),
        StepParameter::ShowNameInReport(true),
    ]);
    seq.jump(labels::DROP_FALLING_PLAYERS);

    seq.add_labelled(StepId::BothDown, labels::BOTH_DOWN, vec![]);
    seq.add(StepId::Wrestle, vec![]);
    seq.jump(labels::DROP_FALLING_PLAYERS);

    seq.add_labelled(StepId::BlockDodge, labels::DODGE_BLOCK, vec![]);
    seq.add_labelled(StepId::Pushback, labels::PUSHBACK, vec![]);

    seq.add_labelled(StepId::DropFallingPlayers, labels::DROP_FALLING_PLAYERS, vec![]);
    seq.add(StepId::HandleDropPlayerContext, vec![]);
    // Java: sequence.add(StepId.CONSUME_PARAMETER, from(CONSUME_PARAMETER, parameterToConsume))
    if !params_to_consume.is_empty() {
        seq.add(StepId::ConsumeParameter, vec![StepParameter::ParametersToConsume(params_to_consume.to_vec())]);
    }

    // Java: publishParameter calls — downstream steps consume these.
    let selected_idx = roll.get_selected_index().max(0) as usize;
    let block_result = roll.get_block_roll()
        .get(selected_idx)
        .copied()
        .map(block_result_for_roll);

    let mut params = vec![
        StepParameter::TargetPlayerId(roll.target_id.clone()),
        StepParameter::NrOfDice(roll.get_nr_of_dice()),
        StepParameter::BlockRoll(roll.get_block_roll().to_vec()),
        StepParameter::DiceIndex(selected_idx),
    ];
    if let Some(old_state) = roll.get_old_player_state() {
        params.push(StepParameter::OldDefenderState(old_state));
    }
    if let Some(result) = block_result {
        params.push(StepParameter::BlockResult(result));
    }

    (seq.build(), params)
}

/// Java: `StepBlockRollMultiple` (bb2025/mutliblock).
pub struct StepBlockRollMultiple {
    /// Java: state.blockRolls (List<BlockRollProperties>)
    pub block_rolls: Vec<BlockRoll>,
    /// Java: state.firstRun (init true)
    pub first_run: bool,
    /// Java: state.attackerTeamSelects (init true)
    pub attacker_team_selects: bool,
    /// Next roll to emit an evaluation sequence for (see next_step's push_self iteration).
    eval_index: usize,
    /// Java: state.reRollSource — stored as name.
    pub re_roll_source: Option<String>,
    /// Java: state.selectedTarget
    pub selected_target: Option<String>,
    /// Java: state.playerIdForSingleUseReRoll
    pub player_id_for_single_use_re_roll: Option<String>,
    /// Java: parameterToConsume — Set<StepParameterKey> of parameters to consume when evaluating.
    pub parameter_to_consume: Vec<std::mem::Discriminant<StepParameter>>,
}

impl StepBlockRollMultiple {
    pub fn new() -> Self {
        Self {
            block_rolls: Vec::new(),
            first_run: true,
            attacker_team_selects: true,
            eval_index: 0,
            re_roll_source: None,
            selected_target: None,
            player_id_for_single_use_re_roll: None,
            parameter_to_consume: Vec::new(),
        }
    }

    /// Java `getSingleDieReRollSource(actingPlayer)`: the re-roll source of the acting player's
    /// UNUSED canRerollSingleDieOncePerPeriod skill (`skill.getRerollSource(SINGLE_DIE)`).
    fn single_die_re_roll_source(game: &Game) -> Option<ReRollSource> {
        let player = game.player(game.acting_player.player_id.as_deref()?)?;
        let skill = player.all_skill_ids().find(|id| {
            id.properties().contains(&NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)
                && !player.used_skills.contains(id)
                && !game.acting_player.used_skills.contains(id)
        })?;
        Some(ReRollSource::new(skill.category_and_name_for(game.rules).1))
    }

    /// Java `handleBrawler(player, blockRoll)`: one die, reported, replaces the first BOTH_DOWN
    /// that was not re-rolled yet; its index goes to the FRONT of the re-rolled indexes.
    fn handle_brawler(game: &mut Game, rng: &mut GameRng, player_id: &str, roll: &mut BlockRoll) {
        let re_rolled_die = rng.roll_block_die();
        game.report_list.add(ReportBlockReRoll::new(
            vec![re_rolled_die], Some(player_id.to_string()), Some(ReRollSource::new("Brawler"))));
        let mut brawler_index = -1;
        for i in 0..roll.get_nr_of_dice() as usize {
            let value = roll.get_block_roll().get(i).copied().unwrap_or(0);
            if block_result_for_roll(value) == BlockResult::BothDown && !roll.index_was_re_rolled(i as i32) {
                let mut updated = roll.get_block_roll().to_vec();
                updated[i] = re_rolled_die;
                roll.set_block_roll(updated);
                brawler_index = i as i32;
                break;
            }
        }
        if brawler_index >= 0 {
            let mut idxs = vec![brawler_index];
            idxs.extend_from_slice(roll.get_re_roll_dice_indexes());
            roll.set_re_roll_dice_indexes(idxs);
        }
    }

    /// Java `adjustRollForIndexedReRoll(roll, actingPlayer, propertyToMark)`: the skill is
    /// marked used, one die is rolled and reported and replaces the die at the Pro index; with
    /// no BOTH_DOWN left in the roll the Brawler source goes.
    fn adjust_roll_for_indexed_re_roll(game: &mut Game, rng: &mut GameRng, player_id: &str, roll: &mut BlockRoll,
                                       source: &ReRollSource, property_to_mark: &str) {
        if let Some(skill) = game.player(player_id).and_then(|p| p.skill_id_with_property(property_to_mark)) {
            crate::step::util_server_steps::mark_skill_used(game, player_id, skill);
        }
        let re_rolled = rng.roll_block_die();
        game.report_list.add(ReportBlockReRoll::new(
            vec![re_rolled], Some(player_id.to_string()), Some(source.clone())));
        let pro_index = roll.get_pro_index();
        let mut updated = roll.get_block_roll().to_vec();
        updated[pro_index as usize] = re_rolled;
        roll.set_block_roll(updated);
        let mut idxs = roll.get_re_roll_dice_indexes().to_vec();
        idxs.push(pro_index);
        roll.set_re_roll_dice_indexes(idxs);
        if !roll.get_block_roll().iter().any(|v| block_result_for_roll(*v) == BlockResult::BothDown) {
            roll.remove_re_roll_source(&ReRollSource::new("Brawler"));
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: ReRollSource singleDieReRollSource = getSingleDieReRollSource(actingPlayer);
        let single_die_source = Self::single_die_re_roll_source(game);
        if self.first_run {
            self.first_run = false;
            // Java's BlockRolls carry originalPlayerState from the BlockTarget objects the
            // client selected (ClientCommandSynchronousMultiBlock); Rust's BLOCK_TARGETS param
            // is id-only, so capture each target's pre-block state HERE, before any block dice.
            // Leaving it None made BlockChoice's restore paths write the DEFAULT PlayerState(0)
            // — a pushed-but-standing target vanished into the reserve box (dark_elf bb2020
            // seed 10: both of Horkon's targets went Reserve while Java kept them on-pitch).
            for roll in &mut self.block_rolls {
                if roll.get_old_player_state().is_none() {
                    if let Some(pid) = roll.target_id.clone() {
                        if let Some(st) = game.field_model.player_state(&pid) {
                            roll.old_player_state = Some(st);
                        }
                    }
                }
            }
            // Java: game.getFieldModel().clearDiceDecorations()
            game.field_model.clear_dice_decorations();

            let acting_player_id = game.acting_player.player_id.clone().unwrap_or_default();
            let team_reroll = game.player(&acting_player_id)
                .map(|p| UtilServerReRoll::is_team_re_roll_available(game, p))
                .unwrap_or(false);
            let single_use_reroll = game.player(&acting_player_id)
                .map(|p| UtilServerReRoll::is_single_use_re_roll_available(game, p))
                .unwrap_or(false);
            let pro_reroll = game.player(&acting_player_id)
                .map(|p| UtilServerReRoll::is_pro_re_roll_available(game, p))
                .unwrap_or(false);
            let brawler_available = game.player(&acting_player_id)
                .map(|p| p.has_skill_property(NamedProperties::CAN_REROLL_SINGLE_BOTH_DOWN))
                .unwrap_or(false);

            for roll in &mut self.block_rolls {
                // Java :183: ServerUtilBlock.findNrOfBlockDice(gameState, attacker, defender,
                //   true, roll.isSuccessFulDauntless(), roll.isDoubleTargetStrength(), false)
                // The full Java path folds ASSISTS into both totals (getTotalAttackerStrength +
                // findBlockStrength) with the multi-block modifiers applied to base strength;
                // pass using_multi_block=false below so they are not applied twice.
                // (Java's isValidAssist multi-block-target exclusion is a no-op here: the
                // CLIENT_SYNCHRONOUS_MULTI_BLOCK flow never calls addMultiBlockTarget.)
                let nr_of_dice = {
                    let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
                    match (
                        game.player(&acting_player_id).cloned(),
                        roll.target_id.as_deref().and_then(|id| game.player(id).cloned()),
                    ) {
                        (Some(attacker), Some(defender)) => {
                            let defender_strength = defender.strength_with_modifiers()
                                + mechanic.multi_block_defender_modifier();
                            let block_strength_attacker = mechanic.get_total_attacker_strength(
                                game, &attacker, &defender, true,
                                roll.is_successful_dauntless(), roll.is_double_target_strength(),
                                defender_strength);
                            let atk_coord = game.field_model.player_coordinates.get(&acting_player_id).copied();
                            let def_coord = game.field_model.player_coordinates.get(&defender.id).copied();
                            let block_strength_defender = match (def_coord, atk_coord) {
                                (Some(dc), Some(ac)) => crate::util::server_util_player::ServerUtilPlayer::find_block_strength_for(
                                    game, dc, defender_strength, ac, true),
                                _ => defender_strength,
                            };
                            let same_team = game.team_home.has_player(&acting_player_id)
                                == game.team_home.has_player(&defender.id);
                            ServerUtilBlock::find_nr_of_block_dice(
                                block_strength_attacker, block_strength_defender,
                                same_team, false, game.rules, false)
                        }
                        _ => 1,
                    }
                };
                roll.set_nr_of_dice(nr_of_dice.unsigned_abs() as i32);
                roll.set_own_choice(nr_of_dice > 0);

                let n = roll.get_nr_of_dice() as usize;
                let fresh: Vec<i32> = (0..n).map(|_| rng.roll_block_die()).collect();
                roll.set_block_roll(fresh);

                if team_reroll { roll.add_re_roll_source(ReRollSource::new("Team ReRoll")); }
                if single_use_reroll { roll.add_re_roll_source(ReRollSource::new("Lord of Chaos")); }
                if pro_reroll { roll.add_re_roll_source(ReRollSource::new("Pro")); }
                if brawler_available { roll.add_re_roll_source(ReRollSource::new("Brawler")); }
                if let Some(ref src) = single_die_source { roll.add_re_roll_source(src.clone()); }
            }

            self.decide_next_step(game)
        } else {
            if self.selected_target.is_some() {
                let acting_player_id = game.acting_player.player_id.clone().unwrap_or_default();
                if let Some(target) = self.selected_target.clone() {
                    if let Some(roll) = self.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some(target.as_str())) {
                        if let Some(ref source_name) = self.re_roll_source.clone() {
                            let source = ReRollSource::new(source_name.as_str());
                            // Java: getResult().addReport(new ReportBlock(defender.getId()))
                            if let Some(tid) = roll.target_id.clone() {
                                game.report_list.add(ReportBlock::new(tid));
                            }
                            // Rust's `use_reroll` knows Java's TEAM_RE_ROLL as "TRR".
                            let spend_source = if source_name == "Team ReRoll" { ReRollSource::new("TRR") } else { source.clone() };
                            if source_name == "Brawler" {
                                // Java: handleBrawler(actingPlayer.getPlayer(), roll)
                                Self::handle_brawler(game, rng, &acting_player_id, roll);
                            } else if use_reroll(game, &spend_source, &acting_player_id, rng) {
                                // Java: roll(roll, true, actingPlayer, singleDieReRollSource)
                                if source_name == "Pro" {
                                    Self::adjust_roll_for_indexed_re_roll(game, rng, &acting_player_id, roll, &source,
                                        NamedProperties::CAN_REROLL_ONCE_PER_TURN);
                                } else if single_die_source.as_ref() == Some(&source) {
                                    Self::adjust_roll_for_indexed_re_roll(game, rng, &acting_player_id, roll, &source,
                                        NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
                                } else {
                                    roll.clear_re_roll_sources();
                                    let n = roll.get_nr_of_dice() as usize;
                                    let fresh: Vec<i32> = (0..n).map(|_| rng.roll_block_die()).collect();
                                    roll.set_block_roll(fresh);
                                }
                            } else if source_name == "Pro" {
                                // Java: a failed Pro roll still uses up its die.
                                let mut idxs = roll.get_re_roll_dice_indexes().to_vec();
                                idxs.push(roll.get_pro_index());
                                roll.set_re_roll_dice_indexes(idxs);
                            }
                            if roll.get_re_roll_dice_indexes().len() == roll.get_nr_of_dice() as usize {
                                roll.clear_re_roll_sources();
                            } else {
                                roll.remove_re_roll_source(&source);
                                roll.remove_re_roll_source(&ReRollSource::new("Team ReRoll"));
                                roll.remove_re_roll_source(&ReRollSource::new("Lord of Chaos"));
                            }
                            // Java: getResult().addReport(new ReportBlockRoll(defender.getTeam().getId(), roll.getBlockRoll(), roll.getTargetId()))
                            let team_id = roll.target_id.as_deref()
                                .and_then(|tid| game.player_team_id(tid))
                                .unwrap_or("")
                                .to_string();
                            game.report_list.add(ReportBlockRoll::new(
                                team_id,
                                roll.get_block_roll().to_vec(),
                                roll.target_id.clone(),
                            ));
                        } else {
                            roll.clear_re_roll_sources();
                        }
                    }
                }
                self.re_roll_source = None;
                self.selected_target = None;
            }
            self.decide_next_step(game)
        }
    }

    /// Java: decideNextStep(Game game)
    fn decide_next_step(&mut self, game: &mut Game) -> StepOutcome {
        let any_unselected = self.block_rolls.iter().any(|r| r.needs_selection());

        if !any_unselected {
            return self.next_step(game.rules);
        }

        // Java: update re-roll sources — remove unavailable, prune Brawler/Hatred when no trigger.
        let acting_player_id = game.acting_player.player_id.clone().unwrap_or_default();
        let team_reroll = game.player(&acting_player_id)
            .map(|p| UtilServerReRoll::is_team_re_roll_available(game, p))
            .unwrap_or(false);
        let single_use = game.player(&acting_player_id)
            .map(|p| UtilServerReRoll::is_single_use_re_roll_available(game, p))
            .unwrap_or(false);
        let pro = game.player(&acting_player_id)
            .map(|p| UtilServerReRoll::is_pro_re_roll_available(game, p))
            .unwrap_or(false);

        // Java: singleDieReRollSkill = getSkillWithProperty(player, canRerollSingleDieOncePerPeriod);
        // singleDieReRollAvailable = present && !actingPlayer.isSkillUsed(skill).
        let single_die_skill = game.player(&acting_player_id)
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD));
        let single_die_gone: Option<ReRollSource> = single_die_skill
            .filter(|skill| game.acting_player.used_skills.contains(skill))
            .map(|skill| ReRollSource::new(skill.category_and_name_for(game.rules).1));

        for roll in &mut self.block_rolls {
            if !team_reroll { roll.remove_re_roll_source(&ReRollSource::new("Team ReRoll")); }
            if !single_use  { roll.remove_re_roll_source(&ReRollSource::new("Lord of Chaos")); }
            if !pro         { roll.remove_re_roll_source(&ReRollSource::new("Pro")); }
            if let Some(ref source) = single_die_gone { roll.remove_re_roll_source(source); }

            // Brawler: valid only when an un-re-rolled BOTH_DOWN die exists.
            let both_down_present = roll.get_block_roll().iter().enumerate()
                .any(|(i, &val)| !roll.index_was_re_rolled(i as i32) && block_result_for_roll(val) == BlockResult::BothDown);
            if !both_down_present {
                roll.remove_re_roll_source(&ReRollSource::new("Brawler"));
            }
        }

        // Java decideNextStep: the attacker chooses (and may re-roll) while one of his own-choice
        // rolls is open or any re-roll is left; then the defending coach picks the dice of the
        // rolls that are not the attacker's choice. One target per answer -- the dialog comes back
        // until every roll has a die (the parity agents pick die 0 of the first open target, as
        // ParityRunner does).
        let any_re_roll_left = self.block_rolls.iter().any(|r| r.has_re_rolls_left());
        if self.attacker_team_selects {
            if self.block_rolls.iter().any(|r| r.needs_selection() && r.is_own_choice()) || any_re_roll_left {
                return self.ask_for_block_dice(game, true);
            }
            self.attacker_team_selects = false;
        }
        if self.block_rolls.iter().any(|r| r.needs_selection() && !r.is_own_choice()) {
            return self.ask_for_block_dice(game, false);
        }
        self.next_step(game.rules)
    }

    /// Java :311-326: `showDialog(createAttackerDialogParameter(player, blockRolls), false)` --
    /// a `DialogReRollBlockForTargetsParameter` over every roll -- or
    /// `showDialog(createDefenderDialogParameter(otherTeam, defenderRolls), true)` -- a
    /// `DialogOpponentBlockSelectionParameter` over the rolls not the attacker's choice
    /// (:365-371). The rolls are written as `BlockRoll.toJsonValue()`.
    fn ask_for_block_dice(&mut self, game: &mut Game, attacker: bool) -> StepOutcome {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let acting_home = game.home_playing;
        let team_id = if attacker == acting_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let block_rolls: Vec<serde_json::Value> = self.block_rolls.iter()
            .filter(|r| attacker || !r.is_own_choice())
            .map(BlockRoll::to_json_value)
            .collect();
        let parameter = if attacker {
            DialogParameter::ReRollBlockForTargets(
                ffb_model::dialog::dialog_re_roll_block_for_targets_parameter::DialogReRollBlockForTargetsParameter {
                    player_id: game.acting_player.player_id.clone(),
                    block_rolls,
                })
        } else {
            DialogParameter::OpponentBlockSelection(
                ffb_model::dialog::dialog_opponent_block_selection_parameter::DialogOpponentBlockSelectionParameter {
                    team_id: Some(team_id.clone()),
                    block_rolls,
                })
        };
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, parameter, !attacker);
        let rolls: Vec<&BlockRoll> = self.block_rolls.iter().filter(|r| attacker || !r.is_own_choice()).collect();
        let targets = rolls.iter()
            .filter_map(|r| r.target_id.clone().map(|t| (t, r.needs_selection())))
            .collect();
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::BlockRollsForTargets { team_id, attacker, targets })
    }

    /// Java `BlockRollProperties` as the dialog carries it: the step's roll plus its re-roll
    /// options -- the team re-roll as a ReRollProperty (TRR), the skill sources keyed by Java's
    /// ReRolledAction name (Pro: Single Die Per Activation, Brawler: Single BothDown, Hatred:
    /// Single Skull, Consummate Professional: Single Die, Lord of Chaos: Single Block Die).
    fn block_roll_properties(roll: &BlockRoll) -> ffb_model::model::block_roll_properties::BlockRollProperties {
        use ffb_model::enums::ReRollProperty;
        let mut rr_action_to_source: Vec<(String, Option<String>)> = Vec::new();
        let mut re_roll_properties = Vec::new();
        let mut sources: Vec<&str> = roll.re_roll_sources.iter().map(|s| s.name.as_str()).collect();
        sources.sort_unstable();
        for name in sources {
            let action = match name {
                "Team ReRoll" => { re_roll_properties.push(Some(ReRollProperty::Trr)); continue; }
                "Pro" => "Single Die Per Activation",
                "Brawler" => "Single BothDown",
                "Hatred" => "Single Skull",
                "Consummate Professional" => "Single Die",
                "Lord of Chaos" => "Single Block Die",
                _ => continue,
            };
            rr_action_to_source.push((action.to_string(), Some(name.to_string())));
        }
        ffb_model::model::block_roll_properties::BlockRollProperties {
            target_id: roll.target_id.clone(),
            old_player_state: roll.old_player_state,
            successful_dauntless: roll.successful_dauntless,
            own_choice: roll.own_choice,
            double_target_strength: roll.double_target_strength,
            nr_of_dice: roll.nr_of_dice,
            id: roll.id,
            pro_index: roll.pro_index,
            block_roll: Some(roll.block_roll.clone()),
            re_roll_dice_indexes: Some(roll.re_roll_dice_indexes.clone()),
            selected_index: roll.selected_index,
            rr_action_to_source,
            re_roll_properties,
            ..Default::default()
        }
    }

    /// Java: nextStep() — reverse rolls, push evaluation sequence for each. `rules` picks the
    /// edition's sequence (bb2020 games are routed to this file too).
    fn next_step(&mut self, _rules: ffb_model::enums::Rules) -> StepOutcome {
        // Java: Collections.reverse(state.blockRolls); state.blockRolls.forEach(generate...)
        // — each generate call PUSHES its evaluation sequence and THEN publishes that roll's
        // parameters, so the publish is scoped to the just-pushed sequence (it stops at that
        // sequence's ConsumeParameter). The Rust driver applies pushes before publishes PER
        // OUTCOME, so batching both rolls starved the second sequence: both rolls' publishes
        // stopped at the FIRST sequence's ConsumeParameter and its BlockChoice ended up with
        // the SECOND roll's result while the second BlockChoice got nothing and parked
        // prompt-less (dark_elf bb2020 seed 5, Horkon's first Multiple Block). Emit ONE roll
        // per pass and push_self to resume — the reverse+LIFO in Java makes the ORIGINAL roll
        // order the evaluation order, which this iteration preserves directly.
        if let Some(roll) = self.block_rolls.get(self.eval_index).cloned() {
            self.eval_index += 1;
            let (seq, params) = generate_block_evaluation_sequence(&roll, &self.parameter_to_consume);
            let mut outcome = StepOutcome::next();
            outcome.push_self = true;
            outcome = outcome.push_seq(seq);
            for p in params {
                outcome = outcome.publish(p);
            }
            return outcome;
        }
        StepOutcome::next()
    }
}

impl Default for StepBlockRollMultiple {
    fn default() -> Self { Self::new() }
}

/// The Java `StepParameterKey` name of each StepParameter variant a multiple-block fork asks this
/// step to consume (bb2020 `StepMultipleBlockFork` PARAMETERS_TO_CONSUME), in StepParameterKey
/// declaration order. Rust keeps the keys as variant discriminants, so the name is found by a
/// sample value of the variant.
fn consumable_keys() -> Vec<(std::mem::Discriminant<StepParameter>, &'static str)> {
    use std::mem::discriminant;
    use ffb_model::enums::PlayerState;
    vec![
        (discriminant(&StepParameter::BlockResult(BlockResult::Pushback)), "BLOCK_RESULT"),
        (discriminant(&StepParameter::BlockRoll(vec![])), "BLOCK_ROLL"),
        (discriminant(&StepParameter::DefenderPushed(false)), "DEFENDER_PUSHED"),
        (discriminant(&StepParameter::DiceIndex(0)), "DICE_INDEX"),
        (discriminant(&StepParameter::FollowupChoice(false)), "FOLLOWUP_CHOICE"),
        (discriminant(&StepParameter::NrOfDice(0)), "NR_OF_DICE"),
        (discriminant(&StepParameter::OldDefenderState(PlayerState::new(0))), "OLD_DEFENDER_STATE"),
        (discriminant(&StepParameter::StartingPushbackSquare(None)), "STARTING_PUSHBACK_SQUARE"),
        (discriminant(&StepParameter::UsingStab(false)), "USING_STAB"),
    ]
}

impl Step for StepBlockRollMultiple {
    fn id(&self) -> StepId { StepId::BlockRollMultiple }

    /// Java bb2020 `StepBlockRollMultiple.toJsonValue` (:418-424): STEP_STATE (`State.toJsonValue`
    /// :443-454: BLOCK_ROLLS, PLAYER_ID = selectedTarget, FIRST_RUN, RE_ROLL_SOURCE,
    /// ATTACKER_SELECTS, PLAYER_ID_SINGLE_USE_RE_ROLL), then STEP_PARAMETER_KEYS (the
    /// `StepParameterKey.name()` of each key to consume; Java's HashSet order is not reproducible,
    /// Rust writes StepParameterKey declaration order).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use ffb_model::model::re_roll_sources;
        let mut state = serde_json::Map::new();
        state.insert("blockRolls".into(),
            serde_json::Value::Array(self.block_rolls.iter().map(BlockRoll::to_json_value).collect()));
        state.insert("playerId".into(), self.selected_target.as_deref().into());
        state.insert("firstRun".into(), self.first_run.into());
        state.insert("reRollSource".into(), self.re_roll_source.as_deref()
            .map(|s| re_roll_sources::java_name(s).unwrap_or(s)).into());
        state.insert("attackerSelects".into(), self.attacker_team_selects.into());
        state.insert("playerIdSingleUseReRoll".into(), self.player_id_for_single_use_re_roll.as_deref().into());
        obj.insert("stepState".into(), serde_json::Value::Object(state));
        let keys: Vec<String> = consumable_keys().into_iter()
            .filter(|(d, _)| self.parameter_to_consume.contains(d))
            .map(|(_, name)| name.to_string()).collect();
        obj.insert("stepParameterKeys".into(), crate::step::step_json::strings(Some(&keys)));
    }

    /// Java bb2020 `StepBlockRollMultiple.initFrom` (:427-434) and `State.initFrom` (:457-467):
    /// the state's keys back, STEP_PARAMETER_KEYS added to the set (`StepParameterKey.valueOf`).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        use ffb_model::model::re_roll_sources;
        if let Some(state) = obj.get("stepState").and_then(serde_json::Value::as_object) {
            let j = crate::step::step_json::JsonIn(state);
            self.block_rolls = state.get("blockRolls").and_then(serde_json::Value::as_array)
                .map(|a| a.iter().filter_map(|v| {
                    let mut roll = BlockRoll::default();
                    roll.init_from(v).ok().map(|_| roll)
                }).collect())
                .unwrap_or_default();
            self.selected_target = j.opt_str("playerId");
            self.first_run = j.bool("firstRun");
            self.re_roll_source = j.opt_str("reRollSource").map(|s| re_roll_sources::engine_name(&s));
            self.attacker_team_selects = j.bool("attackerSelects");
            self.player_id_for_single_use_re_roll = j.opt_str("playerIdSingleUseReRoll");
        }
        let names = crate::step::step_json::JsonIn(obj).strings("stepParameterKeys").unwrap_or_default();
        for (d, name) in consumable_keys() {
            if names.iter().any(|n| n == name) && !self.parameter_to_consume.contains(&d) {
                self.parameter_to_consume.push(d);
            }
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java handles:
        //   CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET → selectedTarget + roll indexes → execute
        //   CLIENT_USE_BRAWLER → reRollSource=BRAWLER; selectedTarget → execute
        match action {
            Action::BlockChoice { die_index, target_id } => {
                // CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET: use target_id to find correct roll.
                let idx = target_id.as_deref()
                    .and_then(|tid| self.block_rolls.iter().position(|r| r.target_id.as_deref() == Some(tid)))
                    .or_else(|| self.block_rolls.iter().position(|r| r.needs_selection()));
                if let Some(i) = idx {
                    self.block_rolls[i].set_selected_index(*die_index as i32);
                    // Java :129-130 `setSelectedIndex(command.getSelectedIndex())` and
                    // `setProIndex(command.getProIndex())`: a plain die pick is the command with no
                    // Pro die, proIndex -1 (ParityRunner RE_ROLL_BLOCK_FOR_TARGETS / the client).
                    self.block_rolls[i].set_pro_index(-1);
                    // Java: state.selectedTarget = command.getTargetId()
                    self.selected_target = self.block_rolls[i].target_id.clone();
                }
            }
            // Java CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET from the client: the re-roll source
            // (reRollSourceSuccessfully), the target, and that roll's selected / Pro / re-rolled dice.
            Action::BlockOrReRollChoiceForTarget { target_id, selected_index, pro_index, re_roll_source, any_dice_indexes } => {
                self.re_roll_source = re_roll_source.clone();
                self.selected_target = Some(target_id.clone());
                if let Some(roll) = self.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some(target_id.as_str())) {
                    roll.set_selected_index(*selected_index);
                    roll.set_pro_index(*pro_index);
                    roll.set_re_roll_dice_indexes(any_dice_indexes.clone());
                }
            }
            Action::UseBrawler { target_id } => {
                self.re_roll_source = Some("Brawler".into()); // Java ReRollSources.BRAWLER name
                self.selected_target = target_id.clone()
                    .or_else(|| {
                        self.block_rolls.iter().find(|r| r.needs_selection())
                            .and_then(|r| r.target_id.clone())
                    });
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::PlayerIdToRemove(id) => {
                self.block_rolls.retain(|r| r.target_id.as_deref() != Some(id.as_str()));
                true
            }
            StepParameter::PlayerIdDauntlessSuccess(id) => {
                if let Some(roll) = self.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some(id.as_str())) {
                    roll.set_successful_dauntless(true);
                }
                true
            }
            StepParameter::DoubleTargetStrengthForPlayer(id) => {
                if let Some(roll) = self.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some(id.as_str())) {
                    roll.set_double_target_strength(true);
                }
                false
            }
            // Java bb2020 init :76-79: new BlockRoll(target.getPlayerId(),
            // target.getOriginalPlayerState(), targets.indexOf(target)) -- the state the client
            // sent, without the selected-target mark. A target without one (an agent that sends
            // ids only) is filled from the field at the first roll.
            StepParameter::BlockTargets(ids) => {
                self.block_rolls.extend(
                    ids.iter().enumerate().map(|(i, target)| {
                        BlockRoll::new_with(
                            target.get_player_id().map(|p| p.as_str()).unwrap_or(""),
                            target.original_player_state,
                            i as i32,
                        )
                    })
                );
                true
            }
            StepParameter::ParametersToConsume(keys) => {
                self.parameter_to_consume.extend(keys.iter().cloned());
                true
            }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys (PLAYER_ID_TO_REMOVE and
    // DOUBLE_TARGET_STRENGTH_FOR_PLAYER set state without consuming).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::PlayerIdDauntlessSuccess(_))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java bb2020 `StepBlockRollMultiple.toJsonValue` (:418-424, State :443-454) and `initFrom`
    /// (:427-434, State :457-467).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepBlockRollMultiple::new();
        let mut roll = BlockRoll::new_with("d1", None, 0);
        roll.set_nr_of_dice(2);
        roll.set_block_roll(vec![3, 6]);
        roll.set_selected_index(1);
        step.block_rolls = vec![roll, BlockRoll::new_with("d2", None, 1)];
        step.first_run = false;
        step.attacker_team_selects = false;
        step.re_roll_source = Some("TRR".into());
        step.selected_target = Some("d1".into());
        step.player_id_for_single_use_re_roll = Some("p9".into());
        step.parameter_to_consume = vec![
            std::mem::discriminant(&StepParameter::UsingStab(true)),
            std::mem::discriminant(&StepParameter::BlockRoll(vec![])),
        ];
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        let state = obj["stepState"].as_object().unwrap();
        assert_eq!(state["blockRolls"].as_array().unwrap().len(), 2);
        assert_eq!(state["blockRolls"][0]["playerId"], "d1");
        assert_eq!(state["blockRolls"][0]["blockRoll"], serde_json::json!([3, 6]));
        assert_eq!(state["playerId"], "d1");
        assert_eq!(state["firstRun"], false);
        assert_eq!(state["reRollSource"], "Team ReRoll");
        assert_eq!(state["attackerSelects"], false);
        assert_eq!(state["playerIdSingleUseReRoll"], "p9");
        assert_eq!(obj["stepParameterKeys"], serde_json::json!(["BLOCK_ROLL", "USING_STAB"]));

        let mut back = StepBlockRollMultiple::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.block_rolls.len(), 2);
        assert_eq!(back.block_rolls[0].target_id.as_deref(), Some("d1"));
        assert_eq!(back.block_rolls[0].get_block_roll(), &[3, 6]);
        assert_eq!(back.block_rolls[0].get_selected_index(), 1);
        assert_eq!(back.block_rolls[1].get_id(), 1);
        assert!(!back.first_run && !back.attacker_team_selects);
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
        assert_eq!(back.selected_target.as_deref(), Some("d1"));
        assert_eq!(back.player_id_for_single_use_re_roll.as_deref(), Some("p9"));
        assert_eq!(back.parameter_to_consume.len(), 2);
        assert!(back.parameter_to_consume.contains(&std::mem::discriminant(&StepParameter::UsingStab(false))));
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.multiblock.StepBlockRollMultiple`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::BlockRollMultiple, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::multiblock::step_block_roll_multiple::"));
    }

    fn eval_roll(id: i32, die: i32) -> BlockRoll {
        let mut roll = BlockRoll::new_with("target1", None, id);
        roll.set_block_roll(vec![die]);
        roll.set_selected_index(0);
        roll.set_nr_of_dice(1);
        roll
    }

    #[test]
    fn generate_block_evaluation_sequence_has_set_defender() {
        let (seq, _params) = generate_block_evaluation_sequence(&eval_roll(0, 4), &[]);
        assert!(seq.iter().any(|s| s.step_id == StepId::SetDefender));
    }

    #[test]
    fn generate_block_evaluation_sequence_has_block_choice() {
        let (seq, _params) = generate_block_evaluation_sequence(&eval_roll(3, 2), &[]);
        let bc = seq.iter().find(|s| s.step_id == StepId::BlockChoice).expect("BlockChoice not found");
        assert!(bc.params.iter().any(|p| matches!(p, StepParameter::BlockRollId(3))));
        assert!(bc.params.iter().any(|p| matches!(p, StepParameter::SuppressExtraEffectHandling(true))));
        assert!(bc.params.iter().any(|p| matches!(p, StepParameter::ShowNameInReport(true))));
        assert!(bc.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnDodge(_))));
        assert!(bc.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnJuggernaut(_))));
        assert!(bc.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnPushback(_))));
    }

    /// Java bb2020 generateBlockEvaluationSequence: DROP_FALLING_PLAYERS is followed by
    /// HANDLE_DROP_PLAYER_CONTEXT at once; STEADY_FOOTING is the bb2025 class's.
    #[test]
    fn the_bb2020_evaluation_sequence_has_no_steady_footing() {
        let ids: Vec<StepId> = generate_block_evaluation_sequence(&eval_roll(0, 6), &[]).0
            .iter().map(|s| s.step_id).collect();
        let drop = ids.iter().position(|s| *s == StepId::DropFallingPlayers).unwrap();
        assert_eq!(ids[drop + 1], StepId::HandleDropPlayerContext);
        assert!(!ids.contains(&StepId::SteadyFooting));
    }

    #[test]
    fn generate_block_evaluation_sequence_publishes_block_result() {
        let (_seq, params) = generate_block_evaluation_sequence(&eval_roll(0, 3), &[]);
        assert!(params.iter().any(|p| matches!(p, StepParameter::BlockResult(_))));
        assert!(params.iter().any(|p| matches!(p, StepParameter::NrOfDice(_))));
        assert!(params.iter().any(|p| matches!(p, StepParameter::BlockRoll(_))));
    }

    fn add_player(game: &mut Game, home: bool, id: &str, strength: i32) {
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home {
            game.team_home.players.push(player);
        } else {
            game.team_away.players.push(player);
        }
    }

    #[test]
    fn multi_block_dice_count_folds_assists() {
        // dark_elf bb2020 seed 53 i=8: the roll phase passed RAW strengths to
        // find_nr_of_block_dice, losing every assist — Java folds them via
        // getTotalAttackerStrength + findBlockStrength. ST3 attacker (-2 multi-block)
        // with one offensive assist = 2 vs ST3 defender = -2 dice (defender's choice);
        // the raw-strength path computed 1 vs 3 → -3 → one extra d6 → RNG desync.
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        add_player(&mut game, true, "att", 3);
        add_player(&mut game, true, "ast", 3);
        add_player(&mut game, false, "def", 3);
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(13, 7));
        game.field_model.set_player_coordinate("ast", FieldCoordinate::new(13, 8));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(12, 8));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("ast", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        game.acting_player.strength = 3;
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["def".into()]));
        step.start(&mut game, &mut GameRng::new(1));
        let roll = &step.block_rolls[0];
        assert_eq!(roll.get_nr_of_dice(), 2,
            "ST3 (-2 MB, +1 assist) v ST3 must be a 2-dice block, got {}", roll.get_nr_of_dice());
        assert!(!roll.is_own_choice(), "attacker weaker → defender's choice");
    }

    /// Java bb2020 StepBlockRollMultiple.init :76-79: each roll takes the target's
    /// originalPlayerState from the BlockTarget the client sent, not the field's state (which
    /// carries the selected-target mark).
    #[test]
    fn a_roll_keeps_the_targets_original_state_from_the_command() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::block_target::BlockTarget;
        use ffb_model::model::block_kind::BlockKind;
        let mut game = make_game();
        add_player(&mut game, false, "d1", 3);
        let original = PlayerState::new(PS_STANDING).change_active(true);
        game.field_model.set_player_state("d1", original.change_selected_block_target(true));
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec![BlockTarget::new("d1", BlockKind::BLOCK, Some(original))]));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.block_rolls[0].get_old_player_state(), Some(original));
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn first_run_is_set_false_after_start() {
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        assert!(step.first_run);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!step.first_run);
    }

    #[test]
    fn default_attacker_team_selects_true() {
        let step = StepBlockRollMultiple::default();
        assert!(step.attacker_team_selects);
    }

    #[test]
    fn set_block_targets_creates_block_rolls() {
        let mut step = StepBlockRollMultiple::new();
        assert!(step.set_parameter(&StepParameter::BlockTargets(vec!["a".into(), "b".into()])));
        assert_eq!(step.block_rolls.len(), 2);
        assert_eq!(step.block_rolls[0].target_id.as_deref(), Some("a"));
    }

    #[test]
    fn player_id_to_remove_removes_roll() {
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into(), "p2".into()]));
        assert!(step.set_parameter(&StepParameter::PlayerIdToRemove("p1".into())));
        assert_eq!(step.block_rolls.len(), 1);
        assert_eq!(step.block_rolls[0].target_id.as_deref(), Some("p2"));
    }

    #[test]
    fn player_id_dauntless_success_sets_flag() {
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into()]));
        step.set_parameter(&StepParameter::PlayerIdDauntlessSuccess("p1".into()));
        assert!(step.block_rolls[0].is_successful_dauntless());
    }

    #[test]
    fn double_target_strength_returns_false() {
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into()]));
        assert!(!step.set_parameter(&StepParameter::DoubleTargetStrengthForPlayer("p1".into())));
    }

    #[test]
    fn use_brawler_sets_source() {
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into()]));
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(&Action::UseBrawler { target_id: None }, &mut game, &mut GameRng::new(0));
        // The re-roll is applied at once (Java ReRollSources.BRAWLER / HATRED): ReportBlock.
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::BLOCK));
        assert!(step.re_roll_source.is_none(), "consumed");
    }

    #[test]
    fn handle_command_returns_next_step() {
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java handleCommand :126-131: the die pick sets the roll's selectedIndex and its proIndex
    /// from the command, -1 for a pick without a Pro die (ParityRunner's
    /// ClientCommandBlockOrReRollChoiceForTarget(target, die, -1, null)).
    #[test]
    fn a_die_pick_sets_the_selected_index_and_no_pro_die() {
        let mut game = make_game();
        let mut step = re_rolling(vec![2, 5], &[], "");
        step.re_roll_source = None;
        step.selected_target = None;
        assert_eq!(step.block_rolls[0].get_pro_index(), 0, "Java's int default");
        step.handle_command(&Action::BlockChoice { die_index: 1, target_id: Some("p1".into()) }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.block_rolls[0].get_selected_index(), 1);
        assert_eq!(step.block_rolls[0].get_pro_index(), -1);
    }

    #[test]
    fn brawler_reroll_adds_block_and_block_re_roll_reports() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into()]));
        step.start(&mut game, &mut GameRng::new(0));
        step.first_run = false;
        step.selected_target = Some("p1".into());
        step.re_roll_source = Some("Brawler".into());
        if let Some(roll) = step.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some("p1")) {
            roll.set_block_roll(vec![2]); // BothDown
            roll.set_nr_of_dice(1);
        }
        step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::BLOCK));
        assert!(game.report_list.has_report(ReportId::BLOCK_RE_ROLL));
    }

    /// A step past its first run with one open roll against "p1" and the given re-roll chosen.
    fn re_rolling(dice: Vec<i32>, sources: &[&str], chosen: &str) -> StepBlockRollMultiple {
        let mut step = StepBlockRollMultiple::new();
        step.first_run = false;
        let mut roll = BlockRoll::new_with("p1", None, 0);
        roll.set_nr_of_dice(dice.len() as i32);
        roll.set_block_roll(dice);
        for s in sources {
            roll.add_re_roll_source(ReRollSource::new(*s));
        }
        step.block_rolls.push(roll);
        step.selected_target = Some("p1".into());
        step.re_roll_source = Some(chosen.into());
        step
    }

    /// Java decideNextStep :311-326 with createAttackerDialogParameter / createDefenderDialogParameter
    /// :365-371: the attacker's dialog is a DialogReRollBlockForTargetsParameter over every roll,
    /// the defender's a DialogOpponentBlockSelectionParameter over the rolls not the attacker's
    /// choice; both on the game, each roll as BlockRoll.toJsonValue.
    #[test]
    fn the_block_dice_dialogs_are_shown_on_the_game() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        let mut step = re_rolling(vec![2, 5], &["Team ReRoll"], "Team ReRoll");
        let mut own = BlockRoll::new_with("p2", None, 1);
        own.set_own_choice(true);
        own.set_block_roll(vec![4, 6]);
        step.block_rolls.push(own);
        step.ask_for_block_dice(&mut game, true);
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollBlockForTargets(p)) => {
                assert_eq!(p.player_id.as_deref(), Some("att"));
                let expected: Vec<_> = step.block_rolls.iter().map(BlockRoll::to_json_value).collect();
                assert_eq!(p.block_rolls, expected);
            }
            other => panic!("expected reRollBlockForTargets on the game, got {other:?}"),
        }
        step.ask_for_block_dice(&mut game, false);
        match &game.dialog_parameter {
            Some(DialogParameter::OpponentBlockSelection(p)) => {
                assert_eq!(p.team_id.as_deref(), Some("away"));
                assert_eq!(p.block_rolls, vec![step.block_rolls[0].to_json_value()], "only the rolls not the attacker's choice");
            }
            other => panic!("expected opponentBlockSelection on the game, got {other:?}"),
        }
    }

    fn sources(step: &StepBlockRollMultiple) -> Vec<String> {
        let mut names: Vec<String> = step.block_rolls[0].re_roll_sources.iter().map(|s| s.name.to_string()).collect();
        names.sort();
        names
    }

    /// Java handleBrawler + the block after it: the BOTH_DOWN that was not re-rolled yet is
    /// replaced and its index goes to the FRONT of the re-rolled indexes; with a die still
    /// untouched only BRAWLER, TEAM_RE_ROLL and LORD_OF_CHAOS leave the roll.
    #[test]
    fn brawler_replaces_the_first_fresh_both_down_and_keeps_the_other_skill_sources() {
        let mut game = make_game();
        let mut step = re_rolling(vec![2, 5, 2], &["Team ReRoll", "Lord of Chaos", "Brawler", "Savage Blow"], "Brawler");
        step.block_rolls[0].set_re_roll_dice_indexes(vec![1]);
        let mut rng = GameRng::new(4);
        let die = GameRng::new(4).d6();
        step.execute_step(&mut game, &mut rng);
        let roll = &step.block_rolls[0];
        assert_eq!(roll.get_block_roll(), &[die, 5, 2]);
        assert_eq!(roll.get_re_roll_dice_indexes(), &[0, 1]);
        assert_eq!(sources(&step), vec!["Savage Blow".to_string()]);
    }

    /// Java roll(roll, true, ..), the team re-roll arm: `roll.clearReRollSources()` and all the
    /// dice again -- nothing can be re-rolled after a team re-roll.
    #[test]
    fn a_team_re_roll_rolls_every_die_again_and_leaves_no_source() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player(&mut game, true, "att", 3);
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        game.turn_data_home.rerolls = 1;
        let mut step = re_rolling(vec![1, 2], &["Team ReRoll", "Brawler", "Savage Blow"], "Team ReRoll");
        step.execute_step(&mut game, &mut GameRng::new(3));
        assert_eq!(game.turn_data_home.rerolls, 0);
        assert!(sources(&step).is_empty());
        assert!(step.block_rolls[0].get_re_roll_dice_indexes().is_empty());
        assert!(game.report_list.has_report(ReportId::BLOCK_ROLL));
    }

    /// Java: `else if (UtilServerReRoll.useReRoll(this, PRO, player)) roll(..) else if (PRO)
    /// reRollDiceIndexes += proIndex` -- Pro is a roll of its own (3+ in BB2020). A failed one
    /// rolls no block die and still uses up the die it was aimed at; a passed one replaces it.
    #[test]
    fn a_pro_re_roll_needs_its_own_roll() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        let (mut failed, mut passed) = (false, false);
        for seed in 0..40u64 {
            let pro_roll = GameRng::new(seed).d6();
            let mut game = make_game();
            add_player(&mut game, true, "att", 3);
            game.team_home.players[0].starting_skills.push(SkillWithValue { skill_id: SkillId::Pro, value: None });
            game.home_playing = true;
            game.acting_player.player_id = Some("att".into());
            let mut step = re_rolling(vec![1, 2], &["Pro", "Brawler"], "Pro");
            step.block_rolls[0].set_pro_index(0);
            step.execute_step(&mut game, &mut GameRng::new(seed));
            let roll = &step.block_rolls[0];
            assert!(game.report_list.has_report(ReportId::RE_ROLL), "seed {seed}: the Pro roll is reported");
            assert_eq!(roll.get_re_roll_dice_indexes(), &[0], "seed {seed}");
            if pro_roll < 3 {
                failed = true;
                assert_eq!(roll.get_block_roll(), &[1, 2], "seed {seed}: no die re-rolled");
                assert!(!game.report_list.has_report(ReportId::BLOCK_RE_ROLL), "seed {seed}");
            } else {
                passed = true;
                assert!(game.report_list.has_report(ReportId::BLOCK_RE_ROLL), "seed {seed}");
                assert_eq!(roll.get_block_roll()[1], 2, "seed {seed}: the other die stays");
            }
        }
        assert!(failed && passed);
    }

}
