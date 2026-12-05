/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.ThrowTeamMateBehaviour.
///
/// The edition's StepThrowTeamMate holds the state and calls the hooks; the throw roll, its
/// modifiers, the result and the re-roll are this class (moved out of the step, FINISH_BACKLOG
/// R4.3b).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::registry::SkillRegistry;
use ffb_model::enums::SkillId;
use crate::step::bb2016::ttm::step_throw_team_mate::*;
use ffb_model::enums::ReRollSource;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::game::Game;
use ffb_model::events::GameEvent;
use ffb_model::enums::PassOutcome;
use ffb_model::util::rng::GameRng;
use ffb_model::report::bb2016::report_throw_team_mate_roll::ReportThrowTeamMateRoll;
use ffb_mechanics::bb2016::pass_mechanic::PassMechanic as Bb2016PassMechanic;
use ffb_mechanics::modifiers::pass_context::PassContext;
use ffb_mechanics::modifiers::pass_modifier_factory::PassModifierFactory;
use ffb_mechanics::pass_mechanic::PassMechanic as PassMechanicTrait;
use crate::step::framework::{StepOutcome, StepId};
use crate::step::generator::bb2016::scatter_player::{ScatterPlayer, ScatterPlayerParams};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use crate::step::abstract_step_with_re_roll::find_skill_reroll_source;

pub struct ThrowTeamMateBehaviour;

impl ThrowTeamMateBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(ThrowTeamMateStepModifier));
        registry.register(SkillId::ThrowTeamMate, sb);
    }
}

impl Default for ThrowTeamMateBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: the anonymous StepModifier<StepThrowTeamMate, StepState>, priority 2.
pub struct ThrowTeamMateStepModifier;

