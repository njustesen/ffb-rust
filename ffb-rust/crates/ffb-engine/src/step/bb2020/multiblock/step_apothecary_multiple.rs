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

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.multiblock.StepApothecaryMultiple`,
/// read against the Java class 2026-12-03 (FINISH_BACKLOG R4.2).
///
/// Java executeStep, in this order (the groups are taken by the status each result has when
/// executeStep STARTS):
///   DO_REQUEST            report; with an apothecary left and a type for the player ->
///                         WAIT_FOR_APOTHECARY_USE and ONE DialogUseApothecariesParameter (return),
///                         else DO_NOT_USE_APOTHECARY
///   USE_APOTHECARY        rollApothecary; a choice -> WAIT_FOR_APOTHECARY_CHOICE (return)
///   DO_NOT_USE_APOTHECARY ReportApothecaryRoll(defender, null, .., casualtyModifiers)
///   NO_APOTHECARY         report
///   USE_IGOR              a Regeneration inducement re-rolls the Regeneration
///   every result not waiting for / past the Igor: applyTo, then the Regeneration roll; a failed
///                         one of a regular player waits for the Igor (WAIT_FOR_IGOR_USE)
///   uses left and someone waiting -> DialogUseMortuaryAssistantsParameter (return)
///   the double-attacker-down repair, handleInjurySideEffects (until one raises), NEXT_STEP.
///
/// Commands: CLIENT_APOTHECARY_CHOICE, CLIENT_USE_APOTHECARIES (decline all),
/// CLIENT_USE_APOTHECARY, CLIENT_USE_IGORS. No Getting Even, no position-choice raise and no
/// team re-roll of a Regeneration: those are the bb2025 class's.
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

/// Java: `StepApothecaryMultiple` (bb2020/multiblock).
pub struct StepApothecaryMultiple {
    /// Java: teamId (from the init parameter ACTING_TEAM; resolved at the first execution)
    pub team_id: Option<String>,
    /// Java: injuryResults
    pub injury_results: Vec<Box<InjuryResult>>,
    /// Java: regenerationFailedResults, as indexes into `injury_results`.
    pub regeneration_failed: Vec<usize>,
    /// The init parameter ACTING_TEAM.
    pub acting_team: Option<bool>,
}

impl StepApothecaryMultiple {
    pub fn new(team_id: String) -> Self {
        Self { team_id: Some(team_id), injury_results: Vec::new(), regeneration_failed: Vec::new(), acting_team: None }
    }

    /// Java `remainingApos()`: the team's TurnData apothecaries plus plague doctors.
    fn remaining_apos(&self, game: &Game) -> i32 {
        let td = if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &game.turn_data_home } else { &game.turn_data_away };
        td.apothecaries + td.plague_doctors
    }

    /// Java `getTurnData()`.
    fn turn_data<'a>(&self, game: &'a mut Game) -> &'a mut ffb_model::model::turn_data::TurnData {
        if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &mut game.turn_data_home } else { &mut game.turn_data_away }
    }

    /// Java `ApothecaryType.forPlayer(game, player, playerState)`.
    fn apothecary_types(game: &Game, player_id: &str, state: Option<PlayerState>) -> Vec<ffb_model::enums::ApothecaryType> {
        use ffb_mechanics::apothecary_mechanic::ApothecaryMechanic as _;
        match (game.player(player_id), state) {
            (Some(defender), Some(ps)) => ffb_mechanics::bb2020::apothecary_mechanic::ApothecaryMechanic::new()
                .apothecary_types(game, defender, ps),
            _ => Vec::new(),
        }
    }

    /// Java: `regenerationTypes` -- the Regeneration inducements with uses left, by
    /// InducementType priority (Mortuary Assistants 1, Plague Doctors 2) -- and `usesLeft`.
    fn regeneration_types(&self, game: &Game) -> (Vec<String>, i32) {
        use ffb_model::inducement::usage::Usage;
        let td = if self.team_id.as_deref() == Some(game.team_home.id.as_str()) { &game.turn_data_home } else { &game.turn_data_away };
        let mut types: Vec<(i32, String, i32)> = td.inducement_set.get_inducements().into_iter()
            .filter(|i| i.has_usage(Usage::REGENERATION) && i.get_uses_left() > 0)
            .map(|i| (if i.has_usage(Usage::APOTHECARY_JOURNEYMEN) { 2 } else { 1 }, i.type_id.clone(), i.get_uses_left()))
            .collect();
        types.sort();
        let uses_left = types.iter().map(|t| t.2).sum();
        (types.into_iter().map(|t| t.1).collect(), uses_left)
    }

    /// Java: `playerState != null && playerState.isCasualty() &&
    /// player.hasSkillProperty(canRollToSaveFromInjury) && injuryType.canUseApo()`.
    fn may_regenerate(game: &Game, result: &InjuryResult) -> bool {
        let ctx = result.injury_context();
        let casualty = ctx.injury.map(|s| s.is_casualty()).unwrap_or(false);
        let can_roll = ctx.defender_id.as_deref().and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(ffb_model::model::property::named_properties::NamedProperties::CAN_ROLL_TO_SAVE_FROM_INJURY))
            .unwrap_or(false);
        casualty && can_roll && ctx.can_use_apo
    }

    /// `executeStep` with the `GameEvent::Injury` of every `injuryResult.report(this)` it makes
    /// attached to the outcome it returns (the reports' coverage events; a prompt return keeps
    /// the injuries reported before it).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut events = Vec::new();
        let outcome = self.execute_step_body(game, rng, &mut events);
        outcome.with_events(events)
    }

    fn execute_step_body(&mut self, game: &mut Game, rng: &mut GameRng, events: &mut Vec<ffb_model::events::GameEvent>) -> StepOutcome {
        // Java init(): teamId from ACTING_TEAM. The driver has no game at construction, so it is
        // resolved here; setParameter's team filter (Java: only the team's own players are
        // added) follows from it.
        if self.team_id.is_none() {
            if let Some(acting) = self.acting_team {
                self.team_id = Some(if acting == game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() });
            }
        }
        if self.regeneration_failed.is_empty() {
            if let Some(ref team_id) = self.team_id.clone() {
                let is_home = *team_id == game.team_home.id;
                self.injury_results.retain(|r| {
                    r.injury_context().defender_id.as_deref()
                        .map(|did| if is_home { game.team_home.has_player(did) } else { game.team_away.has_player(did) })
                        .unwrap_or(false)
                });
            }
        }

        if self.injury_results.is_empty() {
            return StepOutcome::next();
        }
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let team_id = self.team_id.clone().unwrap_or_default();
        // Java: groupedInjuries = injuryResults grouped by the status they have NOW.
        let grouped: Vec<ApothecaryStatus> = self.injury_results.iter()
            .map(|r| r.injury_context().apothecary_status).collect();
        let group = |status: ApothecaryStatus| -> Vec<usize> {
            (0..grouped.len()).filter(|&i| grouped[i] == status).collect()
        };

        let do_request = group(ApothecaryStatus::DoRequest);
        if !do_request.is_empty() {
            let remaining_apos = self.remaining_apos(game);
            let mut descriptions: Vec<serde_json::Value> = Vec::new();
            let mut player_ids = Vec::new();
            for i in do_request {
                events.extend(self.injury_results[i].report(game));
                let (defender_id, state, si) = {
                    let ctx = self.injury_results[i].injury_context();
                    (ctx.defender_id.clone().unwrap_or_default(), ctx.injury, ctx.serious_injury)
                };
                let types = Self::apothecary_types(game, &defender_id, state);
                let ctx = self.injury_results[i].injury_context_mut();
                if remaining_apos > 0 && !types.is_empty() {
                    ctx.apothecary_status = ApothecaryStatus::WaitForApothecaryUse;
                    descriptions.push(Self::injury_description(game, &defender_id, state, si, &types));
                    player_ids.push(defender_id);
                } else {
                    ctx.apothecary_status = ApothecaryStatus::DoNotUseApothecary;
                }
            }
            if !descriptions.is_empty() {
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecaries(
                        ffb_model::dialog::dialog_use_apothecaries_parameter::DialogUseApothecariesParameter {
                            team_id: Some(team_id.clone()),
                            injury_descriptions: descriptions,
                        }), true);
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::UseApothecaries { team_id, player_ids });
            }
        }

        for i in group(ApothecaryStatus::UseApothecary) {
            if let Some(prompt) = roll_apothecary_for_injury(&mut self.injury_results[i], rng, game, events) {
                self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::WaitForApothecaryChoice;
                return StepOutcome::cont().with_prompt(prompt);
            }
            self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::ResultChoice;
        }

        for i in group(ApothecaryStatus::DoNotUseApothecary) {
            let ctx = self.injury_results[i].injury_context();
            let modifiers: Vec<String> = ctx.casualty_modifiers.iter().map(|m| m.name.to_string()).collect();
            game.report_list.add(ReportApothecaryRoll::new(ctx.defender_id.clone(), vec![], None, None, None, modifiers));
            // The report's coverage event (the declined apothecary), as StepApothecary raises it
            // (bb2020 human_sk seed 1005887: a Multiple Block casualty, 4 events for 5 reports).
            events.push(ffb_model::events::GameEvent::ApothecaryRoll {
                player_id: ctx.defender_id.clone().unwrap_or_default(),
                roll: None,
                new_state: None,
                new_serious_injury: None,
            });
        }

        for i in group(ApothecaryStatus::NoApothecary) {
            events.extend(self.injury_results[i].report(game));
        }

        let (mut regeneration_types, mut uses_left) = self.regeneration_types(game);

        // Java: injuriesToUseIgorOn -- the results whose status is USE_IGOR now.
        let use_igor: Vec<usize> = (0..self.injury_results.len())
            .filter(|&i| self.injury_results[i].injury_context().apothecary_status == ApothecaryStatus::UseIgor)
            .collect();
        for i in use_igor {
            self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::DoNotUseIgor;
            if Self::may_regenerate(game, &self.injury_results[i]) && uses_left > 0 {
                let (player_id, state) = {
                    let ctx = self.injury_results[i].injury_context();
                    (ctx.defender_id.clone().unwrap_or_default(), ctx.injury.unwrap_or_default())
                };
                let inducement_type = regeneration_types[0].clone();
                // Java: UtilServerInducementUse.useInducement(gameState, team, inducementType, 1)
                self.turn_data(game).inducement_set.use_one_of(&inducement_type);
                let journeymen = self.turn_data(game).inducement_set.get(&inducement_type)
                    .map(|ind| ind.has_usage(ffb_model::inducement::usage::Usage::APOTHECARY_JOURNEYMEN))
                    .unwrap_or(false);
                if journeymen && self.turn_data(game).plague_doctors > 0 {
                    self.turn_data(game).plague_doctors -= 1;
                }
                uses_left -= 1;
                let type_has_uses = self.turn_data(game).inducement_set.get(&inducement_type)
                    .map(|ind| ind.get_uses_left() > 0).unwrap_or(false);
                if !type_has_uses {
                    regeneration_types.remove(0);
                }
                game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                    team_id.clone(), inducement_type, 0));
                if crate::step::util_server_injury::handle_regeneration_with_state(game, rng, &player_id, state, false).0 {
                    self.regeneration_failed.retain(|&failed| failed != i);
                }
            }
        }

        for i in 0..self.injury_results.len() {
            let status = self.injury_results[i].injury_context().apothecary_status;
            if status == ApothecaryStatus::WaitForIgorUse || status == ApothecaryStatus::DoNotUseIgor {
                continue;
            }
            // Java: injuryResult.applyTo(this) -- with the statistics.
            self.injury_results[i].apply_to_with_stats(game, true);
            self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::DoNotUseIgor;
            if Self::may_regenerate(game, &self.injury_results[i]) {
                let (player_id, state) = {
                    let ctx = self.injury_results[i].injury_context();
                    (ctx.defender_id.clone().unwrap_or_default(), ctx.injury.unwrap_or_default())
                };
                // Java: "roll regen before checking for player type, as mercs and stars can use
                // their regen skill".
                let regenerated = crate::step::util_server_injury::handle_regeneration_with_state(
                    game, rng, &player_id, state, false).0;
                let hired = game.player(&player_id)
                    .map(|p| matches!(p.player_type, ffb_model::enums::PlayerType::Star | ffb_model::enums::PlayerType::Mercenary))
                    .unwrap_or(false);
                if !regenerated && !hired {
                    self.injury_results[i].injury_context_mut().apothecary_status = ApothecaryStatus::WaitForIgorUse;
                    self.regeneration_failed.push(i);
                }
            }
        }

        if uses_left > 0 {
            let waiting: Vec<usize> = (0..self.injury_results.len())
                .filter(|&i| self.injury_results[i].injury_context().apothecary_status == ApothecaryStatus::WaitForIgorUse)
                .collect();
            if !waiting.is_empty() {
                let mut descriptions = Vec::new();
                let mut player_ids = Vec::new();
                for &i in &waiting {
                    let ctx = self.injury_results[i].injury_context();
                    let defender_id = ctx.defender_id.clone().unwrap_or_default();
                    descriptions.push(Self::injury_description(game, &defender_id, ctx.injury, ctx.serious_injury, &[]));
                    player_ids.push(defender_id);
                }
                let max = uses_left.min(descriptions.len() as i32);
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseMortuaryAssistants(
                        ffb_model::dialog::dialog_use_mortuary_assistants_parameter::DialogUseMortuaryAssistantsParameter {
                            team_id: Some(team_id.clone()),
                            injury_descriptions: descriptions,
                            max_mortuary_assistants: max,
                        }), true);
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::RegenerationReRolls {
                    team_id, player_ids, inducement_type: regeneration_types.first().cloned(),
                });
            }
        }

        // Java: "this only happens in case of a double attacker down".
        if self.injury_results.len() == 2
            && self.injury_results[0].injury_context().defender_id == self.injury_results[1].injury_context().defender_id
            && !self.regeneration_failed.is_empty()
        {
            // Java: "reset the player states again to make sure we have defined base state to
            // reapply the injuries".
            let player_id = self.injury_results[0].injury_context().defender_id.clone().unwrap_or_default();
            if let Some(state) = game.field_model.player_state(&player_id) {
                game.field_model.set_player_state(&player_id, state.change_base(PS_RESERVE));
            }
            {
                let is_home = game.team_home.has_player(&player_id);
                let pr = game.game_result.team_result_mut(is_home).player_result_mut(&player_id);
                pr.serious_injury = None;
                pr.serious_injury_decay = None;
            }
            for i in 0..self.injury_results.len() {
                if self.regeneration_failed.contains(&i) {
                    self.injury_results[i].apply_to_with_stats(game, false);
                }
            }
        }

        // Java: for (injuryResult : injuryResults) if (handleInjurySideEffects(this, injuryResult)) break;
        let mut out = StepOutcome::next();
        for r in &self.injury_results {
            let events = crate::step::util_server_injury::handle_injury_side_effects(game, r);
            let raised = !events.is_empty();
            for ev in events {
                out = out.with_event(ev);
            }
            if raised {
                break;
            }
        }
        out
    }

    /// Java `new InjuryDescription(playerId, playerState, seriousInjury, apothecaryTypes)`.
    fn injury_description(
        game: &Game,
        player_id: &str,
        state: Option<PlayerState>,
        serious_injury: Option<ffb_model::enums::SeriousInjuryKind>,
        types: &[ffb_model::enums::ApothecaryType],
    ) -> serde_json::Value {
        serde_json::json!({
            "apothecaryTypes": types.iter().map(|t| t.name()).collect::<Vec<_>>(),
            "playerId": player_id,
            "playerState": state.map(|s| s.0 as i64),
            "seriousInjury": ffb_model::factory::serious_injury_factory::kind_to_json(game.rules, serious_injury)
                .unwrap_or(serde_json::Value::Null),
        })
    }
}

