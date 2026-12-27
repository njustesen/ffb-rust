use std::collections::HashMap;
use ffb_model::enums::{ApothecaryStatus, ApothecaryMode, Keyword, PS_BADLY_HURT, PS_KNOCKED_OUT, PS_STUNNED, PS_PRONE, PS_RESERVE, PS_RIP, PS_SERIOUS_INJURY, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::model::player_state::PlayerState as PlayerStateModel;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_apothecary_roll::ReportApothecaryRoll;
use ffb_model::report::report_apothecary_choice::ReportApothecaryChoice;
use crate::action::Action;
use crate::injury::InjuryResult;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};

/// Handles apothecary (and Raise Dead / Getting Even) across multiple injuries
/// from a multiblock.
///
/// Java executeStep flow (abbreviated):
///   if injuryResults.isEmpty -> NEXT_STEP; return
///   hideDialog
///
///   // Phase 1: regeneration (first call sets up regenerationFailedResults)
///   if !regenerationHandled -> Continue; return
///
///   // Phase 2: apothecary
///   groupedInjuries = regenerationFailedResults grouped by ApothecaryStatus
///   DO_REQUEST group: build injuryDescriptions; if remainingApos>0 && apoTypes not empty:
///     setStatus(WAIT_FOR_APOTHECARY_USE); showDialog(DialogUseApothecariesParameter) -> Continue
///   USE_APOTHECARY group: rollApothecary for each; if choice needed: showDialog -> Continue
///
///   // Phase 3: apply
///   handle doubleAttackerDown edge case; applyTo each result; syncGameModel
///
///   // Phase 4: Getting Even (keyword selection)
///   for SI results with available keywords: gettingEvenResults
///
///   // Phase 5: Raise Dead
///   for dead results with raiseable opponents: deadResults; checkRaiseDead
///
///   // Dispatch
///   if deadResults.isEmpty: checkGettingEven; else checkRaiseDead
///
/// handleCommand handles:
///   CLIENT_USE_INDUCEMENT -> regeneration re-roll via inducement
///   CLIENT_USE_RE_ROLL -> regeneration re-roll via team re-roll
///   CLIENT_APOTHECARY_CHOICE -> confirm apo choice -> executeStep
///   CLIENT_USE_APOTHECARIES -> skip apo use -> executeStep
///   CLIENT_USE_APOTHECARY -> mark specific apo use -> executeStep
///   CLIENT_KEYWORD_SELECTION -> Getting Even keyword chosen -> push GettingEven sequence
///   CLIENT_POSITION_SELECTION -> Raise Dead position chosen -> raisePlayer
///
/// setParameter: INJURY_RESULT -> add to injuryResults if team matches teamId
///
/// init parameters: ACTING_TEAM (bool) -> determines teamId from actingTeam or otherTeam.
///
/// Java: `rollApothecary(InjuryResult)` — rolls a new casualty for apothecary use.
///
/// If BH or KO: auto-cures (emits `ReportApothecaryChoice`).
/// If CAS: rolls new casualty, emits both reports and asks the coach to pick
/// (`AgentPrompt::ApothecaryChoice`, Java's DialogApothecaryChoice).
fn roll_apothecary_for_injury(result: &mut Box<InjuryResult>, rng: &mut GameRng, game: &mut Game,
                              events: &mut Vec<ffb_model::events::GameEvent>) -> Option<ffb_model::prompts::AgentPrompt> {
    let ctx = result.injury_context();
    let defender_id = ctx.defender_id.clone().unwrap_or_default();
    let base = ctx.injury.map(|ps| ps.base()).unwrap_or(0);
    let mut apothecary_choice = base != PS_BADLY_HURT && base != PS_KNOCKED_OUT;

    if apothecary_choice {
        // Java: a new InjuryResult rolled and interpreted by the edition's RollMechanic.
        let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
        let mut new_ctx = crate::injury::InjuryContext::new(ApothecaryMode::Defender);
        new_ctx.defender_id = Some(defender_id.clone());
        let casualty_roll = mechanic.roll_casualty(rng);
        new_ctx.casualty_roll = Some(casualty_roll);
        let new_state = game.player(&defender_id)
            .and_then(|d| mechanic.interpret_casualty_roll_and_add_modifiers(game, &mut new_ctx, d, false));
        let new_si = mechanic.interpret_serious_injury_roll(game, &mut new_ctx);
        apothecary_choice = new_state.map(|s| s.base()) != Some(PS_BADLY_HURT);
        let si_name = |k| crate::mechanic::state_mechanic::serious_injury_display_name(k, game.rules);
        let casualty_modifiers: Vec<String> = result.injury_context().casualty_modifiers.iter().map(|m| m.name.to_string()).collect();
        game.report_list.add(ReportApothecaryRoll::new(
            Some(defender_id.clone()), casualty_roll.to_vec(), new_state, new_si.map(si_name),
            new_ctx.original_serious_injury.map(si_name), casualty_modifiers,
        ));
        // The report's coverage event, as the single-target StepApothecary raises it.
        events.push(ffb_model::events::GameEvent::ApothecaryRoll {
            player_id: defender_id.clone(),
            roll: Some(casualty_roll[0]),
            new_state: new_state.map(|s| s.base() as u16),
            new_serious_injury: None,
        });
        if apothecary_choice {
            let (old_state, old_si) = (result.injury_context().injury, result.injury_context().serious_injury);
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::ApothecaryChoice(
                    ffb_model::dialog::dialog_apothecary_choice_parameter::DialogApothecaryChoiceParameter {
                        player_id: Some(defender_id.clone()),
                        player_state_old: old_state,
                        serious_injury_old: old_si,
                        player_state_new: new_state,
                        serious_injury_new: new_si,
                    }), true);
            return Some(ffb_model::prompts::AgentPrompt::ApothecaryChoice { player_id: defender_id, can_heal: true });
        }
    }
    // Java: no choice -> serious injury cleared, KO -> STUNNED (when the injury type allows), else
    // RESERVE; ReportApothecaryChoice(defender, state, null).
    let cured = if base == PS_KNOCKED_OUT
        && crate::injury::can_apo_ko_into_stun(result.injury_context().injury_type_name.as_deref())
    {
        PlayerState::new(PS_STUNNED)
    } else {
        PlayerState::new(PS_RESERVE)
    };
    let ctx_mut = result.injury_context_mut();
    ctx_mut.injury = Some(cured);
    ctx_mut.serious_injury = None;
    game.report_list.add(ReportApothecaryChoice::new(defender_id, cured, None));
    None
}

