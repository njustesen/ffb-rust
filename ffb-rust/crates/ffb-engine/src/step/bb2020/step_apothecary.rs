/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepApothecary.
///
/// Handles apothecary use after an injury. Driven by ApothecaryStatus state machine:
///   DO_REQUEST → show UseApothecary prompt → WAIT_FOR_APOTHECARY_USE (Continue)
///   CLIENT_USE_APOTHECARY(true)  → USE_APOTHECARY → rollApothecary()
///     → if dialog needed: show ApothecaryChoice prompt (Continue)
///     → else: RESULT_CHOICE → applyTo + sideEffects → NextStep
///   CLIENT_USE_APOTHECARY(false) → DO_NOT_USE_APOTHECARY → applyTo + sideEffects → NextStep
///   NO_APOTHECARY → applyTo + sideEffects → NextStep
use ffb_model::enums::{
    ApothecaryMode, ApothecaryStatus, ApothecaryType, Keyword,
    PlayerState, PS_BADLY_HURT, PS_KNOCKED_OUT, PS_RESERVE, PS_SERIOUS_INJURY, PS_STUNNED,
    SeriousInjuryKind,
};
use ffb_model::events::GameEvent;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::report::mixed::report_apothecary_roll::ReportApothecaryRoll;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use ffb_model::prompts::AgentPrompt;
use crate::action::Action;
use crate::injury::InjuryResult;
use crate::step::framework::{SequenceStep, Step, StepOutcome, StepId, StepParameter};

pub struct StepApothecary {
    /// `GameEvent::RegenerationRoll`s made during this step, attached at its exit. Regeneration is
    /// not a step of its own in either engine — Java resolves it inside StepApothecary — so the
    /// roll has to be reported from here.
    pending_regeneration: Vec<GameEvent>,
    /// Java: fApothecaryMode (mandatory init param)
    pub apothecary_mode: Option<ApothecaryMode>,
    /// Java: fInjuryResult
    pub injury_result: Option<InjuryResult>,
    /// Java: fShowReport (default true in Java constructor)
    pub show_report: bool,
    /// Java: fDefenderPoisoned
    pub defender_poisoned: bool,
    /// Java: fAttackerPoisoned
    pub attacker_poisoned: bool,
    /// Java: apothecaryType
    pub apothecary_type: Option<ApothecaryType>,
    /// §Q2.1: the (old, new) results of a shown DialogApothecaryChoiceParameter. Java answers that
    /// dialog with CLIENT_APOTHECARY_CHOICE(playerState, seriousInjury) -> handleApothecaryChoice;
    /// Rust's agents answer with `Action::UseApothecary` (true = take the new result).
    apothecary_choice_pending: Option<ApothecaryChoicePending>,
}

#[derive(Clone, Copy)]
struct ApothecaryChoicePending {
    old: (Option<PlayerState>, Option<SeriousInjuryKind>),
    new: (Option<PlayerState>, Option<SeriousInjuryKind>),
}

impl StepApothecary {
    pub fn new() -> Self {
        Self {
            pending_regeneration: Vec::new(),
            apothecary_mode: None,
            injury_result: None,
            show_report: true,
            defender_poisoned: false,
            attacker_poisoned: false,
            apothecary_type: None,
            apothecary_choice_pending: None,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (fInjuryResult == null) { getResult().setNextAction(NEXT_STEP); return; }
        if self.injury_result.is_none() {
            return StepOutcome::next();
        }

        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        let mut do_next_step = true;
        let mut pending_events: Vec<GameEvent> = vec![];

        // Java bb2025 StepApothecary.executeStep, the pre-regeneration block (lines 270-300):
        //
        //     if (fInjuryResult.isPreRegeneration()) {
        //         fInjuryResult.report(this);              // the injury with CAS skipped
        //         fInjuryResult.setAlreadyReported(false); // so the post-apo report is written too
        //         if (playerState.isCasualty() && canRollToSaveFromInjury && injuryType.canUseApo()) {
        //             if (handleRegeneration(...)) { setInjury / RESULT_CHOICE / seriousInjury=null; passedRegeneration(); }
        //             else if (Igor inducement) { ... }    // absent from the parity teams
        //             else if (askForReRollIfAvailable(REGENERATION, 4)) { return CONTINUE; }
        //             else passedRegeneration();
        //         } else passedRegeneration();
        //     }
        //
        // Rust had folded the Regeneration roll into the tail below (after `applyTo`) and never
        // called `passed_regeneration`, so (a) the first, CAS-skipped injury report was missing —
        // Java writes two injury reports per casualty — and (b) every later report kept the
        // pre-regeneration `skipInjuryParts`. Report order and content only: the one Regeneration
        // die is thrown in the same place relative to every other die (H.50).
        // BB2020 has no pre-regeneration block: DO_REQUEST / NO_APOTHECARY report the injury, then
        // the default branch does applyTo and handleRegeneration (bb2020 StepApothecary:254-273).
        // Java never calls `passedRegeneration` outside bb2025, so the flag stays true (R5.4: the
        // saved injury result's `preRegeneration`); the bb2020 report (mixed StateMechanic) does
        // not read it.

        let apo_status = self.injury_result.as_ref().unwrap().injury_context.apothecary_status;

        // Java: if (fInjuryResult.injuryContext().getApothecaryStatus() != null) { switch ... }
        match apo_status {
            ApothecaryStatus::DoRequest => {
                let mut injury_event = None;
                if self.show_report {
                    if let Some(ref mut ir) = self.injury_result {
                        injury_event = ir.report(game);
                    }
                }
                // Java: apothecaryTypes = ApothecaryType.forPlayer(game, defender, playerState)
                // Java: showDialog(new DialogUseApothecaryParameter(defenderId, playerState, seriousInjury, apothecaryTypes))
                // Java: setApothecaryStatus(WAIT_FOR_APOTHECARY_USE)
                let defender_id = self.injury_result.as_ref()
                    .and_then(|ir| ir.injury_context.defender_id.clone())
                    .unwrap_or_default();
                {
                    let (player_state, serious_injury) = {
                        let ctx = &self.injury_result.as_ref().unwrap().injury_context;
                        (ctx.injury, ctx.serious_injury)
                    };
                    // Java: ApothecaryType.forPlayer(game, defender, playerState)
                    let apothecary_types = match (game.player(&defender_id), player_state) {
                        (Some(defender), Some(ps)) => {
                            use ffb_mechanics::apothecary_mechanic::ApothecaryMechanic as _;
                            ffb_mechanics::bb2020::apothecary_mechanic::ApothecaryMechanic::new()
                                .apothecary_types(game, defender, ps)
                        }
                        _ => Vec::new(),
                    };
                    // Java: UtilServerDialog.showDialog(getGameState(), new DialogUseApothecaryParameter(defenderId,
                    //   playerState, seriousInjury, apothecaryTypes), true)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecary(
                            ffb_model::dialog::dialog_use_apothecary_parameter::DialogUseApothecaryParameter {
                                player_id: Some(defender_id.clone()),
                                player_state,
                                serious_injury,
                                apothecary_types,
                                knockout_reserve_inducement: None,
                            },
                        ),
                        true,
                    );
                }
                self.injury_result.as_mut().unwrap().injury_context.apothecary_status =
                    ApothecaryStatus::WaitForApothecaryUse;
                do_next_step = false;
                let mut out = StepOutcome::cont().with_prompt(AgentPrompt::UseApothecary {
                    player_id: defender_id,
                    apothecary_type: "team".to_string(),
                });
                if let Some(ev) = injury_event { out = out.with_event(ev); }
                return out;
            }
            ApothecaryStatus::UseApothecary => {
                // Java: if (rollApothecary()) { setStatus(WAIT_FOR_APOTHECARY_USE); doNextStep=false }
                //       else { setStatus(RESULT_CHOICE) }
                let (showed_dialog, apo_events) = self.roll_apothecary(game, rng);
                if showed_dialog {
                    let defender_id = self.injury_result.as_ref()
                        .and_then(|ir| ir.injury_context.defender_id.clone())
                        .unwrap_or_default();
                    self.injury_result.as_mut().unwrap().injury_context.apothecary_status =
                        ApothecaryStatus::WaitForApothecaryUse;
                    do_next_step = false;
                    let mut out = StepOutcome::cont().with_prompt(AgentPrompt::ApothecaryChoice {
                        player_id: defender_id,
                        can_heal: true,
                    });
                    for ev in apo_events { out = out.with_event(ev); }
                    return out;
                } else {
                    self.injury_result.as_mut().unwrap().injury_context.apothecary_status =
                        ApothecaryStatus::ResultChoice;
                    // apo_events = [ApothecaryRoll, ApothecaryChoice] when healed from SI/BH, or [ApothecaryChoice] for KO
                    pending_events.extend(apo_events);
                }
            }
            ApothecaryStatus::DoNotUseApothecary => {
                // Java: getResult().addReport(new ReportApothecaryRoll(defenderId, null, null, null, null, modifiers))
                // null roll/state = "no apo roll taken" (team declined)
                let defender_id = self.injury_result.as_ref()
                    .and_then(|ir| ir.injury_context.defender_id.clone())
                    .unwrap_or_default();
                let casualty_modifiers = self.injury_result.as_ref()
                    .map(|ir| ir.injury_context.casualty_modifiers.iter().map(|m| m.name.to_string()).collect())
                    .unwrap_or_default();
                game.report_list.add(ReportApothecaryRoll::new(
                    Some(defender_id.clone()), vec![], None, None, None, casualty_modifiers,
                ));
                pending_events.push(GameEvent::ApothecaryRoll {
                    player_id: defender_id,
                    roll: None,
                    new_state: None,
                    new_serious_injury: None,
                });
            }
            ApothecaryStatus::NoApothecary => {
                if self.show_report {
                    if let Some(ref mut ir) = self.injury_result {
                        if let Some(ev) = ir.report(game) {
                            pending_events.push(ev);
                        }
                    }
                }
            }
            // WAIT_FOR_APOTHECARY_USE, WAIT_FOR_APOTHECARY_CHOICE, RESULT_CHOICE, etc. — fall through
            _ => {}
        }

