/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.block.StepBlockRoll`.
///
/// Step in block sequence to handle the block roll.
///
/// Sets stepParameter BLOCK_DICE_INDEX for all steps on the stack.
/// Sets stepParameter BLOCK_RESULT for all steps on the stack.
/// Sets stepParameter BLOCK_ROLL for all steps on the stack.
/// Sets stepParameter NR_OF_BLOCK_DICE for all steps on the stack.
use ffb_mechanics::mechanics::block_result_for_roll;
use ffb_model::dialog::dialog_id::DialogId;
use ffb_model::enums::{BlockResult, PlayerAction, ReRollSource};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::util_server_re_roll::use_reroll_with_events;
use crate::util::util_server_dialog::UtilServerDialog;
use crate::util::server_util_player::ServerUtilPlayer;
use crate::util::ServerUtilBlock;

/// Java: `StepBlockRoll` (bb2016/block).
pub struct StepBlockRoll {
    /// Java: `fNrOfDice`
    pub nr_of_dice: i32,
    /// Java: `fBlockRoll`
    pub block_roll: Vec<i32>,
    /// Java: `fDiceIndex`
    pub dice_index: usize,
    /// Java: `fBlockResult`
    pub block_result: Option<BlockResult>,
    /// Java: `successfulDauntless`
    pub successful_dauntless: bool,
    /// AbstractStepWithReRoll embedded state.
    pub re_roll: ReRollState,
    /// The last dialog's `proReRollOption` (Rust-only: Java keeps it in the dialog parameter).
    pub pro_reroll_option: bool,
    /// Rust-only: the dialog's Pro half has been asked (one prompt per question).
    pub skill_offer_asked: bool,
}

impl StepBlockRoll {
    pub fn new() -> Self {
        Self {
            nr_of_dice: 0,
            block_roll: Vec::new(),
            dice_index: 0,
            block_result: None,
            successful_dauntless: false,
            re_roll: ReRollState::new(),
            pro_reroll_option: false,
            skill_offer_asked: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
        let player_action = game.acting_player.player_action;

        // Java: if (fBlockResult == null)
        if self.block_result.is_none() {
            let mut do_roll = true;

            // Java: if (ReRolledActions.BLOCK == getReRolledAction()) {
            //   if ((getReRollSource() == null) || !UtilServerReRoll.useReRoll(...))
            //     doRoll = false; showBlockRollDialog(doRoll); }
            let is_block_reroll = self.re_roll.re_rolled_action.as_ref()
                .map(|a| a.name == "BLOCK")
                .unwrap_or(false);

            // Coverage events produced while consuming the re-roll (the Loner roll).
            let mut reroll_events: Vec<GameEvent> = Vec::new();
            if is_block_reroll {
                if let Some(ref source) = self.re_roll.re_roll_source.clone() {
                    let (consumed, evs) =
                        use_reroll_with_events(game, source, &acting_id, rng);
                    reroll_events = evs;
                    if !consumed {
                        do_roll = false;
                        // Java: showBlockRollDialog(false)
                    }
                } else {
                    do_roll = false;
                    // Java: showBlockRollDialog(true)
                }
            }

            if do_roll {
                // Java: game.getFieldModel().clearDiceDecorations()
                game.field_model.clear_dice_decorations();

                // Java: fNrOfDice = ServerUtilBlock.findNrOfBlockDice(gameState, actingPlayer,
                //         game.getDefender(), (playerAction == MULTIPLE_BLOCK), successfulDauntless)
                // Java: `attacker.getTeam() == defender.getTeam()` (same-team block, e.g. Ball & Chain)
                // is resolved internally by findNrOfBlockDice; the Rust helper takes it as an
                // explicit parameter instead, so it must be computed here.
                let is_multiple_block = player_action == Some(PlayerAction::MultipleBlock);
                let attacker_on_home = game.team_home.has_player(&acting_id);
                let same_team = game.defender_id.as_deref()
                    .map(|id| game.team_home.has_player(id) == attacker_on_home)
                    .unwrap_or(false);

                // Java (ServerUtilBlock.findNrOfBlockDice): the attacker/defender strengths compared
                // for the die count include block ASSISTS (offensive assists via
                // mechanic.getTotalAttackerStrength → ServerUtilPlayer.findBlockStrength, defensive
                // assists via findBlockStrength(defender, ...)). The Rust find_nr_of_block_dice helper
                // only compares pre-resolved totals, so the assists MUST be folded in here — the old
                // code passed raw base strengths and so lost every assist (a 2-dice assisted block
                // rolled as 1 die → RNG desync). Fold them via the edition RollMechanic exactly like
                // Java, then compare with using_multi_block=false (multi-block modifiers are already
                // folded into the totals below, so passing true would double-apply them).
                let (attacker_total, defender_total) = {
                    let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
                    let defender_id = game.defender_id.clone();
                    match (game.player(&acting_id).cloned(), defender_id.as_deref().and_then(|id| game.player(id).cloned())) {
                        (Some(attacker), Some(defender)) => {
                            let def_id = defender_id.clone().unwrap_or_default();
                            // Java: defenderStrength = defender.getStrengthWithModifiers()
                            //   (+ mechanic.multiBlockDefenderModifier() when usingMultiBlock)
                            let mut defender_strength = defender.strength_with_modifiers();
                            if is_multiple_block {
                                defender_strength += mechanic.multi_block_defender_modifier();
                            }
                            // Java: blockStrengthAttacker = mechanic.getTotalAttackerStrength(...)
                            let block_strength_attacker = mechanic.get_total_attacker_strength(
                                game, &attacker, &defender, is_multiple_block,
                                self.successful_dauntless, false, defender_strength);
                            // Java: blockStrengthDefender =
                            //   ServerUtilPlayer.findBlockStrength(game, defender, defenderStrength, attacker, ...)
                            let atk_coord = game.field_model.player_coordinates.get(&acting_id).copied();
                            let def_coord = game.field_model.player_coordinates.get(&def_id).copied();
                            let block_strength_defender = match (def_coord, atk_coord) {
                                (Some(_), Some(_)) => ServerUtilPlayer::find_block_strength_of(
                                    game, &def_id, defender_strength, &acting_id, false),
                                _ => defender_strength,
                            };
                            (block_strength_attacker, block_strength_defender)
                        }
                        _ => (game.acting_player.strength, 3),
                    }
                };
                self.nr_of_dice = ServerUtilBlock::find_nr_of_block_dice(
                    attacker_total, defender_total, same_team, false, game.rules, false);

                // Java: fBlockRoll = getGameState().getDiceRoller().rollBlockDice(fNrOfDice)
                let n = self.nr_of_dice.unsigned_abs() as usize;
                self.block_roll = (0..n.max(1)).map(|_| rng.roll_block_die()).collect();

                // Java: getResult().addReport(new ReportBlock(game.getDefenderId()))
                // Java: getResult().setSound(SoundId.BLOCK)
                if let Some(ref did) = game.defender_id {
                    use ffb_model::report::report_block::ReportBlock;
                    game.report_list.add(ReportBlock::new(did.clone()));
                }
                let block_event = game.defender_id.as_ref().map(|did| {
                    GameEvent::Block { defender_id: did.clone() }
                });

                // Java: showBlockRollDialog(doRoll) — show the die-selection dialog. The Rust engine
                // models the dialog as an AgentPrompt::BlockChoice so the agent can answer with
                // Action::BlockChoice (a bare cont() waits forever — the bb2016 block-sequence stall).
                //
                // Java's DialogBlockRollParameter carries `teamReRollOption` alongside the dice and
                // the client answers the ONE dialog with either a die choice or CLIENT_USE_RE_ROLL.
                // Rust asks one question per prompt, so the offer goes first and the die choice
                // follows (`handle_command` answers the die choice on a decline, without rolling
                // again). Until BACKLOG §H.13.1 the flag was computed and thrown away, so no block
                // was ever re-rolled in any edition.
                let team_reroll_option = self.show_block_roll_dialog(game, true);
                self.skill_offer_asked = false;
                let mut outcome = if team_reroll_option {
                    StepOutcome::cont().with_prompt(self.block_reroll_offer_prompt(game))
                } else {
                    StepOutcome::cont().with_prompt(self.after_team_reroll_prompt(game))
                };
                if let Some(ev) = block_event { outcome = outcome.with_event(ev); }
                for ev in reroll_events {
                    outcome = outcome.with_event(ev);
                }
                return outcome;
            } else {
                // Java: showBlockRollDialog(doRoll) — re-roll path, re-present the dice for
                // selection. `doRoll == false` here, so Java's own condition clears
                // teamReRollOption: the offer is never repeated after a re-roll was consumed (or
                // after a Loner failed to consume it).
                self.show_block_roll_dialog(game, false);
                let mut outcome = StepOutcome::cont().with_prompt(self.block_choice_prompt(game));
                for ev in reroll_events {
                    outcome = outcome.with_event(ev);
                }
                return outcome;
            }
        } else {
            // Java: publishParameter(NR_OF_DICE, fNrOfDice)
            // Java: publishParameter(BLOCK_ROLL, fBlockRoll)
            // Java: publishParameter(DICE_INDEX, fDiceIndex)
            // Java: publishParameter(BLOCK_RESULT, fBlockResult)
            // Java: getResult().setNextAction(StepAction.NEXT_STEP)
            let block_result = self.block_result.unwrap();
            // Coverage instrument: mirror the BB2025 twin's BlockRoll event. This is a LIVE
            // edition override, so without it BB2016 reported the whole block family - `block N
            // dice`, every `block result *`, and the counters derived from them - as ZERO while
            // blocks obviously happened.
            return StepOutcome::next()
                .with_event(ffb_model::events::GameEvent::BlockRoll {
                    attacker_id: game.acting_player.player_id.clone().unwrap_or_default(),
                    defender_id: game.defender_id.clone().unwrap_or_default(),
                    nr_of_dice: self.nr_of_dice,
                    dice: self.block_roll.clone(),
                    selected_index: self.dice_index as i32,
                    own_choice: self.nr_of_dice >= 0,
                    rerolled: self.re_roll.re_roll_source.is_some(),
                })
                .publish(StepParameter::NrOfDice(self.nr_of_dice))
                .publish(StepParameter::BlockRoll(self.block_roll.clone()))
                .publish(StepParameter::DiceIndex(self.dice_index))
                .publish(StepParameter::BlockResult(block_result));
        }
    }

    /// The DialogBlockRollParameter presented to the coach, as an agent prompt (same bridge as
    /// bb2025 StepBlockRoll.block_choice_prompt). `own_choice` = the attacking coach picks unless
    /// the dice are "against" (negative die count → defender's choice).
    fn block_choice_prompt(&self, game: &Game) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::BlockChoice {
            attacker_id: game.acting_player.player_id.clone().unwrap_or_default(),
            defender_id: game.defender_id.clone().unwrap_or_default(),
            dice: self.block_roll.clone(),
            own_choice: self.nr_of_dice >= 0,
            nr_of_dice: self.nr_of_dice,
        }
    }

    /// The prompt after the dialog's TRR half: its Pro half (`AgentPrompt::BlockSkillReRoll`)
    /// when the dialog carries `proReRollOption` and it has not been asked yet, else the die
    /// choice (same bridge as the bb2025 step's `after_team_reroll_prompt`).
    fn after_team_reroll_prompt(&mut self, game: &Game) -> ffb_model::prompts::AgentPrompt {
        if self.pro_reroll_option && !self.skill_offer_asked {
            self.skill_offer_asked = true;
            return ffb_model::prompts::AgentPrompt::BlockSkillReRoll {
                attacker_id: game.acting_player.player_id.clone().unwrap_or_default(),
                dice: self.block_roll.clone(),
                own_choice: self.nr_of_dice >= 0,
                brawler: false,
                pro: true,
                single_block_die: None,
                multi_block_dice: false,
            };
        }
        self.block_choice_prompt(game)
    }

    /// The TRR half of Java's `DialogBlockRollParameter`, as an agent prompt. The source is
    /// `"TRR"` because that is what `ParityRunner.reRollSourceFor` answers a block dialog with
    /// (`ReRollSources.TEAM_RE_ROLL`), and what `use_reroll` consumes.
    fn block_reroll_offer_prompt(&self, game: &Game) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::ReRollOffer {
            source: ReRollSource::new("TRR"),
            action: "BLOCK".to_owned(),
            re_roll_skill: None, team_re_roll_option: true,
            team_id: if game.home_playing {
                game.team_home.id.clone()
            } else {
                game.team_away.id.clone()
            },
        }
    }

    /// Java: showBlockRollDialog(boolean pDoRoll)
    /// Determines which team gets the re-roll option and shows the dialog.
    ///
    /// Returns `teamReRollOption` as Java computed it — the flag the dialog carries — so the
    /// caller can raise the offer prompt. bb2016 uses its own inline formula here rather than
    /// `RollMechanic.isTeamReRollAvailable` (no turn-mode or acting-team term); that is the Java,
    /// and the two must not be conflated.
    fn show_block_roll_dialog(&mut self, game: &mut Game, do_roll: bool) -> bool {
        let acting_id = game.acting_player.player_id.as_deref().unwrap_or("").to_string();

        // Java: boolean teamReRollOption = (getReRollSource() == null) && !reRollUsed && (reRolls > 0)
        let td = game.turn_data();
        let mut team_reroll_option = self.re_roll.re_roll_source.is_none()
            && !td.reroll_used
            && td.rerolls > 0;

        // Java: boolean proReRollOption = (getReRollSource() == null)
        //   && UtilCards.hasUnusedSkillWithProperty(actingPlayer, canRerollOncePerTurn)
        let mut pro_reroll_option = self.re_roll.re_roll_source.is_none()
            && game.player(&acting_id)
                .map(|p| p.has_unused_skill_with_property_in(
                    ffb_model::enums::Rules::Bb2016, NamedProperties::CAN_REROLL_ONCE_PER_TURN))
                .unwrap_or(false);

        // Java: String teamId = homePlaying ? teamHome.getId() : teamAway.getId()
        let mut team_id = if game.home_playing {
            game.team_home.id.clone()
        } else {
            game.team_away.id.clone()
        };

        // Java: if ((fNrOfDice < 0) && (!pDoRoll || (getReRollSource() != null)
        //         || (!teamReRollOption && !proReRollOption))) {
        //         teamId = homePlaying ? teamAway.getId() : teamHome.getId();
        //         teamReRollOption = false; proReRollOption = false; }
        if self.nr_of_dice < 0
            && (!do_roll
                || self.re_roll.re_roll_source.is_some()
                || (!team_reroll_option && !pro_reroll_option))
        {
            team_id = if game.home_playing {
                game.team_away.id.clone()
            } else {
                game.team_home.id.clone()
            };
            team_reroll_option = false;
            pro_reroll_option = false;
        }
        // BACKLOG §M: the dialog's Pro half. bb2016 Pro re-rolls the WHOLE block roll -- the
        // client's "Pro Re-Roll" button answers this same dialog with
        // `sendUseReRoll(BLOCK, ReRollSources.PRO)` (`DialogBlockRoll` :149-150 +
        // `DialogBlockRollHandler` :83), and `useReRoll` then rolls the Pro die (4+). Rust asks it
        // as `AgentPrompt::BlockSkillReRoll { pro }` after the TRR half, the order `ParityRunner`'s
        // BLOCK_ROLL arm answers the dialog in (zero sampler draws either way).
        self.pro_reroll_option = pro_reroll_option;

        // Java: getResult().addReport(new ReportBlockRoll(teamId, fBlockRoll))
        {
            use ffb_model::report::report_block_roll::ReportBlockRoll;
            // Java `bb2016/block/StepBlockRoll:133` uses the TWO-arg constructor, leaving
            // defenderId null; only StepBlockRollMultiple passes a target. Rust passed
            // `game.defender_id`, so every bb2016 block roll carried a `defenderId` key that
            // Java's report omits (IJsonOption drops nulls) — 2 payload diffs per block.
            game.report_list.add(ReportBlockRoll::new(
                team_id.clone(),
                self.block_roll.clone(),
                None,
            ));
        }

        // Java: UtilServerDialog.showDialog(gameState, new DialogBlockRollParameter(teamId, fNrOfDice, fBlockRoll,
        //     teamReRollOption, proReRollOption), (fNrOfDice < 0))
        UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::BlockRoll(
                ffb_model::dialog::dialog_block_roll_parameter::DialogBlockRollParameter {
                    choosing_team_id: Some(team_id),
                    nr_of_dice: self.nr_of_dice,
                    block_roll: self.block_roll.clone(),
                    team_re_roll_option: team_reroll_option,
                    pro_re_roll_option: pro_reroll_option,
                    ..Default::default()
                },
            ),
            self.nr_of_dice < 0,
        );

        team_reroll_option
    }
}

