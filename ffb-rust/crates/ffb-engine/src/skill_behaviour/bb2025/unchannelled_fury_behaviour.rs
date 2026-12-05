/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.UnchannelledFuryBehaviour.
///
/// The mixed StepUnchannelledFury (bb2020 + bb2025) holds the state and calls the hooks; the roll,
/// the re-roll, the Fury of the Blood God offer and `cancelPlayerAction` are this class.
/// `bb2020.UnchannelledFuryBehaviour` is the same but for cancelPlayerAction's switch (bb2020: a
/// TTM spends the PASS, no KICK_EM_BLITZ / PUNT cases), the `bb2025` flag.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::mixed::step_unchannelled_fury::{SkillChoiceStatus, StepUnchannelledFuryHookState, StepUnchannelledFuryState};
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
#[allow(unused_imports)]
use ffb_model::enums::{PlayerAction, PS_PRONE, PS_STANDING, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
#[allow(unused_imports)]
use ffb_model::model::skill_use::SkillUse;
#[allow(unused_imports)]
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::mechanics::minimum_roll_confusion;

pub struct UnchannelledFuryBehaviour;

impl UnchannelledFuryBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(UnchannelledFuryStepModifier));
        registry.register(SkillId::UnchannelledFury, sb);
    }
}

impl Default for UnchannelledFuryBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct UnchannelledFuryStepModifier;

impl StepModifierTrait for UnchannelledFuryStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::UnchannelledFury }

    fn priority(&self) -> i32 { 0 }

    /// Java: UnchannelledFuryBehaviour.handleExecuteStepHook(StepUnchannelledFury step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepUnchannelledFuryHookState>().expect("StepUnchannelledFuryHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng, true));
        false
    }
}

