use ffb_model::enums::{ApothecaryMode, PlayerState, Rules, PS_FALLING, PS_HIT_ON_GROUND};
use ffb_model::enums::{CardEffect, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id::{
    PILING_ON_ARMOR_ONLY, PILING_ON_INJURY_ONLY, PILING_ON_TO_KO_ON_DOUBLE,
    PILING_ON_USES_A_TEAM_REROLL,
};
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::report::report_piling_on::ReportPilingOn;
use ffb_model::report::report_weeping_dagger_roll::ReportWeepingDaggerRoll;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::DropPlayerContext;
use crate::injury::injuryType::injury_type_block::{BlockMode, InjuryTypeBlock};
use crate::injury::injuryType::injury_type_piling_on_armour::InjuryTypePilingOnArmour;
use crate::injury::injuryType::injury_type_piling_on_injury::InjuryTypePilingOnInjury;
use crate::injury::injuryType::injury_type_piling_on_knocked_out::InjuryTypePilingOnKnockedOut;
use crate::injury::InjuryResult;
use crate::step::framework::{Step, StepOutcome, StepParameter};
use crate::step::framework::StepId;
use crate::step::util_server_injury::{drop_player_rng, handle_injury, handle_injury_by_name};
use crate::step::util_server_re_roll::use_reroll;
use crate::util::util_server_re_roll::UtilServerReRoll;

/// Java: `PilingOnBehaviour.rollWeepingDagger` (bb2016/bb2020 skillbehaviour hooks).
fn roll_weeping_dagger(game: &mut Game, rng: &mut GameRng, source_id: &str, target_id: &str) -> bool {
    let minimum_roll = DiceInterpreter::minimum_roll_weeping_dagger();
    let roll = rng.d6();
    let successful = DiceInterpreter::is_skill_roll_successful(roll, minimum_roll);
    if successful {
        // Java `FieldModel.addCardEffect`: the effect plus its (empty) temporary-skill source.
        let _ = ffb_model::model::change::model_change_processor::java_add_card_effect(
            game, Some(target_id), Some(CardEffect::Poisoned));
    }
    game.report_list.add(ReportWeepingDaggerRoll::new(
        Some(source_id.to_string()), successful, roll, minimum_roll, false, vec![],
    ));
    successful
}

/// 1:1 translation of com.fumbbl.ffb.server.step.action.block.StepDropFallingPlayers (BB2016 + BB2020), whose
/// whole body is the edition's PilingOnBehaviour hook.
///
/// Drops players in FALLING state after a block, performing an injury roll for each:
///
/// Defender path:
///   - If `HIT_ON_GROUND` → upgrade to `FALLING`.
///   - If `FALLING && isRooted` → clear rooted.
///   - If `FALLING` → `handleInjury` → publish `STEADY_FOOTING_CONTEXT(DropPlayerContext)`.
///   - If saboteur triggered defender → publish `DROP_PLAYER_CONTEXT` directly (bypass Steady Footing).
///   - If defender is own team and not already prone → publish `END_TURN(true)`.
///
/// Attacker path:
///   - If `FALLING && isRooted` → clear rooted.
///   - If `FALLING` → publish `END_TURN(true)` + `handleInjury` →
///     publish `STEADY_FOOTING_CONTEXT(InjuryResult)` (InjuryResult variant, not DropPlayer variant).
///   - If `fell_from_rush` → injury type `InjuryTypeDropGFI`; else `InjuryTypeBlock`.
///   - If saboteur triggered attacker → publish `DROP_PLAYER_CONTEXT` directly.
///
/// Saboteur paths: the flags come from the Saboteur hook (`skill_behaviour/bb2025/saboteur_behaviour.rs`).
/// The attacker path carries its drop as a `DeferredCommand` in the SteadyFootingContext.
pub struct StepDropFallingPlayers {
    /// Java: state.oldDefenderState
    pub old_defender_state: Option<PlayerState>,
    /// Java: state.injuryResultDefender — cached across sub-steps
    pub injury_result_defender: Option<Box<InjuryResult>>,
    /// Java: state.usingPilingOn (bb2016/bb2020 `PilingOnBehaviour` hook state) — None = not
    /// asked, Some = decided. Always None for BB2025 (no `PilingOn` skill/hook exists there).
    pub using_piling_on: Option<bool>,
    /// Java: local `success` flag from `PilingOnBehaviour.rollWeepingDagger` on the defender's
    /// initial (pre-PilingOn) injury — published as `StepParameter::DefenderPoisoned`.
    pub defender_poisoned: bool,
    /// bb2016: the defender's `dropPlayer` parameters (Java :104) computed before the Piling On
    /// dialog. Java publishes them to the stack at once; Rust's early return for the dialog
    /// dropped them, so the ball the defender carried never bounced (R3.2i). Published first
    /// when the answer arrives, before the attacker's drop, as Java's order has it.
    pub pending_defender_drop_params: Vec<StepParameter>,
}

impl StepDropFallingPlayers {
    pub fn new() -> Self {
        Self {
            old_defender_state: None,
            injury_result_defender: None,
            using_piling_on: None,
            defender_poisoned: false,
            pending_defender_drop_params: Vec::new(),
        }
    }
}

impl Default for StepDropFallingPlayers {
    fn default() -> Self { Self::new() }
}

impl Step for StepDropFallingPlayers {
    fn id(&self) -> StepId { StepId::DropFallingPlayers }

    /// Java `action/block/StepDropFallingPlayers.toJsonValue` (:90-98): INJURY_RESULT_DEFENDER
    /// when set, USING_PILING_ON (Boolean, absent while null), OLD_DEFENDER_STATE.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(result) = &self.injury_result_defender {
            obj.insert("injuryResultDefender".into(), result.to_json_value(rules));
        }
        if let Some(v) = self.using_piling_on {
            obj.insert("usingPilingOn".into(), v.into());
        }
        obj.insert("oldDefenderState".into(), crate::step::step_json::player_state(self.old_defender_state));
    }

    /// Java `action/block/StepDropFallingPlayers.initFrom` (:100-108): INJURY_RESULT_DEFENDER,
    /// USING_PILING_ON, OLD_DEFENDER_STATE.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.injury_result_defender = obj.get("injuryResultDefender")
            .and_then(|v| crate::injury::InjuryResult::from_json(rules, v)).map(Box::new);
        self.using_piling_on = j.opt_bool("usingPilingOn");
        self.old_defender_state = j.player_state("oldDefenderState");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL → handleSkillCommand → EXECUTE_STEP
        // (bb2016/bb2020 `PilingOnBehaviour.handleCommandHook`: `state.usingPilingOn`).
        if let Action::UseSkill { use_skill, .. } = action {
            self.using_piling_on = Some(*use_skill);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldDefenderState(v) => {
                self.old_defender_state = Some(*v);
                true
            }
            _ => false,
        }
    }
}

