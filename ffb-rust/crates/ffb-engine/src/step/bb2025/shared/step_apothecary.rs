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
    /// Set while the bb2025 failed-Regeneration re-roll offer (DialogReRollProperties) is up:
    /// the casualty player whose regeneration may be re-rolled with a team re-roll.
    regen_reroll_pending: Option<String>,
    /// §Q2.1: the (old, new) results of a shown DialogApothecaryChoiceParameter. Java answers that
    /// dialog with CLIENT_APOTHECARY_CHOICE(playerState, seriousInjury) -> handleApothecaryChoice;
    /// Rust's agents answer with `Action::UseApothecary` (true = take the new result).
    apothecary_choice_pending: Option<ApothecaryChoicePending>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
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
            regen_reroll_pending: None,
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
        let pre_regen = self.injury_result.as_ref().map(|ir| ir.is_pre_regeneration()).unwrap_or(false);
        // BB2016 runs this shared step but has NO pre-regeneration block: bb2016 StepApothecary
        // asks for the apothecary first (DO_REQUEST reports the injury; a decline reports the
        // apothecary roll) and rolls Regeneration in the default branch AFTER applyTo (line 245),
        // handled in the tail below. BB2020 is the same shape: bb2020 StepApothecary.executeStep
        // has no pre-regeneration block either — DO_REQUEST / NO_APOTHECARY report the injury,
        // then the default branch does applyTo and handleRegeneration (bb2020 StepApothecary:254-273).
        if pre_regen {
            if let Some(ref mut ir) = self.injury_result {
                if let Some(ev) = ir.report(game) { pending_events.push(ev); }
                ir.set_already_reported(false);
            }
            let (defender_id, ctx_state, can_use_apo) = {
                let ir = self.injury_result.as_ref().unwrap();
                (ir.injury_context.defender_id.clone(), ir.injury_context.injury, ir.injury_context.can_use_apo)
            };
            let can_regen = defender_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(
                    ffb_model::model::property::named_properties::NamedProperties::CAN_ROLL_TO_SAVE_FROM_INJURY))
                .unwrap_or(false);
            let is_casualty = ctx_state.map(|s| s.is_casualty()).unwrap_or(false);
            if let (Some(defender_id), true) = (defender_id, is_casualty && can_regen && can_use_apo) {
                let (regenerated, ev) = crate::step::util_server_injury::handle_regeneration_with_state(
                    game, rng, &defender_id, ctx_state.unwrap(), false,
                );
                if let Some(ev) = ev { self.pending_regeneration.push(ev); }
                if regenerated {
                    // Java: injuryContext().setInjury(fieldModel.getPlayerState(player));
                    //       setApothecaryStatus(RESULT_CHOICE); setSeriousInjury(null); passedRegeneration();
                    let new_state = game.field_model.player_state(&defender_id);
                    if let Some(ir) = self.injury_result.as_mut() {
                        ir.injury_context.injury = new_state;
                        ir.injury_context.apothecary_status = ffb_model::enums::ApothecaryStatus::ResultChoice;
                        ir.injury_context.serious_injury = None;
                        ir.passed_regeneration();
                    }
                    self.cure_poison(game);
                } else if let Some(type_id) = Self::regeneration_inducement_type(game, &defender_id) {
                    // Java :286-292 (R3.4e3): the team's REGENERATION inducement of the lowest
                    // priority is offered first -- DialogUseInducementParameter(team, [type]),
                    // WAIT_FOR_IGOR_USE, CONTINUE; the CLIENT_USE_INDUCEMENT answer is
                    // `handle_command`'s (Java :155-189).
                    let team_id = if game.team_home.has_player(&defender_id) {
                        game.team_home.id.clone()
                    } else {
                        game.team_away.id.clone()
                    };
                    game.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseInducement(
                        ffb_model::dialog::dialog_use_inducement_parameter::DialogUseInducementParameter {
                            team_id: Some(team_id.clone()),
                            inducement_types: vec![Some(type_id.clone())],
                            ..Default::default()
                        }));
                    if let Some(ir) = self.injury_result.as_mut() {
                        ir.injury_context.apothecary_status = ffb_model::enums::ApothecaryStatus::WaitForIgorUse;
                    }
                    let mut out = StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::UseInducement {
                        team_id,
                        inducement_types: vec![type_id],
                        cards: Vec::new(),
                    });
                    for ev in pending_events { out = out.with_event(ev); }
                    return out;
                } else {
                    // Java: `askForReRollIfAvailable(player, REGENERATION, 4, false)`
                    // (bb2025's RollMechanic shows the dialog iff a team re-roll is available;
                    // bb2020's StepApothecary has no such ask). Accepting it re-rolls in
                    // `handle_command` and calls `passed_regeneration` there.
                    let offered = match crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                            game, Some(&defender_id), "REGENERATION", 4, false,
                        ) {
                            Some(mut prompt) => {
                                // Java bb2025 StepApothecary extends AbstractStep, NOT
                                // AbstractStepWithReRoll: it has no CLIENT_USE_SKILL arm, so a
                                // Thinking Man's Troll answer would stall it. The harness answers
                                // the skill only where the current step is AbstractStepWithReRoll
                                // (ParityRunner.usesSingleDieSkillReRoll); strip it here to match
                                // (ripper bb2025 elf vs goblin seeds 5/19: Java STUCK_STEP APOTHECARY).
                                // From REGENERATION_RE_ROLL_SOURCES (upstream 50459b214, 0909
                                // StepApothecary.java:201-211) the step answers CLIENT_USE_SKILL for
                                // a canRerollSingleDieOncePerPeriod skill, so the skill stays offered.
                                if !game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES) {
                                    if let ffb_model::prompts::AgentPrompt::ReRollOffer { re_roll_skill, .. } = &mut prompt {
                                        *re_roll_skill = None;
                                    }
                                }
                                self.regen_reroll_pending = Some(defender_id.clone());
                                let mut out = StepOutcome::cont().with_prompt(prompt);
                                for ev in pending_events { out = out.with_event(ev); }
                                return out;
                            }
                            None => false,
                        };
                    if !offered {
                        if let Some(ir) = self.injury_result.as_mut() { ir.passed_regeneration(); }
                    }
                }
            } else if let Some(ir) = self.injury_result.as_mut() {
                ir.passed_regeneration();
            }
        }

        let apo_status = self.injury_result.as_ref().unwrap().injury_context.apothecary_status;

        // Java: if (fInjuryResult.injuryContext().getApothecaryStatus() != null) { switch ... }
        match apo_status {
            // From BALL_AND_CHAIN_PITCH_INVASION (upstream 2b9c0a9ee, 0909 StepApothecary.java:327-351;
            // u14head :362-386): `if (remainingApos() > 0) { .. dialog .. }` -- with no apothecary
            // (nor plague doctor) left the request "is treated as if the coach declined apo use"
            // (several Ball & Chain players of one team hurt by a pitch invasion): DO_NOT_USE_APOTHECARY
            // and its ReportApothecaryRoll, no injury report, no dialog; from BRETONNIAN_PASTRIES the
            // pastries are offered on their own (u14head :382-384). 3.2.0 (:327-340) always asks.
            ApothecaryStatus::DoRequest
                if game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::BALL_AND_CHAIN_PITCH_INVASION)
                    && {
                        let td = self.injured_turn_data(game);
                        td.apothecaries + td.plague_doctors <= 0
                    } =>
            {
                let defender_id = self.injury_result.as_ref()
                    .and_then(|ir| ir.injury_context.defender_id.clone())
                    .unwrap_or_default();
                self.injury_result.as_mut().unwrap().injury_context.apothecary_status =
                    ApothecaryStatus::DoNotUseApothecary;
                game.report_list.add(ReportApothecaryRoll::new(
                    Some(defender_id.clone()), vec![], None, None, None, vec![],
                ));
                pending_events.push(GameEvent::ApothecaryRoll {
                    player_id: defender_id,
                    roll: None,
                    new_state: None,
                    new_serious_injury: None,
                });
                if let Some(prompt) = self.offer_knockout_reserve(game) {
                    let mut out = StepOutcome::cont().with_prompt(prompt);
                    for ev in pending_events { out = out.with_event(ev); }
                    return out;
                }
            }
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
                            ffb_mechanics::bb2025::apothecary_mechanic::ApothecaryMechanic::new()
                                .apothecary_types(game, defender, ps)
                        }
                        _ => Vec::new(),
                    };
                    // §U1.5 BRETONNIAN_PASTRIES n381 (852ed6dec; u14head StepApothecary.java:368-375):
                    // "a knocked out player can be given the pastries instead, they are offered in
                    // the same dialog" -- `knockoutReserveService.inducementFor(fInjuryResult,
                    // getTurnData().getInducementSet())`, the injured player's team.
                    let knockout_reserve_inducement = self.knockout_reserve_inducement(game);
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
                                knockout_reserve_inducement,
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
                // The pre-regeneration report's event first (FINISH_BACKLOG R2.2b: this return
                // dropped it, so a KO or casualty with an apothecary to ask had one Injury event
                // for Java's two ReportInjury).
                for ev in std::mem::take(&mut pending_events) { out = out.with_event(ev); }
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
                    for ev in std::mem::take(&mut pending_events) { out = out.with_event(ev); }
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
                game.report_list.add(ReportApothecaryRoll::new(
                    Some(defender_id.clone()), vec![], None, None, None, vec![],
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
                // §U1.5 BRETONNIAN_PASTRIES n381 (u14head StepApothecary.java:400-406):
                // `if (offerKnockoutReserve()) return;` -- the pastries on their own for a knocked
                // out player the coach is not asked about apothecaries for. (Java's null status,
                // also offered at :354-357, is NO_APOTHECARY in Rust's InjuryContext.)
                if let Some(prompt) = self.offer_knockout_reserve(game) {
                    let mut out = StepOutcome::cont().with_prompt(prompt);
                    for ev in pending_events { out = out.with_event(ev); }
                    return out;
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
                        if is_home {
                            game.turn_data_home.inducement_set.use_one_for_usage(Usage::REGENERATION);
                        } else {
                            game.turn_data_away.inducement_set.use_one_for_usage(Usage::REGENERATION);
                        }
                        let (_, ev) = crate::step::util_server_injury::handle_regeneration_reporting(game, rng, id);
                        if let Some(ev) = ev { self.pending_regeneration.push(ev); }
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
                }
            }
        }

        if !do_next_step {
            return StepOutcome::cont();
        }
        self.finish_tail(game, pending_events)
    }

    /// §U1.5 BRETONNIAN_PASTRIES: on for bb2025 games from the switch on (the inducement exists
    /// only in the bb2025 collection; this shared step also serves bb2016 / bb2020).
    fn pastries_on(game: &Game) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::BRETONNIAN_PASTRIES)
    }

    /// Java `getTurnData()` (u14head :557-561): the injured player's team's turn data.
    fn injured_turn_data<'a>(&self, game: &'a Game) -> &'a ffb_model::model::turn_data::TurnData {
        let defender = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.as_deref()).unwrap_or("");
        if game.team_home.has_player(defender) { &game.turn_data_home } else { &game.turn_data_away }
    }

    /// u14head :368-369 `knockoutReserveService.inducementFor(fInjuryResult,
    /// getTurnData().getInducementSet()).orElse(null)`; None before the switch.
    fn knockout_reserve_inducement(&self, game: &Game) -> Option<String> {
        let ir = self.injury_result.as_ref()?;
        if !Self::pastries_on(game) {
            return None;
        }
        crate::util::knockout_reserve_service::inducement_for(ir, &self.injured_turn_data(game).inducement_set)
    }

    /// Java `offerKnockoutReserve()` (u14head :503-511): the pastries on their own
    /// (`offerWithoutApothecary`, WAIT_FOR_PASTRIES_USE) when one is available; the prompt.
    fn offer_knockout_reserve(&mut self, game: &mut Game) -> Option<AgentPrompt> {
        let inducement_type = self.knockout_reserve_inducement(game)?;
        let ir = self.injury_result.as_mut()?;
        Some(crate::util::knockout_reserve_service::offer_without_apothecary(game, ir, &inducement_type))
    }

    /// Java `isWaitingForKnockoutReserve()` (u14head :516-520).
    fn is_waiting_for_knockout_reserve(&self) -> bool {
        self.injury_result.as_ref().is_some_and(|ir| match ir.injury_context.apothecary_status {
            ApothecaryStatus::WaitForPastriesUse => true,
            ApothecaryStatus::WaitForApothecaryUse => crate::util::knockout_reserve_service::is_eligible(ir),
            _ => false,
        })
    }

    /// The prompt of the apothecary dialog still shown after an answer Java leaves unhandled.
    fn apothecary_prompt(&self) -> StepOutcome {
        let player_id = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone()).unwrap_or_default();
        StepOutcome::cont().with_prompt(AgentPrompt::UseApothecary { player_id, apothecary_type: "team".to_string() })
    }

    /// Java `StepApothecary.java:382-407`: the `PlayerState.RIP` arm.
    ///
    /// ```java
    /// } else if (playerState.getBase() == PlayerState.RIP) {
    ///   Team raisingTeam = game.getOtherTeam(defender.getTeam());
    ///   if (injuryMechanic.canRaiseDead(raisingTeam, raisingTeamResult, defender) ||
    ///       injuryMechanic.canRaiseInfectedPlayers(raisingTeam, raisingTeamResult, attacker, defender)) {
    ///     List<RosterPosition> raisePositions = injuryMechanic.raisePositions(raisingTeam);
    ///     if (raisePositions.size() == 1) { raisePlayer(..., raisePositions.get(0)); }
    ///     else if (raisePositions.size() > 1) { showDialog(SELECT_POSITION, RAISE_DEAD); CONTINUE; }
    ///   }
    /// }
    /// ```
    ///
    /// Returns the raise events, or the RAISE_DEAD position prompt when the raising team has more
    /// than one position to choose from (answered by `Action::PositionSelection`).
    fn handle_rip_raise(&self, game: &mut Game) -> (Vec<GameEvent>, Option<AgentPrompt>) {
        use ffb_model::enums::PS_RIP;

        let ir = match &self.injury_result { Some(ir) => ir, None => return (vec![], None) };
        let defender_id = match ir.injury_context.defender_id.clone() { Some(id) => id, None => return (vec![], None) };
        // Java: `playerState` is the injury context's FINAL state, and the RIP arm is the `else` of
        // `isSi() && attacker != null`.
        let is_rip = ir.injury_context.injury.map(|ps| ps.base() == PS_RIP).unwrap_or(false);
        if !is_rip {
            return (vec![], None);
        }
        let is_si = game.field_model.player_state(&defender_id).map(|s| s.is_si()).unwrap_or(false);
        if is_si && ir.injury_context.attacker_id.is_some() {
            return (vec![], None);
        }
        let attacker_id = ir.injury_context.attacker_id.clone();
        match raise_dead_positions(game, &defender_id, attacker_id.as_deref()) {
            Some((_, positions)) if positions.len() == 1 => (raise_dead_player(game, &defender_id, &positions[0]), None),
            Some((raising_team_id, positions)) if positions.len() > 1 => {
                (vec![], Some(show_raise_dead_dialog(game, raising_team_id, &positions)))
            }
            _ => (vec![], None),
        }
    }

    /// Java StepApothecary.executeStep tail — Getting Even + injury side effects. Split out so
    /// the bb2025 regeneration re-roll answer (handle_command UseReRoll) can resume here without
    /// re-running the status switches (which would double-report and re-apply).
    fn finish_tail(&mut self, game: &mut Game, pending_events: Vec<GameEvent>) -> StepOutcome {
        {
            // Java StepApothecary.java:231-372 — Getting Even (Hatred). After the injury is
            // applied, if the defender's final state is a Serious Injury caused by an attacker
            // whose position carries a can-get-even-with keyword, Java pushes StepId.GETTING_EVEN
            // (which rolls a d6). When >1 keyword qualifies it first shows a SELECT_KEYWORD dialog,
            // but the chosen keyword only feeds the report / addHatred (client/model-only) and the
            // parity harness answers that dialog via non-seeded RandomStrategy — consuming no seeded
            // dice. So the d6 in StepGettingEven is the only game die, and we push the step directly.
            // Java: `if (playerState.isSi() && attacker != null)` -- the keywords of the attacker's
            // position the defender can get even with (see `getting_even_keywords`). One keyword
            // pushes GETTING_EVEN (which rolls a d6) directly; several are put to the defender's
            // coach in a SELECT_KEYWORD dialog (WAIT_FOR_GETTING_EVEN), answered in handle_command.
            let getting_even: Option<(String, Vec<Keyword>)> = self.injury_result.as_ref().and_then(|ir| {
                let defender_id = ir.injury_context.defender_id.clone()?;
                let attacker_id = ir.injury_context.attacker_id.clone()?;
                let is_si = game.field_model.player_state(&defender_id)
                    .map(|s| s.is_si())
                    .unwrap_or(false);
                if !is_si {
                    return None;
                }
                // From ENABLE_GETTING_EVEN_OPTION (upstream 484de8a27 / ee5cf6c52, 0909
                // StepApothecary.java:383-384): `&& isOptionEnabled(game, ENABLE_GETTING_EVEN)`.
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::ENABLE_GETTING_EVEN_OPTION)
                    && !ffb_model::option::util_game_option::is_option_enabled(
                        game, ffb_model::option::game_option_id::ENABLE_GETTING_EVEN)
                {
                    return None;
                }
                let keywords = getting_even_keywords(game, &attacker_id, &defender_id);
                if keywords.is_empty() { None } else { Some((defender_id, keywords)) }
            });

            // Java StepApothecary.java:382-407 -- the `else if (playerState.getBase() ==
            // PlayerState.RIP)` arm of the same if/else the Getting Even block opens. BB2025 raises
            // the dead from `InjuryMechanic.raisePositions(raisingTeam)` -- a LIST of the roster's
            // Lineman-keyword positions -- which is BB2025's replacement for BB2016/BB2020's single
            // `raisedPositionId`. A roster that declares no raise position therefore still raises in
            // BB2025 (khemri: `undead: true`, `Masters of Undeath` on the team spec, one Lineman
            // position). It is BB2025's ONLY raise: bb2025 StepApothecary never calls
            // `UtilServerInjury.handleInjurySideEffects`, so the roster-default `handleRaiseDead`
            // route (BB2016/BB2020) does not run (see the side effects below).
            let (raise_events, raise_prompt) = self.handle_rip_raise(game);

            // Java: UtilServerInjury.handleInjurySideEffects(this, fInjuryResult)
            let side_events = if let Some(ir) = &self.injury_result {
                // bb2016/bb2020 StepApothecary: UtilServerInjury.handleInjurySideEffects (the
                // roster-default raise + Pump Up the Crowd). bb2025 StepApothecary calls only
                // handlePumpUp and raises from its RIP branch (handle_rip_raise): running the
                // default raise as well raised a second player there (undead_sk bb2025 seed 10).
                crate::step::util_server_injury::handle_pump_up(game, ir)
            } else {
                vec![]
            };
            let mut out = StepOutcome::next();
            match getting_even {
                Some((defender_id, keywords)) if keywords.len() == 1 => {
                    out = out.push_seq(getting_even_sequence(&defender_id, keywords[0]));
                }
                Some((defender_id, keywords)) => {
                    out = StepOutcome::cont().with_prompt(show_getting_even_dialog(game, &defender_id, &keywords));
                    if let Some(ir) = self.injury_result.as_mut() {
                        ir.injury_context.apothecary_status = ApothecaryStatus::WaitForGettingEven;
                    }
                }
                None => {}
            }
            if let Some(prompt) = raise_prompt {
                out = StepOutcome::cont().with_prompt(prompt);
            }
            for ev in raise_events { out = out.with_event(ev); }
            for ev in pending_events { out = out.with_event(ev); }
            for ev in side_events { out = out.with_event(ev); }
            out
        }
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
        // Java `useApo(turnData, type)` :449-459 (a PLAGUE use spends the Plague Doctor inducement).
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
            // Java: curePoison() before modifying injury_result (cure_poison borrows self)
            if player_state_base != PS_KNOCKED_OUT {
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
    /// Java `regenerationInducementType()` :411-421: of the injured player's team's inducements
    /// with REGENERATION usage and uses left, the first by `getPriority()` (Mortuary Assistant 1,
    /// Plague Doctor 2).
    fn regeneration_inducement_type(game: &Game, player_id: &str) -> Option<String> {
        use ffb_model::inducement::usage::Usage;
        let set = if game.team_home.has_player(player_id) {
            &game.turn_data_home.inducement_set
        } else {
            &game.turn_data_away.inducement_set
        };
        let priority = |id: &str| match id { "mortuaryAssistant" => 1, "plagueDoctor" => 2, _ => i32::MAX };
        set.get_inducements().iter()
            .filter(|i| i.has_usage(Usage::REGENERATION) && set.has_uses_left(&i.type_id))
            .min_by_key(|i| priority(&i.type_id))
            .map(|i| i.type_id.clone())
    }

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

/// Java bb2025 StepApothecary / StepApothecaryMultiple, Getting Even:
/// `attacker.getPosition().getKeywords().filter(Keyword::isCanGetEvenWith)`, minus the keywords the
/// defender already hates (`UtilCards.getSkillWithProperty(defender, canRerollSingleSkull)` ->
/// `skill.evaluator().values(skill, defender)`), as a Set sorted by enum ORDINAL (`Keyword` is
/// Comparable by declaration position).
///
/// The hated-keyword subtraction matters: the Old World Alliance Troll Slayer carries
/// Hatred(troll), and a Renegade Troll put it in the SI box -- Rust once rolled a Getting Even d6
/// Java never rolled (renegades_37733 vs old_world_alliance_treeman bb2025 seed 2 i=91, §I.7).
pub(crate) fn getting_even_keywords(game: &Game, attacker_id: &str, defender_id: &str) -> Vec<Keyword> {
    let mut keywords: Vec<Keyword> = game.player(attacker_id)
        .map(|attacker| attacker.keywords.iter()
            .map(|k| Keyword::for_name_at(k, game.server_revision))
            .filter(|k| k.is_can_get_even_with())
            .collect::<Vec<_>>())
        .unwrap_or_default();
    if let Some(defender) = game.player(defender_id) {
        if defender.has_skill_property_in(game.rules, ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_SKULL) {
            let mut hated: Vec<String> = defender.temporary_skill_values(ffb_model::enums::SkillId::Hatred).into_iter().collect();
            if let Some(v) = defender.skill_value_excluding_temporary_ones(ffb_model::enums::SkillId::Hatred) {
                hated.push(v);
            }
            // Java bb2025 Hatred.Evaluator.map (:81-84): each value is split on ';' ("orc;elf"
            // hates both) and every part read with Keyword.forName (bc RED s1233359).
            for v in hated {
                for part in v.split(';') {
                    let k = Keyword::for_name_at(part, game.server_revision);
                    keywords.retain(|kw| *kw != k);
                }
            }
        }
    }
    // Keyword.compareTo: ordinal for official keywords, custom ones after by name (n302).
    keywords.sort_by_key(|k| k.sort_key());
    keywords.dedup();
    keywords
}

/// Java `pushGettingEven(defenderId, keyword)`: a GETTING_EVEN step with PLAYER_ID and KEYWORD.
pub(crate) fn getting_even_sequence(defender_id: &str, keyword: Keyword) -> Vec<SequenceStep> {
    vec![SequenceStep::with_params(
        StepId::GettingEven,
        vec![
            StepParameter::PlayerId(defender_id.to_string()),
            StepParameter::Keyword(keyword.get_name().to_string()),
        ],
    )]
}

/// Java `showDialog(new DialogSelectKeywordParameter(defenderId, keywords, GETTING_EVEN, 1, 1),
/// !game.getActingTeam().hasPlayer(defender))`.
pub(crate) fn show_getting_even_dialog(game: &mut Game, defender_id: &str, keywords: &[Keyword]) -> AgentPrompt {
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::dialog::dialog_select_keyword_parameter::DialogSelectKeywordParameter;
    let names: Vec<String> = keywords.iter().map(|k| k.get_name().to_string()).collect();
    let acting_has_defender = if game.home_playing { game.team_home.has_player(defender_id) } else { game.team_away.has_player(defender_id) };
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, DialogParameter::SelectKeyword(DialogSelectKeywordParameter {
        keywords: names.clone(),
        player_id: Some(defender_id.to_string()),
        keyword_choice_mode: Some("GETTING_EVEN".to_string()),
        min_select: 1,
        max_select: 1,
    }), !acting_has_defender);
    AgentPrompt::SelectKeyword { player_id: defender_id.to_string(), keywords: names }
}

