/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.mixed.DauntlessBehaviour (BB2020 +
/// BB2025), its StepDauntless modifier (priority 2): the Dauntless roll, Blind Rage's re-roll of a
/// failed one, the team re-roll offer, and the Indomitable dialog after a success (the choice is
/// resolved by `IndomitableBehaviour`, priority 3). `bb2016.DauntlessBehaviour` is its own class.
///
/// The second Java modifier is the multi-block roll on StepDauntlessMultiple
/// (`DauntlessMultipleStepModifier`, an AbstractStepModifierMultipleBlock).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::mixed::abstract_step_modifier_multiple_block::{AbstractStepModifierMultipleBlock, MultipleRollsHookState};
use ffb_model::model::player::Player;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_dauntless::{DauntlessStatus, StepDauntlessHookState};
use crate::step::framework::{StepAction, StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::mechanics::minimum_roll_dauntless;
use ffb_model::enums::{ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::report_dauntless_roll::ReportDauntlessRoll;
use ffb_model::util::rng::GameRng;

pub struct DauntlessBehaviour;

impl DauntlessBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DauntlessStepModifier));
        sb.register_step_modifier(Box::new(DauntlessMultipleStepModifier));
        registry.register(SkillId::Dauntless, sb);
    }
}

/// Java: `new AbstractStepModifierMultipleBlock<StepDauntlessMultiple, StepStateMultipleRolls>()`.
pub struct DauntlessMultipleStepModifier;

impl StepModifierTrait for DauntlessMultipleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::DauntlessMultiple }

    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<MultipleRollsHookState>().expect("MultipleRollsHookState");
        self.execute_multiple(game, rng, hs);
        false
    }
}

impl AbstractStepModifierMultipleBlock for DauntlessMultipleStepModifier {
    fn re_rolled_action(&self) -> &'static str { "DAUNTLESS" }

    /// Java: effectiveStrength = max(1, ST - 2); a roll when it is below the opponent's and within 6.
    fn requires_roll(&self, _game: &Game, acting_player: &Player, opponent_player: &Player) -> bool {
        let effective_strength = (acting_player.strength_with_modifiers() - 2).max(1);
        let opponent_strength = opponent_player.strength_with_modifiers();
        effective_strength < opponent_strength && effective_strength + 6 > opponent_strength
    }

    fn can_be_skipped(&self, _game: &Game, acting_player: &Player) -> bool {
        !acting_player.has_skill_property(NamedProperties::CAN_ROLL_TO_MATCH_OPPONENTS_STRENGTH)
    }

    /// Java: minimumRollDauntless(attackerBaseStrength, opponent ST + multiBlockDefenderModifier()
    /// (0 in bb2020 / bb2025)).
    fn minimum_roll(&self, _game: &Game, acting_player: &Player, opponent_player: &Player) -> i32 {
        let attacker_base_strength = (acting_player.strength_with_modifiers() - 2).max(1);
        minimum_roll_dauntless(attacker_base_strength, opponent_player.strength)
    }

    /// Java: the multi-block ReportDauntlessRoll names its target and carries its strength.
    fn add_report(&self, game: &mut Game, player_id: &str, may_block: bool, actual_roll: i32, minimum_roll: i32,
                  re_rolling: bool, current_target_id: &str) {
        let strength = game.player(current_target_id).map(|p| p.strength_with_modifiers()).unwrap_or(0);
        game.report_list.add(ReportDauntlessRoll::new(Some(player_id.to_string()), may_block, actual_roll,
            minimum_roll, re_rolling, strength, Some(current_target_id.to_string())));
    }

    /// Blind Rage, the only skill re-roll source for DAUNTLESS; Java only finds it, never marks it.
    fn unused_re_roll_source(&self, game: &Game, acting_player_id: &str) -> Option<ReRollSource> {
        game.player(acting_player_id)
            .filter(|p| p.has_skill(SkillId::BlindRage) && !p.used_skills.contains(&SkillId::BlindRage))
            .map(|_| ReRollSource::new("Blind Rage"))
    }

    /// Java: publishParameter(PLAYER_ID_DAUNTLESS_SUCCESS, successfulId).
    fn successful_roll_callback(&self, outcome: StepOutcome, successful_id: &str) -> StepOutcome {
        outcome.publish(StepParameter::PlayerIdDauntlessSuccess(successful_id.to_string()))
    }
}

impl Default for DauntlessBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: `new StepModifier<StepDauntless, StepState>(2)`.
pub struct DauntlessStepModifier;

impl StepModifierTrait for DauntlessStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Dauntless }

    fn priority(&self) -> i32 { 2 }

    /// Java: handleExecuteStepHook(StepDauntless step, StepState state); returns stopProcessing.
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDauntlessHookState>().expect("StepDauntlessHookState");
        execute(game, rng, hs)
    }
}