impl StepDropFallingPlayers {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: getGameState().executeStepHooks(this, state) -- the whole body is the edition's
        // PilingOnBehaviour hook (bb2016 / bb2020), keyed on game.rules below; one behaviour
        // file per edition is R4.3. There is no Saboteur before bb2025.
        let attacker_id = game.acting_player.player_id.clone().unwrap_or_default();
        let defender_id = game.defender_id.clone().unwrap_or_default();

        // ── Defender fall ──────────────────────────────────────────────────────

        let mut defender_state = game.field_model.player_state(&defender_id);
        let defender_coord_opt = game.field_model.player_coordinate(&defender_id);
        let defender_coord = defender_coord_opt.unwrap_or(FieldCoordinate::new(0, 0));

        // Java PilingOnBehaviour (bb2020 :61-66, bb2016 :66-71): changeRooted(false) on the LOCAL
        // state only; the field keeps the bit until the drop (bb2025 twin: FUMBBL 1964641).
        if let Some(s) = defender_state {
            if s.base() == PS_FALLING && s.is_rooted() {
                defender_state = Some(s.change_rooted(false));
            }
        }
        // Java: `if (defenderState.getBase() == HIT_ON_GROUND) defenderState =
        // defenderState.changeBase(FALLING);` — a LOCAL variable only; the field keeps
        // HIT_ON_GROUND, so StepSteadyFooting later sees it and skips the Steady Footing dialog
        // (a Ball & Chain blocking an already-prone player). Rust wrote FALLING back to the field
        // and offered Steady Footing Java never offers (star tier: Fungus the Loon, bretonnian vs
        // skaven bb2025 seed 1).
        if let Some(s) = defender_state {
            if s.base() == PS_HIT_ON_GROUND {
                defender_state = Some(s.change_base(PS_FALLING));
            }
        }

        let defender_is_falling = defender_state.map(|s| s.base() == PS_FALLING).unwrap_or(false);
        // Java bb2020 PilingOnBehaviour :70-71 (bb2016 :72-73): the injury and the Piling On offer
        // need `defenderState FALLING && defenderCoordinate != null`. A multiple-block target
        // pushed into the crowd is off the field (StepPushback :192 `fieldModel.remove`) while
        // still FALLING -- its crowd-push injury is applied later by StepApothecaryMultiple -- so
        // it gets no block injury (options overtime bb2020 human_sk seed 40971: Rust rolled armour
        // for it). `droppedOwnTeam` (:152) has no coordinate test and keeps `defender_is_falling`.
        let defender_falls_on_field = defender_is_falling && defender_coord_opt.is_some();