/// Java (bb2025): the raising team -- `game.getOtherTeam(defender.getTeam())` -- and its
/// `injuryMechanic.raisePositions(raisingTeam)`, when `canRaiseDead || canRaiseInfectedPlayers`.
pub(crate) fn raise_dead_positions(game: &Game, defender_id: &str, attacker_id: Option<&str>)
    -> Option<(String, Vec<ffb_model::model::roster_position::RosterPosition>)>
{
    let defender = game.player(defender_id)?.clone();
    let attacker = attacker_id.and_then(|id| game.player(id).cloned());
    let raising_is_home = !game.team_home.has_player(defender_id);
    let raising_team = if raising_is_home { &game.team_home } else { &game.team_away };
    let raising_team_result = game.game_result.team_result(raising_is_home);
    let mechanic = crate::step::util_server_injury::injury_mechanic_for(game.rules);
    if !(mechanic.can_raise_dead(raising_team, raising_team_result, &defender)
        || mechanic.can_raise_infected_players_in(game, raising_team, raising_team_result, attacker.as_ref(), &defender))
    {
        return None;
    }
    Some((raising_team.id.clone(), mechanic.raise_positions(raising_team, game.rules)))
}

/// Java `raisePlayer(...)`: `UtilServerInjury.raisePlayer` with `injuryMechanic.raiseType(raisingTeam)`
/// (unlike `UtilServerInjury.handleRaiseDead`'s `hasVampireLord() ? THRALL : ZOMBIE`), then
/// `sendRaisedPlayer(..., raiseType == ROTTER)` -- a Nurgle raise reports nurglesRot=true
/// (high_elf_vs_nurgle bb2025 seed 1).
pub(crate) fn raise_dead_player(
    game: &mut Game,
    defender_id: &str,
    position: &ffb_model::model::roster_position::RosterPosition,
) -> Vec<GameEvent> {
    let defender_name = match game.player(defender_id) { Some(p) => p.name.clone(), None => return vec![] };
    let raising_is_home = !game.team_home.has_player(defender_id);
    let mechanic = crate::step::util_server_injury::injury_mechanic_for(game.rules);
    let raise_type = mechanic.raise_type(if raising_is_home { &game.team_home } else { &game.team_away });
    crate::step::util_server_injury::raise_player(
        game, raising_is_home, defender_id, &defender_name, raise_type, position,
        raise_type == ffb_model::util::raise_type::RaiseType::ROTTER,
    )
}