impl crate::model::step_modifier::StepModifierTrait for ThrowTeamMateStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::ThrowTeamMate }

    fn priority(&self) -> i32 { 2 }

    /// Java: ThrowTeamMateBehaviour.handleExecuteStepHook(StepThrowTeamMate step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepThrowTeamMateHookState>().expect("StepThrowTeamMateHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepThrowTeamMateState {
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: actingPlayer.setHasPassed(true); game.setConcessionPossible(false); turnData.setPassUsed(true)
        game.acting_player.has_passed = true;
        game.concession_possible = false;
        let turn_data = if game.home_playing {
            &mut game.turn_data_home
        } else {
            &mut game.turn_data_away
        };
        turn_data.pass_used = true;

        // Java: if (ReRolledActions.THROW_TEAM_MATE == getReRolledAction()) { useReRoll or goto failure }
        let mut do_roll = true;
        if self.re_rolled_action.as_deref() == Some("THROW_TEAM_MATE") {
            do_roll = false;
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let thrower_id = game.acting_player.player_id.clone().unwrap_or_default();
                let source = ReRollSource::new(source_name);
                if use_reroll(game, &source, &thrower_id, rng) {
                    do_roll = true;
                }
            }
            if !do_roll {
                return StepOutcome::goto(&self.goto_label_on_failure);
            }
        }

        if do_roll {
            let thrower_id = match game.acting_player.player_id.clone() {
                Some(id) => id,
                None => return StepOutcome::next(),
            };

            let thrower_coord = game.field_model.player_coordinate(&thrower_id);
            let pass_coord = game.pass_coordinate;

            let pass_mechanic = Bb2016PassMechanic::new();
            let passing_distance = match pass_mechanic.find_passing_distance(game, thrower_coord, pass_coord, true) {
                Some(d) => d,
                None => return StepOutcome::next(),
            };

            // Java: passModifierFactory.findModifiers(new PassContext(game, thrower, passingDistance, true))
            // — REGULAR (weather, e.g. Blizzard/Very Sunny) + TACKLEZONE (isAffectedByTackleZones is
            // always true when context.isTtm()) + DISTURBING_PRESENCE + skill modifiers (notably
            // bb2016.ThrowTeamMate itself registers a "+1 Throw Team-Mate" penalty whenever isTtm(),
            // plus Accurate/StrongArm/Stunty) + card modifiers.
            let thrower_player = match game.player(&thrower_id) {
                Some(p) => p,
                None => return StepOutcome::next(),
            };
            let factory = PassModifierFactory::for_rules(game.rules);
            let ctx = PassContext::new(game, thrower_player, passing_distance, true);
            let collection_mods = factory.find_modifiers(&ctx);
            let skill_mods = factory.find_skill_modifiers(&ctx);
            let card_mods = factory.find_card_modifiers(&ctx);
            let modifier_total: i32 = collection_mods.iter().map(|m| m.get_modifier()).sum::<i32>()
                + skill_mods.iter().map(|m| m.get_modifier()).sum::<i32>()
                + card_mods.iter().map(|m| m.get_modifier()).sum::<i32>();
            let modifier_names: Vec<String> = collection_mods.iter().map(|m| m.get_name().to_string())
                .chain(skill_mods.iter().map(|m| m.get_name().to_string()))
                .chain(card_mods.iter().map(|m| m.get_name().to_string()))
                .collect();

            // Java: TtmMechanic.minimumRoll(distance, modifiers) = max(2, 2 + modifierSum)
            //       modifierSum = sum(modifiers) - distance.getModifier2016()
            self.minimum_roll = (2 + (modifier_total - passing_distance.modifier_2016())).max(2);

            let roll = rng.d6();

            // Java: successful = !DiceInterpreter.isPassFumble(roll, passingDistance, passModifiers)
            let successful = !is_ttm_fumble(roll, passing_distance, modifier_total);

            // Java: boolean reRolled = (getReRolledAction() == THROW_TEAM_MATE && getReRollSource() != null);
            //       getResult().addReport(new ReportThrowTeamMateRoll(...))
            let re_rolled = self.re_rolled_action.as_deref() == Some("THROW_TEAM_MATE") && self.re_roll_source.is_some();
            game.report_list.add(ReportThrowTeamMateRoll::new(
                Some(thrower_id.clone()),
                successful,
                roll,
                self.minimum_roll,
                re_rolled,
                modifier_names,
                // Java serialises the PassingDistance by NAME ("Quick Pass"), not the Debug form.
                Some(passing_distance.name().to_string()),
                self.thrown_player_id.clone().unwrap_or_default(),
            ));

            // Coverage: `GameEvent::ThrowTeamMateRoll` had no construction site in the engine, so a
            // roll behind 14,762 ThrowTeamMate activations reported nothing. Report-only.
            let roll_event = GameEvent::ThrowTeamMateRoll {
                // BB2016 never sets `game.thrower_id` (only the BB2025 step does), so read the local.
                thrower_id: thrower_id.clone(),
                thrown_id: self.thrown_player_id.clone().unwrap_or_default(),
                roll,
                // BB2016's TTM has no accuracy grades — `is_ttm_fumble` is the whole result — so the
                // report carries the only two outcomes this edition can produce.
                result: if successful { PassOutcome::Complete } else { PassOutcome::Fumble },
            };

            if successful {
                // Java: scattersSingleDirection = thrownPlayer.hasSkillProperty(ttmScattersInSingleDirection)
                let scatters_single = self.thrown_player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION))
                    .unwrap_or(false);

                // Java: push ScatterPlayer sequence
                let scatter_params = ScatterPlayerParams {
                    thrown_player_id: self.thrown_player_id.clone(),
                    thrown_player_state: self.thrown_player_state,
                    thrown_player_has_ball: self.thrown_player_has_ball,
                    thrown_player_coordinate: thrower_coord,
                    throw_scatter: true,
                    has_swoop: scatters_single,
                };
                let seq = ScatterPlayer::build_sequence(&scatter_params);
                return StepOutcome::next().push_seq(seq).with_event(roll_event);
            } else {
                // Java: if (getReRolledAction() != ReRolledActions.THROW_TEAM_MATE) → try reroll
                if self.re_rolled_action.is_none() {
                    // Java ThrowTeamMateBehaviour (bb2016): setReRolledAction(THROW_TEAM_MATE);
                    // `unusedPassingReroll = UtilCards.getUnusedRerollSource(actingPlayer, PASS)`;
                    // when present showDialog(DialogSkillUseParameter(thrower, its skill,
                    // minimumRoll)) and wait (PassBehaviour's TTM modifier takes the answer), else
                    // askForReRollIfAvailable(..., THROW_TEAM_MATE, minimumRoll, false) or fail.
                    // Rust skipped the Pass skill and asked for a team re-roll (with fumble=true).
                    self.re_rolled_action = Some("THROW_TEAM_MATE".into());
                    let pass_skill = find_skill_reroll_source(game, "PASS").and_then(|src| {
                        game.player(&thrower_id).and_then(|p| p.all_skill_ids().find(|id| format!("{:?}", id) == src.name))
                    });
                    if let Some(skill) = pass_skill {
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                    player_id: Some(thrower_id.clone()),
                                    skill: Some(skill),
                                    minimum_roll: self.minimum_roll,
                                    ..Default::default()
                                },
                            ),
                            false,
                        );
                        return StepOutcome::cont()
                            .with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                                player_id: thrower_id.clone(),
                                skill_id: skill as u16,
                                skill_name: format!("{:?}", skill),
                            })
                            .with_event(roll_event);
                    }
                    if let Some(prompt) = ask_for_reroll_if_available(game, "THROW_TEAM_MATE", self.minimum_roll, false) {
                        self.re_roll_source = Some("TRR".into());
                        return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
                    }
                }
                return StepOutcome::goto(&self.goto_label_on_failure).with_event(roll_event);
            }
        }

        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let name = reg.get(SkillId::ThrowTeamMate).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::throw_team_mate_behaviour::"), "{name}");
    }
}