impl StepUnchannelledFuryState {
    /// Java: UnchannelledFuryBehaviour.handleExecuteStepHook (inlined).
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng, bb2025: bool) -> StepOutcome {
        // Java: if (!game.getTurnMode().checkNegatraits()) → NEXT_STEP
        if !game.turn_mode.check_negatraits() {
            return StepOutcome::next();
        }

        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: if (state.status == SKILL_CHOICE_YES) — FuryOfTheBloodGod dialog accepted
        if self.status == Some(SkillChoiceStatus::Yes) {
            // Java: actingPlayer.markSkillUsed(canPerformTwoBlocksAfterFailedFury)
            //       step.publishParameter(ALLOW_SECOND_BLOCK_ACTION, true) → NextStep
            // Java `actingPlayer.markSkillUsed(skill)` also marks the PLAYER when the usage type is
            // tracked outside the activation -- and Fury of the Blood God is ONCE_PER_GAME. Marking
            // only the acting player let it be offered (and drawn for) again on the next failed
            // fury (bb2025 khemri vs chaos_pact seed 17, turn 3: Rust offered, Java did not).
            if let Some(pid) = game.acting_player.player_id.clone() {
                crate::step::util_server_steps::mark_skill_used(game, &pid, SkillId::FuryOfTheBloodGod);
            } else {
                game.acting_player.used_skills.insert(SkillId::FuryOfTheBloodGod);
            }
            return StepOutcome::next()
                .publish(StepParameter::AllowSecondBlockAction(true));
        }

        // Java: if (state.status == SKILL_CHOICE_NO) — FuryOfTheBloodGod dialog declined
        if self.status == Some(SkillChoiceStatus::No) {
            cancel_unchannelled_fury_action(game, &player_id, bb2025);
            return self.goto_failure(&player_id);
        }

        // Java: if (UtilCards.hasSkill(actingPlayer, skill))
        let has_uf = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::UnchannelledFury))
            .unwrap_or(false);

        if !has_uf {
            return StepOutcome::next();
        }

        // Java: if (UNCHANNELLED_FURY == reRolledAction && (source == null || !useReRoll)) → skip roll
        let skip_roll = if self.re_rolled_action.as_deref() == Some("UNCHANNELLED_FURY") {
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                !use_reroll(game, &source, &player_id, rng)
            } else {
                true // player declined re-roll
            }
        } else {
            false
        };

        if skip_roll {
            // Re-roll declined or token exhausted — check for FuryOfTheBloodGod dialog.
            // Java (UnchannelledFuryBehaviour, this exact branch): `playerAction == PlayerAction.BLOCK`
            // — an *exact* BLOCK check, unlike the broader `isBlockAction()` used in the
            // failed-roll branch further below (which also covers VICIOUS_VINES, BREATHE_FIRE,
            // CHAINSAW, STAB, PROJECTILE_VOMIT, CHOMP).
            let player_action = game.acting_player.player_action;
            if self.has_unused_fury_of_blood_god(game, &player_id)
                && player_action == Some(PlayerAction::Block)
            {
                // Java: showDialog(DialogSkillUseParameter(actingPlayer, furyOfTheBloodGod, 0)).
                // Rust parked with NO prompt -- a stall (star tier: Scyla Anfingrimm, bb2025).
                Self::show_fury_dialog(game, &player_id);
                return StepOutcome::cont().with_prompt(Self::fury_prompt(&player_id));
            }
            cancel_unchannelled_fury_action(game, &player_id, bb2025);
            return self.goto_failure(&player_id);
        }

        // Java: boolean doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill)
        //
        // `hasUnusedSkill(ACTING PLAYER, ...)` — the per-activation `ActingPlayer.fUsedSkills`,
        // cleared whenever the acting player changes, NOT the persistent `Player`. Reading the
        // persistent set here marked the skill used for the rest of the GAME, so a Minotaur rolled
        // Unchannelled Fury once and never again: every later activation silently skipped the d6,
        // leaving Rust one draw behind Java for the whole rest of the game (chaos bb2020 seed 1,
        // block dice [5,1] against Java's [1,6]). Same bug the BB2025 BoneHeadBehaviour already
        // fixed — see `skill_behaviour/bb2025/bone_head_behaviour.rs:99`.
        let has_uf_skill = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::UnchannelledFury))
            .unwrap_or(false);
        // Java: `boolean doRoll = true` — the hasUnusedSkill test is the ELSE branch, taken only
        // when NO re-roll is in flight (`UnchannelledFuryBehaviour.java:66-84`). Reaching here
        // with reRolledAction matching means the re-roll was CONSUMED (useReRoll succeeded in the
        // skip_roll check above), and Java rolls a FRESH d6 even though the first roll already
        // marked the skill used. Gating that fresh roll on the used-skills set skipped it: chaos
        // bb2025 seed 8 i=34 — Java UF 3-fail, Loner 4-pass, fresh roll 5-pass, dodge 2-fail,
        // armour 2+6 +ArmBar breaks; Rust never drew the fresh die and sat one draw behind the
        // stream, turning the same dodge fail into an unbroken 5+2 armour roll.
        let rerolling = self.re_rolled_action.as_deref() == Some("UNCHANNELLED_FURY");
        let do_roll = rerolling
            || (has_uf_skill
                && !game.acting_player.used_skills.contains(&SkillId::UnchannelledFury));

        if !do_roll {
            return StepOutcome::next();
        }

        // Java: step.commitTargetSelection() → targetSelectionState.commit()
        if let Some(ref mut ts) = game.field_model.target_selection_state {
            ts.commit();
        }
        let roll = rng.d6();
        let player_action = game.acting_player.player_action;
        let good_conditions = good_conditions_for_uf(player_action);
        let min_roll = minimum_roll_confusion(good_conditions);
        // Java `UnchannelledFuryBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);

        // Java: actingPlayer.markSkillUsed(skill) — per-activation, see the `do_roll` note above.
        game.acting_player.used_skills.insert(SkillId::UnchannelledFury);

        // Java `UnchannelledFuryBehaviour` (bb2020:115, bb2025:115):
        //   `addReport(new ReportConfusionRoll(pid, successful, roll, minimumRoll, reRolled, skill))`.
        // Unchannelled Fury was the one negatrait whose step never wrote it — Bone Head, Really
        // Stupid, Take Root, Wild Animal and Animal Savagery all do. The gap was exactly measurable
        // over the 33,000-game matrix: 377,161 `confusionRoll` EVENTS against 373,269 reports.
        //
        // Java computes `reRolled` after the re-roll ask, where `getReRolledAction()` is still the
        // value this pass entered with; Rust sets `self.re_rolled_action` at ask time, so the flag
        // has to be read HERE, before that branch, to mean the same thing.
        let uf_re_rolled = self.re_rolled_action.as_deref() == Some("UNCHANNELLED_FURY")
            && self.re_roll_source.is_some();
        game.report_list.add(ffb_model::report::report_confusion_roll::ReportConfusionRoll::new(
            Some(player_id.clone()),
            successful,
            roll,
            min_roll,
            uf_re_rolled,
            Some(SkillId::UnchannelledFury.category_and_name_for(game.rules).1.to_string()),
        ));
        let event = GameEvent::ConfusionRoll { player_id: player_id.clone(), roll, confused: !successful };

        if successful {
            return StepOutcome::next().with_event(event);
        }

        // Java: failed roll — check for re-roll
        if self.re_rolled_action.is_none() {
            if let Some(prompt) = ask_for_reroll_if_available(game, "UNCHANNELLED_FURY", min_roll, false) {
                self.re_rolled_action = Some("UNCHANNELLED_FURY".into());
                self.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_event(event).with_prompt(prompt);
            }
        }

        // No re-roll available — check for FuryOfTheBloodGod dialog
        if self.has_unused_fury_of_blood_god(game, &player_id)
            && player_action.map(|a| a.is_block_action()).unwrap_or(false)
        {
            // Java: showDialog(DialogSkillUseParameter(actingPlayer, furyOfTheBloodGod, 0)).
            Self::show_fury_dialog(game, &player_id);
            return StepOutcome::cont().with_event(event).with_prompt(Self::fury_prompt(&player_id));
        }

        cancel_unchannelled_fury_action(game, &player_id, bb2025);
        self.goto_failure(&player_id).with_event(event)
    }

    /// Java: `UtilServerDialog.showDialog(step.getGameState(), new DialogSkillUseParameter(
    /// actingPlayer.getPlayerId(), furySkill, 0), true)` -- furySkill is the unused
    /// canPerformTwoBlocksAfterFailedFury skill (Fury of the Blood God, as in `fury_prompt`).
    fn show_fury_dialog(game: &mut Game, player_id: &str) {
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                    player_id: Some(player_id.to_string()),
                    skill: Some(SkillId::FuryOfTheBloodGod),
                    minimum_roll: 0,
                    ..Default::default()
                },
            ),
            true,
        );
    }

    fn fury_prompt(player_id: &str) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: player_id.to_string(),
            skill_id: SkillId::FuryOfTheBloodGod as u16,
            skill_name: format!("{:?}", SkillId::FuryOfTheBloodGod),
        }
    }

    fn goto_failure(&self, _player_id: &str) -> StepOutcome {
        StepOutcome::goto(&self.goto_label_on_failure)
            .publish(StepParameter::EndPlayerAction(true))
    }

    /// Java: `UtilCards.getUnusedSkillWithProperty(ACTING PLAYER, canPerformTwoBlocksAfterFailedFury)`
    /// — the per-activation used-skill set, matching the mark in `handle_command`.
    fn has_unused_fury_of_blood_god(&self, game: &Game, player_id: &str) -> bool {
        // Java `UtilCards.getUnusedSkillWithProperty(actingPlayer, canPerformTwoBlocksAfterFailedFury)`:
        // used this activation OR (tracked outside the activation, ONCE_PER_GAME) used earlier.
        game.player(player_id)
            .map(|p| p.has_skill(SkillId::FuryOfTheBloodGod)
                && !p.used_skills.contains(&SkillId::FuryOfTheBloodGod))
            .unwrap_or(false)
            && !game.acting_player.used_skills.contains(&SkillId::FuryOfTheBloodGod)
    }
}