/// Java CLIENT_POSITION_SELECTION: `teamById.getRoster().getPositionById(position[0])` -> raisePlayer.
pub(crate) fn raise_dead_player_as(game: &mut Game, defender_id: &str, position_id: &str) -> Vec<GameEvent> {
    let raising_is_home = !game.team_home.has_player(defender_id);
    let mechanic = crate::step::util_server_injury::injury_mechanic_for(game.rules);
    let raising_team = if raising_is_home { &game.team_home } else { &game.team_away };
    let position = mechanic.raise_positions(raising_team, game.rules).into_iter().find(|p| p.id == position_id);
    match position {
        Some(position) => raise_dead_player(game, defender_id, &position),
        None => vec![],
    }
}

/// Java `showDialog(new DialogSelectPositionParameter(positionIds, RAISE_DEAD, 1, 1, raisingTeamId), true)`.
pub(crate) fn show_raise_dead_dialog(
    game: &mut Game,
    raising_team_id: String,
    positions: &[ffb_model::model::roster_position::RosterPosition],
) -> AgentPrompt {
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::dialog::dialog_select_position_parameter::DialogSelectPositionParameter;
    let ids: Vec<String> = positions.iter().map(|p| p.id.clone()).collect();
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, DialogParameter::SelectPosition(DialogSelectPositionParameter {
        positions: ids.iter().cloned().map(Some).collect(),
        position_choice_mode: Some("RAISE_DEAD".to_string()),
        min_select: 1,
        max_select: 1,
        team_id: Some(raising_team_id.clone()),
    }), true);
    AgentPrompt::SelectPosition { team_id: raising_team_id, available_positions: ids }
}

