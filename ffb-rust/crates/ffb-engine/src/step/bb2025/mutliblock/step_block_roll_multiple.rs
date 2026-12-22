/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.mutliblock.StepBlockRollMultiple`.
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
use crate::step::framework::{Step, StepId, StepOutcome, StepParameter};
use crate::step::framework::SequenceStep;
use crate::step::generator::sequence::{Sequence, labels};

/// Java: bb2025 `StepBlockRollMultiple.generateBlockEvaluationSequence(BlockRoll)`.
///
/// Builds the per-target block evaluation step sequence and returns the sequence steps plus
/// the parameters to publish. STEADY_FOOTING(DEFENDER) and STEADY_FOOTING(ATTACKER) sit
/// between DROP_FALLING_PLAYERS and HANDLE_DROP_PLAYER_CONTEXT (the bb2020 class has neither).
pub fn generate_block_evaluation_sequence(roll: &BlockRoll, params_to_consume: &[std::mem::Discriminant<StepParameter>]) -> (Vec<SequenceStep>, Vec<StepParameter>) {
    use ffb_model::enums::ApothecaryMode;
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
    seq.add(StepId::SteadyFooting, vec![StepParameter::ApothecaryMode(ApothecaryMode::Defender)]);
    seq.add(StepId::SteadyFooting, vec![StepParameter::ApothecaryMode(ApothecaryMode::Attacker)]);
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
use crate::step::util_server_re_roll::use_reroll;
use crate::util::server_util_block::ServerUtilBlock;
use crate::util::util_server_re_roll::UtilServerReRoll;
use ffb_mechanics::mechanics::block_result_for_roll;

/// Java: `StepBlockRollMultiple` (bb2025/mutliblock).
pub struct StepBlockRollMultiple {
    /// Java: state.blockRolls (List<BlockRollProperties>)
    pub block_rolls: Vec<BlockRoll>,
    /// Java: state.firstRun (init true)
    pub first_run: bool,
    /// Java: state.attackerTeamSelects (init true)
    pub attacker_team_selects: bool,
    /// Java: state.reRollSource — stored as name.
    pub re_roll_source: Option<String>,
    /// Java: state.selectedTarget
    pub selected_target: Option<String>,
    /// Java: state.playerIdForSingleUseReRoll
    pub player_id_for_single_use_re_roll: Option<String>,
    /// Java: parameterToConsume — Set<StepParameterKey> of parameters to consume when evaluating.
    pub parameter_to_consume: Vec<std::mem::Discriminant<StepParameter>>,
    /// The non-actual re-roll property each roll (by BlockRoll id) carries from Java 3.2.0
    /// `addReRollData`'s `mechanic.findAdditionalReRollProperty(game.getTurnData()).ifPresent(roll::add)`
    /// (StepBlockRollMultiple.java:341): BRILLIANT_COACHING / PUMP_UP_THE_CROWD / SHOW_STAR. It stays
    /// on the roll until Java's `roll.clearReRolls()` (:264, :275) and is re-added with the rest.
    pub additional_re_roll_properties: std::collections::BTreeMap<i32, ffb_model::enums::ReRollProperty>,
}

impl StepBlockRollMultiple {
    pub fn new() -> Self {
        Self {
            block_rolls: Vec::new(),
            first_run: true,
            attacker_team_selects: true,
            re_roll_source: None,
            selected_target: None,
            player_id_for_single_use_re_roll: None,
            parameter_to_consume: Vec::new(),
            additional_re_roll_properties: std::collections::BTreeMap::new(),
        }
    }

    /// Java 3.2.0 bb2025 `addReRollData` :341 `mechanic.findAdditionalReRollProperty(game.getTurnData())`
    /// (the acting team's turn data). bb2020's StepBlockRollMultiple has no such call; with
    /// EXPLICIT_TEAM_RE_ROLL_SOURCES on, head's addReRollData lists `findTeamReRollProperties`
    /// instead (ask_for_block_dice), which carries no additional property.
    fn additional_re_roll_property(game: &Game) -> Option<ffb_model::enums::ReRollProperty> {
        if game.rules != ffb_model::enums::Rules::Bb2025
            || crate::step::util_server_re_roll::explicit_team_re_roll_sources(game)
        {
            return None;
        }
        crate::mechanic::roll_mechanic_for(game.rules).find_additional_re_roll_property(game.turn_data())
    }

    /// Java `addReRollData`'s additional property for one roll (:341): set when present, else none
    /// (the roll's `clearReRolls()` before it removed the old one).
    fn set_additional_re_roll_property(&mut self, game: &Game, roll_id: i32) {
        match Self::additional_re_roll_property(game) {
            Some(p) => { self.additional_re_roll_properties.insert(roll_id, p); }
            None => { self.additional_re_roll_properties.remove(&roll_id); }
        }
    }

    /// `block_roll_properties` plus the roll's additional re-roll property (Java :336-341 order:
    /// TRR, then the additional one).
    fn roll_properties(&self, roll: &BlockRoll) -> ffb_model::model::block_roll_properties::BlockRollProperties {
        let mut p = Self::block_roll_properties(roll);
        if let Some(extra) = self.additional_re_roll_properties.get(&roll.id) {
            p.re_roll_properties.push(Some(*extra));
        }
        p
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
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
            // Java bb2025 StepBlockRollMultiple.evaluateHatredAvailability (:378-398): Hatred is
            // listed only when `game.getDefender()`'s position keywords meet the skill's values
            // (`hatredPresent`, :385-388), as the single-block step's twin checks. Rust listed it
            // for any Hatred carrier (cert25 star necromantic_vs_ogre bb2025 seed 1204899, U6.2
            // ACTIONS: `Single Skull=Hatred` Java never offered).
            let hatred_available = game.player(&acting_player_id)
                .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_REROLL_SINGLE_SKULL)
                    .map(|hatred| p.skill_value_excluding_temporary_ones(hatred).unwrap_or_default().to_lowercase()))
                .map(|hated| game.defender_id.as_deref().and_then(|d| game.player(d))
                    .map(|def| def.keywords.iter().any(|k| !hated.is_empty() && hated.contains(&k.to_lowercase())))
                    .unwrap_or(false))
                .unwrap_or(false);
            let single_die_source: Option<ReRollSource> = game.player(&acting_player_id)
                .filter(|p| p.has_skill_property_in(game.rules, NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD))
                .map(|_| ReRollSource::new("Consummate Professional"));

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
                                (Some(_), Some(_)) => crate::util::server_util_player::ServerUtilPlayer::find_block_strength_of(
                                    game, &defender.id, defender_strength, &acting_player_id, true),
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
                if hatred_available { roll.add_re_roll_source(ReRollSource::new("Hatred")); }
                if let Some(ref src) = single_die_source { roll.add_re_roll_source(src.clone()); }
                // Java StepBlockRollMultiple:233, after addReRollData.
                game.step_sound = Some(ffb_model::model::SoundId::BLOCK);
                // Java :234 getGameState().removeAdditionalAssist(actingTeam) (3.2.0; Rust had
                // dropped it, so a Cheering Fans assist survived a multiple block).
                if game.home_playing {
                    game.home_additional_assists = 0;
                } else {
                    game.away_additional_assists = 0;
                }
                // CHEERING_FANS_IN_TURN_DATA (n36; StepBlockRollMultiple.java:243 at 0909).
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::CHEERING_FANS_IN_TURN_DATA) {
                    game.turn_data_mut().cheering_fans_block_assist = 0;
                }
            }

            // Java :231 addReRollData for every roll: its additional property (:341).
            let ids: Vec<i32> = self.block_rolls.iter().map(|r| r.id).collect();
            for id in ids {
                self.set_additional_re_roll_property(game, id);
            }

            self.decide_next_step(game)
        } else {
            if self.selected_target.is_some() {
                // Java :264 the selected roll's clearReRolls(); :274-277 every roll with re-rolls
                // left (judged on its sources before this pass's pruning) is cleared and gets
                // addReRollData again. A roll with none left keeps what it had.
                let selected = self.selected_target.clone();
                let refreshed: Vec<i32> = self.block_rolls.iter()
                    .filter(|r| r.target_id != selected && r.has_re_rolls_left())
                    .map(|r| r.id).collect();
                if let Some(r) = self.block_rolls.iter().find(|r| r.target_id == selected) {
                    self.additional_re_roll_properties.remove(&r.id);
                }
                let acting_player_id = game.acting_player.player_id.clone().unwrap_or_default();
                if let Some(target) = self.selected_target.clone() {
                    if let Some(roll) = self.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some(target.as_str())) {
                        if let Some(ref source_name) = self.re_roll_source.clone() {
                            let source = ReRollSource::new(source_name.as_str());
                            // Java: getResult().addReport(new ReportBlock(defender.getId()))
                            if let Some(tid) = roll.target_id.clone() {
                                game.report_list.add(ReportBlock::new(tid));
                            }
                            game.step_sound = Some(ffb_model::model::SoundId::BLOCK);
                            let implicit_result = match source_name.as_str() {
                                "Brawler" => Some(BlockResult::BothDown),
                                "Hatred" => Some(BlockResult::Skull),
                                _ => None,
                            };
                            if let Some(result_to_replace) = implicit_result {
                                // Java: handleImplicitReRollIndex → addReport(new ReportBlockReRoll([reRolledDie], player.getId(), source))
                                let new_die = rng.roll_block_die();
                                game.report_list.add(ReportBlockReRoll::new(
                                    vec![new_die],
                                    Some(acting_player_id.clone()),
                                    Some(source.clone()),
                                ));
                                let nr = roll.get_nr_of_dice() as usize;
                                for i in 0..nr {
                                    let val = roll.get_block_roll().get(i).copied().unwrap_or(0);
                                    if block_result_for_roll(val) == result_to_replace && !roll.index_was_re_rolled(i as i32) {
                                        let mut updated = roll.get_block_roll().to_vec();
                                        updated[i] = new_die;
                                        roll.set_block_roll(updated);
                                        let mut idxs = roll.get_re_roll_dice_indexes().to_vec();
                                        idxs.push(i as i32);
                                        roll.set_re_roll_dice_indexes(idxs);
                                        break;
                                    }
                                }
                                roll.clear_re_roll_sources();
                            } else if source_name == "Pro" {
                                // Java: adjustRollForIndexedReRoll → addReport(new ReportBlockReRoll([reRolledDie], playerId, source))
                                let new_die = rng.roll_block_die();
                                game.report_list.add(ReportBlockReRoll::new(
                                    vec![new_die],
                                    Some(acting_player_id.clone()),
                                    Some(source.clone()),
                                ));
                                let pro_idx = roll.get_pro_index();
                                let old_roll = roll.get_block_roll().to_vec();
                                let mut updated = old_roll;
                                if (pro_idx as usize) < updated.len() { updated[pro_idx as usize] = new_die; }
                                roll.set_block_roll(updated);
                                let mut idxs = roll.get_re_roll_dice_indexes().to_vec();
                                idxs.push(pro_idx);
                                roll.set_re_roll_dice_indexes(idxs);
                                if roll.get_re_roll_dice_indexes().len() == roll.get_nr_of_dice() as usize {
                                    roll.clear_re_roll_sources();
                                } else {
                                    roll.remove_re_roll_source(&source);
                                    roll.remove_re_roll_source(&ReRollSource::new("Team ReRoll"));
                                    roll.remove_re_roll_source(&ReRollSource::new("Lord of Chaos"));
                                }
                            } else if use_reroll(game, &source, &acting_player_id, rng) {
                                let n = roll.get_nr_of_dice() as usize;
                                let fresh: Vec<i32> = (0..n).map(|_| rng.roll_block_die()).collect();
                                roll.set_block_roll(fresh);
                                if roll.get_nr_of_dice() as usize == roll.get_re_roll_dice_indexes().len() {
                                    roll.clear_re_roll_sources();
                                } else {
                                    roll.remove_re_roll_source(&source);
                                    roll.remove_re_roll_source(&ReRollSource::new("Team ReRoll"));
                                    roll.remove_re_roll_source(&ReRollSource::new("Lord of Chaos"));
                                }
                            } else {
                                roll.clear_re_roll_sources();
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
                // Java :267-278: addReRollData after the re-roll (a spent Brilliant Coaching
                // re-roll is no longer found).
                for id in refreshed {
                    self.set_additional_re_roll_property(game, id);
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
            return self.next_step(game);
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

        for roll in &mut self.block_rolls {
            if !team_reroll { roll.remove_re_roll_source(&ReRollSource::new("Team ReRoll")); }
            if !single_use  { roll.remove_re_roll_source(&ReRollSource::new("Lord of Chaos")); }
            if !pro         { roll.remove_re_roll_source(&ReRollSource::new("Pro")); }

            // Brawler: valid only when an un-re-rolled BOTH_DOWN die exists.
            let both_down_present = roll.get_block_roll().iter().enumerate()
                .any(|(i, &val)| !roll.index_was_re_rolled(i as i32) && block_result_for_roll(val) == BlockResult::BothDown);
            if !both_down_present {
                roll.remove_re_roll_source(&ReRollSource::new("Brawler"));
            }

            // BB2025 Hatred: valid only when an un-re-rolled SKULL die exists.
            let skull_present = roll.get_block_roll().iter().enumerate()
                .any(|(i, &val)| !roll.index_was_re_rolled(i as i32) && block_result_for_roll(val) == BlockResult::Skull);
            if !skull_present {
                roll.remove_re_roll_source(&ReRollSource::new("Hatred"));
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
        self.next_step(game)
    }

    /// Java `showDialog(createAttackerDialogParameter(player, blockRolls), false)` /
    /// `showDialog(createDefenderDialogParameter(otherTeam, defenderRolls), true)` (the bb2025
    /// PROPERTIES dialogs; DEVIATION: bb2020's BlockRoll dialogs have no JSON form yet, and the GUI
    /// server runs bb2025 -- bb2020 waits on the prompt alone).
    fn ask_for_block_dice(&mut self, game: &mut Game, attacker: bool) -> StepOutcome {
        let acting_home = game.home_playing;
        let team_id = if attacker == acting_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let rolls: Vec<&BlockRoll> = self.block_rolls.iter().filter(|r| attacker || !r.is_own_choice()).collect();
        let mut properties: Vec<ffb_model::model::block_roll_properties::BlockRollProperties> =
            rolls.iter().map(|r| self.roll_properties(r)).collect();
        // §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES: 1121 StepBlockRollMultiple.java:228-229 / :277-278
        // and addReRollData (`teamReRollProperties.forEach(roll::add)`): a roll that offers the
        // team re-roll lists every team re-roll property (MASCOT, TRR, DRIVE_BONUS, LEADER).
        if crate::step::util_server_re_roll::explicit_team_re_roll_sources(game) {
            let acting = game.acting_player.player_id.clone().unwrap_or_default();
            let team: Vec<Option<ffb_model::enums::ReRollProperty>> =
                crate::step::util_server_re_roll::find_team_re_roll_properties(game, &acting).into_iter().map(Some).collect();
            for p in properties.iter_mut() {
                if p.re_roll_properties.contains(&Some(ffb_model::enums::ReRollProperty::Trr)) {
                    p.re_roll_properties = team.clone();
                }
            }
        }
        let dialog = if attacker {
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollBlockForTargetsProperties(
                ffb_model::dialog::dialog_re_roll_block_for_targets_properties_parameter::DialogReRollBlockForTargetsPropertiesParameter {
                    player_id: game.acting_player.player_id.clone(),
                    block_rolls: properties,
                })
        } else {
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::OpponentBlockSelectionProperties(
                ffb_model::dialog::dialog_opponent_block_selection_properties_parameter::DialogOpponentBlockSelectionPropertiesParameter {
                    team_id: Some(team_id.clone()),
                    block_rolls: properties,
                })
        };
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, dialog, !attacker);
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
    fn next_step(&mut self, game: &Game) -> StepOutcome {
        // Java bb2025 :449-454 / bb2020 :373-378: Collections.reverse(state.blockRolls);
        // state.blockRolls.forEach(generateBlockEvaluationSequence); NEXT_STEP. Each generate
        // call PUSHES its evaluation sequence and THEN publishes that roll's parameters
        // (bb2025 :482-493), so each publish is scoped to the just-pushed sequence (it stops at
        // that sequence's ConsumeParameter). StepOutcome::ordered keeps that interleaving, so
        // every sequence is on the stack at once and this step ends, as in Java. (The old
        // one-roll-per-pass + push_self kept this step on the stack between the sequences:
        // BC set cert25 seed 1206237, stack differs at line 59.)
        self.block_rolls.reverse();
        let mut outcome = StepOutcome::next();
        for roll in self.block_rolls.clone() {
            let (seq, params) = generate_block_evaluation_sequence(&roll, &self.parameter_to_consume);
            outcome = outcome.then_push(seq);
            // §U1.5 TRICKSTER_RELEASES_CHOMPS (n413 3e260320d; head StepBlockRollMultiple.java:459-468
            // oldDefenderState): the state stored at target selection must not restore a chomp
            // released since (by Trickster).
            let release = game.server_revision
                .is_on(ffb_model::model::server_revision::sw::TRICKSTER_RELEASES_CHOMPS);
            let target_chomped = roll.target_id.as_deref()
                .and_then(|id| game.field_model.player_state(id))
                .is_some_and(|st| st.is_chomped());
            for p in params {
                let p = match p {
                    StepParameter::OldDefenderState(old) if release && old.is_chomped() && !target_chomped =>
                        StepParameter::OldDefenderState(old.change_chomped(false)),
                    other => other,
                };
                outcome = outcome.then_publish(p);
            }
        }
        outcome
    }
}

impl Default for StepBlockRollMultiple {
    fn default() -> Self { Self::new() }
}

/// The Java `StepParameterKey` name of each StepParameter variant a multiple-block sequence asks
/// to consume (CONSUME_PARAMETER), in StepParameterKey declaration order. Rust keeps the keys as
/// variant discriminants, so each name is found by a sample value of the variant.
fn consumable_keys() -> Vec<(std::mem::Discriminant<StepParameter>, &'static str)> {
    use std::mem::discriminant;
    use ffb_model::enums::PlayerState;
    use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;
    vec![
        (discriminant(&StepParameter::BlockResult(BlockResult::Pushback)), "BLOCK_RESULT"),
        (discriminant(&StepParameter::BlockRoll(vec![])), "BLOCK_ROLL"),
        (discriminant(&StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchBomb)), "CATCH_SCATTER_THROW_IN_MODE"),
        (discriminant(&StepParameter::DefenderPushed(false)), "DEFENDER_PUSHED"),
        (discriminant(&StepParameter::DiceIndex(0)), "DICE_INDEX"),
        (discriminant(&StepParameter::EndTurn(false)), "END_TURN"),
        (discriminant(&StepParameter::FollowupChoice(false)), "FOLLOWUP_CHOICE"),
        (discriminant(&StepParameter::FoulerHasBall(false)), "FOULER_HAS_BALL"),
        (discriminant(&StepParameter::NrOfDice(0)), "NR_OF_DICE"),
        (discriminant(&StepParameter::OldDefenderState(PlayerState::new(0))), "OLD_DEFENDER_STATE"),
        (discriminant(&StepParameter::StartingPushbackSquare(None)), "STARTING_PUSHBACK_SQUARE"),
        (discriminant(&StepParameter::UsingStab(false)), "USING_STAB"),
    ]
}

/// The inverse of `StepBlockRollMultiple::block_roll_properties`: Java's BlockRollProperties read
/// back into the step's BlockRoll (TRR -> the "Team ReRoll" source, each action-to-source value ->
/// that source).
fn block_roll_from_properties(p: &ffb_model::model::block_roll_properties::BlockRollProperties) -> BlockRoll {
    use ffb_model::enums::ReRollProperty;
    let mut roll = BlockRoll {
        target_id: p.target_id.clone(),
        old_player_state: p.old_player_state,
        successful_dauntless: p.successful_dauntless,
        own_choice: p.own_choice,
        double_target_strength: p.double_target_strength,
        nr_of_dice: p.nr_of_dice,
        id: p.id,
        pro_index: p.pro_index,
        block_roll: p.block_roll.clone().unwrap_or_default(),
        re_roll_dice_indexes: p.re_roll_dice_indexes.clone().unwrap_or_default(),
        selected_index: p.selected_index,
        ..Default::default()
    };
    if p.re_roll_properties.contains(&Some(ReRollProperty::Trr)) {
        roll.add_re_roll_source(ReRollSource::new("Team ReRoll"));
    }
    for (_, source) in &p.rr_action_to_source {
        if let Some(s) = source {
            roll.add_re_roll_source(ReRollSource::new(s.as_str()));
        }
    }
    roll
}

impl Step for StepBlockRollMultiple {
    fn id(&self) -> StepId { StepId::BlockRollMultiple }

    /// Java bb2025 `StepBlockRollMultiple.toJsonValue` (:512-519): STEP_STATE (State.toJsonValue
    /// :539-550: BLOCK_ROLLS as BlockRollProperties JSON, PLAYER_ID = selectedTarget, FIRST_RUN,
    /// RE_ROLL_SOURCE, ATTACKER_SELECTS, PLAYER_ID_SINGLE_USE_RE_ROLL), then STEP_PARAMETER_KEYS
    /// (StepParameterKey names; Java's HashSet order is not reproducible, Rust writes declaration
    /// order).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        use ffb_model::model::re_roll_sources;
        let mut state = serde_json::Map::new();
        state.insert("blockRolls".into(), Value::Array(self.block_rolls.iter()
            // Java writes the reRollProperties HashSet; with TRR plus the additional property
            // (or head's team list) the strict writer refuses two members, so the set is
            // written in insertion order, which init_json_fields reads back as a set.
            .map(|r| self.roll_properties(r).to_json_value_in_any_order().unwrap_or(Value::Null)).collect()));
        state.insert("playerId".into(), self.selected_target.as_deref().into());
        state.insert("firstRun".into(), self.first_run.into());
        state.insert("reRollSource".into(), self.re_roll_source.as_deref()
            .map(|s| re_roll_sources::java_name(s).unwrap_or(s)).into());
        state.insert("attackerSelects".into(), self.attacker_team_selects.into());
        state.insert("playerIdSingleUseReRoll".into(), self.player_id_for_single_use_re_roll.as_deref().into());
        obj.insert("stepState".into(), Value::Object(state));
        let keys: Vec<String> = consumable_keys().into_iter()
            .filter(|(d, _)| self.parameter_to_consume.contains(d))
            .map(|(_, name)| name.to_string()).collect();
        obj.insert("stepParameterKeys".into(), crate::step::step_json::strings(Some(&keys)));
    }

    /// Java bb2025 `StepBlockRollMultiple.initFrom` (:522-530) and `State.initFrom` (:553-564).
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        use ffb_model::model::re_roll_sources;
        use crate::step::step_json::JsonIn;
        if let Some(state) = obj.get("stepState").and_then(serde_json::Value::as_object) {
            use ffb_model::enums::ReRollProperty;
            let props: Vec<ffb_model::model::block_roll_properties::BlockRollProperties> =
                state.get("blockRolls").and_then(serde_json::Value::as_array)
                .map(|a| a.iter().filter_map(|v| {
                    let mut p = ffb_model::model::block_roll_properties::BlockRollProperties::new();
                    p.init_from(rules, v).ok().map(|_| p)
                }).collect())
                .unwrap_or_default();
            self.block_rolls = props.iter().map(block_roll_from_properties).collect();
            self.additional_re_roll_properties = props.iter().filter_map(|p| p.re_roll_properties.iter().flatten()
                .find(|rp| matches!(rp, ReRollProperty::BrilliantCoaching | ReRollProperty::PumpUpTheCrowd | ReRollProperty::ShowStar))
                .map(|rp| (p.id, *rp)))
                .collect();
            let j = JsonIn(state);
            self.selected_target = j.opt_str("playerId");
            self.first_run = j.bool("firstRun");
            self.re_roll_source = j.opt_str("reRollSource").map(|s| re_roll_sources::engine_name(&s));
            self.attacker_team_selects = j.bool("attackerSelects");
            self.player_id_for_single_use_re_roll = j.opt_str("playerIdSingleUseReRoll");
        }
        let names = JsonIn(obj).strings("stepParameterKeys").unwrap_or_default();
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
        //   CLIENT_USE_HATRED → reRollSource=HATRED; selectedTarget → execute
        match action {
            Action::BlockChoice { die_index, target_id } => {
                // CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET: use target_id to find correct roll.
                let idx = target_id.as_deref()
                    .and_then(|tid| self.block_rolls.iter().position(|r| r.target_id.as_deref() == Some(tid)))
                    .or_else(|| self.block_rolls.iter().position(|r| r.needs_selection()));
                if let Some(i) = idx {
                    self.block_rolls[i].set_selected_index(*die_index as i32);
                    // Java bb2025 StepBlockRollMultiple.java:167-168 `setSelectedIndex(command
                    // .getSelectedIndex())` and `setProIndex(command.getProIndex())`: a plain die
                    // pick is the command with no Pro die, proIndex -1 (ParityRunner
                    // RE_ROLL_BLOCK_FOR_TARGETS_PROPERTIES / OPPONENT_BLOCK_SELECTION_PROPERTIES, the
                    // client). Rust left Java's int default 0 (cert25 star chaos_vs_dwarf bb2025
                    // seed 1202193, U6.2 ACTIONS); the bb2020 twin already sets it.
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
            // BB2025 addition: Hatred re-roll
            Action::UseHatred => {
                self.re_roll_source = Some("Hatred".into()); // Java ReRollSources.HATRED name
                if let Some(roll) = self.block_rolls.iter().find(|r| r.needs_selection()) {
                    self.selected_target = roll.target_id.clone();
                }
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
            // Java init :111-116: new BlockRollProperties(target.getPlayerId(),
            // target.getOriginalPlayerState(), targets.indexOf(target)) -- the state the client
            // sent, without the selected-target mark (replay 1965521 file 76). A target without
            // one (an agent that sends ids only) is filled from the field at the first roll.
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
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// Java bb2025/mutliblock/StepBlockRollMultiple.generateBlockEvaluationSequence adds
    /// STEADY_FOOTING(DEFENDER), STEADY_FOOTING(ATTACKER) between DROP_FALLING_PLAYERS and
    /// HANDLE_DROP_PLAYER_CONTEXT (Grim Ironjaw, dwarf vs slann_fumbbl bb2025 seed 1: the
    /// knocked-down targets were never resolved).
    #[test]
    fn bb2025_evaluation_sequence_runs_steady_footing_for_defender_then_attacker() {
        use ffb_model::enums::ApothecaryMode;
        let mut roll = BlockRoll::new_with("target1", None, 0);
        roll.set_block_roll(vec![6]);
        roll.set_selected_index(0);
        roll.set_nr_of_dice(1);
        let (seq, _) = generate_block_evaluation_sequence(&roll, &[]);
        let ids: Vec<StepId> = seq.iter().map(|s| s.step_id).collect();
        let drop = ids.iter().position(|s| *s == StepId::DropFallingPlayers).unwrap();
        assert_eq!(&ids[drop..drop + 4], &[StepId::DropFallingPlayers, StepId::SteadyFooting,
            StepId::SteadyFooting, StepId::HandleDropPlayerContext]);
        assert!(seq[drop + 1].params.iter().any(|p| matches!(p, StepParameter::ApothecaryMode(ApothecaryMode::Defender))));
        assert!(seq[drop + 2].params.iter().any(|p| matches!(p, StepParameter::ApothecaryMode(ApothecaryMode::Attacker))));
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
    fn use_hatred_sets_source() {
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into()]));
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(&Action::UseHatred, &mut game, &mut GameRng::new(0));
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

    #[test]
    fn hatred_reroll_adds_block_and_block_roll_reports() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into()]));
        step.start(&mut game, &mut GameRng::new(0));
        step.first_run = false;
        step.selected_target = Some("p1".into());
        step.re_roll_source = Some("Hatred".into());
        if let Some(roll) = step.block_rolls.iter_mut().find(|r| r.target_id.as_deref() == Some("p1")) {
            roll.set_block_roll(vec![1]); // Skull
            roll.set_nr_of_dice(1);
        }
        step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::BLOCK));
        assert!(game.report_list.has_report(ReportId::BLOCK_RE_ROLL));
        assert!(game.report_list.has_report(ReportId::BLOCK_ROLL));
    }

    /// Java decideNextStep: the coach is asked for each target's die (bb2025: the
    /// reRollBlockForTargetsProperties dialog), one target per answer, until every roll has one.
    #[test]
    fn the_attacker_chooses_each_targets_die() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "att", 7); // ST 7 against 3+2: the attacker's choice
        add_player(&mut game, false, "d1", 3);
        add_player(&mut game, false, "d2", 3);
        for (id, x, y) in [("att", 5, 5), ("d1", 6, 5), ("d2", 6, 6)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
        }
        game.acting_player.player_id = Some("att".into());
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["d1".into(), "d2".into()]));
        let out = step.start(&mut game, &mut GameRng::new(0));
        let first = match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::BlockRollsForTargets { attacker: true, ref targets, .. }) => targets[0].0.clone(),
            ref other => panic!("expected the attacker's dice dialog, got {other:?}"),
        };
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollBlockForTargetsProperties(_))));
        let out = step.handle_command(&Action::BlockChoice { die_index: 0, target_id: Some(first.clone()) }, &mut game, &mut GameRng::new(0));
        let second = match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::BlockRollsForTargets { ref targets, .. }) =>
                targets.iter().find(|(_, open)| *open).map(|(t, _)| t.clone()).expect("one target left"),
            ref other => panic!("expected the dialog again, got {other:?}"),
        };
        assert_ne!(first, second);
        let out = step.handle_command(&Action::BlockChoice { die_index: 0, target_id: Some(second) }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "both dice chosen: evaluation sequences follow");
        // Java nextStep :449-454 + generateBlockEvaluationSequence :482-493: one push per target,
        // each followed by that roll's publishes, all at once; the step itself ends (no re-push).
        use crate::step::framework::OrderedEffect;
        assert!(!out.push_self, "the step ends: Java pushes every sequence in one nextStep");
        let kinds: Vec<char> = out.ordered.iter()
            .map(|e| match e { OrderedEffect::Push(_) => 'S', OrderedEffect::Publish(_) => 'p' }).collect();
        assert_eq!(kinds.iter().filter(|k| **k == 'S').count(), 2, "one sequence per target: {kinds:?}");
        assert_eq!(kinds[0], 'S', "a push first, then its publishes: {kinds:?}");
        let second_push = kinds.iter().skip(1).position(|k| *k == 'S').expect("second push") + 1;
        assert!(second_push > 1 && kinds[1..second_push].iter().all(|k| *k == 'p'),
            "the first roll's publishes come before the second push: {kinds:?}");
    }

    /// Java bb2025 StepBlockRollMultiple.init :111-116: each roll takes the target's
    /// originalPlayerState from the BlockTarget the client sent (without the selected-target
    /// bit), not the state on the field (which carries it). A target restored to its old state
    /// (a skull, a both-down) loses the mark (replay 1965521 file 76: 17990288 back to 257).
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

    /// Java bb2025 StepBlockRollMultiple.handleCommand :157-171 takes the client's source
    /// (ReRollSources.TEAM_RE_ROLL, named "Team ReRoll"); executeStep :244-258 spends it through
    /// UtilServerReRoll.useReRoll, whose RollMechanic.useReRoll tests `TEAM_RE_ROLL ==
    /// reRollSource` (bb2025 :306), and re-rolls the target's dice. Rust only knew its own "TRR"
    /// tag, so a team re-roll on a Multiple Block spent nothing and rolled nothing (replay
    /// 1965521 file 73).
    #[test]
    fn a_team_re_roll_for_a_target_is_spent_and_rerolls_its_dice() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "att", 7);
        add_player(&mut game, false, "d1", 3);
        add_player(&mut game, false, "d2", 3);
        for (id, x, y) in [("att", 5, 5), ("d1", 6, 5), ("d2", 6, 6)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
        }
        game.acting_player.player_id = Some("att".into());
        game.turn_data_mut().rerolls = 2;
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["d1".into(), "d2".into()]));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        step.handle_command(&Action::BlockOrReRollChoiceForTarget {
            target_id: "d1".into(), selected_index: -1, pro_index: 0,
            re_roll_source: Some("Team ReRoll".into()), any_dice_indexes: vec![],
        }, &mut game, &mut rng);
        assert_eq!(game.turn_data().rerolls, 1, "the team re-roll is spent");
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::RE_ROLL),
            "useTeamReRoll reports the source");
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::BLOCK_ROLL));
    }

    /// Java bb2025 StepBlockRollMultiple.evaluateHatredAvailability (:378-398): Hatred joins a
    /// roll's sources only when `game.getDefender()` carries a keyword the skill hates (:385-388);
    /// a Hatred carrier blocking anyone else is offered nothing (cert25 star necromantic_vs_ogre
    /// bb2025 seed 1204899).
    #[test]
    fn hatred_is_listed_only_against_a_hated_keyword() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        for (keyword, listed) in [("Lineman", false), ("Undead", true)] {
          let mut skull_seen = false;
          for seed in 0..64u64 {
            let mut game = make_game();
            game.home_playing = true;
            add_player(&mut game, true, "att", 7);
            add_player(&mut game, false, "d1", 3);
            add_player(&mut game, false, "d2", 3);
            game.team_home.players[0].starting_skills =
                vec![SkillWithValue { skill_id: SkillId::Hatred, value: Some("Undead".into()) }];
            for p in game.team_away.players.iter_mut() {
                p.keywords = vec![keyword.into()];
            }
            for (id, x, y) in [("att", 5, 5), ("d1", 6, 5), ("d2", 6, 6)] {
                game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
                game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
            }
            game.acting_player.player_id = Some("att".into());
            game.defender_id = Some("d1".into());
            let mut step = StepBlockRollMultiple::new();
            step.set_parameter(&StepParameter::BlockTargets(vec!["d1".into(), "d2".into()]));
            step.start(&mut game, &mut GameRng::new(seed));
            let any_skull = step.block_rolls.iter()
                .any(|r| r.get_block_roll().iter().any(|&v| block_result_for_roll(v) == BlockResult::Skull));
            if !any_skull {
                continue;
            }
            skull_seen = true;
            let any_hatred = step.block_rolls.iter()
                .any(|r| r.re_roll_sources.iter().any(|s| s.name == "Hatred"));
            assert_eq!(any_hatred, listed, "{keyword} seed {seed}");
            break;
          }
          assert!(skull_seen, "{keyword}: some seed rolls a skull");
        }
    }

    /// Java bb2025 StepBlockRollMultiple.handleCommand :164-170: the die pick sets the target's
    /// selectedIndex AND its proIndex from the command, -1 for a pick without a Pro die
    /// (ParityRunner's ClientCommandBlockOrReRollChoiceForTarget(target, die, -1, null)); the
    /// other target keeps Java's int default 0 (cert25 star chaos_vs_dwarf bb2025 seed 1202193).
    #[test]
    fn a_die_pick_sets_the_selected_index_and_no_pro_die() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "att", 7);
        add_player(&mut game, false, "d1", 3);
        add_player(&mut game, false, "d2", 3);
        for (id, x, y) in [("att", 5, 5), ("d1", 6, 5), ("d2", 6, 6)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
        }
        game.acting_player.player_id = Some("att".into());
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["d1".into(), "d2".into()]));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        step.handle_command(&Action::BlockChoice { die_index: 0, target_id: Some("d1".into()) }, &mut game, &mut rng);
        let roll = |id: &str| step.block_rolls.iter().find(|r| r.target_id.as_deref() == Some(id)).cloned();
        if let Some(d1) = roll("d1") {
            assert_eq!(d1.get_selected_index(), 0);
            assert_eq!(d1.get_pro_index(), -1, "the pick carries no Pro die");
        }
        if let Some(d2) = roll("d2") {
            assert_eq!(d2.get_pro_index(), 0, "Java's int default");
        }
        assert!(roll("d1").is_some() || roll("d2").is_some(), "the step still holds a roll");
    }

    /// Java bb2025 StepBlockRollMultiple.toJsonValue (:512-519) with State.toJsonValue (:539-550);
    /// initFrom (:522-530) with State.initFrom (:553-564).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        let mut step = StepBlockRollMultiple::new();
        let mut roll = BlockRoll::new_with("a1", Some(PlayerState::new(PS_STANDING)), 0);
        roll.nr_of_dice = 2;
        roll.block_roll = vec![3, 6];
        roll.selected_index = 1;
        roll.add_re_roll_source(ReRollSource::new("Team ReRoll"));
        roll.add_re_roll_source(ReRollSource::new("Brawler"));
        step.block_rolls.push(roll);
        step.first_run = false;
        step.attacker_team_selects = false;
        step.selected_target = Some("a1".into());
        step.player_id_for_single_use_re_roll = Some("h1".into());
        step.parameter_to_consume = vec![std::mem::discriminant(&StepParameter::EndTurn(false))];
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let state = obj["stepState"].as_object().unwrap();
        assert_eq!(state["playerId"], "a1");
        assert_eq!(state["firstRun"], false);
        assert!(state["reRollSource"].is_null());
        assert_eq!(state["attackerSelects"], false);
        assert_eq!(state["playerIdSingleUseReRoll"], "h1");
        let r = &state["blockRolls"][0];
        assert_eq!(r["playerId"], "a1");
        assert_eq!(r["blockRoll"], serde_json::json!([3, 6]));
        assert_eq!(r["selectedIndex"], 1);
        assert_eq!(r["reRollProperties"], serde_json::json!(["TRR"]));
        assert_eq!(r["reRollActionToSourceMap"]["Single BothDown"], "Brawler");
        assert_eq!(obj["stepParameterKeys"], serde_json::json!(["END_TURN"]));

        let mut back = StepBlockRollMultiple::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(!back.first_run && !back.attacker_team_selects);
        assert_eq!(back.selected_target.as_deref(), Some("a1"));
        assert_eq!(back.player_id_for_single_use_re_roll.as_deref(), Some("h1"));
        assert_eq!(back.parameter_to_consume, step.parameter_to_consume);
        assert_eq!(back.block_rolls.len(), 1);
        let b = &back.block_rolls[0];
        assert_eq!(b.target_id.as_deref(), Some("a1"));
        assert_eq!(b.block_roll, vec![3, 6]);
        assert_eq!(b.selected_index, 1);
        assert_eq!(b.nr_of_dice, 2);
        assert!(b.has_re_roll_source(&ReRollSource::new("Team ReRoll")));
        assert!(b.has_re_roll_source(&ReRollSource::new("Brawler")));
    }

    /// Java 3.2.0 bb2025 StepBlockRollMultiple.addReRollData (:332-341): every roll gets TRR when
    /// a team re-roll is available AND `mechanic.findAdditionalReRollProperty(game.getTurnData())`
    /// -- BRILLIANT_COACHING while the drive's Brilliant Coaching re-roll is unused. executeStep
    /// :231 adds it to every roll on the first run; :264 clears the selected roll; :274-277 re-adds
    /// it to the rolls with re-rolls left. Head (EXPLICIT_TEAM_RE_ROLL_SOURCES) lists
    /// findTeamReRollProperties instead. (cert38 skill nippon_sk bb2025 seeds 110981 / 110985:
    /// Java's reRollBlockForTargetsProperties carried BRILLIANT_COACHING, Rust's did not.)
    #[test]
    fn the_dialog_lists_brilliant_coaching_on_each_roll_at_base() {
        use ffb_model::enums::ReRollProperty;
        use ffb_model::types::FieldCoordinate;
        let setup = |revision: Option<&str>| {
            let mut game = make_game();
            game.server_revision = match revision {
                Some(r) => ffb_model::model::server_revision::ServerRevision::at(r).unwrap(),
                None => ffb_model::model::server_revision::ServerRevision::base(),
            };
            game.home_playing = true;
            game.turn_data_home.rerolls = 2;
            game.turn_data_home.rerolls_brilliant_coaching_one_drive = 1;
            add_player(&mut game, true, "att", 4);
            add_player(&mut game, false, "d1", 3);
            add_player(&mut game, false, "d2", 3);
            for (id, x, y) in [("att", 5, 5), ("d1", 6, 5), ("d2", 6, 6)] {
                game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
                game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
            }
            game.acting_player.player_id = Some("att".into());
            game
        };
        let props = |game: &Game| match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollBlockForTargetsProperties(p)) =>
                p.block_rolls.iter().map(|r| (r.target_id.clone().unwrap(), r.re_roll_properties.clone())).collect::<Vec<_>>(),
            other => panic!("expected the attacker's dialog, got {other:?}"),
        };
        let both = vec![Some(ReRollProperty::Trr), Some(ReRollProperty::BrilliantCoaching)];

        let mut game = setup(None);
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["d1".into(), "d2".into()]));
        step.start(&mut game, &mut GameRng::new(0));
        for (t, p) in props(&game) {
            assert_eq!(p, both, "first run, roll {t}");
        }
        // The coach takes a die of d1 without a re-roll: d1 is cleared, d2 (re-rolls left) keeps both.
        step.handle_command(&Action::BlockChoice { die_index: 0, target_id: Some("d1".into()) }, &mut game, &mut GameRng::new(0));
        for (t, p) in props(&game) {
            let want = if t == "d1" { vec![] } else { both.clone() };
            assert_eq!(p, want, "after the pick, roll {t}");
        }
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepBlockRollMultiple::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.block_rolls.len(), 2, "no roll lost in the step state");
        assert_eq!(back.additional_re_roll_properties, step.additional_re_roll_properties, "JSON round trip");

        // Head: the explicit team re-roll properties, no additional property.
        let mut game = setup(Some("head"));
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["d1".into(), "d2".into()]));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(step.additional_re_roll_properties.is_empty());
        for (t, p) in props(&game) {
            assert!(!p.contains(&Some(ReRollProperty::BrilliantCoaching)), "head roll {t}: {p:?}");
        }
    }

    /// Java 3.2.0 bb2025 StepBlockRollMultiple.decideNextStep (:299-330): with no re-roll left and
    /// the attacker's own-choice roll picked, `attackerTeamSelects` turns false (:317); a roll that
    /// is not the attacker's choice is still open (:323), so the server shows
    /// `createDefenderDialogParameter(otherTeam, defender)` (:324-325, :441-443) -- a
    /// DialogOpponentBlockSelectionPropertiesParameter carrying the OTHER team's id and only the
    /// `!isOwnChoice()` rolls (:321-322) -- with stopTurnTimer true. (U8.1 census: the
    /// opponentBlockSelectionProperties dialog is zero on the fixed seed set.)
    #[test]
    fn the_defender_picks_the_die_of_a_roll_that_is_not_the_attackers_choice() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "att", 4);
        add_player(&mut game, false, "weak", 1);   // the attacker's choice
        add_player(&mut game, false, "strong", 6); // the defender's choice
        for (id, x, y) in [("att", 5, 5), ("weak", 6, 5), ("strong", 6, 6)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
        }
        game.acting_player.player_id = Some("att".into());
        assert_eq!(game.turn_data().rerolls, 0, "no team re-roll: nothing keeps the attacker selecting");
        let mut step = StepBlockRollMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["weak".into(), "strong".into()]));
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        let roll = |s: &StepBlockRollMultiple, id: &str| s.block_rolls.iter().find(|r| r.target_id.as_deref() == Some(id)).cloned().unwrap();
        assert!(roll(&step, "weak").is_own_choice() && !roll(&step, "strong").is_own_choice());
        // :313-315 first: the attacker picks his own-choice roll.
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockRollsForTargets { attacker: true, .. })));
        assert!(matches!(game.dialog_parameter, Some(DialogParameter::ReRollBlockForTargetsProperties(_))));

        let out = step.handle_command(&Action::BlockChoice { die_index: 0, target_id: Some("weak".into()) }, &mut game, &mut rng);
        assert!(!step.attacker_team_selects, ":317");
        assert_eq!(out.action, StepAction::Continue, "waits on the defending coach");
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::BlockRollsForTargets { ref team_id, attacker: false, ref targets }) => {
                assert_eq!(team_id, &game.team_away.id);
                assert_eq!(targets, &vec![("strong".to_string(), true)]);
            }
            ref other => panic!("expected the defender's prompt, got {other:?}"),
        }
        assert_eq!(game.dialog_id, Some(ffb_model::dialog::dialog_id::DialogId::OPPONENT_BLOCK_SELECTION_PROPERTIES));
        assert!(game.waiting_for_opponent, "showDialog(..., true): stopTurnTimer");
        let p = match &game.dialog_parameter {
            Some(DialogParameter::OpponentBlockSelectionProperties(p)) => p.clone(),
            other => panic!("expected opponentBlockSelectionProperties, got {other:?}"),
        };
        // DialogOpponentBlockSelectionPropertiesParameter(teamId, blockRolls): the other team.
        assert_eq!(p.get_team_id(), Some(game.team_away.id.as_str()));
        // Only the !isOwnChoice() rolls, as the step holds them.
        let strong = roll(&step, "strong");
        assert_eq!(p.get_block_rolls().len(), 1, "the attacker's own-choice roll is left out");
        let r = &p.get_block_rolls()[0];
        assert_eq!(r.target_id.as_deref(), Some("strong"));
        assert!(!r.own_choice);
        assert_eq!(r.nr_of_dice, strong.get_nr_of_dice());
        assert!(r.nr_of_dice >= 2, "a defender-choice block rolls 2+ dice");
        assert_eq!(r.block_roll.as_deref(), Some(strong.get_block_roll()));
        assert_eq!(r.selected_index, -1, "no die picked yet");
        assert_eq!(r.id, strong.id);
        assert!(r.re_roll_properties.is_empty() && r.rr_action_to_source.is_empty(), "no re-roll offered");
    }
}