        if do_next_step {
            // Java: second switch on apothecaryStatus after first pass
            let apo_status2 = self.injury_result.as_ref().unwrap().injury_context.apothecary_status;
            match apo_status2 {
                ApothecaryStatus::DoNotUseIgor => {
                    // Java: nothing — fall through to handleInjurySideEffects
                }
                ApothecaryStatus::UseIgor => {
                    // Java: find REGENERATION inducement with uses left, useInducement, handleRegeneration
                    let defender_id2 = self.injury_result.as_ref()
                        .and_then(|ir| ir.injury_context.defender_id.clone());
                    if let Some(ref id) = defender_id2 {
                        let is_home = game.team_home.has_player(id);
                        // Java :238-252: the REGENERATION type with uses left of the lowest priority
                        // (Mortuary Assistant 1, Plague Doctor 2): useInducement, ReportInducement,
                        // handleRegeneration, curePoison on success, and a Plague Doctor spent from
                        // the turn data's count.
                        let (team_id, chosen) = {
                            let (team, set) = if is_home {
                                (&game.team_home, &game.turn_data_home.inducement_set)
                            } else {
                                (&game.team_away, &game.turn_data_away.inducement_set)
                            };
                            (team.id.clone(), Self::regeneration_type(set))
                        };
                        if let Some((type_id, journeymen)) = chosen {
                            let td = if is_home { &mut game.turn_data_home } else { &mut game.turn_data_away };
                            crate::util::util_server_inducement_use::UtilServerInducementUse::use_inducement_in_set(
                                &type_id, 1, &mut td.inducement_set);
                            game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                                team_id, type_id, 0));
                            let (success, ev) = crate::step::util_server_injury::handle_regeneration_reporting(game, rng, id);
                            if let Some(ev) = ev { self.pending_regeneration.push(ev); }
                            if success { self.cure_poison(game); }
                            let td = if is_home { &mut game.turn_data_home } else { &mut game.turn_data_away };
                            if journeymen && td.plague_doctors > 0 {
                                td.plague_doctors -= 1;
                            }
                        }
                    }
                }
                _ => {
                    // Java: fInjuryResult.applyTo(this)
                    if let Some(ir) = self.injury_result.as_ref() {
                        ir.apply_to(game);
                    }
                    // bb2025 rolls Regeneration in the pre-regeneration block at the top of this
                    // method; bb2016 and bb2020 roll it HERE, after applyTo (bb2016
                    // StepApothecary:242-258, bb2020 StepApothecary:254-273):
                    //     if (playerState.isCasualty() && canRollToSaveFromInjury && canUseApo())
                    //         if (!handleRegeneration(this, player)) { Igor offer } else curePoison();
                    let (defender_id, can_use_apo) = self.injury_result.as_ref()
                        .map(|ir| (ir.injury_context.defender_id.clone(), ir.injury_context.can_use_apo))
                        .unwrap_or((None, false));
                    if let Some(pid) = defender_id {
                        let state = game.field_model.player_state(&pid);
                        let can_regen = game.player(&pid)
                            .map(|p| p.has_skill_property(
                                ffb_model::model::property::named_properties::NamedProperties::CAN_ROLL_TO_SAVE_FROM_INJURY))
                            .unwrap_or(false);
                        if let (Some(state), true) = (state, can_use_apo && can_regen) {
                            if state.is_casualty() {
                                let (regenerated, ev) = crate::step::util_server_injury::
                                    handle_regeneration_with_state(game, rng, &pid, state, false);
                                if let Some(ev) = ev { self.pending_regeneration.push(ev); }
                                if regenerated {
                                    self.cure_poison(game);
                                } else if let Some(prompt) = Self::regeneration_offer(game, &pid) {
                                    // Java :260-270: a REGENERATION inducement left, not for a star
                                    // or a mercenary: DialogUseMortuaryAssistantParameter,
                                    // WAIT_FOR_IGOR_USE, no next step.
                                    self.injury_result.as_mut().unwrap().injury_context.apothecary_status =
                                        ApothecaryStatus::WaitForIgorUse;
                                    self.pending_regeneration.extend(std::mem::take(&mut pending_events));
                                    return StepOutcome::cont().with_prompt(prompt);
                                }
                            }
                        }
                    }
                }
            }
        }

        if !do_next_step {
            return StepOutcome::cont();
        }
        self.finish_tail(game, pending_events)
    }

    /// Java :241-242: of the inducements with REGENERATION usage and uses left, the one of the
    /// lowest `InducementType.getPriority()` (bb2020 InducementCollection: Mortuary Assistant 1,
    /// Plague Doctor 2). Returns its id and whether it has APOTHECARY_JOURNEYMEN usage.
    fn regeneration_type(set: &ffb_model::model::inducement_set::InducementSet) -> Option<(String, bool)> {
        let priority = |id: &str| match id { "mortuaryAssistant" => 1, "plagueDoctor" => 2, _ => i32::MAX };
        set.get_inducements().iter()
            .filter(|i| i.has_usage(Usage::REGENERATION) && set.has_uses_left(&i.type_id))
            .min_by_key(|i| priority(&i.type_id))
            .map(|i| (i.type_id.clone(), i.has_usage(Usage::APOTHECARY_JOURNEYMEN)))
    }

    /// Java :260-270: after a failed Regeneration, a team with a REGENERATION inducement left is
    /// asked (`game.setDialogParameter(new DialogUseMortuaryAssistantParameter(playerId))`) unless
    /// the player is a star or a mercenary. The agents answer CLIENT_USE_INDUCEMENT
    /// (`Action::UseInducement`) through the `RegenerationReRolls` prompt.
    fn regeneration_offer(game: &mut Game, player_id: &str) -> Option<AgentPrompt> {
        use ffb_model::enums::PlayerType;
        let home = game.team_home.has_player(player_id);
        let (team, set) = if home {
            (&game.team_home, &game.turn_data_home.inducement_set)
        } else {
            (&game.team_away, &game.turn_data_away.inducement_set)
        };
        let (type_id, _) = Self::regeneration_type(set)?;
        let team_id = team.id.clone();
        if matches!(game.player(player_id)?.player_type, PlayerType::Star | PlayerType::Mercenary) {
            return None;
        }
        game.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseMortuaryAssistant(
            ffb_model::dialog::dialog_use_mortuary_assistant_parameter::DialogUseMortuaryAssistantParameter {
                player_id: Some(player_id.to_string()),
            }));
        Some(AgentPrompt::RegenerationReRolls {
            team_id,
            player_ids: vec![player_id.to_string()],
            inducement_type: Some(type_id),
        })
    }

    /// Java executeStep tail: `UtilServerInjury.handleInjurySideEffects(this, fInjuryResult)`
    /// (the roster-default raise and Pump Up the Crowd), then NEXT_STEP.
    fn finish_tail(&mut self, game: &mut Game, pending_events: Vec<GameEvent>) -> StepOutcome {
        let side_events = match &self.injury_result {
            Some(ir) => crate::step::util_server_injury::handle_injury_side_effects(game, ir),
            None => vec![],
        };
        let mut out = StepOutcome::next();
        for ev in pending_events { out = out.with_event(ev); }
        for ev in side_events { out = out.with_event(ev); }
        out
    }

    /// Java: private boolean rollApothecary()
    ///
    /// Marks the apothecary used, rolls a new casualty die.
    /// Returns (showed_dialog, events) — events are all reports emitted during this call.
    fn roll_apothecary(&mut self, game: &mut Game, rng: &mut GameRng) -> (bool, Vec<GameEvent>) {
        // Java: use_apo(turnData, apothecaryType)
        let apo_type = self.apothecary_type.unwrap_or(ffb_model::enums::ApothecaryType::Team);
        let defender_on_home = self.injury_result.as_ref()
            .and_then(|ir| ir.injury_context.defender_id.as_deref())
            .map(|id| game.team_home.has_player(id))
            .unwrap_or(false);
        // Java `useApo(turnData, type)` :285-292.
        crate::step::util_server_injury::use_apo(
            if defender_on_home { &mut game.turn_data_home } else { &mut game.turn_data_away }, apo_type);

        let ir = match self.injury_result.as_ref() {
            Some(ir) => ir,
            None => return (false, vec![]),
        };
        let player_state_base = ir.injury_context.injury.map(|s| s.base()).unwrap_or(PS_BADLY_HURT);
        let player_id = ir.injury_context.defender_id.clone().unwrap_or_default();

        // Java: apothecaryChoice = !(BADLY_HURT || KNOCKED_OUT)
        let mut apothecary_choice =
            player_state_base != PS_BADLY_HURT && player_state_base != PS_KNOCKED_OUT;

        let mut events: Vec<GameEvent> = vec![];
        if apothecary_choice {
            // Java (bb2016 :281-292, bb2025/shared :475-489): a new InjuryResult whose casualty is
            // rolled and interpreted by the edition's RollMechanic --
            //   setCasualtyRoll(rollMechanic.rollCasualty(diceRoller))      [d16,d6] / bb2016 [d6,d8]
            //   setInjury(rollMechanic.interpretCasualtyRollAndAddModifiers(game, ctx, defender, false))
            //   setSeriousInjury(rollMechanic.interpretSeriousInjuryRoll(game, ctx))
            //   apothecaryChoice = (newState.getBase() != BADLY_HURT)
            let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
            let mut new_ctx = crate::injury::InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
            new_ctx.defender_id = Some(player_id.clone());
            let casualty_roll = mechanic.roll_casualty(rng);
            new_ctx.casualty_roll = Some(casualty_roll);
            let new_state = game.player(&player_id)
                .and_then(|d| mechanic.interpret_casualty_roll_and_add_modifiers(game, &mut new_ctx, d, false));
            new_ctx.injury = new_state;
            let new_serious_injury = mechanic.interpret_serious_injury_roll(game, &mut new_ctx);
            new_ctx.serious_injury = new_serious_injury;
            let new_state_base = new_state.map(|s| s.base()).unwrap_or(PS_BADLY_HURT);
            apothecary_choice = new_state_base != PS_BADLY_HURT;
            let si_name = |k| crate::mechanic::state_mechanic::serious_injury_display_name(k, game.rules);
            // Java: new ReportApothecaryRoll(defender, newCasualtyRoll, newState, newSI,
            //   newInjuryResult...getOriginalSeriousInjury(), fInjuryResult...casualtyModifiers)
            let casualty_modifiers = self.injury_result.as_ref()
                .map(|ir| ir.injury_context.casualty_modifiers.iter().map(|m| m.name.to_string()).collect())
                .unwrap_or_default();
            game.report_list.add(ReportApothecaryRoll::new(
                Some(player_id.clone()), casualty_roll.to_vec(), new_state, new_serious_injury.map(si_name),
                new_ctx.original_serious_injury.map(si_name), casualty_modifiers,
            ));
            events.push(GameEvent::ApothecaryRoll {
                player_id: player_id.clone(),
                roll: Some(casualty_roll[0]),
                new_state: Some(new_state_base as u16),
                new_serious_injury: None,
            });
            if apothecary_choice {
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogApothecaryChoiceParameter(
                //   defender.getId(), fInjuryResult...getPlayerState(), fInjuryResult...getSeriousInjury(),
                //   newInjuryResult...getPlayerState(), newInjuryResult...getSeriousInjury()), true)
                let (player_state_old, serious_injury_old) = self.injury_result.as_ref()
                    .map(|ir| (ir.injury_context.injury, ir.injury_context.serious_injury))
                    .unwrap_or((None, None));
                self.apothecary_choice_pending = Some(ApothecaryChoicePending {
                    old: (player_state_old, serious_injury_old),
                    new: (new_state, new_serious_injury),
                });
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::ApothecaryChoice(
                        ffb_model::dialog::dialog_apothecary_choice_parameter::DialogApothecaryChoiceParameter {
                            player_id: Some(player_id.clone()),
                            player_state_old,
                            serious_injury_old,
                            player_state_new: new_state,
                            serious_injury_new: new_serious_injury,
                        },
                    ),
                    true,
                );
            }
        }

        if !apothecary_choice {
            // Java: `if (KO && injuryType.canApoKoIntoStun()) STUNNED else { curePoison(); RESERVE }`
            // (curePoison first: it borrows self).
            let ko_into_stun = player_state_base == PS_KNOCKED_OUT
                && crate::injury::can_apo_ko_into_stun(self.injury_result.as_ref()
                    .and_then(|ir| ir.injury_context.injury_type_name.as_deref()));
            if !ko_into_stun {
                self.cure_poison(game);
            }
            // Java: fInjuryResult.injuryContext().setSeriousInjury(null)
            // Java: if (KO && canApoKoIntoStun) → STUNNED else RESERVE
            let ir = self.injury_result.as_mut().unwrap();
            ir.injury_context.serious_injury = None;
            if player_state_base == PS_KNOCKED_OUT {
                // Java: injuryType.canApoKoIntoStun() — true for most types, false for CrowdPush/TrapDoor
                if crate::injury::can_apo_ko_into_stun(ir.injury_context.injury_type_name.as_deref()) {
                    ir.injury_context.set_injury(PlayerState::new(PS_STUNNED));
                } else {
                    ir.injury_context.set_injury(PlayerState::new(PS_RESERVE));
                }
            } else {
                ir.injury_context.set_injury(PlayerState::new(PS_RESERVE));
            }
            // Java: addReport(new ReportApothecaryChoice(defenderId, playerState, null)). It was only
            // an event here, so every apothecary use was one report short of Java (§Q2.1 found it:
            // no gate had ever accepted an apothecary).
            if let Some(state) = ir.injury_context.injury {
                game.report_list.add(ffb_model::report::report_apothecary_choice::ReportApothecaryChoice::new(
                    player_id.clone(), state, None));
            }
            // healed=true: apo cured the player (BH→RESERVE or KO→STUNNED)
            events.push(GameEvent::ApothecaryChoice {
                player_id,
                healed: true,
            });
        }

        (apothecary_choice, events)
    }

    /// Java: private void curePoison() — removes POISONED card effect from the injured player.
    fn cure_poison(&self, game: &mut Game) {
        use ffb_model::enums::CardEffect;
        let player_id = self.injury_result.as_ref()
            .and_then(|ir| ir.injury_context.defender_id.clone());
        let player_id = match player_id { Some(id) => id, None => return };
        let mode = match &self.apothecary_mode { Some(m) => *m, None => return };
        let should_cure = matches!(mode, ApothecaryMode::Defender) && self.defender_poisoned
            || matches!(mode, ApothecaryMode::Attacker) && self.attacker_poisoned;
        if should_cure {
            ffb_model::model::change::model_change_processor::java_remove_card_effect(game, &player_id, CardEffect::Poisoned);
        }
    }

    /// Java: private void handleApothecaryChoice(PlayerState pPlayerState, SeriousInjury pSeriousInjury)
    fn handle_apothecary_choice(&mut self, player_state: PlayerState, serious_injury: Option<SeriousInjuryKind>) {
        if let Some(ir) = self.injury_result.as_mut() {
            if player_state.base() == PS_BADLY_HURT {
                // Java: BADLY_HURT choice → set RESERVE (healed)
                ir.injury_context.set_injury(PlayerState::new(PS_RESERVE));
                ir.injury_context.serious_injury = None;
            } else {
                ir.injury_context.set_injury(player_state);
                ir.injury_context.serious_injury = serious_injury;
            }
            ir.injury_context.apothecary_status = ApothecaryStatus::ResultChoice;
        }
    }
}