impl Default for StepApothecaryMultiple {
    fn default() -> Self {
        Self { team_id: None, injury_results: Vec::new(), regeneration_failed: Vec::new(), acting_team: None }
    }
}

impl Step for StepApothecaryMultiple {
    fn id(&self) -> StepId { StepId::ApothecaryMultiple }

    /// Java bb2020 `StepApothecaryMultiple.toJsonValue` (:456-467): APOTHECARY_MODE,
    /// INJURY_RESULTS_REGENERATION_FAILED, INJURY_RESULTS. Java's `apothecaryMode` field (:73) is
    /// never assigned, so it is always written as null; Rust has no such field. The
    /// regeneration-failed list is Rust's indexes into `injury_results`, written as those results.
    /// Java does not write `teamId`.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("apothecaryMode".into(), serde_json::Value::Null);
        obj.insert("injuryResultsRegenerationFailed".into(), serde_json::Value::Array(
            self.regeneration_failed.iter().filter_map(|&i| self.injury_results.get(i))
                .map(|r| r.to_json_value(rules)).collect()));
        obj.insert("injuryResults".into(), serde_json::Value::Array(
            self.injury_results.iter().map(|r| r.to_json_value(rules)).collect()));
    }

    /// Java bb2020 `StepApothecaryMultiple.initFrom` (:470-483): APOTHECARY_MODE (no Rust state),
    /// INJURY_RESULTS_REGENERATION_FAILED and INJURY_RESULTS when present. Java reads the failed
    /// list as its own InjuryResult objects; Rust keeps indexes, so each failed result is mapped to
    /// the first not yet taken entry of `injury_results` that encodes the same.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        if let Some(a) = obj.get("injuryResults").and_then(serde_json::Value::as_array) {
            self.injury_results = a.iter().filter_map(|v| InjuryResult::from_json(rules, v)).map(Box::new).collect();
        }
        if let Some(a) = obj.get("injuryResultsRegenerationFailed").and_then(serde_json::Value::as_array) {
            let encoded: Vec<serde_json::Value> = self.injury_results.iter().map(|r| r.to_json_value(rules)).collect();
            let mut failed: Vec<usize> = Vec::new();
            for v in a {
                let normalized = InjuryResult::from_json(rules, v).map(|r| r.to_json_value(rules));
                if let Some(i) = (0..encoded.len())
                    .find(|i| !failed.contains(i) && (Some(&encoded[*i]) == normalized.as_ref() || &encoded[*i] == v)) {
                    failed.push(i);
                }
            }
            self.regeneration_failed = failed;
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // The agents answer DialogApothecaryChoiceParameter with yes / no; "no" keeps the
            // original injury (Java CLIENT_APOTHECARY_CHOICE with the old state).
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
            // Java CLIENT_USE_APOTHECARY: of the results waiting, the named player's uses an
            // apothecary (while one is left: useApo) or not; every other one is asked again.
            Action::UseApothecary { player_id, use_apothecary, .. } => {
                for i in 0..self.injury_results.len() {
                    if self.injury_results[i].injury_context().apothecary_status != ApothecaryStatus::WaitForApothecaryUse {
                        continue;
                    }
                    let defender = self.injury_results[i].injury_context().defender_id.clone().unwrap_or_default();
                    let new_status = if defender.eq_ignore_ascii_case(player_id) {
                        if *use_apothecary {
                            if self.remaining_apos(game) <= 0 {
                                ApothecaryStatus::DoNotUseApothecary
                            } else {
                                // Java: useApo(turnData of the defender's team, apothecaryType)
                                let td = if game.team_home.has_player(&defender) { &mut game.turn_data_home } else { &mut game.turn_data_away };
                                td.use_apothecary(ffb_model::enums::ApothecaryType::Team);
                                ApothecaryStatus::UseApothecary
                            }
                        } else {
                            ApothecaryStatus::DoNotUseApothecary
                        }
                    } else {
                        ApothecaryStatus::DoRequest
                    };
                    self.injury_results[i].injury_context_mut().apothecary_status = new_status;
                }
            }
            // Java CLIENT_APOTHECARY_CHOICE: handleApothecaryChoice(result, state, seriousInjury).
            Action::ApothecaryChoice { player_state, serious_injury, player_id } => {
                let si: Option<ffb_model::enums::SeriousInjuryKind> = serious_injury.as_deref()
                    .and_then(|s| serde_json::from_str(&format!("\"{s}\"")).ok());
                // Java :113-118: that player's injury waiting for the choice.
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
            // Java CLIENT_USE_APOTHECARIES: every waiting result declines.
            Action::Acknowledge => {
                for r in &mut self.injury_results {
                    if r.injury_context().apothecary_status == ApothecaryStatus::WaitForApothecaryUse {
                        r.injury_context_mut().apothecary_status = ApothecaryStatus::DoNotUseApothecary;
                    }
                }
            }
            // Java CLIENT_USE_IGORS(injuryDescriptions): an empty selection declines for every
            // waiting result; a selected one uses the Igor; the others keep waiting.
            Action::UseInducement { player_ids, .. } => {
                let mut selected = player_ids.clone();
                let empty_selection = selected.is_empty();
                for r in &mut self.injury_results {
                    if r.injury_context().apothecary_status != ApothecaryStatus::WaitForIgorUse {
                        continue;
                    }
                    let defender = r.injury_context().defender_id.clone().unwrap_or_default();
                    let new_status = if empty_selection {
                        ApothecaryStatus::DoNotUseIgor
                    } else if let Some(pos) = selected.iter().position(|id| *id == defender) {
                        selected.remove(pos);
                        ApothecaryStatus::UseIgor
                    } else {
                        ApothecaryStatus::WaitForIgorUse
                    };
                    r.injury_context_mut().apothecary_status = new_status;
                }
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
                // Java: only added if the defender belongs to teamId. The team is not resolved
                // before the first execution, so the filter runs there.
                self.injury_results.push(r.clone());
                true
            }
            _ => false,
        }
    }

    /// Java `injuryResults` (:74, :205) holds the published objects by reference: a result
    /// another stack step reported (a multi-block lash-out's StepApothecary(ANIMAL_SAVAGERY))
    /// is already reported here too (`DriverStepStack::sync_injury_result`).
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
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    fn make_injury(defender_id: &str, apo_mode: ApothecaryMode, status: ApothecaryStatus) -> Box<InjuryResult> {
        let mut ir = Box::new(InjuryResult::new(apo_mode));
        ir.injury_context_mut().defender_id = Some(defender_id.to_string());
        ir.injury_context_mut().apothecary_status = status;
        ir
    }

    /// Java bb2020 `StepApothecaryMultiple.toJsonValue` (:456-467) and `initFrom` (:470-483).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepApothecaryMultiple::default();
        step.injury_results = vec![
            make_injury("d1", ApothecaryMode::Defender, ApothecaryStatus::DoRequest),
            make_injury("d2", ApothecaryMode::Attacker, ApothecaryStatus::NoApothecary),
        ];
        step.regeneration_failed = vec![1];
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        // :458 apothecaryMode is never assigned in Java
        assert_eq!(obj["apothecaryMode"], serde_json::Value::Null);
        let results = obj["injuryResults"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0], step.injury_results[0].to_json_value(Rules::Bb2020));
        assert_eq!(obj["injuryResultsRegenerationFailed"],
            serde_json::json!([step.injury_results[1].to_json_value(Rules::Bb2020)]));

        let mut back = StepApothecaryMultiple::default();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.injury_results.len(), 2);
        assert_eq!(back.injury_results[0].injury_context().defender_id.as_deref(), Some("d1"));
        assert_eq!(back.injury_results[1].injury_context().defender_id.as_deref(), Some("d2"));
        assert_eq!(back.regeneration_failed, vec![1]);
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
        // Java: the result stays in the list; applying it leaves it at DO_NOT_USE_IGOR.
        assert_eq!(step.injury_results[0].injury_context().apothecary_status, ApothecaryStatus::DoNotUseIgor);
        // StepApothecaryMultiple.java NO_APOTHECARY group: `injuryResult.report(this)` writes the
        // ReportInjury; its coverage event travels with the outcome (it was dropped, R4.6b1).
        let reports = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::INJURY).count();
        let events = out.events.iter().filter(|e| matches!(e, ffb_model::events::GameEvent::Injury { .. })).count();
        assert_eq!((reports, events), (1, 1));
    }

    /// Java StepApothecaryMultiple (bb2020) DO_NOT_USE_APOTHECARY group: a ReportApothecaryRoll
    /// per declined result; its coverage event travels with the outcome as the single-target
    /// StepApothecary's does (bb2020 human_sk seed 1005887: 4 events for 5 reports).
    #[test]
    fn a_declined_apothecary_reports_with_its_event() {
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player { id: "home_1".into(), nr: 1, ..Default::default() });
        game.field_model.set_player_coordinate("home_1", FieldCoordinate::new(5, 7));
        let mut step = StepApothecaryMultiple::default();
        step.team_id = Some("home".to_string());
        step.injury_results.push(make_injury("home_1", ApothecaryMode::HitPlayer, ApothecaryStatus::DoNotUseApothecary));
        let out = step.start(&mut game, &mut GameRng::new(0));
        let reports = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::APOTHECARY_ROLL).count();
        let events = out.events.iter().filter(|e| matches!(e, ffb_model::events::GameEvent::ApothecaryRoll { .. })).count();
        assert_eq!((reports, events), (1, 1));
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

    /// A seed on which both Regeneration rolls (the first two d6) fail.
    fn both_fail_seed() -> u64 {
        (0..200u64).find(|&seed| {
            let mut rng = GameRng::new(seed);
            rng.d6() < 4 && rng.d6() < 4
        }).expect("a seed with two failed regeneration rolls")
    }

    /// Java executeStep: every result is applied and THEN rolls its Regeneration; a failed one
    /// of a regular player waits for the Igor, and with a use left the coach gets ONE
    /// DialogUseMortuaryAssistantsParameter for all of them (max = min(usesLeft, waiting)).
    #[test]
    fn failed_regenerations_are_put_to_the_mortuary_assistant() {
        use ffb_model::enums::PS_SERIOUS_INJURY;
        use ffb_model::report::report_id::ReportId;
        let (game, step, out, _) = two_regenerating_casualties(both_fail_seed());
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::RegenerationReRolls { ref player_ids, ref inducement_type, .. })
            if player_ids.len() == 2 && inducement_type.as_deref() == Some("mortuaryAssistant")), "{:?}", out.prompt);
        match game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseMortuaryAssistants(ref d)) => {
                assert_eq!(d.max_mortuary_assistants, 1);
                assert_eq!(d.injury_descriptions.len(), 2);
            }
            ref other => panic!("expected the mortuary assistant dialog, got {other:?}"),
        }
        assert!(game.report_list.has_report(ReportId::REGENERATION_ROLL));
        for id in ["home_03", "home_04"] {
            assert_eq!(game.field_model.player_state(id).unwrap().base(), PS_SERIOUS_INJURY, "{id}: applied before the roll");
        }
        assert_eq!(step.regeneration_failed, vec![0, 1]);
        assert!(step.injury_results.iter().all(|r| r.injury_context().apothecary_status == ApothecaryStatus::WaitForIgorUse));
    }

    /// Java CLIENT_USE_IGORS: the selected result uses the inducement (reported, one use gone)
    /// and rolls its Regeneration again; the other keeps waiting, but with no use left the
    /// step goes on.
    #[test]
    fn a_selected_casualty_re_rolls_its_regeneration_with_the_inducement() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step, _, mut rng) = two_regenerating_casualties(both_fail_seed());
        let rolls_before = game.report_list.get_reports().iter().filter(|r| r.get_id() == ReportId::REGENERATION_ROLL).count();
        let out = step.handle_command(&Action::UseInducement {
            inducement_type: Some("mortuaryAssistant".into()), card_id: None, player_ids: vec!["home_04".into()],
        }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::INDUCEMENT));
        assert_eq!(game.turn_data_home.inducement_set.get("mortuaryAssistant").unwrap().get_uses_left(), 0);
        let rolls_after = game.report_list.get_reports().iter().filter(|r| r.get_id() == ReportId::REGENERATION_ROLL).count();
        assert_eq!(rolls_after, rolls_before + 1, "one more Regeneration roll");
        assert_eq!(step.injury_results[1].injury_context().apothecary_status, ApothecaryStatus::DoNotUseIgor);
        assert_eq!(step.injury_results[0].injury_context().apothecary_status, ApothecaryStatus::WaitForIgorUse);
    }

    /// Java CLIENT_USE_IGORS with an empty selection: DO_NOT_USE_IGOR for every waiting result,
    /// nothing is spent and the step ends.
    #[test]
    fn an_empty_selection_declines_the_mortuary_assistant() {
        let (mut game, mut step, _, mut rng) = two_regenerating_casualties(both_fail_seed());
        let out = step.handle_command(&Action::UseInducement { inducement_type: None, card_id: None, player_ids: vec![] },
            &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_data_home.inducement_set.get("mortuaryAssistant").unwrap().get_uses_left(), 1);
        assert!(step.injury_results.iter().all(|r| r.injury_context().apothecary_status == ApothecaryStatus::DoNotUseIgor));
    }

}