impl Default for StepBlockRoll {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlockRoll {
    fn id(&self) -> StepId { StepId::BlockRoll }

    /// Java bb2016 `StepBlockRoll.toJsonValue` (:142-150) after AbstractStepWithReRoll's keys.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll.json_fields(obj);
        obj.insert("nrOfDice".into(), self.nr_of_dice.into());
        obj.insert("blockRoll".into(), crate::step::step_json::ints_or_null(&self.block_roll));
        obj.insert("diceIndex".into(), (self.dice_index as i64).into());
        obj.insert("blockResult".into(), self.block_result.map(|r| r.name()).into());
        obj.insert("successfulDauntless".into(), self.successful_dauntless.into());
    }

    /// Java bb2016 `StepBlockRoll.initFrom` (:153-...): AbstractStepWithReRoll's keys,
    /// NR_OF_DICE, BLOCK_ROLL, DICE_INDEX, BLOCK_RESULT, SUCCESSFUL_DAUNTLESS.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll.init_json(obj);
        self.nr_of_dice = j.i32("nrOfDice");
        self.block_roll = j.ints("blockRoll");
        self.dice_index = j.i32("diceIndex").max(0) as usize;
        self.block_result = j.opt_str("blockResult").and_then(|r| BlockResult::from_name(&r));
        self.successful_dauntless = j.bool("successfulDauntless");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: StepCommandStatus commandStatus = super.handleCommand(pReceivedCommand)
        // Java: if (commandStatus == UNHANDLED_COMMAND) {
        //   case CLIENT_BLOCK_CHOICE: fDiceIndex = ...; fBlockResult = forRoll(fBlockRoll[fDiceIndex]) }
        match action {
            Action::BlockChoice { die_index, .. } => {
                // Java: fDiceIndex = blockChoiceCommand.getDiceIndex()
                self.dice_index = *die_index;
                // Java: fBlockResult = game.getRules().<BlockResultFactory>getFactory(BLOCK_RESULT).forRoll(fBlockRoll[fDiceIndex])
                if let Some(&roll) = self.block_roll.get(*die_index) {
                    self.block_result = Some(block_result_for_roll(roll));
                }
            }
            // Declining is NOT a command in Java: the block dialog has no decline, and answering
            // it with a null-source re-roll drives `doRoll = false` → `showBlockRollDialog(true)`
            // → the same dialog forever. The client declines by answering the same dialog with a
            // die choice, so return the die-choice prompt directly — re-entering `execute_step`
            // would roll a fresh set of block dice, since `re_rolled_action` is still unset.
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll.re_roll_source = None;
                return StepOutcome::cont().with_prompt(self.after_team_reroll_prompt(game));
            }
            // BACKLOG §M: the dialog's "Pro Re-Roll" -- Java CLIENT_USE_RE_ROLL(BLOCK, PRO) via
            // `AbstractStepWithReRoll.handleCommand`; `useReRoll` rolls the Pro die. bb2016 Pro
            // re-rolls the whole block roll, so the agents' die index is not used.
            Action::UseProReRollForBlock { .. } => {
                self.re_roll.set_re_rolled_action(ReRolledAction::new("BLOCK"));
                self.re_roll.set_re_roll_source(ReRollSource::new("Pro"));
            }
            // Java: CLIENT_USE_RE_ROLL via `AbstractStepWithReRoll.handleCommand` — set the
            // action and the source, then re-execute, where `useReRoll` spends the team re-roll
            // and rolls Loner for a carrier who has it.
            Action::UseReRoll { use_reroll: true } => {
                self.re_roll.set_re_rolled_action(ReRolledAction::new("BLOCK"));
                self.re_roll.set_re_roll_source(ReRollSource::new("TRR"));
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: SUCCESSFUL_DAUNTLESS (consumed)
            StepParameter::SuccessfulDauntless(v) => { self.successful_dauntless = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::SuccessfulDauntless(_))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn start_with_no_result_stays_cont() {
        // Java: when fBlockResult is null, show dialog → CONTINUE
        let mut step = StepBlockRoll::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::Continue);
        assert!(!step.block_roll.is_empty());
    }