impl Default for StepApothecary {
    fn default() -> Self { Self::new() }
}

impl Step for StepApothecary {
    fn id(&self) -> StepId { StepId::Apothecary }

    /// Java bb2020.StepApothecary `toJsonValue` (:369-380): APOTHECARY_MODE, INJURY_RESULT when
    /// set, SHOW_REPORT, APOTHECARY_TYPE (`name()`) when set.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("apothecaryMode".into(), self.apothecary_mode.map(|m| m.name()).into());
        if let Some(result) = &self.injury_result {
            obj.insert("injuryResult".into(), result.to_json_value(rules));
        }
        obj.insert("showReport".into(), self.show_report.into());
        if let Some(t) = self.apothecary_type {
            obj.insert("apothecaryType".into(), t.name().into());
        }
    }

    /// Java bb2020.StepApothecary `initFrom` (:383-...): APOTHECARY_MODE, INJURY_RESULT
    /// (`InjuryResult.initFrom`), SHOW_REPORT, APOTHECARY_TYPE.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.apothecary_mode = j.opt_str("apothecaryMode").and_then(|m| ApothecaryMode::for_name_loaded(&m));
        self.injury_result = obj.get("injuryResult").filter(|v| !v.is_null())
            .and_then(|v| InjuryResult::from_json(rules, v));
        self.show_report = j.bool("showReport");
        self.apothecary_type = j.opt_str("apothecaryType").and_then(|t| ApothecaryType::from_name(&t));
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut out = self.execute_step(game, rng);
        for ev in std::mem::take(&mut self.pending_regeneration) {
            out = out.with_event(ev);
        }
        out
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_USE_APOTHECARY → set status USE/DO_NOT_USE, re-run executeStep
            Action::UseApothecary { player_id, use_apothecary, .. } => {
                let defender_id = self.injury_result.as_ref()
                    .and_then(|ir| ir.injury_context.defender_id.as_deref())
                    .unwrap_or("");
                if self.injury_result.is_some() && player_id == defender_id {
                    // §Q2.1: answering the apothecary CHOICE dialog. Java CLIENT_APOTHECARY_CHOICE
                    // -> handleApothecaryChoice(chosen state, chosen serious injury) -> EXECUTE_STEP.
                    if let Some(choice) = self.apothecary_choice_pending.take() {
                        let (state, si) = if *use_apothecary { choice.new } else { choice.old };
                        self.handle_apothecary_choice(state.unwrap_or_default(), si);
                        return self.execute_step(game, rng);
                    }
                    let new_status = if *use_apothecary {
                        ApothecaryStatus::UseApothecary
                    } else {
                        ApothecaryStatus::DoNotUseApothecary
                    };
                    // Java: apothecaryType = useApothecaryCommand.getApothecaryType()
                    // Action::UseApothecary doesn't carry type yet — default to Team
                    self.apothecary_type = Some(crate::step::util_server_injury::dialog_apothecary_type(game));
                    self.injury_result.as_mut().unwrap().injury_context.apothecary_status = new_status;
                    return self.execute_step(game, rng);
                }
            }
            // Java :133-144: CLIENT_USE_INDUCEMENT of a REGENERATION type while WAIT_FOR_IGOR_USE --
            // USE_IGOR when it names the defender, DO_NOT_USE_IGOR otherwise; EXECUTE_STEP.
            Action::UseInducement { inducement_type, player_ids, .. } => {
                let regeneration = inducement_type.as_deref().and_then(|t|
                    ffb_model::factory::inducement_type_factory::for_name_in(game.rules, t))
                    .is_some_and(|t| t.usages.contains(&Usage::REGENERATION));
                let waiting = self.injury_result.as_ref()
                    .is_some_and(|ir| ir.injury_context.apothecary_status == ApothecaryStatus::WaitForIgorUse);
                if regeneration && waiting {
                    let defender = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone());
                    let use_it = defender.is_some_and(|d| player_ids.iter().any(|p| *p == d));
                    self.injury_result.as_mut().unwrap().injury_context.apothecary_status =
                        if use_it { ApothecaryStatus::UseIgor } else { ApothecaryStatus::DoNotUseIgor };
                }
            }
            // Java: CLIENT_APOTHECARY_CHOICE → handleApothecaryChoice(state, seriousInjury)
            Action::ApothecaryChoice { player_state, serious_injury, player_id } => {
                // Java :137-138: only for the injured defender.
                let defender = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone());
                if self.injury_result.is_some() && player_id.as_ref().is_none_or(|p| defender.as_ref() == Some(p)) {
                    let ps = PlayerState::new(*player_state);
                    let si: Option<SeriousInjuryKind> = serious_injury.as_deref().and_then(|s| {
                        serde_json::from_str(&format!("\"{}\"", s)).ok()
                    });
                    self.handle_apothecary_choice(ps, si);
                }
            }
            _ => {}
        }
        let mut out = self.execute_step(game, rng);
        for ev in std::mem::take(&mut self.pending_regeneration) {
            out = out.with_event(ev);
        }
        out
    }

    fn shared_injury_result_mut(&mut self) -> Option<&mut crate::injury::InjuryResult> {
        self.injury_result.as_mut()
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: StepParameterKey.APOTHECARY_MODE (mandatory init param)
            StepParameter::ApothecaryMode(v) => {
                self.apothecary_mode = Some(*v);
                true
            }
            // Java: INJURY_RESULT — accepted only when modes match
            StepParameter::InjuryResult(ir) => {
                if self.apothecary_mode == Some(ir.injury_context().apothecary_mode) {
                    self.injury_result = Some((**ir).clone());
                    true
                } else {
                    false
                }
            }
            // Java: USING_PILING_ON — if (DEFENDER && !pilingOn) fShowReport = false
            StepParameter::UsingPilingOn(v) => {
                if self.apothecary_mode == Some(ApothecaryMode::Defender) && !v {
                    self.show_report = false;
                    true
                } else {
                    false
                }
            }
            // Java: DEFENDER_POISONED
            StepParameter::DefenderPoisoned(v) => {
                self.defender_poisoned = *v;
                self.apothecary_mode == Some(ApothecaryMode::Defender)
            }
            // Java: ATTACKER_POISONED
            StepParameter::AttackerPoisoned(v) => {
                self.attacker_poisoned = *v;
                self.apothecary_mode == Some(ApothecaryMode::Attacker)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    /// Java StepApothecary `apothecaryType = useApothecaryCommand.getApothecaryType()` -- the
    /// dialog's first type in the harness (ParityRunner USE_APOTHECARY `types.get(0)`). A mercenary
    /// is offered only the WANDERING apothecary, so using it spends the wandering one even with a
    /// team apothecary in the count (TurnData.useApothecary :351); Rust spent a TEAM apothecary.
    #[test]
    fn a_mercenary_spends_the_wandering_apothecary() {
        use ffb_model::enums::{PlayerType, PS_SERIOUS_INJURY};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "d1".into(), player_type: PlayerType::Mercenary, ..Default::default() });
        game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
        game.turn_data_home.apothecaries = 2;
        game.turn_data_home.wandering_apothecaries = 1;
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".into());
        ir.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        ir.injury_context.apothecary_status = ApothecaryStatus::DoRequest;
        step.injury_result = Some(ir);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(&game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecary(p))
                if p.apothecary_types.first() == Some(&ApothecaryType::Wandering)), "{:?}", game.dialog_parameter);
        step.handle_command(&Action::UseApothecary { player_id: "d1".into(), use_apothecary: true, apothecary_type: None },
            &mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.wandering_apothecaries, 0, "the wandering apothecary was used");
    }

    /// Java `useApo` :285-292: using the PLAGUE apothecary spends the turn data's Plague Doctor
    /// and one use of the Plague Doctor inducement.
    #[test]
    fn a_plague_apothecary_spends_the_plague_doctor_inducement() {
        use ffb_model::inducement::inducement::Inducement;
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player { id: "d1".into(), ..Default::default() });
        game.turn_data_home.plague_doctors = 1;
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("plagueDoctor", 1, vec![Usage::REGENERATION, Usage::APOTHECARY_JOURNEYMEN]));
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        step.apothecary_type = Some(ApothecaryType::Plague);
        step.roll_apothecary(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.plague_doctors, 0);
        assert!(!game.turn_data_home.inducement_set.has_uses_left("plagueDoctor"));
    }

    /// Java bb2020 StepApothecary :260-270, :133-144, :237-252: a failed Regeneration with a
    /// Mortuary Assistant left raises DialogUseMortuaryAssistantParameter and waits; the answer
    /// naming the player uses it (ReportInducement) and rolls Regeneration again; a mercenary is
    /// never asked.
    #[test]
    fn a_failed_regeneration_offers_the_mortuary_assistant() {
        use ffb_model::enums::{PlayerType, SkillId, PS_RIP};
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::types::FieldCoordinate;
        use ffb_model::util::rng::GENERAL_DICE_CATEGORY;

        fn setup(player_type: PlayerType) -> (Game, StepApothecary) {
            let mut game = make_game();
            let mut p = Player { id: "d1".into(), player_type, ..Default::default() };
            p.starting_skills = vec![SkillWithValue::new(SkillId::Regeneration)];
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("d1", PlayerState::new(PS_RIP));
            game.turn_data_home.inducement_set.add_inducement(
                Inducement::new("mortuaryAssistant", 1, vec![Usage::REGENERATION]));
            let mut step = StepApothecary::default();
            step.apothecary_mode = Some(ApothecaryMode::Defender);
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("d1".into());
            ir.injury_context.set_injury(PlayerState::new(PS_RIP));
            ir.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
            ir.injury_context.can_use_apo = true;
            step.injury_result = Some(ir);
            (game, step)
        }
        fn rng(dice: &[i32]) -> GameRng {
            let mut r = GameRng::new(0);
            dice.iter().for_each(|d| r.add_test_roll(GENERAL_DICE_CATEGORY, *d));
            r
        }

        let (mut game, mut step) = setup(PlayerType::Regular);
        let out = step.start(&mut game, &mut rng(&[1]));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseMortuaryAssistant(_))));
        let out = step.handle_command(&Action::UseInducement {
            inducement_type: Some("mortuaryAssistant".into()), card_id: None, player_ids: vec!["d1".into()],
        }, &mut game, &mut rng(&[6]));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::INDUCEMENT));
        assert!(!game.turn_data_home.inducement_set.has_uses_left("mortuaryAssistant"));

        let (mut game, mut step) = setup(PlayerType::Mercenary);
        let out = step.start(&mut game, &mut rng(&[1]));
        assert_eq!(out.action, StepAction::NextStep, "a mercenary is never offered it");
    }

    /// NEVER_REACHED bb2020 dialog useMortuaryAssistant and inducements mortuaryAssistant /
    /// plagueDoctor. Java bb2020/StepApothecary.java: a dead player with Regeneration fails the
    /// roll (:255-260); with a REGENERATION inducement left and the player neither star nor
    /// mercenary (:261-266) the step shows `DialogUseMortuaryAssistantParameter(playerId)` (:267),
    /// sets WAIT_FOR_IGOR_USE (:268) and waits. CLIENT_USE_INDUCEMENT of a REGENERATION type
    /// (:133-144): naming the player is USE_IGOR, which spends the inducement of the lowest
    /// priority, reports it and rolls Regeneration again (:237-248), a Plague Doctor also leaving
    /// the turn data's count (:249-251); not naming him is DO_NOT_USE_IGOR (:235-236): nothing
    /// spent, no die. Both end with NEXT_STEP (:278-281).
    #[test]
    fn the_mortuary_assistant_and_plague_doctor_question_and_both_answers() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{SkillId, PS_RIP, PS_RESERVE};
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::types::FieldCoordinate;
        use ffb_model::util::rng::GENERAL_DICE_CATEGORY;
        fn rng(dice: &[i32]) -> GameRng {
            let mut r = GameRng::new(0);
            dice.iter().for_each(|d| r.add_test_roll(GENERAL_DICE_CATEGORY, *d));
            r
        }
        for (kind, usages) in [
            ("mortuaryAssistant", vec![Usage::REGENERATION]),
            ("plagueDoctor", vec![Usage::REGENERATION, Usage::APOTHECARY_JOURNEYMEN]),
        ] {
            for accept in [true, false] {
                let mut game = make_game();
                let mut p = Player { id: "d1".into(), ..Default::default() };
                p.starting_skills = vec![SkillWithValue::new(SkillId::Regeneration)];
                game.team_home.players.push(p);
                game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
                game.field_model.set_player_state("d1", PlayerState::new(PS_RIP));
                game.turn_data_home.inducement_set.add_inducement(Inducement::new(kind, 1, usages.clone()));
                game.turn_data_home.plague_doctors = 1;
                let mut step = StepApothecary::default();
                step.apothecary_mode = Some(ApothecaryMode::Defender);
                let mut ir = InjuryResult::new(ApothecaryMode::Defender);
                ir.injury_context.defender_id = Some("d1".into());
                ir.injury_context.set_injury(PlayerState::new(PS_RIP));
                ir.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
                ir.injury_context.can_use_apo = true;
                step.injury_result = Some(ir);

                // The failed Regeneration (1) and the question.
                let out = step.start(&mut game, &mut rng(&[1]));
                assert_eq!(out.action, StepAction::Continue, "{kind}");
                match &game.dialog_parameter {
                    Some(DialogParameter::UseMortuaryAssistant(d)) => assert_eq!(d.player_id.as_deref(), Some("d1")),
                    other => panic!("{kind}: no useMortuaryAssistant dialog: {other:?}"),
                }
                assert_eq!(out.prompt, Some(AgentPrompt::RegenerationReRolls {
                    team_id: "home".into(), player_ids: vec!["d1".into()], inducement_type: Some(kind.into()) }));
                assert_eq!(step.injury_result.as_ref().unwrap().injury_context.apothecary_status,
                    ApothecaryStatus::WaitForIgorUse);
                assert!(game.turn_data_home.inducement_set.has_uses_left(kind));
                assert!(!game.report_list.has_report(ReportId::INDUCEMENT));
                let _ = DialogId::USE_MORTUARY_ASSISTANT;

                // The answer.
                let player_ids = if accept { vec!["d1".to_string()] } else { vec![] };
                let mut answer_rng = rng(&[6]);
                let out = step.handle_command(&Action::UseInducement {
                    inducement_type: Some(kind.into()), card_id: None, player_ids }, &mut game, &mut answer_rng);
                assert_eq!(out.action, StepAction::NextStep, "{kind} accept={accept}");
                assert!(game.dialog_parameter.is_none(), ":192 hideDialog");
                if accept {
                    assert!(!game.turn_data_home.inducement_set.has_uses_left(kind));
                    assert!(game.report_list.has_report(ReportId::INDUCEMENT));
                    assert_eq!(game.field_model.player_state("d1").map(|s| s.base()), Some(PS_RESERVE),
                        "{kind}: Regeneration is rolled again and the 6 regenerates the player");
                    assert_eq!(game.turn_data_home.plague_doctors, if kind == "plagueDoctor" { 0 } else { 1 });
                } else {
                    assert!(game.turn_data_home.inducement_set.has_uses_left(kind));
                    assert!(!game.report_list.has_report(ReportId::INDUCEMENT));
                    assert_eq!(game.field_model.player_state("d1").map(|s| s.base()), Some(PS_RIP),
                        "no second Regeneration roll: the queued 6 would have regenerated him");
                    assert_eq!(game.turn_data_home.plague_doctors, 1);
                }
            }
        }
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.StepApothecary`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(crate::step::StepId::Apothecary, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::step_apothecary::"));
    }

    fn make_ir(mode: ApothecaryMode, status: ApothecaryStatus) -> InjuryResult {
        let mut ir = InjuryResult::new(mode);
        ir.injury_context.apothecary_status = status;
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        ir
    }

    #[test]
    fn new_sets_show_report_true() {
        let step = StepApothecary::new();
        assert!(step.show_report);
    }

    /// Regression (goblin seed 12 i=52): an Always-Hungry-eaten player (InjuryTypeEatPlayer,
    /// can_use_apo == false) must NOT roll a Regeneration die in StepApothecary, even though it is a
    /// casualty (RIP) and has the Regeneration skill — Java gates the pre-regeneration handleRegeneration
    /// on injuryType.canUseApo(). Rolling it desynced the shared dice stream.
    #[test]
    fn eaten_player_can_use_apo_false_skips_regeneration_roll() {
        use ffb_model::enums::{SkillId, PS_RIP};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        fn run(can_use_apo: bool) -> u64 {
            let mut game = make_game();
            let mut p = Player { id: "d1".into(), ..Default::default() };
            p.starting_skills = vec![SkillWithValue::new(SkillId::Regeneration)];
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("d1", PlayerState::new(PS_RIP));

            let mut step = StepApothecary::default();
            step.apothecary_mode = Some(ApothecaryMode::Defender);
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("d1".into());
            ir.injury_context.set_injury(PlayerState::new(PS_RIP));
            ir.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
            ir.injury_context.can_use_apo = can_use_apo;
            step.injury_result = Some(ir);

            let mut rng = GameRng::new(0);
            step.start(&mut game, &mut rng);
            rng.call_count
        }

        // can_use_apo == false (eaten): no regeneration die rolled.
        assert_eq!(run(false), 0, "eaten player (can_use_apo=false) must not roll Regeneration");
        // can_use_apo == true (normal casualty): the Regeneration die IS rolled.
        assert_eq!(run(true), 1, "a regenerating casualty with can_use_apo=true rolls one Regeneration d6");
    }

    #[test]
    fn start_without_injury_result_returns_next() {
        let mut game = make_game();
        let mut step = StepApothecary::new();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn apothecary_mode_parameter_accepted() {
        let mut step = StepApothecary::default();
        let accepted = step.set_parameter(&StepParameter::ApothecaryMode(ApothecaryMode::Attacker));
        assert!(accepted);
        assert_eq!(step.apothecary_mode, Some(ApothecaryMode::Attacker));
    }

    #[test]
    fn injury_result_accepted_when_modes_match() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = InjuryResult::new(ApothecaryMode::Defender);
        let accepted = step.set_parameter(&StepParameter::InjuryResult(Box::new(ir)));
        assert!(accepted);
        assert!(step.injury_result.is_some());
    }

    #[test]
    fn injury_result_rejected_when_modes_differ() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = InjuryResult::new(ApothecaryMode::Attacker);
        let accepted = step.set_parameter(&StepParameter::InjuryResult(Box::new(ir)));
        assert!(!accepted);
        assert!(step.injury_result.is_none());
    }

    #[test]
    fn using_piling_on_false_clears_show_report_in_defender_mode() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.set_parameter(&StepParameter::UsingPilingOn(false));
        assert!(!step.show_report);
    }

    #[test]
    fn using_piling_on_true_does_not_clear_show_report() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.set_parameter(&StepParameter::UsingPilingOn(true));
        assert!(step.show_report);
    }

    #[test]
    fn defender_poisoned_parameter_accepted_in_defender_mode() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let accepted = step.set_parameter(&StepParameter::DefenderPoisoned(true));
        assert!(accepted);
        assert!(step.defender_poisoned);
    }

    #[test]
    fn attacker_poisoned_parameter_accepted_in_attacker_mode() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Attacker);
        let accepted = step.set_parameter(&StepParameter::AttackerPoisoned(true));
        assert!(accepted);
        assert!(step.attacker_poisoned);
    }

    #[test]
    fn no_apothecary_status_returns_next() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::NoApothecary);
        ir.injury_context.set_injury(PlayerState::new(PS_STUNNED));
        step.injury_result = Some(ir);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn do_not_use_apothecary_status_returns_next() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::DoNotUseApothecary);
        step.injury_result = Some(ir);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn do_request_status_shows_prompt_and_continues() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::DoRequest);
        step.injury_result = Some(ir);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
        assert_eq!(
            step.injury_result.as_ref().unwrap().injury_context.apothecary_status,
            ApothecaryStatus::WaitForApothecaryUse
        );
        // bb2020 StepApothecary never calls passedRegeneration (only bb2025 classes do): the
        // result waiting for the apothecary answer is still pre-regeneration, as in Java's dump.
        assert!(step.injury_result.as_ref().unwrap().is_pre_regeneration());
    }

    #[test]
    fn use_apothecary_command_false_sets_do_not_use() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse);
        step.injury_result = Some(ir);
        let action = Action::UseApothecary { player_id: "d1".to_string(), use_apothecary: false, apothecary_type: None };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // DO_NOT_USE_APOTHECARY → falls through to applyTo/sideEffects → NextStep
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn use_apothecary_command_true_triggers_roll() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse);
        step.injury_result = Some(ir);
        // Seed the RNG so rollApothecary's die(16) produces a known result
        let action = Action::UseApothecary { player_id: "d1".to_string(), use_apothecary: true, apothecary_type: None };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(42));
        // Either showed choice dialog (Continue) or resolved directly (NextStep)
        assert!(matches!(out.action, StepAction::Continue | StepAction::NextStep));
    }

    #[test]
    fn use_apothecary_command_wrong_player_ignored() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse);
        step.injury_result = Some(ir);
        let action = Action::UseApothecary { player_id: "wrong".to_string(), use_apothecary: false, apothecary_type: None };
        // wrong player_id → not matched → executeStep with unchanged WaitForApothecaryUse
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        // WaitForApothecaryUse falls through the main switch (no match) → applyTo todo → NextStep
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_apothecary_choice_badly_hurt_sets_reserve() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        step.handle_apothecary_choice(PlayerState::new(PS_BADLY_HURT), None);
        let ir = step.injury_result.as_ref().unwrap();
        assert_eq!(ir.injury_context.injury.unwrap().base(), PS_RESERVE);
        assert!(ir.injury_context.serious_injury.is_none());
        assert_eq!(ir.injury_context.apothecary_status, ApothecaryStatus::ResultChoice);
    }

    #[test]
    fn handle_apothecary_choice_serious_injury_preserved() {
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        let si = PlayerState::new(PS_SERIOUS_INJURY);
        step.handle_apothecary_choice(si, Some(SeriousInjuryKind::HeadInjuryAv));
        let ir = step.injury_result.as_ref().unwrap();
        assert_eq!(ir.injury_context.injury.unwrap().base(), PS_SERIOUS_INJURY);
        assert_eq!(ir.injury_context.serious_injury, Some(SeriousInjuryKind::HeadInjuryAv));
    }

    /// Java bb2020/StepApothecary.executeStep ends in `handleInjurySideEffects` + NEXT_STEP: the
    /// class has no Getting Even (a bb2025 skill) whatever keywords the attacker carries.
    #[test]
    fn a_serious_injury_pushes_no_getting_even_in_this_edition() {
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
        game.team_away.players.push(Player { id: "a1".into(), keywords: vec!["goblin".into(), "troll".into()], ..Default::default() });
        game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("d1", PlayerState::new(PS_SERIOUS_INJURY));
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".into());
        ir.injury_context.attacker_id = Some("a1".into());
        ir.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        ir.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
        step.injury_result = Some(ir);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.prompt.is_none());
        assert!(!out.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven));
    }

    /// Java rollApothecary: `if (KO && injuryType.canApoKoIntoStun()) STUNNED else { curePoison();
    /// RESERVE }` -- a knocked-out player the apothecary cannot merely stun (crowd push) goes to
    /// the reserves AND loses the poison; one that is stunned keeps it.
    #[test]
    fn the_apothecary_cures_poison_unless_a_knock_out_becomes_a_stun() {
        use ffb_model::enums::CardEffect;
        use ffb_model::model::player::Player;
        fn run(injury_type: Option<&str>) -> (u16, bool) {
            let mut game = make_game();
            game.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
            game.field_model.add_card_effect("d1", CardEffect::Poisoned);
            let mut step = StepApothecary::default();
            step.apothecary_mode = Some(ApothecaryMode::Defender);
            step.defender_poisoned = true;
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("d1".into());
            ir.injury_context.injury_type_name = injury_type.map(|s| s.to_string());
            ir.injury_context.set_injury(PlayerState::new(PS_KNOCKED_OUT));
            step.injury_result = Some(ir);
            step.roll_apothecary(&mut game, &mut GameRng::new(0));
            let base = step.injury_result.as_ref().unwrap().injury_context.injury.unwrap().base();
            (base as u16, game.field_model.has_card_effect("d1", CardEffect::Poisoned))
        }
        assert_eq!(run(None), (PS_STUNNED as u16, true), "stunned: still poisoned");
        assert_eq!(run(Some("InjuryTypeCrowdPush")), (PS_RESERVE as u16, false), "reserve: cured");
    }

    #[test]
    fn roll_apothecary_ko_sets_stunned() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_KNOCKED_OUT));
        step.injury_result = Some(ir);
        step.roll_apothecary(&mut game, &mut GameRng::new(0));
        let result = step.injury_result.as_ref().unwrap().injury_context.injury.unwrap().base();
        assert_eq!(result, PS_STUNNED);
    }

    #[test]
    fn roll_apothecary_badly_hurt_sets_reserve() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_BADLY_HURT));
        step.injury_result = Some(ir);
        step.roll_apothecary(&mut game, &mut GameRng::new(0));
        let result = step.injury_result.as_ref().unwrap().injury_context.injury.unwrap().base();
        assert_eq!(result, PS_RESERVE);
    }

    #[test]
    fn apothecary_choice_action_badly_hurt_cures_to_reserve() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse);
        ir.injury_context.set_injury(PlayerState::new(PS_BADLY_HURT));
        step.injury_result = Some(ir);
        let action = Action::ApothecaryChoice { player_state: PS_BADLY_HURT, serious_injury: None, player_id: None };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        let result = step.injury_result.as_ref().unwrap();
        assert_eq!(result.injury_context.injury.unwrap().base(), PS_RESERVE);
        assert_eq!(result.injury_context.apothecary_status, ApothecaryStatus::ResultChoice);
    }

    #[test]
    fn apothecary_choice_action_serious_injury_name_parsed() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        let action = Action::ApothecaryChoice {
            player_state: PS_SERIOUS_INJURY,
            serious_injury: Some("HeadInjuryAv".into()),
            player_id: None,
        };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        let result = step.injury_result.as_ref().unwrap();
        assert_eq!(result.injury_context.serious_injury, Some(SeriousInjuryKind::HeadInjuryAv));
        assert_eq!(result.injury_context.apothecary_status, ApothecaryStatus::ResultChoice);
    }

    #[test]
    fn apothecary_choice_action_no_injury_result_noop() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        let action = Action::ApothecaryChoice { player_state: 0, serious_injury: None, player_id: None };
        // Should not panic
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert!(step.injury_result.is_none());
    }

    #[test]
    fn roll_apothecary_serious_injury_emits_apothecary_roll_event() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        step.injury_result = Some(ir);
        let (_showed_dialog, events) = step.roll_apothecary(&mut game, &mut GameRng::new(0));
        // Serious injury triggers a real roll → first event is ApothecaryRoll
        assert!(!events.is_empty());
        assert!(matches!(events[0], GameEvent::ApothecaryRoll { .. }));
    }

    #[test]
    fn roll_apothecary_ko_emits_apothecary_choice_event() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_KNOCKED_OUT));
        step.injury_result = Some(ir);
        let (_showed_dialog, events) = step.roll_apothecary(&mut game, &mut GameRng::new(0));
        // KO → no die roll, player healed to STUNNED → ApothecaryChoice { healed: true }
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], GameEvent::ApothecaryChoice { healed: true, .. }));
    }

    #[test]
    fn roll_apothecary_decrements_defender_team_apothecaries() {
        let mut game = make_game();
        game.turn_data_away.apothecaries = 2;
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("away_p1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_KNOCKED_OUT));
        step.injury_result = Some(ir);
        step.roll_apothecary(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_away.apothecaries, 1);
    }

    #[test]
    fn do_not_use_apothecary_adds_apothecary_roll_report() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::DoNotUseApothecary);
        step.injury_result = Some(ir);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::APOTHECARY_ROLL));
    }

    #[test]
    fn roll_apothecary_serious_injury_adds_apothecary_roll_report() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        step.injury_result = Some(ir);
        step.roll_apothecary(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::APOTHECARY_ROLL));
    }

}