/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.mutliblock.StepApothecaryMultiple`.
pub struct StepApothecaryMultiple {
    /// Java: teamId (resolved from init param ACTING_TEAM at start())
    pub team_id: Option<String>,
    /// Java: injuryResults (List<InjuryResult>)
    pub injury_results: Vec<Box<InjuryResult>>,
    /// Java: regenerationFailedResults — populated after regeneration phase.
    pub regeneration_failed_results: Vec<Box<InjuryResult>>,
    /// Java: gettingEvenResults — BB2025: SI players (defender ids) still to get even.
    pub getting_even_results: Vec<String>,
    /// Java: deadResults — BB2025: RIP players (defender ids) whose raise position is still open.
    pub dead_results: Vec<String>,
    /// Java: availableKeyWordsMap -- keyed by the defender id here (Java: the result's index).
    pub available_keywords_map: HashMap<String, Vec<Keyword>>,
    /// Whether ACTING_TEAM init param was set.
    pub acting_team: Option<bool>,
    /// How many apothecaries have been consumed this step.
    pub apos_used: i32,
    /// Java `regenerationFailedResults != null`: the regeneration phase has run; re-executions
    /// after a coach's answer go straight to the apothecary phase.
    regeneration_done: bool,
    /// The casualty whose failed Regeneration is offered a team re-roll (Java
    /// `askForReRollIfAvailable(player, REGENERATION, 4)`), answered by CLIENT_USE_RE_ROLL.
    regen_reroll_pending: Option<String>,
    /// Java bb2025 executeStep reports the regeneration-failed results ("only report cas rolls")
    /// once the regeneration phase is over; later executions find them already reported.
    post_regeneration_reported: bool,
    /// Java keeps a regenerated result in `injuryResults` (injury = the new RESERVE state, no
    /// serious injury, NO_APOTHECARY; :646-650) and applies it with the others (:412-416), which
    /// records its send-to-box reason / turn / half. Rust took it out of the list; these are the
    /// results that pass, applied in the final pass.
    regenerated_results: Vec<Box<InjuryResult>>,
    /// From BRETONNIAN_PASTRIES (upstream 40bd49f83, u14head StepApothecaryMultiple.java:424-432):
    /// the players whose pastries succeeded. Java removes all of that player's results from
    /// `regenerationFailedResults` but keeps them in `injuryResults`; Rust's working list
    /// (`injury_results`) is Java's `regenerationFailedResults`, so the results stay and these
    /// players are left out wherever Java walks `regenerationFailedResults`. Not serialized (the
    /// save/reload rows are `none`).
    knockout_reserve_players: Vec<String>,
}

impl StepApothecaryMultiple {
    pub fn new(team_id: String) -> Self {
        Self {
            team_id: Some(team_id),
            injury_results: Vec::new(),
            regeneration_failed_results: Vec::new(),
            getting_even_results: Vec::new(),
            dead_results: Vec::new(),
            available_keywords_map: HashMap::new(),
            acting_team: None,
            apos_used: 0,
            regeneration_done: false,
            regen_reroll_pending: None,
            post_regeneration_reported: false,
            regenerated_results: Vec::new(),
            knockout_reserve_players: Vec::new(),
        }
    }

    /// The Bretonnian Pastries flow (upstream PR #381, u14head StepApothecaryMultiple): bb2025 from
    /// the BRETONNIAN_PASTRIES switch.
    fn pastries_on(game: &Game) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::BRETONNIAN_PASTRIES)
    }

    /// Whether the result at `i` has left Java's `regenerationFailedResults` through successful
    /// pastries (u14head :424-432).
    fn knocked_out_into_reserves(&self, i: usize) -> bool {
        self.injury_results[i].injury_context().defender_id.as_ref()
            .is_some_and(|d| self.knockout_reserve_players.contains(d))
    }

    /// The TurnData of the step's team, read only (u14head `getTurnData()` :821-824).
    fn turn_data_ref<'a>(&self, game: &'a Game) -> &'a ffb_model::model::turn_data::TurnData {
        if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &game.turn_data_home } else { &game.turn_data_away }
    }

    /// u14head `InjuryDescription(playerId, playerState, seriousInjury, apothecaryTypes,
    /// knockoutReserveInducement)` as the dialog's JSON (mixed/InjuryDescription.java:68-77: the
    /// inducement only when there is one).
    fn injury_description(game: &Game, ctx: &crate::injury::InjuryContext, types: &[ffb_model::enums::ApothecaryType],
                          knockout_reserve_inducement: Option<&str>) -> serde_json::Value {
        let mut description = serde_json::json!({
            "apothecaryTypes": types.iter().map(|t| t.name()).collect::<Vec<_>>(),
            "playerId": ctx.defender_id.clone().unwrap_or_default(),
            "playerState": ctx.injury.map(|s| s.0 as i64),
            "seriousInjury": ffb_model::factory::serious_injury_factory::kind_to_json(game.rules, ctx.serious_injury)
                .unwrap_or(serde_json::Value::Null),
        });
        if let Some(t) = knockout_reserve_inducement {
            description["inducementType"] = serde_json::Value::from(t);
        }
        description
    }

    /// u14head `showApothecariesDialog` (:370-373): DialogUseApothecariesParameter, CONTINUE.
    fn show_apothecaries_dialog(&self, game: &mut Game, descriptions: Vec<serde_json::Value>, player_ids: Vec<String>) -> StepOutcome {
        let team_id = self.team_id.clone().unwrap_or_default();
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecaries(
                ffb_model::dialog::dialog_use_apothecaries_parameter::DialogUseApothecariesParameter {
                    team_id: Some(team_id.clone()),
                    injury_descriptions: descriptions,
                }), true);
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::UseApothecaries { team_id, player_ids })
    }

    /// u14head `knockoutReserveInducement(injuryResult, knockoutReserveDefenders)` (:380-388): the
    /// pastries to offer for the result at `i`, once per player per dialog.
    fn knockout_reserve_inducement(&self, game: &Game, i: usize, defenders: &mut std::collections::HashSet<String>) -> Option<String> {
        let inducement = crate::util::knockout_reserve_service::inducement_for(
            &self.injury_results[i], &self.turn_data_ref(game).inducement_set)?;
        let defender_id = self.injury_results[i].injury_context().defender_id.clone().unwrap_or_default();
        (self.can_be_moved_to_reserves(i) && defenders.insert(defender_id)).then_some(inducement)
    }

    /// u14head `addKnockoutReserveOffers(noApothecary, ..)` (:354-368): the pastries on their own
    /// for each knocked out player of the NO_APOTHECARY group.
    fn add_knockout_reserve_offers(&mut self, game: &Game, no_apothecary: &[usize], descriptions: &mut Vec<serde_json::Value>,
                                   player_ids: &mut Vec<String>, defenders: &mut std::collections::HashSet<String>) {
        for &i in no_apothecary {
            if let Some(t) = self.knockout_reserve_inducement(game, i, defenders) {
                let ctx = self.injury_results[i].injury_context_mut();
                ctx.apothecary_status = ApothecaryStatus::WaitForPastriesUse;
                descriptions.push(Self::injury_description(game, ctx, &[], Some(&t)));
                player_ids.push(ctx.defender_id.clone().unwrap_or_default());
            }
        }
    }

    /// u14head `canBeMovedToReserves(knockedOutResult)` (:439-449): none of the player's results is
    /// in a pastries status or was treated by the apothecary, and no other of his results still in
    /// `regenerationFailedResults` is a casualty. (Rust's regenerated results are NO_APOTHECARY and
    /// not in that list, so only the working list can match.)
    fn can_be_moved_to_reserves(&self, i: usize) -> bool {
        let defender_id = self.injury_results[i].injury_context().defender_id.clone();
        !self.injury_results.iter().enumerate()
            .filter(|(_, r)| r.injury_context().defender_id == defender_id)
            .any(|(j, r)| {
                let status = r.injury_context().apothecary_status;
                matches!(status, ApothecaryStatus::WaitForPastriesUse | ApothecaryStatus::DoNotUsePastries
                    | ApothecaryStatus::UsePastries | ApothecaryStatus::UseApothecary
                    | ApothecaryStatus::WaitForApothecaryChoice | ApothecaryStatus::ResultChoice)
                    || (j != i && !self.knocked_out_into_reserves(j) && r.injury_context().is_casualty())
            })
    }

    /// u14head `knockoutReserveOfferedFor(playerIds)` (:393-412): the result waiting in the shown
    /// apothecaries dialog for which the pastries were offered to the named player.
    fn knockout_reserve_offered_for(&self, game: &Game, player_ids: &[String]) -> Option<usize> {
        let player_id = player_ids.first()?;
        if !self.regeneration_done {
            return None;
        }
        let Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecaries(dialog)) = &game.dialog_parameter
        else { return None };
        let offered = dialog.injury_descriptions.iter().any(|d| d.get("playerId").and_then(|v| v.as_str()) == Some(player_id.as_str())
            && d.get("inducementType").is_some_and(|v| !v.is_null()));
        if !offered {
            return None;
        }
        (0..self.injury_results.len()).find(|&i| {
            let r = &self.injury_results[i];
            r.injury_context().defender_id.as_deref() == Some(player_id.as_str())
                && !self.knocked_out_into_reserves(i)
                && crate::util::knockout_reserve_service::is_eligible(r)
                && matches!(r.injury_context().apothecary_status,
                    ApothecaryStatus::WaitForPastriesUse | ApothecaryStatus::WaitForApothecaryUse)
        })
    }

    /// u14head `resetUnansweredOffers(answered)` (:420-422).
    fn reset_unanswered_offers(&mut self, answered: Option<usize>) {
        for (i, r) in self.injury_results.iter_mut().enumerate() {
            if Some(i) != answered {
                crate::util::knockout_reserve_service::reset_offer(r);
            }
        }
    }

    /// u14head `handleKnockoutReserve(result, inducementType)` (:424-432): successful pastries take
    /// all of the player's results out of `regenerationFailedResults`.
    fn handle_knockout_reserve(&mut self, game: &mut Game, rng: &mut GameRng, i: usize, inducement_type: Option<&str>) {
        let defender_id = self.injury_results[i].injury_context().defender_id.clone().unwrap_or_default();
        if crate::util::knockout_reserve_service::use_inducement(game, rng, &mut self.injury_results[i], &defender_id, inducement_type) {
            self.knockout_reserve_players.push(defender_id);
        }
    }

    /// Java leaves a command it does not handle unanswered (UNHANDLED_COMMAND): the step keeps
    /// waiting on the dialog that is open.
    fn unhandled(&self, game: &Game) -> StepOutcome {
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecaries(dialog)) => {
                let player_ids = dialog.injury_descriptions.iter()
                    .filter_map(|d| d.get("playerId").and_then(|v| v.as_str()).map(str::to_string)).collect();
                StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::UseApothecaries {
                    team_id: self.team_id.clone().unwrap_or_default(), player_ids })
            }
            _ => StepOutcome::cont(),
        }
    }

    /// Java `remainingApos()`: the team's TurnData apothecaries plus plague doctors.
    fn remaining_apos(&self, game: &Game) -> i32 {
        let td = if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &game.turn_data_home } else { &game.turn_data_away };
        td.apothecaries + td.plague_doctors
    }

    /// Java `ApothecaryType.forPlayer(game, player, playerState)`.
    fn apothecary_types(game: &Game, player_id: &str, state: Option<PlayerState>) -> Vec<ffb_model::enums::ApothecaryType> {
        use ffb_mechanics::apothecary_mechanic::ApothecaryMechanic as _;
        match (game.player(player_id), state) {
            (Some(defender), Some(ps)) => ffb_mechanics::bb2025::apothecary_mechanic::ApothecaryMechanic::new()
                .apothecary_types(game, defender, ps),
            _ => Vec::new(),
        }
    }

    /// `executeStep` with the `GameEvent::Injury` of every `result.report(this)` it makes
    /// attached to the outcome it returns (the reports' coverage events; a prompt return keeps
    /// the injuries reported before it).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut events = Vec::new();
        let outcome = self.execute_step_body(game, rng, &mut events);
        outcome.with_events(events)
    }

    fn execute_step_body(&mut self, game: &mut Game, rng: &mut GameRng, events: &mut Vec<ffb_model::events::GameEvent>) -> StepOutcome {
        // Step 1: Resolve team_id from game state on first call.
        if self.team_id.is_none() {
            if let Some(acting) = self.acting_team {
                if acting == game.home_playing {
                    self.team_id = Some(game.team_home.id.clone());
                } else {
                    self.team_id = Some(game.team_away.id.clone());
                }
            }
        }

        // Step 2: Filter to only team's players.
        if let Some(ref team_id) = self.team_id.clone() {
            let is_home = *team_id == game.team_home.id;
            self.injury_results.retain(|r| {
                r.injury_context().defender_id.as_deref()
                    .map(|did| if is_home { game.team_home.has_player(did) } else { game.team_away.has_player(did) })
                    .unwrap_or(false)
            });
        }

        // Step 3: If no injuries, done immediately.
        if self.injury_results.is_empty() {
            return StepOutcome::next();
        }
        // Java: UtilServerDialog.hideDialog(getGameState())
        // DEVIATION: the step's showDialog calls (DialogUseApothecariesParameter,
        // DialogApothecaryChoiceParameter, DialogReRollRegenerationMultipleParameter,
        // DialogUseInducementParameter, DialogSelectKeywordParameter, DialogSelectPositionParameter)
        // and the hideDialogs on CLIENT_KEYWORD_SELECTION / CLIENT_POSITION_SELECTION are not
        // ported: this Rust step answers every one of those decisions inline (headless) and never
        // waits, so there is no point at which the dialog would be open.
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        // Phase 1: Regeneration — for each injury, roll Regeneration if player has the skill.
        // Successful regeneration: remove from injury_results (injury nullified).
        // Failed: move to regeneration_failed_results for apothecary processing.
        let first_pass = !self.regeneration_done;
        self.regeneration_done = true;
        if first_pass {
            // Java bb2025 regenerationHandled (first call): "report injuries without cas rolls" —
            // result.report(this) on every result while still preRegeneration (skip CAS), then
            // setAlreadyReported(false) so the post-regeneration pass reports the cas part.
            // Missing, a multi-block's knockdowns wrote no injury reports at all (Grim Ironjaw,
            // dwarf vs slann_fumbbl bb2025 seed 1).
            for r in self.injury_results.iter_mut() {
                events.extend(r.report(game));
                r.set_already_reported(false);
            }
            let mut results_to_keep = Vec::new();
            let mut regeneration_group = Vec::new();
            let drained: Vec<Box<InjuryResult>> = self.injury_results.drain(..).collect();
            for r in drained {
                let player_id = r.injury_context().defender_id.clone();
                // Java bb2025 regenerationHandled: results are grouped by
                // `canRollToSaveFromInjury && injuryType.canUseApo()`; the others pass
                // regeneration untouched. A casualty that regenerates is cured; one that fails
                // with a re-roll (Regeneration inducement or team re-roll) left stays
                // PRE-regeneration for the re-roll question below; any other passes.
                let mut r = r;
                let can_regen = player_id.as_deref().and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(ffb_model::model::property::named_properties::NamedProperties::CAN_ROLL_TO_SAVE_FROM_INJURY))
                    .unwrap_or(false) && r.injury_context().can_use_apo;
                let ctx_state = r.injury_context().injury;
                let is_casualty = ctx_state.map(|s| s.is_casualty()).unwrap_or(false);
                match (player_id.as_deref(), ctx_state) {
                    (Some(pid), Some(state)) if can_regen && is_casualty => {
                        if crate::step::util_server_injury::handle_regeneration_with_state(game, rng, pid, state, false).0 {
                            // Java :647-650: the result stays, now describing the cure, and is
                            // applied in the final pass (no apothecary, nothing reported again).
                            r.injury_context_mut().injury = game.field_model.player_state(pid);
                            r.injury_context_mut().serious_injury = None;
                            r.passed_regeneration();
                            r.injury_context_mut().apothecary_status = ApothecaryStatus::NoApothecary;
                            self.regenerated_results.push(r);
                            continue;
                        }
                        if !self.regeneration_re_rolls_available(game, pid) {
                            r.passed_regeneration();
                        }
                    }
                    _ => r.passed_regeneration(),
                }
                if can_regen {
                    regeneration_group.push(r);
                } else {
                    results_to_keep.push(r);
                }
            }
            // Java: `regenerationGroups.getOrDefault(false, ..)` goes into regenerationFailedResults
            // FIRST, then the `true` group -- the players who can roll to save from an injury come
            // last, whatever the order of the blocks. Every later pass (the cas-roll reports, the
            // apothecary groups, applyTo) walks that list (dwarf v orc + Grim Ironjaw bb2025 seed
            // 18: a Troll and a Black Orc down, Java reports the Black Orc first).
            results_to_keep.extend(regeneration_group);
            self.regeneration_failed_results = results_to_keep;
        }

        // Work from regeneration_failed_results for apothecary processing.
        // (injury_results is now empty; swap to regeneration_failed_results for phase 2+)
        if self.injury_results.is_empty() {
            std::mem::swap(&mut self.injury_results, &mut self.regeneration_failed_results);
        }

        // Java bb2025 `if (!regenerationHandled()) { CONTINUE; return; }`: a failed Regeneration
        // that can still be re-rolled is put to the coach first.
        if let Some(out) = self.ask_for_regeneration_re_rolls(game) {
            return out;
        }

        // Java bb2025 executeStep: `regenerationFailedResults.forEach(result -> result.report(this))`
        // — "only report cas rolls" (preRegeneration is now false: EVERYTHING_BUT_CAS).
        if !self.post_regeneration_reported {
            self.post_regeneration_reported = true;
            for r in self.injury_results.iter_mut() {
                events.extend(r.report(game));
            }
        }

        // Java executeStep, DO_REQUEST group: every casualty the team could still patch up is put
        // to the coach in ONE DialogUseApothecariesParameter (WAIT_FOR_APOTHECARY_USE); the others
        // get no apothecary. Remaining apothecaries are the team's TurnData ones (+ plague doctors).
        //
        // From BRETONNIAN_PASTRIES (upstream 40bd49f83, u14head StepApothecaryMultiple.java:462-519):
        // the groups leave out the players whose pastries succeeded (no longer in
        // `regenerationFailedResults`); a knocked out player of the DO_REQUEST group is offered the
        // pastries in the same dialog (with the apothecaries, or on their own when no apothecary
        // can be offered, WAIT_FOR_PASTRIES_USE); the NO_APOTHECARY group (taken before the
        // DO_REQUEST statuses change) is offered them on their own whenever the dialog is shown,
        // and after the chosen apothecaries are rolled.
        let pastries = Self::pastries_on(game);
        let in_group = |s: &Self, i: usize, status: ApothecaryStatus|
            s.injury_results[i].injury_context().apothecary_status == status && !s.knocked_out_into_reserves(i);
        let do_request: Vec<usize> = (0..self.injury_results.len())
            .filter(|&i| in_group(self, i, ApothecaryStatus::DoRequest))
            .collect();
        let no_apothecary: Vec<usize> = if pastries {
            (0..self.injury_results.len()).filter(|&i| in_group(self, i, ApothecaryStatus::NoApothecary)).collect()
        } else {
            Vec::new()
        };
        let mut descriptions: Vec<serde_json::Value> = Vec::new();
        let mut player_ids = Vec::new();
        let mut knockout_reserve_defenders = std::collections::HashSet::new();
        if !do_request.is_empty() {
            let remaining_apos = self.remaining_apos(game);
            for i in do_request {
                let (defender_id, state) = {
                    let ctx = self.injury_results[i].injury_context();
                    (ctx.defender_id.clone().unwrap_or_default(), ctx.injury)
                };
                let types = Self::apothecary_types(game, &defender_id, state);
                // u14head :477-478: a knocked out player can be given the pastries instead.
                let knockout_reserve_inducement = if pastries {
                    self.knockout_reserve_inducement(game, i, &mut knockout_reserve_defenders)
                } else {
                    None
                };
                let ctx = self.injury_results[i].injury_context_mut();
                if remaining_apos > 0 && !types.is_empty() {
                    ctx.apothecary_status = ApothecaryStatus::WaitForApothecaryUse;
                    descriptions.push(Self::injury_description(game, ctx, &types, knockout_reserve_inducement.as_deref()));
                    player_ids.push(defender_id);
                } else if let Some(t) = knockout_reserve_inducement {
                    // u14head :483-486
                    ctx.apothecary_status = ApothecaryStatus::WaitForPastriesUse;
                    descriptions.push(Self::injury_description(game, ctx, &[], Some(&t)));
                    player_ids.push(defender_id);
                } else {
                    ctx.apothecary_status = ApothecaryStatus::DoNotUseApothecary;
                }
            }
        }
        if !descriptions.is_empty() {
            // u14head :494-498
            self.add_knockout_reserve_offers(game, &no_apothecary, &mut descriptions, &mut player_ids, &mut knockout_reserve_defenders);
            return self.show_apothecaries_dialog(game, descriptions, player_ids);
        }

        // Java USE_APOTHECARY group: rollApothecary each; a new casualty the coach may prefer waits
        // for DialogApothecaryChoiceParameter (WAIT_FOR_APOTHECARY_CHOICE), otherwise RESULT_CHOICE.
        for i in 0..self.injury_results.len() {
            if !in_group(self, i, ApothecaryStatus::UseApothecary) {
                continue;
            }
            if let Some(prompt) = roll_apothecary_for_injury(&mut self.injury_results[i], rng, game, events) {
                self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::WaitForApothecaryChoice;
                return StepOutcome::cont().with_prompt(prompt);
            }
            self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::ResultChoice;
        }
        if self.injury_results.iter().any(|r| r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryChoice) {
            return StepOutcome::cont();
        }

        // From BRETONNIAN_PASTRIES (u14head :514-519): once the chosen apothecaries are rolled, the
        // remaining knocked out players are offered the pastries on their own.
        if pastries {
            self.add_knockout_reserve_offers(game, &no_apothecary, &mut descriptions, &mut player_ids, &mut knockout_reserve_defenders);
            if !descriptions.is_empty() {
                return self.show_apothecaries_dialog(game, descriptions, player_ids);
            }
        }

        // From BRETONNIAN_PASTRIES (u14head :521-533): in a double attacker down whose
        // `regenerationFailedResults` is empty (every result treated by the apothecary or taken out
        // by successful pastries), successful pastries decide the outcome: only that result is
        // applied (`applyTo(this, true)`), and nothing is left for Getting Even / Raise Dead.
        if pastries {
            let acting_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
            let double_attacker_down = self.injury_results.len() + self.regenerated_results.len() == 2
                && self.team_id.as_deref() == Some(acting_team_id.as_str());
            let regeneration_failed_empty = (0..self.injury_results.len()).all(|i| self.knocked_out_into_reserves(i)
                || self.injury_results[i].injury_context().apothecary_status == ApothecaryStatus::ResultChoice);
            let successful = self.injury_results.iter().position(|r|
                r.injury_context().apothecary_status == ApothecaryStatus::UsePastries && r.injury_context().is_reserve());
            if let (true, true, Some(k)) = (double_attacker_down, regeneration_failed_empty, successful) {
                self.injury_results[k].apply_to_with_stats(game, true);
                self.injury_results.clear();
                self.regenerated_results.clear();
                return self.check_getting_even(game, StepOutcome::next());
            }
        }

        // Step 6: apply the injuries (Java applies every result; an apothecary's RESULT_CHOICE
        // carries the chosen state). The pastries statuses (from BRETONNIAN_PASTRIES only) are
        // final too, and a result taken out of `regenerationFailedResults` by successful pastries
        // is still in Java's `injuryResults`, so it is applied (u14head :552-556).
        let applied = |status: ApothecaryStatus| status == ApothecaryStatus::NoApothecary
            || status == ApothecaryStatus::DoNotUseApothecary
            || status == ApothecaryStatus::ResultChoice
            || status == ApothecaryStatus::UsePastries
            || status == ApothecaryStatus::DoNotUsePastries;
        // Java :388-417 over the WHOLE injuryResults list, regenerated results included: outside a
        // double attacker down every result is applied (the regenerated ones record their
        // send-to-box reason / turn / half -- the state hash's PlayerResult, khemri_sk bb2025 seed
        // 1002432); in a double attacker down with no failed regeneration and both results
        // RESERVE, the first one is.
        // From APOTHECARY_MULTIPLE_UPDATES_STATS (upstream 55ffd9303, 0909
        // StepApothecaryMultiple.java:431-461): every applyTo passes updateStats = true; 3.2.0
        // (:431-460) passes false.
        let update_stats = game.server_revision
            .is_on(ffb_model::model::server_revision::sw::APOTHECARY_MULTIPLE_UPDATES_STATS);
        {
            let acting_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
            let total = self.injury_results.len() + self.regenerated_results.len();
            let java_double = total == 2 && self.team_id.as_deref() == Some(acting_team_id.as_str());
            let regenerated = std::mem::take(&mut self.regenerated_results);
            if !java_double {
                for r in &regenerated {
                    r.apply_to_with_stats(game, update_stats);
                }
            } else if self.injury_results.is_empty()
                && regenerated.iter().all(|r| r.injury_context().injury.is_some_and(|s| s.base() == ffb_model::enums::PS_RESERVE))
            {
                if let Some(r) = regenerated.first() {
                    r.apply_to_with_stats(game, update_stats);
                }
            }
        }
        // bb2025 `applyTo(this, false)`; bb2020 `injuryResult.applyTo(this)` -- WITH the
        // statistics, casualty SPPs and the blood spot.
        for r in &self.injury_results {
            if applied(r.injury_context().apothecary_status) {
                r.apply_to_with_stats(game, update_stats);
            }
        }
        // Java walks `regenerationFailedResults` for Getting Even and Raise Dead after applying.
        let final_contexts: Vec<crate::injury::InjuryContext> = self.injury_results.iter()
            .map(|r| r.injury_context().clone()).collect();
        self.injury_results.retain(|r| !applied(r.injury_context().apothecary_status));

        // Java: double-attacker-down: two injury results for same player + regeneration failed.
        {
            let double_attacker = self.injury_results.len() == 2
                && {
                    let id0 = self.injury_results[0].injury_context().defender_id.clone();
                    let id1 = self.injury_results[1].injury_context().defender_id.clone();
                    id0.is_some() && id0 == id1
                }
                && !self.regeneration_failed_results.is_empty();

            if double_attacker {
                // Java (bb2025): playerState.changeBase(PlayerState.PRONE) — note this differs
                // from the bb2020 sibling which uses PlayerState.RESERVE here.
                let player_id = self.injury_results[0].injury_context().defender_id.clone().unwrap_or_default();
                if let Some(ps) = game.field_model.player_state(&player_id) {
                    let base = PS_PRONE;
                    game.field_model.set_player_state(&player_id, ps.change_base(base));
                }
                {
                    let is_home = game.team_home.players.iter().any(|p| p.id == player_id);
                    let tr = game.game_result.team_result_mut(is_home);
                    let pr = tr.player_result_mut(&player_id);
                    pr.serious_injury = None;
                    pr.serious_injury_decay = None;
                }
                // Re-apply only regeneration-failed injury results.
                for r in &self.injury_results {
                    let is_regen_failed = self.regeneration_failed_results.iter()
                        .any(|rf| rf.injury_context().defender_id == r.injury_context().defender_id
                            && rf.injury_context().injury == r.injury_context().injury);
                    if is_regen_failed {
                        r.apply_to_with_stats(game, update_stats);
                    }
                }
            }
        }

        // Java: for each regeneration-failed result, check handlePumpUp (BB2025 Pump Up the Crowd).
        {
            let mechanic = crate::mechanic::state_mechanic_for(game.rules);
            let regen_ids: Vec<_> = self.regeneration_failed_results.iter()
                .map(|r| r.injury_context().clone())
                .collect();
            for ctx in &regen_ids {
                if mechanic.handle_pump_up(game, ctx) {
                    let _team_id = ctx.defender_id.as_deref().unwrap_or("");
                }
            }
        }


        // Java: an SI caused by an attacker whose position carries keywords the defender can get
        // even with joins gettingEvenResults (keywords per result in availableKeyWordsMap).
        use crate::step::bb2025::shared::step_apothecary as apo;
        for ctx in &final_contexts {
            let (Some(defender_id), Some(attacker_id)) = (ctx.defender_id.as_deref(), ctx.attacker_id.as_deref()) else { continue };
            if !ctx.injury.map(|s| s.is_si()).unwrap_or(false) {
                continue;
            }
            // From ENABLE_GETTING_EVEN_OPTION (upstream 484de8a27 / ee5cf6c52, 0909
            // StepApothecaryMultiple.java:474-475): `&& isOptionEnabled(game, ENABLE_GETTING_EVEN)`.
            if game.server_revision.is_on(ffb_model::model::server_revision::sw::ENABLE_GETTING_EVEN_OPTION)
                && !ffb_model::option::util_game_option::is_option_enabled(
                    game, ffb_model::option::game_option_id::ENABLE_GETTING_EVEN)
            {
                continue;
            }
            let keywords = apo::getting_even_keywords(game, attacker_id, defender_id);
            if !keywords.is_empty() {
                self.getting_even_results.push(defender_id.to_string());
                self.available_keywords_map.insert(defender_id.to_string(), keywords);
            }
        }
        // Java: a dead player gets no Getting Even; the first one per raising team that the team
        // can raise joins deadResults.
        let mut raising_teams: Vec<String> = Vec::new();
        for ctx in &final_contexts {
            let Some(defender_id) = ctx.defender_id.as_deref() else { continue };
            if ctx.injury.map(|s| s.base()) != Some(PS_RIP) {
                continue;
            }
            self.getting_even_results.retain(|id| !id.eq_ignore_ascii_case(defender_id));
            if let Some((raising_team_id, _)) = apo::raise_dead_positions(game, defender_id, ctx.attacker_id.as_deref()) {
                if !raising_teams.contains(&raising_team_id) {
                    self.dead_results.push(defender_id.to_string());
                    raising_teams.push(raising_team_id);
                }
            }
        }
        // Java: a single keyword needs no question -- push GETTING_EVEN for it right away.
        let mut out = StepOutcome::next();
        for defender_id in self.getting_even_results.clone() {
            let keywords = self.available_keywords_map.get(&defender_id).cloned().unwrap_or_default();
            if keywords.len() == 1 {
                out = out.push_seq(apo::getting_even_sequence(&defender_id, keywords[0]));
                self.getting_even_results.retain(|id| *id != defender_id);
            }
        }
        if self.dead_results.is_empty() {
            return self.check_getting_even(game, out);
        }
        // Java: a raising team with fewer than two positions needs no question (one: raised now).
        for defender_id in self.dead_results.clone() {
            let positions = Self::raise_positions_against(game, &defender_id);
            if positions.len() < 2 {
                self.dead_results.retain(|id| *id != defender_id);
                if positions.len() == 1 {
                    for ev in apo::raise_dead_player(game, &defender_id, &positions[0]) { out = out.with_event(ev); }
                }
            }
        }
        self.check_raise_dead(game, out)
    }

    /// Java `injuryMechanic.raisePositions(game.getOtherTeam(defender.getTeam()))`.
    fn raise_positions_against(game: &Game, defender_id: &str) -> Vec<ffb_model::model::roster_position::RosterPosition> {
        let raising_is_home = !game.team_home.has_player(defender_id);
        let raising_team = if raising_is_home { &game.team_home } else { &game.team_away };
        crate::step::util_server_injury::injury_mechanic_for(game.rules).raise_positions(raising_team, game.rules)
    }

    /// Java `checkGettingEven()`: NEXT_STEP when no keyword question is left, else the
    /// SELECT_KEYWORD dialog for the first remaining player (CONTINUE).
    fn check_getting_even(&mut self, game: &mut Game, out: StepOutcome) -> StepOutcome {
        let Some(defender_id) = self.getting_even_results.first().cloned() else { return out };
        let keywords = self.available_keywords_map.get(&defender_id).cloned().unwrap_or_default();
        let prompt = crate::step::bb2025::shared::step_apothecary::show_getting_even_dialog(game, &defender_id, &keywords);
        Self::waiting(out, prompt)
    }

    /// Java `checkRaiseDead()`: Getting Even when no position question is left, else the
    /// RAISE_DEAD SELECT_POSITION dialog for the first dead player's raising team (CONTINUE).
    fn check_raise_dead(&mut self, game: &mut Game, out: StepOutcome) -> StepOutcome {
        let Some(defender_id) = self.dead_results.first().cloned() else { return self.check_getting_even(game, out) };
        let raising_is_home = !game.team_home.has_player(&defender_id);
        let raising_team_id = if raising_is_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let positions = Self::raise_positions_against(game, &defender_id);
        let prompt = crate::step::bb2025::shared::step_apothecary::show_raise_dead_dialog(game, raising_team_id, &positions);
        Self::waiting(out, prompt)
    }

    /// `out` (its pushes and events kept) turned into a CONTINUE waiting on `prompt`.
    fn waiting(out: StepOutcome, prompt: ffb_model::prompts::AgentPrompt) -> StepOutcome {
        let mut waiting = StepOutcome::cont().with_prompt(prompt);
        waiting.pushes = out.pushes;
        waiting.events = out.events;
        waiting
    }

    /// The TurnData of the step's team (Java `getTurnData()`).
    fn turn_data<'a>(&self, game: &'a mut Game) -> &'a mut ffb_model::model::turn_data::TurnData {
        if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &mut game.turn_data_home } else { &mut game.turn_data_away }
    }

    /// Java `regenerationTypes(inducementSet)`: the Regeneration inducements with uses left, by
    /// InducementType priority (Mortuary Assistants 1, Plague Doctors -- which also count as an
    /// apothecary -- 2).
    fn regeneration_inducement_types(&self, game: &Game) -> Vec<String> {
        let td = if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &game.turn_data_home } else { &game.turn_data_away };
        let mut types: Vec<(i32, String)> = td.inducement_set.get_inducements().into_iter()
            .filter(|i| i.has_usage(ffb_model::inducement::usage::Usage::REGENERATION) && i.get_uses_left() > 0)
            .map(|i| (if i.has_usage(ffb_model::inducement::usage::Usage::APOTHECARY_JOURNEYMEN) { 2 } else { 1 }, i.type_id.clone()))
            .collect();
        types.sort();
        types.into_iter().map(|(_, t)| t).collect()
    }

    /// Java `regenerationReRollsAvailable(player)`: a Regeneration inducement use left, or a
    /// team re-roll the player may use.
    fn regeneration_re_rolls_available(&self, game: &Game, player_id: &str) -> bool {
        if !self.regeneration_inducement_types(game).is_empty() {
            return true;
        }
        // From REGENERATION_RE_ROLL_SOURCES (upstream 063cfd3bb, 0909
        // StepApothecaryMultiple.java:751-757): `findReRollOptions(.., REGENERATION, null)
        // .canActuallyReRoll()` -- a mascot, a team re-roll or a Thinking Man's Troll; 3.2.0
        // (:692-695): `isTeamReRollAvailable`.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES) {
            return crate::step::util_server_re_roll::find_re_roll_options(game, player_id, "REGENERATION")
                .can_actually_reroll();
        }
        game.player(player_id)
            .map(|p| crate::util::util_server_re_roll::UtilServerReRoll::is_team_re_roll_available(game, p))
            .unwrap_or(false)
    }

    /// The failed Regeneration of `player_id` re-rolled with the answered source: 0909
    /// `rerollRegen` (:326-338) spends it (`use_reroll` takes the command's source, the team re-roll
    /// when none is named) and rolls again; either way the result passes regeneration.
    fn re_roll_regeneration_with_source(&mut self, game: &mut Game, rng: &mut GameRng, player_id: &str, source: &str) {
        let do_roll = crate::step::util_server_re_roll::use_reroll(
            game, &ffb_model::enums::ReRollSource::new(source), player_id, rng);
        self.re_roll_regeneration(game, rng, player_id, do_roll);
    }

    /// Java bb2025 `regenerationHandled()` after the first regeneration pass: the failed
    /// regenerations that can still be re-rolled are asked about -- one player with an inducement
    /// gets DialogUseInducementParameter, one without gets the team re-roll offer
    /// (`askForReRollIfAvailable(player, REGENERATION, 4)`), several get
    /// DialogReRollRegenerationMultipleParameter. `None` when nothing is left to ask.
    fn ask_for_regeneration_re_rolls(&mut self, game: &mut Game) -> Option<StepOutcome> {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let fails: Vec<String> = self.injury_results.iter()
            .filter(|r| r.is_pre_regeneration())
            .filter_map(|r| r.injury_context().defender_id.clone())
            .filter(|pid| self.regeneration_re_rolls_available(game, pid))
            .collect();
        let team_id = self.team_id.clone().unwrap_or_default();
        let team_is_home = team_id == game.team_home.id;
        let opponent_asked = team_is_home != game.home_playing;
        let inducement = self.regeneration_inducement_types(game).into_iter().next();
        match fails.len() {
            0 => None,
            1 => {
                let pid = fails[0].clone();
                if let Some(inducement_type) = inducement {
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, DialogParameter::UseInducement(
                        ffb_model::dialog::dialog_use_inducement_parameter::DialogUseInducementParameter {
                            team_id: Some(team_id.clone()),
                            inducement_types: vec![Some(inducement_type.clone())],
                            cards: vec![],
                            player_id: Some(pid.clone()),
                        }), opponent_asked);
                    return Some(StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::RegenerationReRolls {
                        team_id, player_ids: vec![pid], inducement_type: Some(inducement_type),
                    }));
                }
                match crate::step::util_server_re_roll::ask_for_reroll_if_available_for(game, Some(&pid), "REGENERATION", 4, false) {
                    Some(mut prompt) => {
                        // Java StepApothecaryMultiple extends AbstractStep: no CLIENT_USE_SKILL arm,
                        // so only the team re-roll can answer (as in StepApothecary). From
                        // REGENERATION_RE_ROLL_SOURCES (upstream 0adeece84, 0909 :209-224) it has one.
                        if !game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES) {
                            if let ffb_model::prompts::AgentPrompt::ReRollOffer { re_roll_skill, .. } = &mut prompt {
                                *re_roll_skill = None;
                            }
                        }
                        self.regen_reroll_pending = Some(pid);
                        Some(StepOutcome::cont().with_prompt(prompt))
                    }
                    None => {
                        for r in self.injury_results.iter_mut() {
                            if r.injury_context().defender_id.as_deref() == Some(pid.as_str()) {
                                r.passed_regeneration();
                            }
                        }
                        None
                    }
                }
            }
            _ => {
                // From REGENERATION_RE_ROLL_SOURCES (upstream 063cfd3bb, 0909 :731-745): with no
                // Regeneration inducement each player's `findReRollOptions(.., REGENERATION, null)`
                // goes into the dialog, which is written in the 0909 form.
                let on_wire = game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES);
                let re_roll_options = if on_wire && inducement.is_none() {
                    fails.iter().map(|pid| crate::step::util_server_re_roll::find_re_roll_options(game, pid, "REGENERATION")).collect()
                } else {
                    vec![]
                };
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, DialogParameter::ReRollRegenerationMultiple(
                    ffb_model::dialog::dialog_re_roll_regeneration_multiple_parameter::DialogReRollRegenerationMultipleParameter {
                        player_ids: fails.clone(),
                        inducement_type: inducement.clone(),
                        re_roll_options,
                        re_roll_options_on_wire: on_wire,
                    }), opponent_asked);
                Some(StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::RegenerationReRolls {
                    team_id, player_ids: fails, inducement_type: inducement,
                }))
            }
        }
    }

    /// Java: the re-rolled Regeneration of `player_id` (CLIENT_USE_INDUCEMENT / CLIENT_USE_RE_ROLL):
    /// a success cures the casualty (the result leaves the list); either way it has passed
    /// regeneration.
    fn re_roll_regeneration(&mut self, game: &mut Game, rng: &mut GameRng, player_id: &str, do_roll: bool) {
        let Some(i) = self.injury_results.iter().position(|r| r.injury_context().defender_id.as_deref() == Some(player_id)) else { return };
        if do_roll {
            let state = self.injury_results[i].injury_context().injury.unwrap_or_default();
            if crate::step::util_server_injury::handle_regeneration_with_state(game, rng, player_id, state, true).0 {
                self.injury_results.remove(i);
                return;
            }
        }
        self.injury_results[i].passed_regeneration();
    }
}