    #[test]
    fn block_result_set_publishes_parameters_and_next_step() {
        // Java: when fBlockResult is set, publish and NEXT_STEP
        let mut step = StepBlockRoll::new();
        step.block_result = Some(BlockResult::Pow);
        step.block_roll = vec![6];
        step.nr_of_dice = 1;
        step.dice_index = 0;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockResult(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::NrOfDice(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockRoll(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DiceIndex(_))));
    }

    #[test]
    fn block_choice_command_sets_dice_index_and_block_result() {
        // Java: CLIENT_BLOCK_CHOICE sets fDiceIndex + fBlockResult
        let mut step = StepBlockRoll::new();
        step.block_roll = vec![1, 6, 3];
        step.nr_of_dice = 3;
        let mut game = make_game();
        let out = step.handle_command(
            &Action::BlockChoice { die_index: 1, target_id: None },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.dice_index, 1);
        assert_eq!(step.block_result, Some(BlockResult::Pow));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn successful_dauntless_parameter_accepted() {
        let mut step = StepBlockRoll::new();
        assert!(!step.successful_dauntless);
        step.set_parameter(&StepParameter::SuccessfulDauntless(true));
        assert!(step.successful_dauntless);
    }

    #[test]
    fn rolled_dice_values_in_range_1_to_6() {
        let mut step = StepBlockRoll::new();
        step.nr_of_dice = 3;
        let mut game = make_game();
        step.start(&mut game, &mut GameRng::new(11));
        for &v in &step.block_roll {
            assert!((1..=6).contains(&v), "die value out of range: {v}");
        }
    }

    #[test]
    fn roll_emits_report_block() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepBlockRoll::new();
        let mut game = make_game();
        game.defender_id = Some("def".into());
        step.start(&mut game, &mut GameRng::new(1));
        assert!(game.report_list.has_report(ReportId::BLOCK), "ReportBlock must be emitted on roll");
    }