fn execute(game: &mut Game, rng: &mut GameRng, hs: &mut StepDauntlessHookState) -> bool {
    let st = &mut hs.state;
    let player_id = match game.acting_player.player_id.clone() {
        Some(id) => id,
        None => {
            hs.outcome = Some(StepOutcome::next());
            return false;
        }
    };
    let mut outcome = StepOutcome::next();
    let mut do_next_step = true;
    let mut stop_processing = false;

    // Java: if (state.status == null && hasSkill(actingPlayer, skill) && strengthInRange
    //           && !state.usesSpecialAction())
    if st.status.is_none() {
        let re_rolled = st.re_rolled_action.as_deref() == Some("DAUNTLESS");
        let eligible = re_rolled || {
            let has_dauntless = game.player(&player_id)
                .map(|p| p.has_skill(SkillId::Dauntless) && !p.used_skills.contains(&SkillId::Dauntless))
                .unwrap_or(false);
            has_dauntless && !st.uses_special_action()
        };
        // Java: actingPlayer.getStrength() -- raw strength, no modifiers.
        let attacker_st = game.player(&player_id).map(|p| p.strength).unwrap_or(3);
        // Java: game.getDefender().getStrengthWithModifiers().
        let defender_st = game.defender_id.as_ref()
            .and_then(|id| game.player(id))
            .map(|p| p.strength_with_modifiers())
            .unwrap_or(3);
        let in_range = attacker_st < defender_st && attacker_st + 6 > defender_st;

        if eligible && in_range {
            // Java: if (reRolledAction == DAUNTLESS) { if (source == null || !useReRoll) doDauntless = false }
            let mut do_roll = true;
            if re_rolled {
                match st.re_roll_source.clone() {
                    Some(source_name) => {
                        if !use_reroll(game, &ReRollSource::new(source_name.as_str()), &player_id, rng) {
                            do_roll = false;
                        }
                    }
                    None => do_roll = false,
                }
            }
            if do_roll {
                let min_roll = minimum_roll_dauntless(attacker_st, defender_st);
                let mut roll = rng.d6();
                let mut success = roll >= min_roll;
                let mut events: Vec<GameEvent> = vec![GameEvent::DauntlessRoll {
                    player_id: player_id.clone(),
                    roll,
                    success,
                }];

                // Java: if (!successful) { reRollSource = UtilCards.getUnusedRerollSource(actingPlayer,
                //   DAUNTLESS); if (reRollSource != null) { report; roll again; report the re-roll } }
                // Blind Rage is the only skill re-roll source for DAUNTLESS. Java never marks it used
                // here, so it applies to every failed Dauntless roll.
                if !success && !re_rolled {
                    let has_blind_rage = game.player(&player_id)
                        .map(|p| p.has_skill(SkillId::BlindRage) && !p.used_skills.contains(&SkillId::BlindRage))
                        .unwrap_or(false);
                    if has_blind_rage {
                        // Java DauntlessBehaviour (mixed :81) uses the 6-arg constructor: no defender.
                        game.report_list.add(ReportDauntlessRoll::new(
                            Some(player_id.clone()), success, roll, min_roll, false, defender_st, None,
                        ));
                        roll = rng.d6();
                        success = roll >= min_roll;
                        st.re_rolled_action = Some("DAUNTLESS".into());
                        st.re_roll_source = Some("Blind Rage".into());
                        // Java: ReportReRoll(playerId, reRollSource, successful, minimumRoll).
                        game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
                            Some(player_id.clone()),
                            ReRollSource::new("Blind Rage"),
                            success,
                            min_roll,
                        ));
                        events.push(GameEvent::DauntlessRoll { player_id: player_id.clone(), roll, success });
                    }
                }

                let reported_rerolled = st.re_rolled_action.as_deref() == Some("DAUNTLESS")
                    && st.re_roll_source.is_some();
                game.report_list.add(ReportDauntlessRoll::new(
                    Some(player_id.clone()), success, roll, min_roll, reported_rerolled, defender_st, None,
                ));
                for event in events { outcome = outcome.with_event(event); }

                if success {
                    outcome = outcome.publish(StepParameter::SuccessfulDauntless(true));
                    // Java: Skill indomitable = UtilCards.getUnusedSkillWithProperty(actingPlayer,
                    //   canDoubleStrengthAfterDauntless); if (indomitable != null) { WAITING_FOR_SKILL_USE; dialog }
                    let indomitable = game.player(&player_id)
                        .filter(|p| p.has_skill(SkillId::Indomitable) && !p.used_skills.contains(&SkillId::Indomitable))
                        .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_DOUBLE_STRENGTH_AFTER_DAUNTLESS));
                    if let Some(skill) = indomitable {
                        do_next_step = false;
                        st.status = Some(DauntlessStatus::WaitingForSkillUse);
                        let stop_turn_timer = game.active_team().players.iter().any(|p| p.id == player_id);
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                    player_id: Some(player_id.clone()),
                                    skill: Some(skill),
                                    minimum_roll: 0,
                                    ..Default::default()
                                },
                            ),
                            stop_turn_timer,
                        );
                        outcome = outcome.with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: player_id.clone(),
                            skill_id: skill as u16,
                            skill_name: format!("{:?}", skill),
                        });
                    }
                } else if !re_rolled && !reported_rerolled {
                    // Java: `else if (!reRolled && askForReRollIfAvailable(...)) { doNextStep = false;
                    // stopProcessing = true; }` -- `reRolled` is read after the Blind Rage re-roll.
                    if let Some(prompt) = ask_for_reroll_if_available(game, "DAUNTLESS", min_roll, false) {
                        st.re_rolled_action = Some("DAUNTLESS".into());
                        st.re_roll_source = Some("TRR".into());
                        do_next_step = false;
                        stop_processing = true;
                        outcome = outcome.with_prompt(prompt);
                    }
                }
            }
        }
    }

    outcome.action = if do_next_step { StepAction::NextStep } else { StepAction::Continue };
    hs.outcome = Some(outcome);
    stop_processing
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;

    #[test]
    fn bb2020_and_bb2025_register_this_class() {
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::Dauntless).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains("::mixed::dauntless_behaviour::"), "{rules:?}: {name}");
        }
    }
}