impl Step for StepApothecary {
    fn id(&self) -> StepId { StepId::Apothecary }

    /// Java `toJsonValue` (:528-539): APOTHECARY_MODE, INJURY_RESULT when set, SHOW_REPORT,
    /// APOTHECARY_TYPE (`name()`) when set.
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

    /// Java `bb2025.shared.StepApothecary.initFrom`: APOTHECARY_MODE, INJURY_RESULT,
    /// SHOW_REPORT, APOTHECARY_TYPE — the inverse of `json_fields`.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.apothecary_mode = j.opt_str("apothecaryMode")
            .and_then(|m| ffb_model::enums::ApothecaryMode::for_name_loaded(&m));
        self.injury_result = obj.get("injuryResult")
            .and_then(|v| crate::injury::InjuryResult::from_json(rules, v)).map(Into::into);
        self.show_report = j.bool("showReport");
        self.apothecary_type = j.opt_str("apothecaryType")
            .and_then(|t| ffb_model::enums::ApothecaryType::from_name(&t));
    }

    /// R5.4e: fDefenderPoisoned / fAttackerPoisoned are not in Java's `toJsonValue`, and the open
    /// Regeneration re-roll offer / apothecary choice are the Rust bridges for Java's dialogs;
    /// carried across a reload with the parked regeneration events.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_put;
        unsaved_put(obj, "defenderPoisoned", &self.defender_poisoned);
        unsaved_put(obj, "attackerPoisoned", &self.attacker_poisoned);
        unsaved_put(obj, "regenRerollPending", &self.regen_reroll_pending);
        unsaved_put(obj, "apothecaryChoicePending", &self.apothecary_choice_pending);
        unsaved_put(obj, "pendingRegeneration", &self.pending_regeneration);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_get;
        self.defender_poisoned = unsaved_get(obj, "defenderPoisoned").unwrap_or(false);
        self.attacker_poisoned = unsaved_get(obj, "attackerPoisoned").unwrap_or(false);
        self.regen_reroll_pending = unsaved_get(obj, "regenRerollPending").unwrap_or(None);
        self.apothecary_choice_pending = unsaved_get(obj, "apothecaryChoicePending").unwrap_or(None);
        self.pending_regeneration = unsaved_get(obj, "pendingRegeneration").unwrap_or_default();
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
            Action::UseApothecary { player_id, use_apothecary, apothecary_type } => {
                let defender_id = self.injury_result.as_ref()
                    .and_then(|ir| ir.injury_context.defender_id.as_deref())
                    .unwrap_or("");
                if self.injury_result.is_some() && player_id == defender_id
                    && self.injury_result.as_ref().unwrap().injury_context.apothecary_status == ApothecaryStatus::WaitForPastriesUse
                {
                    // §U1.5 BRETONNIAN_PASTRIES n381 (u14head StepApothecary.java:157-165): "only the
                    // pastries were offered, so this can only decline them"; an accepting answer is
                    // left unhandled (the dialog stays up).
                    if *use_apothecary {
                        return self.apothecary_prompt();
                    }
                    crate::util::knockout_reserve_service::decline(self.injury_result.as_mut().unwrap());
                    return self.execute_step(game, rng);
                }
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
                    // Java :151 `apothecaryType = useApothecaryCommand.getApothecaryType()`; a null
                    // type is resolved at use (:464-466, the first type offered).
                    self.apothecary_type = Some(apothecary_type
                        .unwrap_or_else(|| crate::step::util_server_injury::dialog_apothecary_type(game)));
                    self.injury_result.as_mut().unwrap().injury_context.apothecary_status = new_status;
                    return self.execute_step(game, rng);
                }
            }
            // Java bb2025 CLIENT_USE_RE_ROLL (ReRolledActions.REGENERATION): an accepted TEAM
            // re-roll spends via useReRoll (the Loner roll happens inside) and rolls a FRESH
            // regeneration die; success clears the casualty (RESERVE via handleRegeneration) +
            // seriousInjury and sets RESULT_CHOICE. Either way `passedRegeneration` — the step
            // proceeds to its tail. Rust's folded flow reaches this AFTER the apothecary answer
            // (Java rolls regen before its apo dialog), so the tail is all that remains; the two
            // orders consume identical engine dice and agent draws (the apo handlers spend zero).
            Action::UseReRoll { use_reroll } => {
                if let Some(pid) = self.regen_reroll_pending.take() {
                    // Java :193 `if (getReRollSource() == TEAM_RE_ROLL)`: only the team re-roll
                    // re-rolls Regeneration; any other source the answer names (the Mascot a biased
                    // coach takes from the dialog) just passes (R3.4e4, underworld v orc bb2025
                    // seed 1005050: Rust spent the Mascot, Java nothing).
                    // From REGENERATION_RE_ROLL_SOURCES (upstream 50459b214, 0909
                    // StepApothecary.java:195-200, rerollRegen :247-259): any source the answer
                    // names is spent (`use_reroll` takes the command's source), a used Thinking
                    // Man's Troll (CLIENT_USE_SKILL, the driver's UseSkillReRoll) included.
                    let any_source = game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES);
                    let team_source = any_source || game.command_re_roll_source.as_ref().is_none_or(|s| s.name == "TRR");
                    if *use_reroll && team_source
                        && crate::step::util_server_re_roll::use_reroll(
                            game, &ffb_model::enums::ReRollSource::new("TRR"), &pid, rng)
                    {
                        let ctx_state = self.injury_result.as_ref()
                            .and_then(|ir| ir.injury_context.injury)
                            .or_else(|| game.field_model.player_state(&pid))
                            .unwrap_or_default();
                        let (regenerated, ev) = crate::step::util_server_injury::
                            handle_regeneration_with_state(game, rng, &pid, ctx_state, true);
                        if let Some(ev) = ev { self.pending_regeneration.push(ev); }
                        if regenerated {
                            if let Some(ir) = self.injury_result.as_mut() {
                                if let Some(st) = game.field_model.player_state(&pid) {
                                    ir.injury_context.set_injury(st);
                                }
                                ir.injury_context.serious_injury = None;
                                ir.injury_context.apothecary_status = ApothecaryStatus::ResultChoice;
                            }
                        }
                    }
                    // Java: `fInjuryResult.passedRegeneration(); commandStatus = EXECUTE_STEP;` —
                    // the pre-regeneration block is skipped and the apothecary switch runs (the
                    // NO_APOTHECARY report, `applyTo`, side effects). With the ask now ahead of
                    // the switch, jumping to the tail here skipped `applyTo` (undead bb2025 seed 3).
                    if let Some(ir) = self.injury_result.as_mut() { ir.passed_regeneration(); }
                    return self.execute_step(game, rng);
                }
            }
            // From REGENERATION_RE_ROLL_SOURCES (upstream 50459b214, 0909 StepApothecary.java:201-211):
            // CLIENT_USE_SKILL for a canRerollSingleDieOncePerPeriod skill (Thinking Man's Troll)
            // re-rolls the Regeneration with `skill.getRerollSource(SINGLE_DIE)` when used, and only
            // passes regeneration when declined. 3.2.0 has no CLIENT_USE_SKILL arm.
            Action::UseSkill { skill_id, use_skill }
                if self.regen_reroll_pending.is_some()
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES)
                    && skill_id.properties_for(game.rules).contains(
                        &ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) =>
            {
                if *use_skill {
                    game.command_re_roll_source = Some(ffb_model::enums::ReRollSource::new(format!("{:?}", skill_id)));
                    let out = self.handle_command(&Action::UseReRoll { use_reroll: true }, game, rng);
                    game.command_re_roll_source = None;
                    return out;
                }
                self.regen_reroll_pending = None;
                if let Some(ir) = self.injury_result.as_mut() { ir.passed_regeneration(); }
            }
            // Java :155-189 (R3.4e3), CLIENT_USE_INDUCEMENT while WAIT_FOR_IGOR_USE: a REGENERATION
            // type with a use left is spent (a Plague Doctor also spends a PLAGUE apothecary),
            // ReportInducement(team, type, 1), Regeneration rolled again (success: the new state,
            // RESULT_CHOICE, no serious injury; failure: DO_REQUEST, or NO_APOTHECARY when no
            // apothecary type serves the player); a null type (`Action::Acknowledge`, the
            // client's decline) takes the failure branch's status. Then passedRegeneration.
            Action::UseInducement { .. } | Action::Acknowledge
                if self.injury_result.as_ref().map(|ir| ir.injury_context.apothecary_status)
                    == Some(ApothecaryStatus::WaitForIgorUse) =>
            {
                use ffb_model::inducement::usage::Usage;
                let pid = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone())
                    .unwrap_or_default();
                let inducement = match action {
                    Action::UseInducement { inducement_type: Some(t), .. } =>
                        ffb_model::factory::inducement_type_factory::for_name_in(game.rules, t),
                    _ => None,
                };
                let no_apothecary_status = |game: &Game, state: Option<PlayerState>| {
                    use ffb_mechanics::apothecary_mechanic::ApothecaryMechanic as _;
                    let types = match (game.player(&pid), state) {
                        (Some(p), Some(ps)) => ffb_mechanics::bb2025::apothecary_mechanic::ApothecaryMechanic::new()
                            .apothecary_types(game, p, ps),
                        _ => Vec::new(),
                    };
                    if types.is_empty() { ApothecaryStatus::NoApothecary } else { ApothecaryStatus::DoRequest }
                };
                let ctx_state = self.injury_result.as_ref().and_then(|ir| ir.injury_context.injury);
                match inducement {
                    Some(t) if t.usages.contains(&Usage::REGENERATION) => {
                        let home = game.team_home.has_player(&pid);
                        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
                        let td = if home { &mut game.turn_data_home } else { &mut game.turn_data_away };
                        if td.inducement_set.has_uses_left(&t.id) {
                            crate::util::util_server_inducement_use::UtilServerInducementUse::use_inducement_in_set(
                                &t.id, 1, &mut td.inducement_set);
                            if t.usages.contains(&Usage::APOTHECARY_JOURNEYMEN) {
                                td.use_apothecary(ApothecaryType::Plague);
                            }
                            game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                                team_id, t.id.clone(), 1));
                            let (regenerated, ev) = crate::step::util_server_injury::
                                handle_regeneration_with_state(game, rng, &pid, ctx_state.unwrap_or_default(), true);
                            if let Some(ev) = ev { self.pending_regeneration.push(ev); }
                            if regenerated {
                                if let Some(ir) = self.injury_result.as_mut() {
                                    if let Some(st) = game.field_model.player_state(&pid) {
                                        ir.injury_context.set_injury(st);
                                    }
                                    ir.injury_context.apothecary_status = ApothecaryStatus::ResultChoice;
                                    ir.injury_context.serious_injury = None;
                                }
                            } else {
                                let status = no_apothecary_status(game, ctx_state);
                                if let Some(ir) = self.injury_result.as_mut() { ir.injury_context.apothecary_status = status; }
                            }
                        }
                        if let Some(ir) = self.injury_result.as_mut() { ir.passed_regeneration(); }
                    }
                    Some(_) => {}
                    None => {
                        let status = no_apothecary_status(game, ctx_state);
                        if let Some(ir) = self.injury_result.as_mut() {
                            ir.injury_context.apothecary_status = status;
                            ir.passed_regeneration();
                        }
                    }
                }
                let mut out = self.execute_step(game, rng);
                for ev in std::mem::take(&mut self.pending_regeneration) { out = out.with_event(ev); }
                return out;
            }
            // §U1.5 BRETONNIAN_PASTRIES n381/n384/n335 (u14head StepApothecary.java:213-218):
            // CLIENT_USE_INDUCEMENT while the pastries are offered (alone, or in the apothecary
            // dialog for a knock out): an answer for the injured player with a KNOCKOUT_RESERVE type
            // (`isAnswer`) is used (`use`: d6, 2+ RESERVE / USE_PASTRIES, else the offer is reset to
            // DO_REQUEST / NO_APOTHECARY and asked again), then EXECUTE_STEP; anything else is left
            // unhandled. The sender check is the server's (APOTHECARY_SENDER).
            Action::UseInducement { inducement_type, player_ids, .. }
                if Self::pastries_on(game) && self.is_waiting_for_knockout_reserve() =>
            {
                let pid = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone())
                    .unwrap_or_default();
                if !crate::util::knockout_reserve_service::is_answer(game, inducement_type.as_deref(), player_ids, &pid) {
                    return self.apothecary_prompt();
                }
                let ir = self.injury_result.as_mut().unwrap();
                crate::util::knockout_reserve_service::use_inducement(game, rng, ir, &pid, inducement_type.as_deref());
                let mut out = self.execute_step(game, rng);
                for ev in std::mem::take(&mut self.pending_regeneration) { out = out.with_event(ev); }
                return out;
            }
            // Java CLIENT_KEYWORD_SELECTION (WAIT_FOR_GETTING_EVEN): hideDialog, one GETTING_EVEN
            // per chosen keyword (pushed in reverse, so they run in the chosen order), NEXT_STEP.
            Action::KeywordSelection { player_id, keywords }
                if self.injury_result.as_ref().map(|ir| ir.injury_context.apothecary_status)
                    == Some(ApothecaryStatus::WaitForGettingEven) =>
            {
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                let mut out = StepOutcome::next();
                for keyword in keywords.iter().rev() {
                    out = out.push_seq(getting_even_sequence(player_id, Keyword::for_name_at(keyword, game.server_revision)));
                }
                return out;
            }
            // Java CLIENT_POSITION_SELECTION: hideDialog, raise the dead player as the chosen
            // position of the selecting team, NEXT_STEP.
            Action::PositionSelection { positions, .. } => {
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                let mut out = StepOutcome::next();
                let defender_id = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone());
                if let (Some(defender_id), Some(position_id)) = (defender_id, positions.first()) {
                    for ev in raise_dead_player_as(game, &defender_id, position_id) { out = out.with_event(ev); }
                }
                return out;
            }
            // Java: CLIENT_APOTHECARY_CHOICE → handleApothecaryChoice(state, seriousInjury)
            Action::ApothecaryChoice { player_state, serious_injury, player_id } => {
                // Java :137-138: only for the injured defender.
                let defender = self.injury_result.as_ref().and_then(|ir| ir.injury_context.defender_id.clone());
                if self.injury_result.is_some() && player_id.as_ref().is_none_or(|p| defender.as_ref() == Some(p)) {
                    let ps = PlayerState::new(*player_state);
                    // Java's SeriousInjury name from the GUI (DialogApothecaryChoiceHandler :49-53),
                    // or the Rust variant name the parity agents send.
                    let si: Option<SeriousInjuryKind> = serious_injury.as_deref().and_then(|s| {
                        crate::mechanic::state_mechanic::serious_injury_from_display_name(s)
                            .or_else(|| serde_json::from_str(&format!("\"{}\"", s)).ok())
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
        Game::new(home, away, Rules::Bb2025)
    }

    fn casualty_regen_game() -> Game {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "troll".into(), name: "troll".into(), nr: 1, position_id: "p".into(),
            movement: 4, strength: 5, agility: 1, passing: 0, armour: 10,
            starting_skills: vec![SkillWithValue::new(ffb_model::enums::SkillId::Regeneration)],
            ..Default::default()
        });
        game.field_model.set_player_state("troll",
            ffb_model::enums::PlayerState::new(ffb_model::enums::PS_BADLY_HURT));
        game.turn_data_home.rerolls = 1;
        game
    }

    /// Java bb2025 StepApothecary CLIENT_USE_RE_ROLL(REGENERATION): the accepted team re-roll
    /// SPENDS (useReRoll) and rolls a FRESH regeneration die (handleRegeneration rerolled=true).
    #[test]
    fn accepted_regen_reroll_spends_trr_and_rolls_fresh() {
        let mut game = casualty_regen_game();
        let mut step = StepApothecary::new();
        step.regen_reroll_pending = Some("troll".into());
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let _ = step.handle_command(
            &crate::action::Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
        assert_eq!(game.turn_data_home.rerolls, 0, "the team re-roll is spent");
        assert!(rng.call_count > before, "a fresh regeneration die is rolled");
        assert!(step.regen_reroll_pending.is_none());
    }

    /// Java bb2025 StepApothecary :286-292 and :155-189 (R3.4e3): a failed Regeneration with a
    /// Mortuary Assistant left offers it (DialogUseInducementParameter) ahead of the team re-roll;
    /// using it spends it, reports it and rolls Regeneration again; declining spends nothing.
    #[test]
    fn a_failed_regeneration_offers_the_regeneration_inducement() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::util::rng::GENERAL_DICE_CATEGORY;
        fn setup() -> (Game, StepApothecary) {
            let mut game = casualty_regen_game();
            game.field_model.set_player_state("troll", PlayerState::new(ffb_model::enums::PS_RIP));
            game.turn_data_home.inducement_set.add_inducement(
                Inducement::new("mortuaryAssistant", 1, vec![Usage::REGENERATION]));
            let mut step = StepApothecary::new();
            step.apothecary_mode = Some(ApothecaryMode::Defender);
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("troll".into());
            ir.injury_context.set_injury(PlayerState::new(ffb_model::enums::PS_RIP));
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
        let (mut game, mut step) = setup();
        assert!(step.injury_result.as_ref().unwrap().is_pre_regeneration());
        let out = step.start(&mut game, &mut rng(&[1]));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::UseInducement { ref inducement_types, .. })
            if inducement_types == &vec!["mortuaryAssistant".to_string()]), "{:?}", out.prompt);
        step.handle_command(&Action::UseInducement {
            inducement_type: Some("mortuaryAssistant".into()), card_id: None, player_ids: vec![],
        }, &mut game, &mut rng(&[6]));
        assert!(game.report_list.has_report(ReportId::INDUCEMENT));
        assert!(!game.turn_data_home.inducement_set.has_uses_left("mortuaryAssistant"));
        assert_eq!(game.turn_data_home.rerolls, 1, "the team re-roll is not asked for");

        let (mut game, mut step) = setup();
        step.start(&mut game, &mut rng(&[1]));
        step.handle_command(&Action::Acknowledge, &mut game, &mut rng(&[]));
        assert!(game.turn_data_home.inducement_set.has_uses_left("mortuaryAssistant"), "declined");
    }

    /// Java :192-205: only a TEAM_RE_ROLL answer re-rolls Regeneration; a Mascot answer spends
    /// nothing and rolls nothing.
    #[test]
    fn a_mascot_answer_does_not_re_roll_regeneration() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        let mut game = casualty_regen_game();
        // 3.2.0 only: REGENERATION_RE_ROLL_SOURCES spends any source.
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("teamMascot", 1, vec![Usage::CONDITIONAL_REROLL]));
        let mut step = StepApothecary::new();
        step.regen_reroll_pending = Some("troll".into());
        game.command_re_roll_source = Some(ffb_model::enums::ReRollSource::new("Team Mascot"));
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        step.handle_command(&crate::action::Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
        assert_eq!(rng.call_count, before, "no mascot roll, no regeneration roll");
        assert!(game.turn_data_home.inducement_set.has_uses_left("teamMascot"));
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    /// §U1.5 REGENERATION_RE_ROLL_SOURCES (upstream 50459b214; 0909 StepApothecary.java:195-200,
    /// rerollRegen :247-259): the Mascot answer is spent (the mascot d6) and the Regeneration is
    /// rolled again; at the base it passes (the test above).
    #[test]
    fn a_mascot_answer_re_rolls_regeneration_from_the_switch_on() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        let mut regenerated = false;
        for seed in 0..40u64 {
            let mut game = casualty_regen_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
            game.turn_data_home.inducement_set.add_inducement(
                Inducement::new("teamMascot", 1, vec![Usage::CONDITIONAL_REROLL]));
            let mut step = StepApothecary::new();
            step.regen_reroll_pending = Some("troll".into());
            game.command_re_roll_source = Some(ffb_model::enums::ReRollSource::new("Team Mascot"));
            let mut rng = GameRng::new(seed);
            let before = rng.call_count;
            step.handle_command(&crate::action::Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
            assert!(rng.call_count > before, "the mascot d6 (seed {seed})");
            assert!(!game.turn_data_home.inducement_set.has_uses_left("teamMascot"), "the mascot is spent");
            assert_eq!(game.turn_data_home.rerolls, 1, "the team re-roll is not");
            regenerated |= rng.call_count >= before + 2;
        }
        assert!(regenerated, "a successful mascot rolls Regeneration again");
    }

    /// §U1.5 REGENERATION_RE_ROLL_SOURCES (0909 StepApothecary.java:201-211): CLIENT_USE_SKILL
    /// for Thinking Man's Troll re-rolls the Regeneration with the skill (marked used); declined,
    /// it only passes regeneration. 3.2.0 has no such arm (the offer strips the skill there).
    #[test]
    fn thinking_mans_troll_re_rolls_regeneration_from_the_switch_on() {
        use ffb_model::enums::SkillId;
        let setup = || {
            let mut game = casualty_regen_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
            game.turn_data_home.rerolls = 0;
            game.team_home.players[0].starting_skills.push(
                ffb_model::model::skill_def::SkillWithValue::new(SkillId::ThinkingMansTroll));
            let mut step = StepApothecary::new();
            step.regen_reroll_pending = Some("troll".into());
            (game, step)
        };
        let (mut game, mut step) = setup();
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        step.handle_command(&Action::UseSkill { skill_id: SkillId::ThinkingMansTroll, use_skill: true }, &mut game, &mut rng);
        assert!(rng.call_count > before, "a fresh Regeneration die");
        assert!(game.player("troll").unwrap().used_skills.contains(&SkillId::ThinkingMansTroll), "TMT spent");
        assert!(step.regen_reroll_pending.is_none());

        let (mut game, mut step) = setup();
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::ThinkingMansTroll, use_skill: false }, &mut game, &mut rng);
        assert_eq!(rng.call_count, before, "declined: no dice");
        assert!(!game.player("troll").unwrap().used_skills.contains(&SkillId::ThinkingMansTroll));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java: the declined offer spends nothing and rolls nothing — passedRegeneration only.
    #[test]
    fn declined_regen_reroll_spends_nothing() {
        let mut game = casualty_regen_game();
        let mut step = StepApothecary::new();
        step.regen_reroll_pending = Some("troll".into());
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let out = step.handle_command(
            &crate::action::Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert_eq!(game.turn_data_home.rerolls, 1, "nothing spent on a decline");
        assert_eq!(rng.call_count, before, "no dice rolled on a decline");
        assert_eq!(out.action, StepAction::NextStep, "the step proceeds to its tail");
    }

    fn make_ir(mode: ApothecaryMode, status: ApothecaryStatus) -> InjuryResult {
        let mut ir = InjuryResult::new(mode);
        ir.injury_context.apothecary_status = status;
        ir.injury_context.defender_id = Some("d1".to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        ir
    }

    /// A knocked out home player "ko" whose team holds `pastries` Bretonnian Pastries.
    fn knocked_out_with_pastries(pastries: i32, status: ApothecaryStatus) -> (Game, StepApothecary) {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::newest();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "ko".into(), name: "ko".into(), ..Default::default()
        });
        game.field_model.set_player_state("ko", PlayerState::new(PS_KNOCKED_OUT));
        // An apothecary to ask about (from BALL_AND_CHAIN_PITCH_INVASION a DO_REQUEST without one
        // is declined at once).
        game.turn_data_home.apothecaries = 1;
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("bretonnianPastries", pastries, vec![Usage::KNOCKOUT_RESERVE]));
        let mut step = StepApothecary::new();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("ko".into());
        ir.injury_context.set_injury(PlayerState::new(PS_KNOCKED_OUT));
        ir.injury_context.apothecary_status = status;
        step.injury_result = Some(ir);
        (game, step)
    }

    fn status(step: &StepApothecary) -> ApothecaryStatus {
        step.injury_result.as_ref().unwrap().injury_context.apothecary_status
    }

    fn pastries(n: &[i32]) -> GameRng {
        let mut r = GameRng::new(0);
        n.iter().for_each(|d| r.add_test_roll(ffb_model::util::rng::GENERAL_DICE_CATEGORY, *d));
        r
    }

    fn use_pastries() -> Action {
        Action::UseInducement { inducement_type: Some("bretonnianPastries".into()), card_id: None, player_ids: vec!["ko".into()] }
    }

    /// §U1.5 BRETONNIAN_PASTRIES: u14head StepApothecary.java:400-406 (NO_APOTHECARY ->
    /// offerKnockoutReserve) + KnockoutReserveService.offerWithoutApothecary :59-65: a knocked out
    /// player with pastries left gets them offered alone (no apothecary types), WAIT_FOR_PASTRIES_USE.
    /// 3.2.0 (:337-341) applies the knock out.
    #[test]
    fn a_knock_out_without_apothecary_is_offered_the_pastries_from_the_switch_on() {
        let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::NoApothecary);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        assert_eq!(step.start(&mut game, &mut GameRng::new(0)).action, StepAction::NextStep);

        let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::NoApothecary);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(status(&step), ApothecaryStatus::WaitForPastriesUse);
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecary(d)) => {
                assert!(d.apothecary_types.is_empty());
                assert_eq!(d.get_knockout_reserve_inducement(), Some("bretonnianPastries"));
            }
            other => panic!("{other:?}"),
        }
    }

    /// u14head StepApothecary.java:213-218 + KnockoutReserveService.use :111-130: a 2+ moves the
    /// player to the Reserves box (USE_PASTRIES, applied); the pastries are spent.
    #[test]
    fn used_pastries_on_a_two_put_the_player_in_reserves() {
        let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::NoApothecary);
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&use_pastries(), &mut game, &mut pastries(&[2]));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(status(&step), ApothecaryStatus::UsePastries);
        assert_eq!(game.field_model.player_state("ko").map(|s| s.base()), Some(PS_RESERVE));
        assert!(!game.turn_data_home.inducement_set.has_uses_left("bretonnianPastries"));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::BRETONNIAN_PASTRIES_ROLL));
    }

    /// u14head KnockoutReserveService.use + resetOffer (n384, 0368b7453): a failed roll resets the
    /// offer, so it is made again while pastries are left; with none left the knock out stands.
    #[test]
    fn a_failed_pastries_roll_offers_them_again_while_any_are_left() {
        let (mut game, mut step) = knocked_out_with_pastries(2, ApothecaryStatus::NoApothecary);
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&use_pastries(), &mut game, &mut pastries(&[1]));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(status(&step), ApothecaryStatus::WaitForPastriesUse);
        let out = step.handle_command(&use_pastries(), &mut game, &mut pastries(&[1]));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("ko").map(|s| s.base()), Some(PS_KNOCKED_OUT));
    }

    /// u14head StepApothecary.java:157-165: in WAIT_FOR_PASTRIES_USE a declining
    /// CLIENT_USE_APOTHECARY declines the pastries (DO_NOT_USE_PASTRIES, the knock out applied); an
    /// accepting one is left unhandled.
    #[test]
    fn declining_the_pastries_alone_applies_the_knock_out() {
        let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::NoApothecary);
        step.start(&mut game, &mut GameRng::new(0));
        let yes = Action::UseApothecary { player_id: "ko".into(), use_apothecary: true, apothecary_type: None };
        assert_eq!(step.handle_command(&yes, &mut game, &mut GameRng::new(0)).action, StepAction::Continue);
        assert_eq!(status(&step), ApothecaryStatus::WaitForPastriesUse);
        let no = Action::UseApothecary { player_id: "ko".into(), use_apothecary: false, apothecary_type: None };
        assert_eq!(step.handle_command(&no, &mut game, &mut GameRng::new(0)).action, StepAction::NextStep);
        assert_eq!(status(&step), ApothecaryStatus::DoNotUsePastries);
        assert!(game.turn_data_home.inducement_set.has_uses_left("bretonnianPastries"));
    }

    /// u14head StepApothecary.java:362-375: DO_REQUEST offers the pastries in the apothecary dialog
    /// for a knock out (`knockoutReserveInducement`); a pastries answer there is taken
    /// (`isWaitingForKnockoutReserve`: WAIT_FOR_APOTHECARY_USE and eligible). Not before the switch.
    #[test]
    fn the_apothecary_dialog_carries_the_pastries_for_a_knock_out_from_the_switch_on() {
        for (rev, offered) in [("3.2.0", false), ("u14head", true)] {
            let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::DoRequest);
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(status(&step), ApothecaryStatus::WaitForApothecaryUse);
            match &game.dialog_parameter {
                Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecary(d)) =>
                    assert_eq!(d.get_knockout_reserve_inducement().is_some(), offered, "{rev}"),
                other => panic!("{other:?}"),
            }
        }
        let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::DoRequest);
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(&use_pastries(), &mut game, &mut pastries(&[5]));
        assert_eq!(status(&step), ApothecaryStatus::UsePastries);
        assert_eq!(game.field_model.player_state("ko").map(|s| s.base()), Some(PS_RESERVE));
    }

    /// §U1.5 BALL_AND_CHAIN_PITCH_INVASION: upstream 2b9c0a9ee (0909 StepApothecary.java:327-351):
    /// a DO_REQUEST with no apothecary left is declined at once -- DO_NOT_USE_APOTHECARY, the
    /// "not used" ReportApothecaryRoll, the injury applied, no dialog. 3.2.0 (:327-340) asks.
    #[test]
    fn a_request_without_apothecaries_is_declined_from_the_switch_on() {
        use ffb_model::report::report_id::ReportId;
        for (rev, asked) in [("3.2.0", true), ("0909", false)] {
            let (mut game, mut step) = knocked_out_with_pastries(0, ApothecaryStatus::DoRequest);
            game.turn_data_home.apothecaries = 0;
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            let out = step.start(&mut game, &mut GameRng::new(0));
            if asked {
                assert_eq!(out.action, StepAction::Continue, "{rev}");
                assert_eq!(status(&step), ApothecaryStatus::WaitForApothecaryUse);
            } else {
                assert_eq!(out.action, StepAction::NextStep, "{rev}");
                assert_eq!(status(&step), ApothecaryStatus::DoNotUseApothecary);
                assert!(game.report_list.has_report(ReportId::APOTHECARY_ROLL));
                assert!(game.dialog_parameter.is_none());
                assert_eq!(game.field_model.player_state("ko").map(|s| s.base()), Some(PS_KNOCKED_OUT));
            }
        }
    }

    /// u14head StepApothecary.java:379-384: the declined request still offers the pastries on
    /// their own (`offerKnockoutReserve`).
    #[test]
    fn a_request_without_apothecaries_offers_the_pastries_alone() {
        let (mut game, mut step) = knocked_out_with_pastries(1, ApothecaryStatus::DoRequest);
        game.turn_data_home.apothecaries = 0;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(status(&step), ApothecaryStatus::WaitForPastriesUse);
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

    /// Java `StepApothecary.java:382-407`: the `PlayerState.RIP` arm raises the dead player onto
    /// the OTHER team from `InjuryMechanic.raisePositions(raisingTeam)` -- BB2025's replacement for
    /// the single roster-level `raisedPositionId`.
    ///
    /// Regression (khemri bb2025 @1.0 seed 57): khemri declares no `raisedPositionId` in either
    /// engine, so `UtilServerInjury.handleRaiseDead`'s roster-default route correctly raises
    /// nothing -- and this branch was missing, so Rust raised nothing at all where Java added
    /// `<deadId>R1` to the raising team. A raised player takes `maxPlayerNr + 1`, i.e. above 11,
    /// which the state hash cannot see, so the extra player stayed invisible until it appeared in
    /// the agent's eligible set and moved the sampler's choice.
    ///
    /// Asserts the SHAPE -- that a player is added to the raising team, with the raise position and
    /// the `R1` id -- not a die count: this branch rolls no dice at all.
    #[test]
    fn a_bb2025_rip_raises_a_lineman_onto_the_other_team_but_bb2020_does_not() {
        use ffb_model::enums::{PlayerType, PS_RIP};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;

        fn run(rules: Rules) -> (usize, Option<String>) {
            let mut home = test_team("home", 0);
            // Java reads the raise positions off the raising team's ROSTER, and `canRaiseDead`
            // requires the Masters of Undeath special rule on the TEAM (the khemri parity team spec
            // carries `<rule>Masters of Undeath</rule>`; the roster itself carries only `undead`).
            home.roster_id = "khemri.lrb6".into();
            home.special_rules = vec!["Masters of Undeath".into()];
            let away = test_team("away", 0);
            let mut game = Game::new(home, away, rules);

            // The dead player is on AWAY, so HOME is the raising team.
            let mut d = Player { id: "d1".into(), name: "Dead One".into(), nr: 3, ..Default::default() };
            d.strength = 3; // canRaiseDead: getStrengthWithModifiers() <= 4
            game.team_away.players.push(d);
            game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("d1", PlayerState::new(PS_RIP));

            let before = game.team_home.players.len();
            let max_nr_before = game.team_home.players.iter().map(|p| p.nr).max().unwrap_or(0);
            let mut step = StepApothecary::default();
            step.apothecary_mode = Some(ApothecaryMode::Defender);
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("d1".into());
            ir.injury_context.set_injury(PlayerState::new(PS_RIP));
            ir.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
            step.injury_result = Some(ir);

            step.start(&mut game, &mut GameRng::new(0));
            let added = game.team_home.players.len() - before;
            let raised = game.team_home.players.iter().find(|p| p.id == "d1R1").map(|p| {
                assert_eq!(p.player_type, PlayerType::RaisedFromDead);
                // Java: raisedPlayer.setNr(necroTeam.getMaxPlayerNr() + 1). On a real 11-16 man
                // squad that lands above 11, which is the hash's blind spot.
                assert_eq!(p.nr, max_nr_before + 1, "raised player takes maxPlayerNr + 1");
                p.position_id.clone()
            });
            (added, raised)
        }

        // BB2025: raisePositions is the roster's Lineman-keyword positions; khemri has exactly one.
        let (added, raised) = run(Rules::Bb2025);
        assert_eq!(added, 1, "BB2025 must raise the RIP'd player onto the other team");
        assert_eq!(raised.as_deref(), Some("khemri.skeleton"),
            "the raise position is khemri's single Lineman-keyword position");

        // BB2020's raisePositions is Collections.emptyList(), and khemri declares no
        // raisedPositionId, so nothing is raised.
        assert_eq!(run(Rules::Bb2020), (0, None), "BB2020 raises only from the roster default");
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
        // An apothecary to ask about (BALL_AND_CHAIN_PITCH_INVASION declines a request without one).
        game.turn_data_home.apothecaries = 1;
        game.turn_data_away.apothecaries = 1;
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
    }

    /// Java bb2025 StepApothecary: the pre-regeneration block reports the injury, then DO_REQUEST
    /// reports it again before the apothecary dialog -- two ReportInjury, so two Injury events
    /// (FINISH_BACKLOG R2.2b: the DO_REQUEST return dropped the first).
    #[test]
    fn do_request_after_the_pre_regeneration_report_carries_both_injury_events() {
        let mut game = make_game();
        game.turn_data_home.apothecaries = 1;
        game.turn_data_away.apothecaries = 1;
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = make_ir(ApothecaryMode::Defender, ApothecaryStatus::DoRequest);
        ir.pre_regeneration = true;
        step.injury_result = Some(ir);
        let out = step.start(&mut game, &mut GameRng::new(0));
        let injury_reports = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::INJURY).count();
        let injury_events = out.events.iter().filter(|e| matches!(e, GameEvent::Injury { .. })).count();
        assert_eq!(injury_reports, 2);
        assert_eq!(injury_events, 2, "{:?}", out.events);
        assert!(out.prompt.is_some());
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

    /// Java StepApothecary :151 `apothecaryType = useApothecaryCommand.getApothecaryType()`:
    /// the coach's type is kept (a GUI coach picking the Wandering Apothecary).
    #[test]
    fn use_apothecary_command_keeps_the_coachs_apothecary_type() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        let action = Action::UseApothecary {
            player_id: "d1".to_string(),
            use_apothecary: false,
            apothecary_type: Some(ApothecaryType::Wandering),
        };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(step.apothecary_type, Some(ApothecaryType::Wandering));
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

    /// Regression (goblin seed 2 step ~165): a Serious Injury inflicted by an attacker whose position
    /// carries a can-get-even-with keyword must push StepGettingEven (Java StepApothecary.java:231-372).
    /// StepGettingEven rolls a d6, so omitting the push desynced the shared dice stream.
    #[test]
    fn a_defender_who_already_hates_the_attackers_keyword_gets_no_getting_even() {
        // Java StepApothecary: the defender's Hatred values are REMOVED from the attacker's
        // can-get-even-with keywords. Troll Slayer (Hatred(troll)) put in the SI box by a Troll:
        // nothing left to gain, no GETTING_EVEN step, no d6.
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "d1".into(),
            starting_skills: vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::Hatred, value: Some("troll".into()) }],
            ..Default::default()
        });
        game.team_away.players.push(Player { id: "a1".into(), keywords: vec!["Troll".into()], ..Default::default() });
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
        assert!(!out.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven),
            "an already-hated keyword must not push StepGettingEven");
    }

    /// Java bb2025 Hatred.Evaluator.values / map (Hatred.java:68-84): a Hatred value names several
    /// keywords split on ';' ("orc;elf"), each read with Keyword.forName (any case). StepApothecary
    /// :364-367 removes them all, so an Elf attacker leaves nothing to get even with (bc RED
    /// s1233359: Rust rolled a Getting Even d6 Java never rolled).
    #[test]
    fn a_hatred_value_naming_several_keywords_removes_each() {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "d1".into(),
            starting_skills: vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::Hatred, value: Some("orc;elf".into()) }],
            ..Default::default()
        });
        game.team_away.players.push(Player { id: "a1".into(), keywords: vec!["Elf".into()], ..Default::default() });
        game.team_away.players.push(Player { id: "a2".into(), keywords: vec!["Orc".into(), "Goblin".into()], ..Default::default() });
        assert!(getting_even_keywords(&game, "a1", "d1").is_empty());
        assert_eq!(getting_even_keywords(&game, "a2", "d1"), vec![Keyword::for_name_at("Goblin", game.server_revision)]);
    }

    /// n302 (36ffc0521): Getting Even offers an attacker's custom position keywords by their own
    /// spelling, sorted after the official ones (`Keyword.compareTo` at 1121); before
    /// CUSTOM_KEYWORDS every custom keyword collapses into UNKNOWN.
    #[test]
    fn getting_even_keeps_custom_keywords_from_the_switch_on() {
        use ffb_model::model::player::Player;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
        game.team_away.players.push(Player { id: "a1".into(),
            keywords: vec!["Kroxigor".into(), "Lizardman".into(), "Fungus".into()], ..Default::default() });
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let names = |g: &Game| getting_even_keywords(g, "a1", "d1").iter().map(|k| k.get_name().to_string()).collect::<Vec<_>>();
        assert_eq!(names(&game), vec!["Lizardman", "Unknown"]);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("36ffc0521").unwrap();
        assert_eq!(names(&game), vec!["Lizardman", "Fungus", "Kroxigor"]);
    }

    #[test]
    fn serious_injury_with_hated_attacker_pushes_getting_even() {
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
        // Attacker on the away team with the "goblin" keyword (is_can_get_even_with == true).
        game.team_away.players.push(Player { id: "a1".into(), keywords: vec!["goblin".into()], ..Default::default() });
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
        assert!(
            out.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven),
            "SI caused by a hated-keyword attacker must push StepGettingEven",
        );

        // A plain attacker (no can-get-even-with keyword) must NOT push it.
        let mut game2 = make_game();
        game2.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
        game2.team_away.players.push(Player { id: "a1".into(), keywords: vec!["Lineman".into()], ..Default::default() });
        game2.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
        game2.field_model.set_player_state("d1", PlayerState::new(PS_SERIOUS_INJURY));
        let mut step2 = StepApothecary::default();
        step2.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir2 = InjuryResult::new(ApothecaryMode::Defender);
        ir2.injury_context.defender_id = Some("d1".into());
        ir2.injury_context.attacker_id = Some("a1".into());
        ir2.injury_context.set_injury(PlayerState::new(PS_SERIOUS_INJURY));
        ir2.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
        step2.injury_result = Some(ir2);
        let out2 = step2.start(&mut game2, &mut GameRng::new(0));
        assert!(
            !out2.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven),
            "an attacker with only the Lineman keyword must not push StepGettingEven",
        );
    }

    /// Upstream 484de8a27 / ee5cf6c52 (0909 StepApothecary.java:383-384): Getting Even needs
    /// `isOptionEnabled(ENABLE_GETTING_EVEN)` (factory default true). At 3.2.0 there is no option.
    #[test]
    fn a_disabled_getting_even_option_pushes_nothing_from_the_switch_on() {
        use ffb_model::model::player::Player;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::types::FieldCoordinate;
        let run = |rev: ServerRevision, enabled: Option<&str>| {
            let mut game = make_game();
            game.server_revision = rev;
            if let Some(v) = enabled {
                game.options.set(ffb_model::option::game_option_id::ENABLE_GETTING_EVEN, v);
            }
            game.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
            game.team_away.players.push(Player { id: "a1".into(), keywords: vec!["goblin".into()], ..Default::default() });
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
            out.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven)
        };
        let at0909 = || ServerRevision::at("0909").unwrap();
        assert!(run(ServerRevision::base(), Some("false")), "3.2.0 reads no option");
        assert!(run(at0909(), None), "0909: the factory default is true");
        assert!(!run(at0909(), Some("false")), "0909: disabled, no Getting Even");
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

    /// Java StepApothecary :137-138: CLIENT_APOTHECARY_CHOICE is taken only when its playerId
    /// is the injured defender's.
    #[test]
    fn apothecary_choice_for_another_player_is_ignored() {
        let choice = |player_id: &str| Action::ApothecaryChoice {
            player_state: PS_SERIOUS_INJURY,
            serious_injury: Some("HeadInjuryAv".into()),
            player_id: Some(player_id.into()),
        };
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        step.handle_command(&choice("someone_else"), &mut game, &mut GameRng::new(0));
        assert_ne!(step.injury_result.as_ref().map(|r| r.injury_context.serious_injury),
            Some(Some(SeriousInjuryKind::HeadInjuryAv)));

        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        step.handle_command(&choice("d1"), &mut game, &mut GameRng::new(0));
        assert_eq!(step.injury_result.as_ref().unwrap().injury_context.serious_injury, Some(SeriousInjuryKind::HeadInjuryAv));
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

    /// Java StepApothecary :134-142 + handleApothecaryChoice :512-523: the GUI sends the
    /// seriousInjury of CLIENT_APOTHECARY_CHOICE as Java's SeriousInjury name
    /// (DialogApothecaryChoiceHandler :49-53), and the chosen injury is kept (FUMBBL 1965838).
    #[test]
    fn apothecary_choice_takes_the_java_serious_injury_name() {
        let mut game = make_game();
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        step.injury_result = Some(make_ir(ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryUse));
        let action = Action::ApothecaryChoice {
            player_state: PS_SERIOUS_INJURY,
            serious_injury: Some("Seriously Hurt (MNG)".into()),
            player_id: Some("d1".into()),
        };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        let result = step.injury_result.as_ref().unwrap();
        assert_eq!(result.injury_context.serious_injury, Some(SeriousInjuryKind::SeriouslyHurt));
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

    /// Java bb2025 StepApothecary: an attacker with SEVERAL keywords the defender can get even
    /// with -> DialogSelectKeywordParameter(GETTING_EVEN) to the defender's coach
    /// (WAIT_FOR_GETTING_EVEN); the answer pushes one GETTING_EVEN per chosen keyword.
    #[test]
    fn several_getting_even_keywords_ask_the_defenders_coach() {
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "d1".into(), ..Default::default() });
        game.team_away.players.push(Player { id: "a1".into(), keywords: vec!["Troll".into(), "Goblin".into()], ..Default::default() });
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
        assert_eq!(out.action, crate::step::framework::StepAction::Continue);
        assert!(out.pushes.is_empty(), "nothing pushed before the coach answers");
        // Java sorts the keyword Set by enum ordinal: GOBLIN before TROLL.
        assert!(matches!(out.prompt, Some(AgentPrompt::SelectKeyword { ref player_id, ref keywords })
            if player_id == "d1" && keywords == &vec!["Goblin".to_string(), "Troll".to_string()]), "{:?}", out.prompt);
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectKeyword(_))));

        let answer = Action::KeywordSelection { player_id: "d1".into(), keywords: vec!["Troll".into()] };
        let out = step.handle_command(&answer, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert!(game.dialog_parameter.is_none());
        let pushed: Vec<_> = out.pushes.iter().flatten().collect();
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].step_id, StepId::GettingEven);
        assert!(pushed[0].params.iter().any(|p| matches!(p, StepParameter::Keyword(k) if k == "Troll")));
    }

    /// Regression (undead_sk bb2025 seed 10 i=124): bb2025 StepApothecary raises ONLY from its
    /// RIP branch -- it never runs handleInjurySideEffects' roster-default raise. Undead have two
    /// Lineman-keyword positions, so Java asks the raising coach (SELECT_POSITION, RAISE_DEAD) in
    /// its roster HashMap order -- Zombie before Skeleton -- and raises ONE player. Rust ran the
    /// default raise as well and raised two (Zombie, then the answered Skeleton).
    #[test]
    fn a_bb2025_raise_with_two_positions_asks_once_and_raises_once() {
        use ffb_model::enums::PS_RIP;
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut home = test_team("home", 0);
        home.roster_id = "undead.lrb6".into();
        home.special_rules = vec!["Masters of Undeath".into()];
        let mut game = Game::new(home, test_team("away", 0), ffb_model::enums::Rules::Bb2025);
        let mut d = Player { id: "d1".into(), name: "Dead One".into(), nr: 3, ..Default::default() };
        d.strength = 3;
        game.team_away.players.push(d);
        game.field_model.set_player_coordinate("d1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("d1", PlayerState::new(PS_RIP));
        let mut step = StepApothecary::default();
        step.apothecary_mode = Some(ApothecaryMode::Defender);
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("d1".into());
        ir.injury_context.set_injury(PlayerState::new(PS_RIP));
        ir.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
        step.injury_result = Some(ir);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.team_home.players.is_empty(), "nothing raised before the coach answers");
        let positions = match out.prompt {
            Some(AgentPrompt::SelectPosition { ref team_id, ref available_positions }) => {
                assert_eq!(team_id, "home");
                available_positions.clone()
            }
            ref other => panic!("expected the RAISE_DEAD question, got {other:?}"),
        };
        assert_eq!(positions, vec!["undead.zombie".to_string(), "undead.skeleton".to_string()]);

        let answer = Action::PositionSelection { team_id: "home".into(), positions: vec!["undead.zombie".into()] };
        let out = step.handle_command(&answer, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert_eq!(game.team_home.players.len(), 1, "exactly one raise");
        assert_eq!(game.team_home.players[0].position_id, "undead.zombie");
        assert_eq!(game.game_result.home.raised_dead, 1);
    }
}