    #[test]
    fn roll_emits_report_block_roll() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepBlockRoll::new();
        let mut game = make_game();
        game.defender_id = Some("def".into());
        step.start(&mut game, &mut GameRng::new(1));
        assert!(game.report_list.has_report(ReportId::BLOCK_ROLL), "ReportBlockRoll must be emitted via showBlockRollDialog");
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
    fn multi_block_applies_defender_strength_modifier_not_same_team_abs() {
        // Java: findNrOfBlockDice adds +1 to defender strength when usingMultiBlock, and only
        // forces nrOfDice positive (abs) when attacker.getTeam() == defender.getTeam().
        // Bug: the Rust call previously passed `is_multiple_block` into the `same_team` slot
        // and `successful_dauntless` into the `using_multi_block` slot, so a cross-team
        // multiple-block declaration was wrongly treated as same-team (forcing nrOfDice
        // positive via abs()) instead of applying the +1 defender strength modifier.
        let mut step = StepBlockRoll::new();
        let mut game = make_game();
        add_player(&mut game, true, "att", 4);
        add_player(&mut game, false, "def", 4);
        game.acting_player.player_id = Some("att".into());
        game.acting_player.strength = 4;
        game.acting_player.player_action = Some(PlayerAction::MultipleBlock);
        game.defender_id = Some("def".into());
        step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(
            step.nr_of_dice, -2,
            "equal strength + multi-block should give defender the +1 modifier (nrOfDice = -2), \
             not force abs() as if same-team"
        );
    }