impl Default for StepApothecaryMultiple {
    fn default() -> Self {
        Self {
            team_id: None,
            injury_results: Vec::new(),
            regeneration_failed_results: Vec::new(),
            getting_even_results: Vec::new(),
            dead_results: Vec::new(),
            available_keywords_map: HashMap::new(),
            acting_team: None,
            apos_used: 0,
            regeneration_done: false,
            regen_reroll_pending: None,
            post_regeneration_reported: false,
            regenerated_results: Vec::new(),
            knockout_reserve_players: Vec::new(),
        }
    }
}

impl Step for StepApothecaryMultiple {
    fn id(&self) -> StepId { StepId::ApothecaryMultiple }

    /// Java bb2025 `StepApothecaryMultiple.toJsonValue` (:742-755): INJURY_RESULTS_REGENERATION_FAILED
    /// only once the regeneration phase has run (Java's list is null before), INJURY_RESULTS,
    /// INJURY_RESULTS_DEAD, INJURY_RESULTS_GETTING_EVEN (arrays of InjuryResult JSON) and
    /// AVAILABLE_KEYWORDS_MAP (`{"<index in injuryResults>": [keyword names]}`).
    ///
    /// Rust holds the state differently: a regenerated result is moved to `regenerated_results`
    /// (Java keeps it in `injuryResults`), so it is written after `injury_results`; the dead and
    /// getting-even lists are defender ids, written as the `injury_results` entry of that defender;
    /// the keyword map is keyed by defender id, written under that entry's index.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        let index_of = |id: &str| self.injury_results.iter()
            .position(|r| r.injury_context().defender_id.as_deref() == Some(id));
        let by_ids = |ids: &[String]| Value::Array(ids.iter()
            .filter_map(|id| index_of(id).map(|i| self.injury_results[i].to_json_value(rules))).collect());
        if self.regeneration_done {
            obj.insert("injuryResultsRegenerationFailed".into(), Value::Array(
                self.regeneration_failed_results.iter().map(|r| r.to_json_value(rules)).collect()));
        }
        obj.insert("injuryResults".into(), Value::Array(self.injury_results.iter()
            .chain(self.regenerated_results.iter()).map(|r| r.to_json_value(rules)).collect()));
        obj.insert("injuryResultsDead".into(), by_ids(&self.dead_results));
        obj.insert("injuryResultsGettingEven".into(), by_ids(&self.getting_even_results));
        let mut keywords = serde_json::Map::new();
        for (id, kws) in &self.available_keywords_map {
            let key = index_of(id).map(|i| i.to_string()).unwrap_or_else(|| "-1".to_string());
            keywords.insert(key, Value::Array(kws.iter().map(|k| Value::from(k.get_name())).collect()));
        }
        obj.insert("availableKeywordsMap".into(), Value::Object(keywords));
    }

    /// m34: what the step holds outside Java's `toJsonValue`, for the fast-core bridge only
    /// (`DriverGameState::step_stack_unsaved_json`): the ACTING_TEAM parameter, the whole
    /// getting-even list (the JSON writes only the entries still in `injuryResults`) and the
    /// keyword map by defender id (sorted). No `init_unsaved_json`: a reload loses them as before.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        obj.insert("actingTeam".into(), self.acting_team.into());
        obj.insert("gettingEvenResults".into(),
            Value::Array(self.getting_even_results.iter().map(|id| Value::from(id.as_str())).collect()));
        let mut ids: Vec<&String> = self.available_keywords_map.keys().collect();
        ids.sort();
        let mut keywords = serde_json::Map::new();
        for id in ids {
            keywords.insert(id.clone(), Value::Array(self.available_keywords_map[id].iter().map(|k| Value::from(k.get_name())).collect()));
        }
        obj.insert("availableKeywordsByPlayer".into(), Value::Object(keywords));
    }

    /// Java bb2025 `StepApothecaryMultiple.initFrom` (:765-781): the inverse of `json_fields`. All
    /// results are read into `injury_results` (a regenerated one cannot be told apart, as in
    /// Java's single list); dead / getting-even results become their defender ids; keyword map
    /// keys (indexes into `injuryResults`) become that result's defender id.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let read = |key: &str| -> Vec<Box<InjuryResult>> {
            obj.get(key).and_then(serde_json::Value::as_array)
                .map(|a| a.iter().filter_map(|v| InjuryResult::from_json(rules, v)).map(Box::new).collect())
                .unwrap_or_default()
        };
        let ids = |results: Vec<Box<InjuryResult>>| -> Vec<String> {
            results.iter().filter_map(|r| r.injury_context().defender_id.clone()).collect()
        };
        self.regeneration_done = obj.get("injuryResultsRegenerationFailed").map(|v| !v.is_null()).unwrap_or(false);
        self.regeneration_failed_results = read("injuryResultsRegenerationFailed");
        self.injury_results = read("injuryResults");
        self.regenerated_results = Vec::new();
        self.dead_results = ids(read("injuryResultsDead"));
        self.getting_even_results = ids(read("injuryResultsGettingEven"));
        self.available_keywords_map = HashMap::new();
        if let Some(m) = obj.get("availableKeywordsMap").and_then(serde_json::Value::as_object) {
            for (k, v) in m {
                let id = k.parse::<usize>().ok()
                    .and_then(|i| self.injury_results.get(i))
                    .and_then(|r| r.injury_context().defender_id.clone());
                if let Some(id) = id {
                    let kws = v.as_array().map(|a| a.iter().filter_map(|s| s.as_str())
                        .map(Keyword::for_name).collect()).unwrap_or_default();
                    self.available_keywords_map.insert(id, kws);
                }
            }
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // A declined apothecary-choice dialog (the agents' answer) keeps the original injury.
            Action::UseApothecary { player_id, use_apothecary: false, .. }
                if self.injury_results.iter().any(|r| r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryChoice
                    && r.injury_context().defender_id.as_deref() == Some(player_id.as_str())) =>
            {
                for r in &mut self.injury_results {
                    if r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryChoice
                        && r.injury_context().defender_id.as_deref() == Some(player_id.as_str())
                    {
                        r.injury_context_mut().apothecary_status = ApothecaryStatus::ResultChoice;
                    }
                }
            }
            Action::UseApothecary { player_id, use_apothecary, .. } => {
                // Java CLIENT_USE_APOTHECARY: the named casualty uses an apothecary (when one is left:
                // useApo) or not; every other casualty still waiting is asked again (DO_REQUEST).
                let remaining = self.remaining_apos(game);
                let team_home = self.team_id.as_deref() == Some(game.team_home.id.as_str());
                let mut used = false;
                for r in &mut self.injury_results {
                    if r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryUse
                        && r.injury_context().defender_id.as_deref() == Some(player_id.as_str())
                        && !used
                    {
                        let new_status = if *use_apothecary && remaining > 0 {
                            used = true;
                            ApothecaryStatus::UseApothecary
                        } else {
                            ApothecaryStatus::DoNotUseApothecary
                        };
                        r.injury_context_mut().apothecary_status = new_status;
                    }
                }
                if used {
                    let td = if team_home { &mut game.turn_data_home } else { &mut game.turn_data_away };
                    td.use_apothecary(ffb_model::enums::ApothecaryType::Team);
                    self.apos_used += 1;
                }
                if Self::pastries_on(game) {
                    // From BRETONNIAN_PASTRIES (u14head :329): `resetUnansweredOffers(null)`, which
                    // also puts a pastries offer back (WAIT_FOR_PASTRIES_USE -> NO_APOTHECARY).
                    self.reset_unanswered_offers(None);
                } else {
                    for r in &mut self.injury_results {
                        if r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryUse {
                            r.injury_context_mut().apothecary_status = ApothecaryStatus::DoRequest;
                        }
                    }
                }
            }
            // Java CLIENT_APOTHECARY_CHOICE: the chosen state and serious injury (RESULT_CHOICE).
            Action::ApothecaryChoice { player_state, serious_injury, player_id } => {
                // Java's SeriousInjury name from the GUI (DialogApothecaryChoiceHandler :49-53),
                // or the Rust variant name the parity agents send.
                let si: Option<ffb_model::enums::SeriousInjuryKind> = serious_injury.as_deref()
                    .and_then(|s| crate::mechanic::state_mechanic::serious_injury_from_display_name(s)
                        .or_else(|| serde_json::from_str(&format!("\"{s}\"")).ok()));
                // Java :197-202: that player's injury waiting for the choice.
                if let Some(r) = self.injury_results.iter_mut()
                    .find(|r| r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryChoice
                        && player_id.as_ref().is_none_or(|p| r.injury_context().defender_id.as_ref() == Some(p)))
                {
                    let ctx = r.injury_context_mut();
                    ctx.injury = Some(PlayerState::new(*player_state));
                    ctx.serious_injury = si;
                    ctx.apothecary_status = ApothecaryStatus::ResultChoice;
                }
            }
            Action::Acknowledge => {
                // Java: CLIENT_USE_APOTHECARIES → all WAIT_FOR_APOTHECARY_USE → DO_NOT_USE_APOTHECARY.
                for r in &mut self.injury_results {
                    if r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryUse {
                        r.injury_context_mut().apothecary_status = ApothecaryStatus::DoNotUseApothecary;
                    }
                }
                // From BRETONNIAN_PASTRIES (u14head :287-290): the pastries offered on their own are
                // declined too.
                if Self::pastries_on(game) {
                    for r in &mut self.injury_results {
                        if r.injury_context().apothecary_status == ApothecaryStatus::WaitForPastriesUse {
                            crate::util::knockout_reserve_service::decline(r);
                        }
                    }
                }
            }
            // Java CLIENT_USE_RE_ROLL (REGENERATION): an accepted team re-roll is spent and the
            // Regeneration rolled again; either way the player has passed regeneration.
            //
            // 3.2.0 (:168-193) re-rolls only for `getReRollSource() == TEAM_RE_ROLL` and spends
            // `ReRollSources.TEAM_RE_ROLL` itself; any other source just passes. Rust spent the
            // command's source (`use_reroll` takes it), e.g. a Mascot, which 3.2.0 never does: fixed
            // for the base here. From REGENERATION_RE_ROLL_SOURCES (upstream 0adeece84, 0909
            // :174-187, rerollRegen :326-338) the answered source is spent, whatever it is.
            Action::UseReRoll { use_reroll } => {
                if let Some(pid) = self.regen_reroll_pending.take() {
                    if *use_reroll && game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES) {
                        self.re_roll_regeneration_with_source(game, rng, &pid, "TRR");
                    } else {
                        let team_source = game.command_re_roll_source.take()
                            .is_none_or(|s| s.name == "TRR" || s.name == "Team ReRoll");
                        let do_roll = *use_reroll && team_source
                            && crate::step::util_server_re_roll::use_reroll(game, &ffb_model::enums::ReRollSource::new("TRR"), &pid, rng);
                        self.re_roll_regeneration(game, rng, &pid, do_roll);
                    }
                }
            }
            // From REGENERATION_RE_ROLL_SOURCES (upstream a2a84ca4d, 0909 :189-205):
            // CLIENT_USE_RE_ROLL_FOR_TARGET(REGENERATION) re-rolls the named player's failed
            // Regeneration with the named source; no target or no source declines every open one.
            Action::UseReRollForTarget { re_rolled_action, re_roll_source, target_id }
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES)
                    && re_rolled_action.as_deref().is_some_and(|a| a.eq_ignore_ascii_case("REGENERATION")
                        || a.eq_ignore_ascii_case("Regeneration")) =>
            {
                match (target_id, re_roll_source) {
                    (Some(target), Some(source)) => {
                        if self.injury_results.iter().any(|r| r.injury_context().defender_id.as_deref() == Some(target.as_str())) {
                            self.regen_reroll_pending = None;
                            self.re_roll_regeneration_with_source(game, rng, target, source);
                        }
                    }
                    _ => {
                        self.regen_reroll_pending = None;
                        for r in self.injury_results.iter_mut() {
                            r.passed_regeneration();
                        }
                    }
                }
            }
            // From REGENERATION_RE_ROLL_SOURCES (upstream 0adeece84, 0909 :209-224): CLIENT_USE_SKILL
            // for a canRerollSingleDieOncePerPeriod skill (Thinking Man's Troll) of a player whose
            // Regeneration failed: used, it re-rolls with `skill.getRerollSource(SINGLE_DIE)`; either
            // way the result passes regeneration.
            Action::UseSkill { skill_id, use_skill }
                if self.regen_reroll_pending.is_some()
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES)
                    && skill_id.properties_for(game.rules).contains(
                        &ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) =>
            {
                let pid = self.regen_reroll_pending.take().unwrap_or_default();
                if *use_skill {
                    self.re_roll_regeneration_with_source(game, rng, &pid, &format!("{:?}", skill_id));
                } else {
                    self.re_roll_regeneration(game, rng, &pid, false);
                }
            }
            // From BRETONNIAN_PASTRIES (u14head :125-134): a KNOCKOUT_RESERVE inducement answers
            // the pastries offered in the apothecaries dialog for that player: the other offers are
            // put back, the pastries rolled, and the step executed again. Any other use of it is
            // left unhandled.
            Action::UseInducement { inducement_type: Some(t), player_ids, .. }
                if Self::pastries_on(game)
                    && crate::util::knockout_reserve_service::has_usage(game, t, ffb_model::inducement::usage::Usage::KNOCKOUT_RESERVE) =>
            {
                let answered = self.knockout_reserve_offered_for(game, player_ids).filter(|&i| {
                    let injured = self.injury_results[i].injury_context().defender_id.clone().unwrap_or_default();
                    crate::util::knockout_reserve_service::is_answer(game, Some(t), player_ids, &injured)
                });
                let Some(i) = answered else { return self.unhandled(game) };
                self.reset_unanswered_offers(Some(i));
                self.handle_knockout_reserve(game, rng, i, Some(t));
            }
            // From BRETONNIAN_PASTRIES (u14head :124, :135, :146): the regeneration answer takes no
            // inducement or a REGENERATION one; any other is left unhandled.
            Action::UseInducement { inducement_type: Some(t), .. }
                if Self::pastries_on(game)
                    && !crate::util::knockout_reserve_service::has_usage(game, t, ffb_model::inducement::usage::Usage::REGENERATION) =>
            {
                return self.unhandled(game);
            }
            // Java CLIENT_USE_INDUCEMENT: the chosen player's Regeneration is re-rolled with the
            // inducement (a Plague Doctor also counts as an apothecary used) or, without one, a
            // team re-roll; no player declines every open re-roll.
            Action::UseInducement { inducement_type, player_ids, .. } => {
                match player_ids.first() {
                    Some(pid) if self.injury_results.iter().any(|r| r.injury_context().defender_id.as_deref() == Some(pid.as_str())) => {
                        let pid = pid.clone();
                        let do_roll = match inducement_type {
                            Some(t) => {
                                let used = self.turn_data(game).inducement_set.use_one_of(t);
                                if used {
                                    let journeymen = self.turn_data(game).inducement_set.get(t)
                                        .map(|i| i.has_usage(ffb_model::inducement::usage::Usage::APOTHECARY_JOURNEYMEN))
                                        .unwrap_or(false);
                                    let player_home = game.team_home.has_player(&pid);
                                    if journeymen {
                                        let td = if player_home { &mut game.turn_data_home } else { &mut game.turn_data_away };
                                        td.use_apothecary(ffb_model::enums::ApothecaryType::Plague);
                                    }
                                    let team_id = if player_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
                                    game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(team_id, t.clone(), 1));
                                }
                                used
                            }
                            None => crate::step::util_server_re_roll::use_reroll(game, &ffb_model::enums::ReRollSource::new("TRR"), &pid, rng),
                        };
                        self.re_roll_regeneration(game, rng, &pid, do_roll);
                    }
                    _ => {
                        for r in self.injury_results.iter_mut() {
                            r.passed_regeneration();
                        }
                    }
                }
            }
            // Java CLIENT_KEYWORD_SELECTION: hideDialog, one GETTING_EVEN per chosen keyword
            // (pushed in reverse), then the next Getting Even question or NEXT_STEP.
            Action::KeywordSelection { player_id, keywords }
                if self.getting_even_results.first() == Some(player_id) =>
            {
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                let mut out = StepOutcome::next();
                for keyword in keywords.iter().rev() {
                    out = out.push_seq(crate::step::bb2025::shared::step_apothecary::getting_even_sequence(player_id, Keyword::for_name_at(keyword, game.server_revision)));
                }
                self.getting_even_results.remove(0);
                return self.check_getting_even(game, out);
            }
            // Java CLIENT_POSITION_SELECTION: hideDialog, raise the first dead player as the chosen
            // position, then the next Raise Dead question (or Getting Even).
            Action::PositionSelection { positions, .. } if !self.dead_results.is_empty() => {
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                let defender_id = self.dead_results.remove(0);
                let mut out = StepOutcome::next();
                if let Some(position_id) = positions.first() {
                    for ev in crate::step::bb2025::shared::step_apothecary::raise_dead_player_as(game, &defender_id, position_id) {
                        out = out.with_event(ev);
                    }
                }
                return self.check_raise_dead(game, out);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ActingTeam(v) => {
                self.acting_team = Some(*v);
                true
            }
            StepParameter::InjuryResult(r) => {
                // Java: only add if defender belongs to teamId.
                // team_id may not be resolved yet; filtering is deferred to execute_step.
                self.injury_results.push(r.clone());
                true
            }
            _ => false,
        }
    }

    /// Java `injuryResults` holds the published objects by reference (as the bb2020 class).
    fn held_injury_results_mut(&mut self) -> Vec<&mut InjuryResult> {
        self.injury_results.iter_mut().map(|r| r.as_mut()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{ApothecaryMode, ApothecaryStatus, Rules};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn make_injury(defender_id: &str, apo_mode: ApothecaryMode, status: ApothecaryStatus) -> Box<InjuryResult> {
        let mut ir = Box::new(InjuryResult::new(apo_mode));
        ir.injury_context_mut().defender_id = Some(defender_id.to_string());
        ir.injury_context_mut().apothecary_status = status;
        ir
    }

    /// R7.3 (the cert20 census never saw `apothecaryChoice`). Java rollApothecary (:565-602): a
    /// KO'd or badly hurt defender gets no second roll; the injury becomes STUNNED for a KO whose
    /// injury type `canApoKoIntoStun`, else RESERVE, the serious injury is cleared, and
    /// ReportApothecaryChoice(defender, that state, null) is added.
    #[test]
    fn a_knocked_out_or_badly_hurt_defender_is_cured_without_a_choice() {
        use ffb_model::report::report_apothecary_choice::ReportApothecaryChoice;
        let cure = |state: u32, injury_type: &str| {
            let mut game = make_game();
            let mut result = make_injury("a1", ApothecaryMode::Defender, ApothecaryStatus::DoRequest);
            result.injury_context_mut().injury = Some(PlayerState::new(state));
            result.injury_context_mut().injury_type_name = Some(injury_type.to_string());
            let mut events = Vec::new();
            let prompt = roll_apothecary_for_injury(&mut result, &mut GameRng::new(1), &mut game, &mut events);
            assert!(prompt.is_none(), "no choice to make");
            let report = game.report_list.get_reports().iter()
                .find_map(|r| (r.as_ref() as &dyn std::any::Any).downcast_ref::<ReportApothecaryChoice>())
                .map(|r| (r.player_id.clone(), r.player_state.base(), r.serious_injury.clone()))
                .expect("ReportApothecaryChoice");
            (result.injury_context().injury.map(|s| s.base()), report)
        };
        let (state, report) = cure(PS_KNOCKED_OUT, "InjuryTypeBlock");
        assert_eq!(state, Some(PS_STUNNED));
        assert_eq!(report, ("a1".to_string(), PS_STUNNED, None));
        assert_eq!(cure(PS_KNOCKED_OUT, "InjuryTypeCrowdPush").0, Some(PS_RESERVE));
        assert_eq!(cure(PS_BADLY_HURT, "InjuryTypeBlock").0, Some(PS_RESERVE));
    }

    /// Java StepApothecaryMultiple :197-202: CLIENT_APOTHECARY_CHOICE sets that player's injury
    /// to the chosen state and serious injury. The GUI sends Java's SeriousInjury name
    /// (DialogApothecaryChoiceHandler :49-53), "Seriously Hurt (MNG)".
    #[test]
    fn the_apothecary_choice_takes_the_java_serious_injury_name() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "home_03".into(), name: "home_03".into(), nr: 3, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("home_03", FieldCoordinate::new(5, 7));
        game.field_model.set_player_state("home_03", PlayerState::new(PS_STANDING));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        let mut ir = make_injury("home_03", ApothecaryMode::Defender, ApothecaryStatus::WaitForApothecaryChoice);
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
        step.injury_results.push(ir);
        let action = Action::ApothecaryChoice {
            player_state: PS_SERIOUS_INJURY,
            serious_injury: Some("Seriously Hurt (MNG)".into()),
            player_id: Some("home_03".into()),
        };
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(game.game_result.home.player_result("home_03").and_then(|r| r.serious_injury),
            Some(ffb_model::enums::SeriousInjuryKind::SeriouslyHurt));
    }

    #[test]
    fn acting_team_resolution_applies_attacker_ko() {
        // dark_elf bb2020 seed 53 i=8: the driver constructed this step with
        // new(String::new()), pre-setting team_id to Some("") — the acting-team → team-id
        // resolution (Java: init from ACTING_TEAM) is guarded on team_id.is_none() and never
        // ran, so the retain filter compared "" against real team ids and dropped the
        // multiple-block attacker's KO. Default-constructed (team_id None) + ActingTeam(true)
        // must resolve to the acting team and apply the KO.
        use ffb_model::enums::{PlayerState, PS_KNOCKED_OUT, PS_PRONE, PS_STANDING};
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "home_02".into(), name: "home_02".into(), nr: 2,
            position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.home_playing = true;
        game.field_model.set_player_coordinate("home_02", FieldCoordinate::new(12, 6));
        game.field_model.set_player_state("home_02", PlayerState::new(PS_PRONE));
        let _ = PS_STANDING;
        let mut step = StepApothecaryMultiple::default();
        step.set_parameter(&StepParameter::ActingTeam(true));
        let mut ir = make_injury("home_02", ApothecaryMode::Attacker, ApothecaryStatus::NoApothecary);
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_KNOCKED_OUT));
        step.set_parameter(&StepParameter::InjuryResult(ir));
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.team_id.as_deref(), Some("home"),
            "ActingTeam(true) with home acting must resolve team_id to the home team");
        let state = game.field_model.player_state("home_02").expect("state");
        assert_eq!(state.base(), PS_KNOCKED_OUT,
            "the acting-team apothecary step must apply the attacker's KO");
    }

    /// Java bb2025 StepApothecaryMultiple: regenerationHandled reports every result pre-regen
    /// (skipInjuryParts CAS), then executeStep reports the regeneration-failed ones again with
    /// EVERYTHING_BUT_CAS — for two targets: CAS, CAS, EVERYTHING_BUT_CAS, EVERYTHING_BUT_CAS
    /// (Grim Ironjaw's Multiple Block, dwarf vs slann_fumbbl bb2025 seed 1).
    #[test]
    fn bb2025_reports_each_injury_pre_and_post_regeneration() {
        use ffb_model::enums::{PlayerState, PS_PRONE, PS_STANDING};
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        for id in ["away_04", "away_05"] {
            game.team_away.players.push(ffb_model::model::player::Player {
                id: id.into(), name: id.into(), nr: 4, position_id: "lineman".into(),
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
                ..Default::default()
            });
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(12, 6));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
        }
        game.home_playing = true;
        let mut step = StepApothecaryMultiple::default();
        step.set_parameter(&StepParameter::ActingTeam(false));
        for id in ["away_05", "away_04"] {
            let mut ir = make_injury(id, ApothecaryMode::Defender, ApothecaryStatus::NoApothecary);
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_PRONE));
            step.set_parameter(&StepParameter::InjuryResult(ir));
        }
        step.start(&mut game, &mut GameRng::new(0));
        let skips: Vec<String> = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::INJURY)
            .filter_map(|r| r.to_json())
            .map(|j| j["skipInjuryParts"].as_str().unwrap_or("").to_string())
            .collect();
        assert_eq!(skips, vec!["CAS", "CAS", "EVERYTHING_BUT_CAS", "EVERYTHING_BUT_CAS"]);
    }

    #[test]
    fn start_no_injuries_returns_next_step() {
        let mut game = make_game();
        let mut step = StepApothecaryMultiple::new("home_lineman".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn default_no_injuries_returns_next_step() {
        let mut game = make_game();
        let mut step = StepApothecaryMultiple::default();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn new_stores_team_id() {
        let step = StepApothecaryMultiple::new("team_x".into());
        assert_eq!(step.team_id.as_deref(), Some("team_x"));
    }

    #[test]
    fn set_acting_team_accepted() {
        let mut step = StepApothecaryMultiple::default();
        assert!(step.set_parameter(&StepParameter::ActingTeam(true)));
        assert_eq!(step.acting_team, Some(true));
    }

    #[test]
    fn set_injury_result_accepted() {
        let mut step = StepApothecaryMultiple::default();
        let ir = Box::new(InjuryResult::new(ApothecaryMode::HitPlayer));
        assert!(step.set_parameter(&StepParameter::InjuryResult(ir)));
        assert_eq!(step.injury_results.len(), 1);
    }

    #[test]
    fn handle_command_no_injuries_returns_next_step() {
        let mut game = make_game();
        let mut step = StepApothecaryMultiple::new("team".into());
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn team_id_resolved_from_acting_team_true() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepApothecaryMultiple::default();
        step.acting_team = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.team_id.as_deref(), Some("home"));
    }

    #[test]
    fn team_id_resolved_from_acting_team_false() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepApothecaryMultiple::default();
        step.acting_team = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.team_id.as_deref(), Some("away"));
    }

    #[test]
    fn start_injury_no_defender_filters_out() {
        // Injury with no defender_id: filtered out.
        let mut game = make_game();
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        let mut ir = Box::new(InjuryResult::new(ApothecaryMode::HitPlayer));
        ir.injury_context_mut().apothecary_status = ApothecaryStatus::NoApothecary;
        step.injury_results.push(ir);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_apothecary_injury_applied_then_next_step() {
        let mut game = make_game();
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;
        let player = Player {
            id: "home_1".into(), nr: 1, name: "p1".into(),
            position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("home_1", FieldCoordinate::new(5, 7));

        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        step.injury_results.push(make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::NoApothecary));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.injury_results.is_empty());
    }

    /// 3.2.0 StepApothecaryMultiple :454-460 `injuryResult.applyTo(this, false)`: an applied
    /// multi-block injury records no statistics (no suffered counter, no blood spot); 0909 :457-461
    /// (upstream 55ffd9303, switch APOTHECARY_MULTIPLE_UPDATES_STATS) passes true, so
    /// InjuryResult.applyTo records them.
    #[test]
    fn an_applied_injury_updates_the_stats_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, recorded) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "home_1".into(), nr: 1, name: "p1".into(), position_id: "lineman".into(),
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
            });
            game.field_model.set_player_coordinate("home_1", FieldCoordinate::new(5, 7));
            let mut step = StepApothecaryMultiple::default();
            step.team_id = Some("home".to_string());
            let mut ir = make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::NoApothecary);
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_KNOCKED_OUT));
            ir.injury_context_mut().suffered_injury = Some(PlayerState::new(PS_KNOCKED_OUT));
            step.injury_results.push(ir);
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(!game.field_model.bloodspots.is_empty(), recorded, "{rev:?}");
        }
    }

    /// Upstream 484de8a27 / ee5cf6c52 (0909 StepApothecaryMultiple.java:474-475): an SI joins
    /// gettingEvenResults only with `isOptionEnabled(ENABLE_GETTING_EVEN)` (factory default true).
    #[test]
    fn a_disabled_getting_even_option_collects_nothing_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let run = |rev: ServerRevision, enabled: Option<&str>| {
            let mut game = make_game();
            game.server_revision = rev;
            if let Some(v) = enabled {
                game.options.set(ffb_model::option::game_option_id::ENABLE_GETTING_EVEN, v);
            }
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "home_1".into(), nr: 1, name: "p1".into(), position_id: "lineman".into(),
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
            });
            game.team_away.players.push(ffb_model::model::player::Player {
                id: "a1".into(), nr: 1, keywords: vec!["goblin".into()], ..Default::default()
            });
            game.field_model.set_player_coordinate("home_1", FieldCoordinate::new(5, 7));
            let mut step = StepApothecaryMultiple::default();
            step.team_id = Some("home".to_string());
            let mut ir = make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::NoApothecary);
            ir.injury_context_mut().attacker_id = Some("a1".into());
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
            ir.injury_context_mut().suffered_injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
            step.injury_results.push(ir);
            // One keyword: GETTING_EVEN is pushed right away (the result leaves the list).
            let out = step.start(&mut game, &mut GameRng::new(0));
            !step.getting_even_results.is_empty()
                || out.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven)
        };
        let at0909 = || ServerRevision::at("0909").unwrap();
        assert!(run(ServerRevision::base(), Some("false")), "3.2.0 reads no option");
        assert!(run(at0909(), None), "0909: the factory default is true");
        assert!(!run(at0909(), Some("false")), "0909: disabled, no Getting Even");
    }

    #[test]
    fn acknowledge_clears_wait_for_apo_use() {
        let mut game = make_game();
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        step.injury_results.push(
            make_injury("unknown", ApothecaryMode::HitPlayer, ApothecaryStatus::WaitForApothecaryUse)
        );
        step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        for r in &step.injury_results {
            assert_ne!(r.injury_context().apothecary_status, ApothecaryStatus::WaitForApothecaryUse);
        }
    }

    #[test]
    fn injuries_for_other_team_filtered_out() {
        let mut game = make_game();
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;
        let away_player = Player {
            id: "away_1".into(), nr: 1, name: "p1".into(),
            position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_away.players.push(away_player);

        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string()); // home team only
        step.injury_results.push(
            make_injury("away_1", ApothecaryMode::HitPlayer, ApothecaryStatus::NoApothecary)
        );

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepApothecaryMultiple::default();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn double_attacker_down_resets_state_to_prone_not_reserve() {
        // Java StepApothecaryMultiple (bb2025), doubleAttackerDown branch:
        //   game.getFieldModel().setPlayerState(player, playerState.changeBase(PlayerState.PRONE));
        // (the bb2020 sibling uses PlayerState.RESERVE here instead — bb2025 differs).
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;

        let mut game = make_game();
        let player = Player {
            id: "home_1".into(), nr: 1, name: "p1".into(),
            position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate("home_1", FieldCoordinate::new(5, 7));
        game.field_model.set_player_state("home_1", PlayerState::new(PS_STUNNED));

        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        // Two injury results for the same defender, with a status untouched by the
        // DoRequest/UseApothecary phases so both survive the apply/retain step.
        step.injury_results.push(make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::WaitForApothecaryUse));
        step.injury_results.push(make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::WaitForApothecaryUse));
        // The regeneration phase has run (re-execution after a coach's answer).
        step.regeneration_done = true;
        // Non-empty regeneration_failed_results to enable the doubleAttackerDown branch
        // and skip the phase-1 regeneration filtering.
        step.regeneration_failed_results.push(
            make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::ResultChoice)
        );

        step.start(&mut game, &mut GameRng::new(0));

        let final_state = game.field_model.player_state("home_1").expect("player state set");
        assert_eq!(final_state.base(), PS_PRONE, "bb2025 double-attacker-down must reset to PRONE, not RESERVE");
    }

    /// Java DO_REQUEST group: a casualty the team could patch up is put to the coach in one
    /// DialogUseApothecariesParameter; declining them all (CLIENT_USE_APOTHECARIES) applies it.
    #[test]
    fn multi_block_casualties_ask_for_the_apothecary() {
        use ffb_model::enums::{PlayerState, PS_STANDING, PS_SERIOUS_INJURY};
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "home_03".into(), name: "home_03".into(), nr: 3, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        game.team_home.apothecaries = 1;
        game.turn_data_home.apothecaries = 1;
        game.field_model.set_player_coordinate("home_03", FieldCoordinate::new(5, 7));
        game.field_model.set_player_state("home_03", PlayerState::new(PS_STANDING));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        let mut ir = make_injury("home_03", ApothecaryMode::Defender, ApothecaryStatus::DoRequest);
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
        step.injury_results.push(ir);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::UseApothecaries { ref player_ids, .. })
            if player_ids == &vec!["home_03".to_string()]), "{:?}", out.prompt);
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecaries(_))));
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_data_home.apothecaries, 1, "declined: none used");
        assert_eq!(game.field_model.player_state("home_03").unwrap().base(), PS_SERIOUS_INJURY);
    }

    /// Home players "ko1" / "ko2" (standing, the away team acting) knocked out, the home team
    /// holding `pastries` Bretonnian Pastries and `apos` apothecaries; every injury starts with
    /// `status` (DO_REQUEST for an apothecary offer, NO_APOTHECARY otherwise).
    fn knock_outs_with_pastries(players: &[&str], pastries: i32, apos: i32, status: ApothecaryStatus)
        -> (Game, StepApothecaryMultiple) {
        use ffb_model::enums::{PlayerState, PS_KNOCKED_OUT, PS_STANDING};
        use ffb_model::inducement::{inducement::Inducement, usage::Usage};
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::newest();
        game.home_playing = false;
        game.turn_data_home.apothecaries = apos;
        game.team_home.apothecaries = apos;
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("bretonnianPastries", pastries, vec![Usage::KNOCKOUT_RESERVE]));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        for (n, id) in players.iter().enumerate() {
            if !game.team_home.has_player(id) {
                game.team_home.players.push(ffb_model::model::player::Player {
                    id: (*id).into(), name: (*id).into(), nr: n as i32 + 1, position_id: "lineman".into(),
                    movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
                    ..Default::default()
                });
                game.field_model.set_player_coordinate(id, FieldCoordinate::new(5 + n as i32, 7));
                game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
            }
            let mut ir = make_injury(id, ApothecaryMode::Defender, status);
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_KNOCKED_OUT));
            step.injury_results.push(ir);
        }
        (game, step)
    }

    fn pastries_rolls(rolls: &[i32]) -> GameRng {
        let mut rng = GameRng::new(0);
        rolls.iter().for_each(|d| rng.add_test_roll(ffb_model::util::rng::GENERAL_DICE_CATEGORY, *d));
        rng
    }

    fn use_pastries_for(player: &str) -> Action {
        Action::UseInducement { inducement_type: Some("bretonnianPastries".into()), card_id: None, player_ids: vec![player.into()] }
    }

    fn apothecaries_dialog(game: &Game) -> Vec<serde_json::Value> {
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecaries(d)) => d.injury_descriptions.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// §U1.5 BRETONNIAN_PASTRIES: u14head StepApothecaryMultiple.java:494-519 +
    /// addKnockoutReserveOffers :354-368: knocked out players without an apothecary offer get the
    /// pastries on their own in the apothecaries dialog (no apothecary types, the inducement,
    /// WAIT_FOR_PASTRIES_USE). 3.2.0 applies the knock outs.
    #[test]
    fn knock_outs_without_apothecary_are_offered_the_pastries_from_the_switch_on() {
        use ffb_model::enums::PS_KNOCKED_OUT;
        let (mut game, mut step) = knock_outs_with_pastries(&["ko1", "ko2"], 1, 0, ApothecaryStatus::NoApothecary);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        assert_eq!(step.start(&mut game, &mut GameRng::new(0)).action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("ko1").unwrap().base(), PS_KNOCKED_OUT);

        let (mut game, mut step) = knock_outs_with_pastries(&["ko1", "ko2"], 1, 0, ApothecaryStatus::NoApothecary);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::UseApothecaries { ref player_ids, .. })
            if player_ids == &vec!["ko1".to_string(), "ko2".to_string()]), "{:?}", out.prompt);
        let descriptions = apothecaries_dialog(&game);
        assert_eq!(descriptions.len(), 2);
        for d in &descriptions {
            assert_eq!(d["inducementType"], "bretonnianPastries");
            assert_eq!(d["apothecaryTypes"], serde_json::json!([]));
        }
        assert!(step.injury_results.iter().all(|r| r.injury_context().apothecary_status == ApothecaryStatus::WaitForPastriesUse));
    }

    /// u14head :468-498: a knocked out player the coach is asked about an apothecary for gets the
    /// pastries in the same description; a NO_APOTHECARY knock out is added on its own.
    #[test]
    fn the_apothecary_offer_carries_the_pastries_for_a_knock_out() {
        let (mut game, mut step) = knock_outs_with_pastries(&["ko1", "ko2"], 1, 1, ApothecaryStatus::DoRequest);
        step.injury_results[1].injury_context_mut().apothecary_status = ApothecaryStatus::NoApothecary;
        step.start(&mut game, &mut GameRng::new(0));
        let descriptions = apothecaries_dialog(&game);
        assert_eq!(descriptions.len(), 2, "{descriptions:?}");
        assert_eq!(descriptions[0]["playerId"], "ko1");
        assert_ne!(descriptions[0]["apothecaryTypes"], serde_json::json!([]));
        assert_eq!(descriptions[0]["inducementType"], "bretonnianPastries");
        assert_eq!(descriptions[1]["playerId"], "ko2");
        assert_eq!(descriptions[1]["apothecaryTypes"], serde_json::json!([]));
        assert_eq!(step.injury_results[0].injury_context().apothecary_status, ApothecaryStatus::WaitForApothecaryUse);
        assert_eq!(step.injury_results[1].injury_context().apothecary_status, ApothecaryStatus::WaitForPastriesUse);
    }

    /// u14head :125-134 + handleKnockoutReserve :424-432 + KnockoutReserveService.use: the
    /// pastries for one player are rolled (2+: Reserves), the other offer is put back and made
    /// again while pastries are left; a CLIENT_USE_APOTHECARIES then declines it (:287-290) and
    /// the knock out is applied.
    #[test]
    fn used_pastries_put_one_player_in_reserves_and_the_other_is_asked_again() {
        use ffb_model::enums::PS_KNOCKED_OUT;
        let (mut game, mut step) = knock_outs_with_pastries(&["ko1", "ko2"], 2, 0, ApothecaryStatus::NoApothecary);
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&use_pastries_for("ko1"), &mut game, &mut pastries_rolls(&[2]));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::BRETONNIAN_PASTRIES_ROLL));
        assert_eq!(step.injury_results[0].injury_context().apothecary_status, ApothecaryStatus::UsePastries);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::UseApothecaries { ref player_ids, .. })
            if player_ids == &vec!["ko2".to_string()]), "{:?}", out.prompt);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("ko1").unwrap().base(), PS_RESERVE);
        assert_eq!(game.field_model.player_state("ko2").unwrap().base(), PS_KNOCKED_OUT);
        assert_eq!(game.turn_data_home.inducement_set.get("bretonnianPastries").unwrap().get_uses(), 1);
    }

    /// KnockoutReserveService.use :111-130 + resetOffer: a failed roll resets the offer, so the
    /// player is asked again while pastries are left; with none left the knock out is applied.
    #[test]
    fn a_failed_pastries_roll_asks_again_while_any_are_left() {
        use ffb_model::enums::PS_KNOCKED_OUT;
        let (mut game, mut step) = knock_outs_with_pastries(&["ko1"], 2, 0, ApothecaryStatus::NoApothecary);
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&use_pastries_for("ko1"), &mut game, &mut pastries_rolls(&[1]));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(step.injury_results[0].injury_context().apothecary_status, ApothecaryStatus::WaitForPastriesUse);
        let out = step.handle_command(&use_pastries_for("ko1"), &mut game, &mut pastries_rolls(&[1]));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("ko1").unwrap().base(), PS_KNOCKED_OUT);
    }

    /// u14head knockoutReserveOfferedFor :393-412: pastries for a player they were not offered to
    /// are left unhandled; the dialog stays.
    #[test]
    fn pastries_for_a_player_not_offered_them_are_unhandled() {
        let (mut game, mut step) = knock_outs_with_pastries(&["ko1"], 1, 0, ApothecaryStatus::NoApothecary);
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&use_pastries_for("ko9"), &mut game, &mut pastries_rolls(&[6]));
        assert_eq!(out.action, StepAction::Continue);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::BRETONNIAN_PASTRIES_ROLL));
        assert_eq!(step.injury_results[0].injury_context().apothecary_status, ApothecaryStatus::WaitForPastriesUse);
    }

    /// u14head canBeMovedToReserves :439-449 + knockoutReserveInducement :380-388: a player with
    /// two knock outs (a double attacker down) is offered the pastries once; successful pastries
    /// decide his outcome (successfulKnockoutReserve :451-456, applied alone :525-529).
    #[test]
    fn a_double_attacker_down_gets_the_pastries_once_and_they_decide_the_outcome() {
        let (mut game, mut step) = knock_outs_with_pastries(&["ko1", "ko1"], 1, 0, ApothecaryStatus::NoApothecary);
        game.home_playing = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(apothecaries_dialog(&game).len(), 1);
        assert_eq!(step.injury_results[1].injury_context().apothecary_status, ApothecaryStatus::NoApothecary);
        let out = step.handle_command(&use_pastries_for("ko1"), &mut game, &mut pastries_rolls(&[4]));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("ko1").unwrap().base(), PS_RESERVE);
    }

    fn regenerating_home_player(game: &mut Game, id: &str, x: i32) {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        game.team_home.players.push(ffb_model::model::player::Player {
            id: id.into(), name: id.into(), nr: x, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::Regeneration)],
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 7));
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    fn two_regenerating_casualties(seed: u64) -> (Game, StepApothecaryMultiple, StepOutcome, GameRng) {
        use ffb_model::enums::{PlayerState, PS_SERIOUS_INJURY};
        use ffb_model::inducement::{inducement::Inducement, usage::Usage};
        let mut game = make_game();
        regenerating_home_player(&mut game, "home_03", 3);
        regenerating_home_player(&mut game, "home_04", 4);
        game.turn_data_home.inducement_set.add_inducement(Inducement::new("mortuaryAssistant", 1, vec![Usage::REGENERATION]));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        for id in ["home_03", "home_04"] {
            let mut ir = make_injury(id, ApothecaryMode::Defender, ApothecaryStatus::NoApothecary);
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
            step.injury_results.push(ir);
        }
        let mut rng = GameRng::new(seed);
        let out = step.start(&mut game, &mut rng);
        (game, step, out, rng)
    }

    /// Two Regeneration casualties of the acting home team with no Regeneration inducement and no
    /// team re-roll, only a Team Mascot, at `revision`.
    fn two_regenerating_casualties_with_a_mascot(seed: u64, revision: ffb_model::model::server_revision::ServerRevision)
        -> (Game, StepApothecaryMultiple, StepOutcome, GameRng)
    {
        use ffb_model::enums::{PlayerState, PS_SERIOUS_INJURY};
        use ffb_model::inducement::{inducement::Inducement, usage::Usage};
        let mut game = make_game();
        game.server_revision = revision;
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        regenerating_home_player(&mut game, "home_03", 3);
        regenerating_home_player(&mut game, "home_04", 4);
        game.turn_data_home.inducement_set.add_inducement(Inducement::new("teamMascot", 1, vec![Usage::CONDITIONAL_REROLL]));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        for id in ["home_03", "home_04"] {
            let mut ir = make_injury(id, ApothecaryMode::Defender, ApothecaryStatus::NoApothecary);
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
            step.injury_results.push(ir);
        }
        let mut rng = GameRng::new(seed);
        let out = step.start(&mut game, &mut rng);
        (game, step, out, rng)
    }

    /// §U1.5 REGENERATION_RE_ROLL_SOURCES (upstream 063cfd3bb / a2a84ca4d; 0909
    /// StepApothecaryMultiple.java:731-757, :189-205): with no Regeneration inducement two failed
    /// Regenerations are asked about whenever `findReRollOptions(.., REGENERATION)` can re-roll (here
    /// the mascot alone), the dialog carries each player's ReRollOptions in the 0909 wire form, and
    /// CLIENT_USE_RE_ROLL_FOR_TARGET re-rolls the named player with the named source. At the base
    /// only a team re-roll makes them askable, so nothing is asked.
    #[test]
    fn a_mascot_re_rolls_a_multi_block_regeneration_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let both_failed = |(_, _, out, _): &(Game, StepApothecaryMultiple, StepOutcome, GameRng)| out.prompt.is_none()
            || matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::RegenerationReRolls { ref player_ids, .. }) if player_ids.len() == 2);
        // base: the same seeds ask nothing (3.2.0 :692-695 isTeamReRollAvailable only).
        for seed in 0..40u64 {
            let (_, _, out, _) = two_regenerating_casualties_with_a_mascot(seed, ServerRevision::base());
            assert!(!matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::RegenerationReRolls { .. })), "seed {seed}");
        }
        let (mut game, mut step, _, mut rng) = (0..200u64)
            .map(|s| two_regenerating_casualties_with_a_mascot(s, ServerRevision::at("0909").unwrap()))
            .filter(both_failed)
            .find(|(_, _, out, _)| out.prompt.is_some())
            .expect("a seed where both Regenerations fail");
        let Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollRegenerationMultiple(ref p)) = game.dialog_parameter
            else { panic!("{:?}", game.dialog_parameter) };
        assert!(p.re_roll_options_on_wire && p.inducement_type.is_none());
        assert_eq!(p.re_roll_options.len(), 2);
        assert!(p.re_roll_options[0].properties.contains(&ffb_model::enums::ReRollProperty::Mascot));
        assert!(!p.re_roll_options[0].properties.contains(&ffb_model::enums::ReRollProperty::Pro), "REGENERATION is passive");

        let calls = rng.call_count;
        step.handle_command(&Action::UseReRollForTarget {
            re_rolled_action: Some("regeneration".into()), re_roll_source: Some("Team Mascot".into()), target_id: Some("home_03".into()),
        }, &mut game, &mut rng);
        assert!(rng.call_count >= calls + 2, "the mascot d6 and a fresh Regeneration die");
        assert!(!game.turn_data_home.inducement_set.has_uses_left("teamMascot"), "the mascot is spent");
    }

    /// Java bb2025 StepApothecaryMultiple :646-650 + :412-416: a casualty that regenerates stays
    /// in `injuryResults` (now RESERVE, no serious injury) and is applied with the others, which
    /// records its send-to-box reason on the player result (khemri_sk bb2025 seed 1002432).
    #[test]
    fn a_regenerated_casualty_is_still_applied() {
        use ffb_model::enums::{PlayerState, PS_RESERVE, PS_SERIOUS_INJURY, SendToBoxReason};
        let (game, _) = (0..200u64).find_map(|seed| {
            let mut game = make_game();
            regenerating_home_player(&mut game, "home_03", 3);
            let mut step = StepApothecaryMultiple::default();
            step.team_id = Some("home".to_string());
            let mut ir = make_injury("home_03", ApothecaryMode::Defender, ApothecaryStatus::NoApothecary);
            ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
            ir.injury_context_mut().send_to_box_reason = Some(SendToBoxReason::Blocked);
            step.injury_results.push(ir);
            step.start(&mut game, &mut GameRng::new(seed));
            (game.field_model.player_state("home_03").map(|s| s.base()) == Some(PS_RESERVE))
                .then_some((game, seed))
        }).expect("a seed where Regeneration succeeds");
        let pr = game.game_result.home.player_results.get("home_03").expect("player result");
        assert_eq!(pr.send_to_box_reason, Some(SendToBoxReason::Blocked));
        assert!(pr.serious_injury.is_none());
    }

    /// Java bb2025 StepApothecaryMultiple.regenerationHandled: SEVERAL failed Regenerations that a
    /// Regeneration inducement could re-roll -> one DialogReRollRegenerationMultipleParameter; no
    /// player chosen (CLIENT_USE_INDUCEMENT without players) lets every failure stand.
    #[test]
    fn several_failed_regenerations_are_asked_together() {
        let (mut game, mut step, out, mut rng) = (0..200u64)
            .map(two_regenerating_casualties)
            .find(|(_, _, out, _)| matches!(out.prompt,
                Some(ffb_model::prompts::AgentPrompt::RegenerationReRolls { ref player_ids, .. }) if player_ids.len() == 2))
            .expect("a seed where both Regenerations fail");
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::RegenerationReRolls { ref inducement_type, .. })
            if inducement_type.as_deref() == Some("mortuaryAssistant")));
        assert!(matches!(game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollRegenerationMultiple(_))));

        let calls = rng.call_count;
        let decline = Action::UseInducement { inducement_type: Some("mortuaryAssistant".into()), card_id: None, player_ids: vec![] };
        let out = step.handle_command(&decline, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count, calls, "declined: no Regeneration re-rolled");
        assert!(game.turn_data_home.inducement_set.has_uses_left("mortuaryAssistant"));
        assert_eq!(game.field_model.player_state("home_03").unwrap().base(), ffb_model::enums::PS_SERIOUS_INJURY);
    }

    /// Java CLIENT_USE_INDUCEMENT with a player: the inducement is spent (ReportInducement) and
    /// that player's Regeneration rolled again; the other failure stands.
    #[test]
    fn a_chosen_regeneration_is_re_rolled_with_the_inducement() {
        let (mut game, mut step, _, mut rng) = (0..200u64)
            .map(two_regenerating_casualties)
            .find(|(_, _, out, _)| matches!(out.prompt,
                Some(ffb_model::prompts::AgentPrompt::RegenerationReRolls { ref player_ids, .. }) if player_ids.len() == 2))
            .expect("a seed where both Regenerations fail");
        let calls = rng.call_count;
        let accept = Action::UseInducement { inducement_type: Some("mortuaryAssistant".into()), card_id: None, player_ids: vec!["home_03".into()] };
        let out = step.handle_command(&accept, &mut game, &mut rng);
        assert_eq!(rng.call_count, calls + 1, "one fresh Regeneration die");
        assert!(!game.turn_data_home.inducement_set.has_uses_left("mortuaryAssistant"), "the inducement is spent");
        assert!(game.report_list.get_reports().iter().any(|r| r.get_id() == ffb_model::report::report_id::ReportId::INDUCEMENT));
        // No inducement left: the remaining failure is not asked again.
        assert_eq!(out.action, StepAction::NextStep, "{:?}", out.prompt);
    }

    /// Java bb2025 StepApothecaryMultiple: an SI from an attacker with several get-even keywords
    /// -> checkGettingEven's DialogSelectKeywordParameter; the answer pushes GETTING_EVEN.
    #[test]
    fn a_multi_block_serious_injury_asks_which_keyword_to_get_even_with() {
        use ffb_model::enums::{PlayerState, PS_SERIOUS_INJURY, PS_STANDING};
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player { id: "home_05".into(), name: "home_05".into(), ..Default::default() });
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "away_01".into(), keywords: vec!["Troll".into(), "Goblin".into()], ..Default::default()
        });
        game.field_model.set_player_coordinate("home_05", FieldCoordinate::new(5, 7));
        game.field_model.set_player_state("home_05", PlayerState::new(PS_STANDING));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        let mut ir = make_injury("home_05", ApothecaryMode::Defender, ApothecaryStatus::NoApothecary);
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
        ir.injury_context_mut().attacker_id = Some("away_01".into());
        step.injury_results.push(ir);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SelectKeyword { ref keywords, .. })
            if keywords == &vec!["Goblin".to_string(), "Troll".to_string()]), "{:?}", out.prompt);
        let answer = Action::KeywordSelection { player_id: "home_05".into(), keywords: vec!["Goblin".into()] };
        let out = step.handle_command(&answer, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.iter().flatten().any(|s| s.step_id == StepId::GettingEven));
        assert!(game.dialog_parameter.is_none());
    }

    /// Java bb2025 StepApothecaryMultiple.toJsonValue (:742-755) / initFrom (:765-781).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepApothecaryMultiple::default();
        step.injury_results.push(make_injury("home_01", ApothecaryMode::Defender, ApothecaryStatus::NoApothecary));
        step.injury_results.push(make_injury("home_02", ApothecaryMode::Defender, ApothecaryStatus::NoApothecary));
        step.dead_results = vec!["home_01".into()];
        step.getting_even_results = vec!["home_02".into()];
        step.available_keywords_map.insert("home_02".into(), vec![Keyword::TROLL, Keyword::GOBLIN]);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        // the regeneration phase has not run: Java's regenerationFailedResults is null (:744)
        assert!(!obj.contains_key("injuryResultsRegenerationFailed"));
        assert_eq!(obj["injuryResults"].as_array().unwrap().len(), 2);
        assert_eq!(obj["injuryResultsDead"].as_array().unwrap().len(), 1);
        assert_eq!(obj["injuryResultsGettingEven"].as_array().unwrap().len(), 1);
        assert_eq!(obj["availableKeywordsMap"], serde_json::json!({"1": ["Troll", "Goblin"]}));

        let mut back = StepApothecaryMultiple::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.injury_results.len(), 2);
        assert_eq!(back.injury_results[1].injury_context().defender_id.as_deref(), Some("home_02"));
        assert_eq!(back.dead_results, vec!["home_01".to_string()]);
        assert_eq!(back.getting_even_results, vec!["home_02".to_string()]);
        assert_eq!(back.available_keywords_map.get("home_02"), Some(&vec![Keyword::TROLL, Keyword::GOBLIN]));
        assert!(!back.regeneration_done);

        step.regeneration_done = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["injuryResultsRegenerationFailed"], serde_json::json!([]));
        let mut back = StepApothecaryMultiple::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.regeneration_done);
    }
}