        // Java: `PilingOn` exists for BB2016 and BB2020 (`skill/bb2016/PilingOn.java`,
        // `skill/bb2020/PilingOn.java`); its behaviour hooks are registered on this class.
        let piling_on_supported = true;

        // Java bb2016 `PilingOnBehaviour`:
        //     step.publishParameters(UtilServerInjury.dropPlayer(step, game.getDefender(), DEFENDER));  // line 104
        //     InjuryTypeServer<?> injuryType = new InjuryTypeBlock(); ...
        //     state.injuryResultDefender = UtilServerInjury.handleInjury(step, injuryType, ...);        // line 115
        // The drop comes FIRST, and for a Ball & Chain defender it rolls its own injury — so the two
        // rolls must be emitted in that order. Rust used to drop the defender only at publish time,
        // AFTER the block injury; the parameters are stashed here and published at the original site.
        let mut defender_drop_params: Vec<StepParameter> = Vec::new();

        if defender_falls_on_field && self.injury_result_defender.is_none() {
            if game.rules == Rules::Bb2016 {
                defender_drop_params =
                    drop_player_rng(game, rng, &defender_id, false, ApothecaryMode::Defender);
            }
            // Java: pick injuryType based on oldDefenderState
            // The Ball and Chain + Violent Innovator grantsSpp check exists only in bb2025's
            // StepDropFallingPlayers (:139); the bb2016 / bb2020 classes have none.
            let grants_spp = false;
            let injury_type_name = match self.old_defender_state {
                Some(s) if s.is_stunned() => {
                    if grants_spp { "InjuryTypeBlockStunnedForSpp" } else { "InjuryTypeBlockStunned" }
                }
                Some(s) if s.is_prone_or_stunned() => {
                    if grants_spp { "InjuryTypeBlockProneForSpp" } else { "InjuryTypeBlockProne" }
                }
                // BB2016 PilingOnBehaviour: `new InjuryTypeBlock()` (Mode.REGULAR, chainsaw=true).
                _ if game.rules == Rules::Bb2016 => "InjuryTypeBlock",
                // BB2020 PilingOnBehaviour (attacker not also falling): `new InjuryTypeBlock(mode, false)`
                // with `mode = REGULAR` — the attacker-also-falling `DO_NOT_USE_MODIFIERS` sub-case is
                // handled below via a direct construction (no matching dispatch-by-name key exists).
                // BB2025 (non-PilingOn): `new InjuryTypeBlock(Mode.REGULAR, false)`, unconditionally.
                _ => "InjuryTypeBlockNoAttackerChainsaw",
            };
            // BB2020 PilingOnBehaviour: when the attacker is ALSO falling, the regular-case mode
            // is `DO_NOT_USE_MODIFIERS` rather than `REGULAR` — no string key for that combination
            // exists in `make_injury_type`, so construct it directly for this one narrow case.
            let attacker_also_falling = game.field_model.player_state(&attacker_id)
                .map(|s| s.base() == PS_FALLING).unwrap_or(false);
            let result = if game.rules == Rules::Bb2020
                && injury_type_name == "InjuryTypeBlockNoAttackerChainsaw"
                && attacker_also_falling
            {
                handle_injury(
                    game, rng, &mut InjuryTypeBlock::new_with_chainsaw(BlockMode::DoNotUseModifiers, true, false),
                    Some(&attacker_id.clone()), &defender_id,
                    defender_coord, None, None, ApothecaryMode::Defender,
                )
            } else {
                handle_injury_by_name(
                    game, rng, injury_type_name,
                    Some(&attacker_id.clone()), &defender_id,
                    defender_coord, None, None, ApothecaryMode::Defender,
                )
            };
            self.injury_result_defender = Some(Box::new(result));

            // Java: PilingOnBehaviour — Weeping Dagger poison on the defender's initial injury.
            if piling_on_supported
                && game.player(&attacker_id)
                    .map(|p| p.has_skill_property(NamedProperties::APPLIES_POISON_ON_BADLY_HURT))
                    .unwrap_or(false)
                && self.injury_result_defender.as_ref()
                    .map(|ir| ir.injury_context.is_badly_hurt())
                    .unwrap_or(false)
            {
                if roll_weeping_dagger(game, rng, &attacker_id, &defender_id) {
                    self.defender_poisoned = true;
                }
            }
        }

        let mut out = StepOutcome::next();