/// Java: UnchannelledFuryBehaviour.cancelPlayerAction — same as BoneHead but without confusion flag.
/// On failure: set to STANDING (not confused) and deactivate.
///
/// BB2020 and BB2025 editions have slightly different `cancelPlayerAction` switch bodies:
/// - BB2020: PASS/PASS_MOVE/THROW_TEAM_MATE/THROW_TEAM_MATE_MOVE all set `passUsed`; no
///   KICK_EM_BLITZ or PUNT cases.
/// - BB2025: PASS/PASS_MOVE set `passUsed`, THROW_TEAM_MATE/THROW_TEAM_MATE_MOVE set `ttmUsed`
///   separately; BLITZ/BLITZ_MOVE/KICK_EM_BLITZ set `blitzUsed`; adds PUNT/PUNT_MOVE → `puntUsed`.
/// Neither edition's switch includes STAND_UP_BLITZ.
pub fn cancel_unchannelled_fury_action(game: &mut Game, player_id: &str, is_bb2025: bool) {
    match game.acting_player.player_action {
        Some(PlayerAction::Blitz) | Some(PlayerAction::BlitzMove) => {
            game.turn_data_mut().blitz_used = true;
        }
        Some(PlayerAction::KickEmBlitz) if is_bb2025 => {
            game.turn_data_mut().blitz_used = true;
        }
        Some(PlayerAction::KickTeamMate) | Some(PlayerAction::KickTeamMateMove) => {
            game.turn_data_mut().ktm_used = true;
        }
        Some(PlayerAction::Pass) | Some(PlayerAction::PassMove) => {
            game.turn_data_mut().pass_used = true;
        }
        Some(PlayerAction::ThrowTeamMate) | Some(PlayerAction::ThrowTeamMateMove) => {
            if is_bb2025 {
                game.turn_data_mut().ttm_used = true;
            } else {
                game.turn_data_mut().pass_used = true;
            }
        }
        Some(PlayerAction::HandOver) | Some(PlayerAction::HandOverMove) => {
            game.turn_data_mut().hand_over_used = true;
        }
        Some(PlayerAction::Foul) | Some(PlayerAction::FoulMove) => {
            let allows_additional_foul = game.player(player_id)
                .map(|p| p.has_skill_property(NamedProperties::ALLOWS_ADDITIONAL_FOUL))
                .unwrap_or(false);
            if !allows_additional_foul {
                game.turn_data_mut().foul_used = true;
            }
        }
        Some(PlayerAction::SecureTheBall) => {
            game.turn_data_mut().secure_the_ball_used = true;
        }
        Some(PlayerAction::Punt) | Some(PlayerAction::PuntMove) if is_bb2025 => {
            game.turn_data_mut().punt_used = true;
        }
        _ => {}
    }

    if let Some(state) = game.field_model.player_state(player_id) {
        // Java: if standing_up → changeBase(PRONE).changeActive(false)
        //       else → changeBase(STANDING).changeActive(false)
        let new_state = if game.acting_player.standing_up {
            state.change_base(PS_PRONE).change_active(false)
        } else {
            state.change_base(PS_STANDING).change_active(false)
        };
        game.field_model.set_player_state(player_id, new_state);
    }

    game.pass_coordinate = None;
    // Java: targetSelectionState.failed()
    if let Some(ref mut ts) = game.field_model.target_selection_state {
        ts.failed();
    }
    // Java: setSound(SoundId.ROAR) — client-only
}

/// Java: goodConditions = BlitzMove | isKickingDowned | Blitz | isBlockAction | MultipleBlock | StandUpBlitz
pub fn good_conditions_for_uf(player_action: Option<PlayerAction>) -> bool {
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editions_register_their_classes() {
        use ffb_model::enums::Rules;
        for (rules, module) in [(Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::UnchannelledFury).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