    #[test]
    fn offensive_assist_gives_two_dice_for_equal_strength_block() {
        // amazon bb2016 seed1 i=14: a01(ST3) blocks h02(ST3) with team-mate a02 adjacent to h02.
        // The offensive assist makes it a 2-dice block in Java; the old code passed raw base
        // strengths to find_nr_of_block_dice (no assists) → 1 die → one fewer d6 → RNG desync.
        use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING};
        use ffb_model::types::FieldCoordinate;
        let mut step = StepBlockRoll::new();
        let mut game = make_game();
        add_player(&mut game, false, "att", 3);   // away attacker
        add_player(&mut game, false, "ast", 3);   // away assister
        add_player(&mut game, true, "def", 3);    // home defender
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(13, 7));
        game.field_model.set_player_coordinate("ast", FieldCoordinate::new(13, 8));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(12, 8));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("ast", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.home_playing = false;
        game.acting_player.player_id = Some("att".into());
        game.acting_player.strength = 3;
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.defender_id = Some("def".into());

        step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(
            step.nr_of_dice, 2,
            "equal ST3 v ST3 with one offensive assist must be a 2-dice block, got {}",
            step.nr_of_dice
        );
        assert_eq!(step.block_roll.len(), 2, "a 2-dice block must roll 2 d6");
    }

    #[test]
    fn negative_nr_of_dice_swaps_report_team_to_defender_when_no_reroll_available() {
        // Java: showBlockRollDialog swaps teamId (and the ReportBlockRoll it reports) to the
        // defending team when fNrOfDice < 0 and the attacking team has no team/skill re-roll
        // available. This swap was entirely missing from the Rust translation.
        use ffb_model::report::report_block_roll::ReportBlockRoll;
        use ffb_model::report::report_id::ReportId;
        let mut step = StepBlockRoll::new();
        let mut game = make_game();
        add_player(&mut game, true, "att", 3);
        add_player(&mut game, false, "def", 4);
        game.acting_player.player_id = Some("att".into());
        game.acting_player.strength = 3;
        game.defender_id = Some("def".into());
        // test_team() has 0 rerolls and the attacker has no canRerollOncePerTurn skill,
        // so both teamReRollOption and proReRollOption are false → swap condition applies.
        step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(step.nr_of_dice, -2, "attacker weaker than defender → defender chooses");
        let report = game.report_list.get_reports().iter()
            .find(|r| r.get_id() == ReportId::BLOCK_ROLL)
            .expect("ReportBlockRoll must be emitted");
        let block_roll_report: &ReportBlockRoll = (&**report as &dyn std::any::Any)
            .downcast_ref()
            .expect("report must be a ReportBlockRoll");
        assert_eq!(
            block_roll_report.get_choosing_team_id(),
            game.team_away.id.as_str(),
            "with fNrOfDice < 0 and no reroll available, teamId must swap to the defending team"
        );
    }

    // ── Block re-roll offer (BACKLOG §H.14 phase 1) ───────────────────────────
    //
    // bb2016's dialog carries `teamReRollOption` and the flag was computed and discarded, so no
    // bb2016 block was ever re-rolled (0 of 175,387 in the 2026-09-10 matrix).

    fn game_with_team_reroll_2016() -> Game {
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "atk".into(), name: "atk".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("atk", FieldCoordinate::new(5, 5));
        game.home_playing = true;
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());
        game.turn_data_home.rerolls = 2;
        game.turn_data_home.reroll_used = false;
        game
    }

    #[test]
    fn bb2016_block_offers_the_team_reroll_before_the_die_choice() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_team_reroll_2016();
        let out = step.start(&mut game, &mut GameRng::new(1));
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, ref action, .. }) => {
                assert_eq!(source.name, "TRR");
                assert_eq!(action, "BLOCK");
            }
            other => panic!("expected a BLOCK ReRollOffer, got {other:?}"),
        }
    }

    /// bb2016 gates on its own `!isReRollUsed() && getReRolls() > 0` — the per-turn flag, which
    /// bb2020/bb2025 never set.
    #[test]
    fn bb2016_block_offers_nothing_once_the_turn_reroll_is_used() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_team_reroll_2016();
        game.turn_data_home.reroll_used = true;
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockChoice { .. })));
    }

    #[test]
    fn bb2016_declining_keeps_the_same_dice() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_team_reroll_2016();
        step.start(&mut game, &mut GameRng::new(1));
        let rolled = step.block_roll.clone();
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(2));
        assert_eq!(step.block_roll, rolled, "a decline must not re-roll the block dice");
        assert_eq!(game.turn_data_home.rerolls, 2);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockChoice { .. })));
    }

    #[test]
    fn bb2016_accepting_spends_the_reroll_and_rolls_again() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_team_reroll_2016();
        step.start(&mut game, &mut GameRng::new(1));
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(2));
        assert_eq!(game.turn_data_home.rerolls, 1, "the team re-roll is spent");
        assert!(game.turn_data_home.reroll_used, "bb2016 also sets the per-turn flag");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockChoice { .. })));
    }

    // ── Pro on the block dialog (BACKLOG §M) ──────────────────────────────────
    //
    // bb2016's dialog carries `proReRollOption`; the client's "Pro Re-Roll" answers it with
    // CLIENT_USE_RE_ROLL(BLOCK, PRO), which re-rolls the WHOLE roll after a 4+ Pro die.

    fn game_with_pro_2016() -> Game {
        let mut game = game_with_team_reroll_2016();
        game.team_home.players[0].starting_skills =
            vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Pro)];
        game
    }

    #[test]
    fn bb2016_pro_is_asked_after_the_declined_team_reroll() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_pro_2016();
        step.start(&mut game, &mut GameRng::new(1));
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(2));
        assert!(matches!(out.prompt,
            Some(ffb_model::prompts::AgentPrompt::BlockSkillReRoll { pro: true, brawler: false, .. })));
        // Declining the Pro half too: the die choice, same dice.
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(3));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockChoice { .. })));
    }

    #[test]
    fn bb2016_pro_without_team_reroll_is_asked_first() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_pro_2016();
        game.turn_data_home.rerolls = 0;
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(matches!(out.prompt,
            Some(ffb_model::prompts::AgentPrompt::BlockSkillReRoll { pro: true, .. })));
    }

    #[test]
    fn bb2016_using_pro_rolls_the_pro_die_and_marks_used_pro() {
        let mut step = StepBlockRoll::new();
        let mut game = game_with_pro_2016();
        game.turn_data_home.rerolls = 0;
        step.start(&mut game, &mut GameRng::new(1));
        let out = step.handle_command(
            &Action::UseProReRollForBlock { die_index: 0 }, &mut game, &mut GameRng::new(2));
        assert!(game.field_model.player_state("atk").unwrap_or_default().has_used_pro(),
            "useReRoll(PRO) sets usedPro before rolling the Pro die");
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::RE_ROLL),
            "the Pro die is reported (ReportReRoll PRO)");
        // Whatever the Pro die did, the re-shown dialog carries no option any more.
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::BlockChoice { .. })));
    }
}