        // Java: PilingOnBehaviour.handleExecuteStepHook — BB2016/BB2020 only.
        if piling_on_supported {
            if let Some(using) = self.using_piling_on {
                // Phase 2: PilingOn dialog answered.
                for p in std::mem::take(&mut self.pending_defender_drop_params) {
                    out = out.publish(p);
                }
                let re_roll_injury = self.injury_result_defender.as_ref()
                    .map(|ir| ir.injury_context.is_armor_broken())
                    .unwrap_or(false);
                game.report_list.add(ReportPilingOn::new(attacker_id.clone(), using, re_roll_injury));

                // Java bb2016 :79-80 / bb2020 PilingOnBehaviour: `usingPilingOn && (!usesATeamReroll
                // || useReRoll(TEAM_RE_ROLL))` -- a DECLINED Piling On spends no team re-roll (R3.2i;
                // Rust spent it on every answer).
                let uses_a_team_reroll = is_option_enabled(game, PILING_ON_USES_A_TEAM_REROLL);
                if using && (!uses_a_team_reroll
                    || use_reroll(game, &ReRollSource::new("TRR"), &attacker_id, rng))
                {
                    // Java actingPlayer.markSkillUsed(skill)
                    crate::step::util_server_steps::mark_skill_used(game, &attacker_id, ffb_model::enums::SkillId::PilingOn);
                    // Java PilingOnBehaviour: dropPlayer(step, actingPlayer, ApothecaryMode.ATTACKER)
                    for p in crate::step::util_server_injury::drop_player_rng(game, rng, &attacker_id, false, ffb_model::enums::ApothecaryMode::Attacker) {
                        out = out.publish(p);
                    }

                    let attacker_coord_for_ko = game.field_model.player_coordinate(&attacker_id)
                        .unwrap_or(FieldCoordinate::new(0, 0));
                    let (new_ir, rolled_double) = if re_roll_injury {
                        let old = self.injury_result_defender.as_deref();
                        let ir = handle_injury(
                            game, rng, &mut InjuryTypePilingOnInjury::new(),
                            Some(&attacker_id), &defender_id, defender_coord, None, old, ApothecaryMode::Defender,
                        );
                        let d = ir.injury_context.get_injury_roll()
                            .map(|r| DiceInterpreter::is_double(&r)).unwrap_or(false);
                        (ir, d)
                    } else {
                        let ir = handle_injury(
                            game, rng, &mut InjuryTypePilingOnArmour::new(),
                            Some(&attacker_id), &defender_id, defender_coord, None, None, ApothecaryMode::Defender,
                        );
                        let d = ir.injury_context.get_armor_roll()
                            .map(|r| DiceInterpreter::is_double(&r)).unwrap_or(false);
                        (ir, d)
                    };
                    self.injury_result_defender = Some(Box::new(new_ir));

                    if rolled_double && is_option_enabled(game, PILING_ON_TO_KO_ON_DOUBLE) {
                        let ko = handle_injury(
                            game, rng, &mut InjuryTypePilingOnKnockedOut::new(),
                            None, &attacker_id, attacker_coord_for_ko, None, None, ApothecaryMode::Attacker,
                        );
                        out = out.publish(StepParameter::InjuryResult(Box::new(ko)));
                    }
                }
            } else if defender_falls_on_field {
                // Phase 1: check PilingOn eligibility (mirrors the just-computed initial drop).
                let uses_a_team_reroll = is_option_enabled(game, PILING_ON_USES_A_TEAM_REROLL);
                let armor_broken = self.injury_result_defender.as_ref()
                    .map(|ir| ir.injury_context.is_armor_broken()).unwrap_or(false);
                let is_casualty = self.injury_result_defender.as_ref()
                    .map(|ir| ir.injury_context.is_casualty()).unwrap_or(false);
                let attacker_rooted = game.field_model.player_state(&attacker_id)
                    .map(|s| s.is_rooted()).unwrap_or(false);
                let attacker_also_falling = game.field_model.player_state(&attacker_id)
                    .map(|s| s.base() == PS_FALLING).unwrap_or(false);
                let piling_on_eligible = !attacker_also_falling
                    // Java resolves canPileOnOpponent through the edition's PilingOn class; bb2020's
                    // has none, so the edition-blind union offered a pile-on Java never shows.
                    && game.player(&attacker_id)
                        .map(|p| p.has_unused_skill_with_property_in(game.rules, NamedProperties::CAN_PILE_ON_OPPONENT)
                            // hasUnusedSkillWithProperty(actingPlayer, ..): the activation's set too
                            && p.all_skill_ids().any(|s| s.has_property_in(game.rules, NamedProperties::CAN_PILE_ON_OPPONENT)
                                && !crate::step::util_server_steps::acting_skill_used(game, &attacker_id, s)))
                        .unwrap_or(false)
                    && (!uses_a_team_reroll
                        || game.player(&attacker_id)
                            .map(|p| UtilServerReRoll::is_team_re_roll_available(game, p))
                            .unwrap_or(false))
                    && game.field_model.player_coordinate(&attacker_id).zip(Some(defender_coord))
                        .map(|(a, d)| a.is_adjacent(d)).unwrap_or(false)
                    && !is_casualty
                    && !attacker_rooted
                    && (!is_option_enabled(game, PILING_ON_INJURY_ONLY) || armor_broken)
                    && (!is_option_enabled(game, PILING_ON_ARMOR_ONLY) || !armor_broken)
                    && (!game.player(&defender_id)
                        .map(|p| p.has_skill_property(NamedProperties::PREVENT_ARMOUR_MODIFICATIONS))
                        .unwrap_or(false)
                        || armor_broken)
                    && !game.player(&attacker_id)
                        .map(|p| UtilCards::has_skill_to_cancel_property_in(p, game.rules, NamedProperties::CAN_PILE_ON_OPPONENT))
                        .unwrap_or(false)
                    && !game.player(&defender_id)
                        .map(|p| p.has_skill_property(NamedProperties::PREVENT_DAMAGING_INJURY_MODIFICATIONS))
                        .unwrap_or(false);

                if piling_on_eligible {
                    let injury_event = self.injury_result_defender.as_deref_mut()
                        .and_then(|ir| ir.report(game));
                    // Java bb2016 / bb2020 PilingOnBehaviour :141-142: `showDialog(new
                    // DialogPilingOnParameter(attackerId, armorBroken, usesATeamReroll), false)`.
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::PilingOn(
                            ffb_model::dialog::dialog_piling_on_parameter::DialogPilingOnParameter {
                                player_id: Some(attacker_id.clone()),
                                re_roll_injury: armor_broken,
                                uses_a_team_reroll,
                            }),
                        false,
                    );
                    let mut cont_out = StepOutcome::cont().with_prompt(AgentPrompt::PilingOn {
                        player_id: attacker_id.clone(),
                        target_id: defender_id.clone(),
                    });
                    if let Some(ev) = injury_event { cont_out = cont_out.with_event(ev); }
                    self.pending_defender_drop_params = std::mem::take(&mut defender_drop_params);
                    return cont_out;
                }
            }
        }

        if piling_on_supported {
            if self.defender_poisoned {
                out = out.publish(StepParameter::DefenderPoisoned(true));
            }
            if let Some(v) = self.using_piling_on {
                out = out.publish(StepParameter::UsingPilingOn(v));
            }
        }

        // Java: droppedOwnTeam = FALLING && defender.team == attacker.team
        //                         && oldDefenderState != null && !oldDefenderState.isProneOrStunned()
        let attacker_team_id = game.player_team_id(&attacker_id).map(|s| s.to_owned());
        let defender_team_id = game.player_team_id(&defender_id).map(|s| s.to_owned());
        let dropped_own_team = defender_is_falling
            && attacker_team_id.is_some()
            && attacker_team_id == defender_team_id
            && self.old_defender_state.is_some()
            && !self.old_defender_state.map(|s| s.is_prone_or_stunned()).unwrap_or(false);

        if let Some(ref injury_result) = self.injury_result_defender {
            let dpc = DropPlayerContext {
                injury_result: Some(injury_result.clone()),
                end_turn: dropped_own_team,
                eligible_for_safe_pair_of_hands: true,
                label: None,
                player_id: if defender_id.is_empty() { None } else { Some(defender_id.clone()) },
                apothecary_mode: Some(ApothecaryMode::Defender),
                requires_armour_break: false,
                ..DropPlayerContext::new()
            };

            if game.rules == Rules::Bb2016 {
                // Java bb2016 PilingOnBehaviour: dropPlayer(defender) (line 104) then publish
                // INJURY_RESULT (line 149) for StepApothecary(DEFENDER) to apply. bb2016 has no
                // Steady Footing step, so a SteadyFootingContext here would never apply the injury.
                // drop_player sets the defender PRONE and (if carrying) flags the ball moving; the
                // ball scatter is a separate later CatchScatterThrowIn step (no RNG consumed here),
                // so this ordering does not perturb the dice stream.
                for p in std::mem::take(&mut defender_drop_params) {
                    out = out.publish(p);
                }
                out = out.publish(StepParameter::InjuryResult(injury_result.clone()));
                if dropped_own_team {
                    out = out.publish(StepParameter::EndTurn(true));
                }
            } else {
                // Java bb2020 PilingOnBehaviour :157 publishes DROP_PLAYER_CONTEXT directly
                // (Steady Footing is a bb2025 mechanic; dark_elf bb2020 seed 5).
                out = out.publish(StepParameter::DropPlayerContext(Box::new(dpc)));
            }
        } else if dropped_own_team {
            out = out.publish(StepParameter::EndTurn(true));
        }

        // ── Attacker fall ──────────────────────────────────────────────────────

        let mut attacker_state = game.field_model.player_state(&attacker_id);
        let attacker_coord_opt = game.field_model.player_coordinate(&attacker_id);
        let attacker_coord = attacker_coord_opt.unwrap_or(FieldCoordinate::new(0, 0));

        // Local only, as above.
        if let Some(s) = attacker_state {
            if s.base() == PS_FALLING && s.is_rooted() {
                attacker_state = Some(s.change_rooted(false));
            }
        }

        // Java bb2020 PilingOnBehaviour :163-164 (bb2016 :160-161): `attackerState FALLING &&
        // attackerCoordinate != null`.
        let attacker_is_falling = attacker_state.map(|s| s.base() == PS_FALLING).unwrap_or(false)
            && attacker_coord_opt.is_some();

        if attacker_is_falling {
            out = out.publish(StepParameter::EndTurn(true));

            let fell_from_rush = game.acting_player.fell_from_rush;

            // Java: `PilingOnBehaviour` (bb2016/bb2020) drops the attacker directly before
            // rolling their own injury, in the non-fell-from-rush branch.
            if !fell_from_rush {
                // BB2020: `dropPlayer(..., true)`; BB2016: `dropPlayer(...)` (no SPOH arg, i.e. false).
                let eligible_for_safe_pair_of_hands = game.rules == Rules::Bb2020;
                // Java line 164: `UtilServerInjury.dropPlayer(step, actingPlayer.getPlayer(), ATTACKER)`
                // — a Ball & Chain attacker rolls its own injury here, before line 165's block injury.
                for p in drop_player_rng(
                    game, rng, &attacker_id, eligible_for_safe_pair_of_hands, ApothecaryMode::Attacker,
                ) {
                    out = out.publish(p);
                }
            }

            let injury_result_attacker = if game.rules == Rules::Bb2020
                && !fell_from_rush
            {
                // Java: `new InjuryTypeBlock(Mode.DO_NOT_USE_MODIFIERS)` (allowAttackerChainsaw=true).
                handle_injury(
                    game, rng, &mut InjuryTypeBlock::new_with_chainsaw(BlockMode::DoNotUseModifiers, true, true),
                    Some(&defender_id), &attacker_id, attacker_coord, None, None, ApothecaryMode::Attacker,
                )
            } else {
                let injury_type_attacker = if fell_from_rush { "InjuryTypeDropGFI" } else { "InjuryTypeBlock" };
                // Java: defender passed as attacker of the injury (punching back)
                handle_injury_by_name(
                    game, rng, injury_type_attacker,
                    Some(&defender_id),
                    &attacker_id,
                    attacker_coord, None, None, ApothecaryMode::Attacker,
                )
            };

            // Java: `PilingOnBehaviour` — Weeping Dagger poison on the attacker's own fall
            // injury, only in the non-fell-from-rush branch.
            if !fell_from_rush
                && game.player(&defender_id)
                    .map(|p| p.has_skill_property(NamedProperties::APPLIES_POISON_ON_BADLY_HURT))
                    .unwrap_or(false)
                && injury_result_attacker.injury_context.is_badly_hurt()
                && roll_weeping_dagger(game, rng, &defender_id, &attacker_id)
            {
                out = out.publish(StepParameter::AttackerPoisoned(true));
            }

            // Java bb2016 PilingOnBehaviour :174 and bb2020 :183 publish INJURY_RESULT for the
            // attacker's own fall; StepApothecary(ATTACKER) applies it (amazon bb2016 seed 1 i=98,
            // dark_elf bb2020 seed 5).
            out = out.publish(StepParameter::InjuryResult(Box::new(injury_result_attacker)));
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{PlayerState, PS_FALLING, PS_STANDING, PS_STUNNED, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    fn make_game_with_rules(rules: Rules) -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, rules)
    }

    fn add_player(game: &mut Game, team: &str, id: &str, coord: FieldCoordinate, state_base: u32) {
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if team == "home" { game.team_home.players.push(p); }
        else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(state_base));
    }

    /// Java StepFactory: `action.block.StepDropFallingPlayers` is the class of BB2016 and
    /// BB2020 games (bb2025 has its own, with the Saboteur hook and Steady Footing).
    #[test]
    fn the_driver_builds_this_class_for_bb2016_and_bb2020() {
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let step = crate::step::driver::make_step_for(StepId::DropFallingPlayers, rules);
            assert!(step.type_name().contains("::action::block::step_drop_falling_players::"), "{rules:?}");
        }
        let step = crate::step::driver::make_step_for(StepId::DropFallingPlayers, Rules::Bb2025);
        assert!(step.type_name().contains("::bb2025::shared::step_drop_falling_players::"));
    }

    #[test]
    fn start_no_players_returns_next() {
        let mut game = make_game();
        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn old_defender_state_parameter_accepted() {
        let mut step = StepDropFallingPlayers::default();
        let state = PlayerState::new(PS_STUNNED);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(state)));
        assert_eq!(step.old_defender_state, Some(state));
    }

    #[test]
    fn unknown_parameter_rejected() {
        let mut step = StepDropFallingPlayers::default();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    /// Java bb2020 PilingOnBehaviour :64-66 clears a falling defender's rooted bit on the LOCAL
    /// state only, and the defender's drop comes later (StepSteadyFooting): the field keeps it.
    #[test]
    fn a_falling_defenders_rooted_bit_stays_on_the_field() {
        let mut game = make_game_with_rules(Rules::Bb2020);
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        let s = game.field_model.player_state("def").unwrap().change_rooted(true);
        game.field_model.set_player_state("def", s);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());
        let mut step = StepDropFallingPlayers::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.player_state("def").unwrap().is_rooted());
    }

    /// Java bb2020 PilingOnBehaviour :70-71: the block injury needs `defenderCoordinate != null`.
    /// A multiple-block target pushed into the crowd is removed from the field (bb2020
    /// StepPushback :192) but stays FALLING until StepApothecaryMultiple applies its crowd-push
    /// injury, so no armour is rolled for it here (options overtime bb2020 human_sk seed 40971).
    #[test]
    fn a_falling_defender_off_the_field_gets_no_block_injury() {
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let mut game = make_game_with_rules(rules);
            add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
            add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
            game.field_model.remove_player_coordinate("def");
            game.acting_player.player_id = Some("atk".into());
            game.defender_id = Some("def".into());
            let mut rng = GameRng::new(7);
            let mut step = StepDropFallingPlayers::new();
            let out = step.start(&mut game, &mut rng);
            assert_eq!(out.action, StepAction::NextStep, "{rules:?}");
            assert!(step.injury_result_defender.is_none(), "{rules:?}: no block injury off the field");
            assert!(out.published.is_empty(), "{rules:?}: nothing published, got {:?}", out.published);
            assert_eq!(rng.call_count, 0, "{rules:?}: no dice consumed");
            assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_FALLING);
        }
    }

    #[test]
    fn no_players_falling_no_parameters_published() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_STANDING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.is_empty(), "expected no parameters published");
    }

    // ── Saboteur hook wiring (BB2025 only) ───────────────────────────────────────────

    fn add_saboteur(game: &mut Game, team: &str, player_id: &str) {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        let player = if team == "home" { game.team_home.player_mut(player_id) }
            else { game.team_away.player_mut(player_id) };
        if let Some(p) = player {
            p.extra_skills.push(SkillWithValue::new(SkillId::Saboteur));
        }
    }

    // ── PilingOn (BB2016/BB2020 only) — Phase ABI ────────────────────────────────────

    fn add_piling_on_skill(game: &mut Game, player_id: &str) {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        if let Some(p) = game.team_home.player_mut(player_id) {
            p.extra_skills.push(SkillWithValue::new(SkillId::PilingOn));
        }
    }

    /// Java bb2020's `PilingOn` registers NO properties (`eligible() == false`; only bb2016's
    /// PilingOn and every edition's BallAndChain register canPileOnOpponent), so a bb2020 player
    /// whose only source is Piling On is NEVER offered the pile-on (BACKLOG §M phase 2 sweep:
    /// khorne_sk bb2020 -- Rust offered it from the edition-blind property union).
    #[test]
    fn bb2020_piling_on_skill_alone_is_not_offered() {
        let mut game = make_game_with_rules(Rules::Bb2020);
        // PILING_ON_USES_A_TEAM_REROLL factory default is `true` (reroll variant); disable it to
        // exercise the classic bb2020 piling-on where the attacker is dropped prone.
        game.options.set(PILING_ON_USES_A_TEAM_REROLL, "false");
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_ne!(out.action, StepAction::Continue, "bb2020 Piling On grants no canPileOnOpponent");
        assert!(!matches!(out.prompt, Some(AgentPrompt::PilingOn { .. })),
            "no PilingOn dialog under bb2020, got {:?}", out.prompt);
    }

    #[test]
    fn bb2016_no_piling_on_skill_publishes_injury_result_not_steady_footing() {
        // bb2016 has no Steady Footing step; the injury must be published as INJURY_RESULT
        // (StepApothecary applies it), mirroring Java bb2016 PilingOnBehaviour (line 149).
        let mut game = make_game_with_rules(Rules::Bb2016);
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))),
            "bb2016 must publish INJURY_RESULT for StepApothecary");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "bb2016 must NOT wrap the injury in a SteadyFootingContext (no Steady Footing step)");
        // The defender must be dropped (PRONE) inline, as Java's dropPlayer(defender) does.
        assert_eq!(game.field_model.player_state("def").unwrap().base(), ffb_model::enums::PS_PRONE);
    }

    #[test]
    fn bb2020_piling_on_declined_publishes_using_piling_on_false() {
        let mut game = make_game_with_rules(Rules::Bb2020);
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::PilingOn, use_skill: false },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingPilingOn(false))));
        // Java bb2020 PilingOnBehaviour :157 publishes DROP_PLAYER_CONTEXT + INJURY_RESULT
        // directly — Steady Footing is bb2025-only, and the multi-block evaluation sequence
        // contains no SteadyFooting step to unwrap a wrapped context.
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "bb2020 must NOT wrap the defender drop in a SteadyFootingContext");
    }

    /// Java bb2016 PilingOnBehaviour :79-80: `usingPilingOn && (!usesATeamReroll ||
    /// useReRoll(TEAM_RE_ROLL))` -- the re-roll is spent only for a USED Piling On. Rust spent it
    /// on a decline too (R3.2i, chaos_dwarf_sk bb2016 seed 1003726: an extra "Team ReRoll" report
    /// after `pilingOn used=false`).
    #[test]
    fn a_declined_piling_on_spends_no_team_re_roll() {
        let mut game = make_game_with_rules(Rules::Bb2016);
        game.options.set(PILING_ON_USES_A_TEAM_REROLL, "true");
        game.home_playing = true;
        game.turn_data_home.rerolls = 2;
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::PilingOn, use_skill: false },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(game.turn_data_home.rerolls, 2, "a declined Piling On keeps the team re-roll");
    }

    /// Java bb2016 PilingOnBehaviour :104 publishes the defender's `dropPlayer` parameters before
    /// the dialog (:141); they reach the stack whatever the answer. Rust computed them into a local
    /// and lost them on the dialog's early return, so a ball-carrying defender's ball never
    /// bounced after a declined Piling On (R3.2i, chaos_dwarf_sk bb2016 seed 1003731).
    #[test]
    fn the_defenders_ball_bounces_after_the_piling_on_answer() {
        let mut game = make_game_with_rules(Rules::Bb2016);
        game.options.set(PILING_ON_USES_A_TEAM_REROLL, "true");
        game.home_playing = true;
        game.turn_data_home.rerolls = 2;
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(6, 5));
        game.field_model.ball_in_play = true;
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let first = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(first.prompt, Some(AgentPrompt::PilingOn { .. })), "Piling On offered");
        // Java bb2016 PilingOnBehaviour :141-142: the DialogPilingOnParameter is on the game.
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::PilingOn(p)) => {
                assert_eq!(p.player_id.as_deref(), Some("atk"));
                assert!(p.uses_a_team_reroll);
                let armor_broken = step.injury_result_defender.as_ref().unwrap().injury_context.is_armor_broken();
                assert_eq!(p.re_roll_injury, armor_broken);
            }
            other => panic!("expected the pilingOn dialog on the game, got {other:?}"),
        }
        let out = step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::PilingOn, use_skill: false },
            &mut game, &mut GameRng::new(0),
        );
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::CatchScatterThrowInMode(crate::step::framework::CatchScatterThrowInMode::ScatterBall))),
            "the defender's ball scatters, got {:?}", out.published);
    }

    #[test]
    fn bb2020_piling_on_accepted_marks_skill_used_and_drops_attacker() {
        let mut game = make_game_with_rules(Rules::Bb2020);
        // PILING_ON_USES_A_TEAM_REROLL factory default is `true` (reroll variant); disable it to
        // exercise the classic bb2020 piling-on where the attacker is dropped prone.
        game.options.set(PILING_ON_USES_A_TEAM_REROLL, "false");
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::PilingOn, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        // Java actingPlayer.markSkillUsed: the activation's set (the Player too only when the
        // edition's usage type tracks it outside the activation).
        assert!(
            game.acting_player.used_skills.contains(&ffb_model::enums::SkillId::PilingOn),
            "PilingOn should be marked used on the acting attacker"
        );
        assert_eq!(game.field_model.player_state("atk").unwrap().base(), ffb_model::enums::PS_PRONE);
    }

    #[test]
    fn bb2020_piling_on_accepted_publishes_fresh_using_piling_on_and_steady_footing() {
        let mut game = make_game_with_rules(Rules::Bb2020);
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::UseSkill { skill_id: ffb_model::enums::SkillId::PilingOn, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingPilingOn(true))));
        // Java bb2020 publishes the re-rolled defender injury via DROP_PLAYER_CONTEXT +
        // INJURY_RESULT directly (PilingOnBehaviour :157) — no SteadyFootingContext in bb2020.
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))),
            "re-rolled defender InjuryResult should be published via DROP_PLAYER_CONTEXT");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "bb2020 must NOT wrap the defender drop in a SteadyFootingContext");
    }

}
