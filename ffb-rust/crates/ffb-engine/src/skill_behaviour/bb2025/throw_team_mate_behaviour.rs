/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.ThrowTeamMateBehaviour.
///
/// The edition's StepThrowTeamMate holds the state and calls the hooks; the throw roll, its
/// modifiers, the result and the re-roll are this class (moved out of the step, FINISH_BACKLOG
/// R4.3b).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2025::ttm::step_throw_team_mate::*;
use std::collections::HashSet;
use ffb_model::enums::{PassOutcome, ReRollSource, SkillId};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_throw_team_mate_roll::ReportThrowTeamMateRoll;
use ffb_model::events::GameEvent;
use ffb_mechanics::bb2025::pass_mechanic::PassMechanic as Bb2025PassMechanic;
use ffb_mechanics::bb2025::ttm_mechanic::TtmMechanic as Bb2025TtmMechanic;
use ffb_mechanics::modifiers::pass_modifier::PassModifier;
use ffb_mechanics::modifiers::pass_context::PassContext;
use ffb_mechanics::modifiers::pass_modifier_factory::PassModifierFactory;
use ffb_mechanics::pass_mechanic::PassMechanic as PassMechanicTrait;
use ffb_mechanics::ttm_mechanic::TtmMechanic as TtmMechanicTrait;
use crate::step::framework::{StepOutcome, StepId, StepParameter};
use crate::step::util_server_re_roll::use_reroll;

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
        // Java: actingPlayer.setHasPassed(true); game.setThrowerId; game.setConcessionPossible(false)
        game.acting_player.has_passed = true;
        game.thrower_id = game.acting_player.player_id.clone();
        game.concession_possible = false;

        let rerolled_action_key = if self.kicked { "KICK_TEAM_MATE" } else { "THROW_TEAM_MATE" };
        // BB2020 spends the team's once-per-turn PASS on a Throw Team-Mate
        // (`bb2020/ThrowTeamMateBehaviour` calls setPassUsed, and its `TtmMechanic.isTtmAvailable`
        // is literally `!turnData.isPassUsed()`); BB2025 tracks TTM on its own flag and leaves the
        // pass intact. This shared step runs for both, so under BB2020 a team could throw a
        // team-mate AND still pass in the same turn — visible at the very next activation as
        // java `f0001` vs rust `f0000` (ogre bb2020 seed 6).
        // (bb2025 class since §R4.2: bb2020's is `bb2020/ttm/step_throw_team_mate.rs`.)
        let bb2020 = false;
        let turn_data = if game.home_playing {
            &mut game.turn_data_home
        } else {
            &mut game.turn_data_away
        };
        if self.kicked {
            turn_data.ktm_used = true;
        } else if bb2020 {
            turn_data.pass_used = true;
        } else {
            turn_data.ttm_used = true; // BB2025 uses ttm_used, not pass_used
        }
        // Java ThrowTeamMateBehaviour: UtilServerDialog.hideDialog(step.getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        let mut do_roll = true;
        if self.re_rolled_action.as_deref() == Some(rerolled_action_key) {
            do_roll = false;
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let thrower_id = game.acting_player.player_id.clone().unwrap_or_default();
                let source = ReRollSource::new(source_name);
                if use_reroll(game, &source, &thrower_id, rng) {
                    do_roll = true;
                }
            }
            if !do_roll {
                return self.handle_pass_result();
            }
        }

        if do_roll {
            let thrower_id = match game.acting_player.player_id.clone() {
                Some(id) => id,
                None => return StepOutcome::next(),
            };

            let thrower_coord = game.field_model.player_coordinate(&thrower_id);
            let pass_coord = game.pass_coordinate;

            let pass_mechanic = Bb2025PassMechanic::new();
            let passing_distance = match pass_mechanic.find_passing_distance(game, thrower_coord, pass_coord, true) {
                Some(d) => d,
                None => return StepOutcome::next(),
            };

            let ttm_mechanic = Bb2025TtmMechanic::new();
            // Java: passModifiers = PassModifierFactory.findModifiers(new PassContext(game, thrower,
            //       passingDistance, true)); minimumRoll = ttmMechanic.minimumRoll(distance, passModifiers).
            // Rust previously passed an EMPTY modifier set, so a thrower standing in an opposing tackle
            // zone (e.g. a Treeman at the line of scrimmage) got NO +1 modifier — a roll of 2 evaluated
            // as Inaccurate (throw-scatter 3×d8) instead of Java's Fumble (1×d8 bounce), desyncing the
            // whole TTM (halfling seed 2 i=1). The empty-set minimum_roll/modifier_sum already add the
            // distance modifier; add the factory modifiers (tackle zones, skills, cards) on top, with the
            // PassContext ttm flag = true (so TTM-specific modifier applicability matches Java).
            // The names go in the report (Java's `ReportThrowTeamMateRoll` carries the modifier
            // collection); the sum is what the roll needs.
            let mut ttm_modifier_names: Vec<String> = Vec::new();
            let factory_total: i32 = {
                let factory = PassModifierFactory::for_rules(game.rules);
                if let Some(thrower) = game.player(&thrower_id) {
                    let ctx = PassContext::new(game, thrower, passing_distance, true);
                    let mut total = 0;
                    for m in factory.find_modifiers(&ctx).iter() {
                        ttm_modifier_names.push(m.get_name().to_string());
                        total += m.get_modifier();
                    }
                    for m in factory.find_skill_modifiers(&ctx).iter() {
                        ttm_modifier_names.push(m.get_name().to_string());
                        total += m.get_modifier();
                    }
                    for m in factory.find_card_modifiers(&ctx).iter() {
                        ttm_modifier_names.push(m.get_name().to_string());
                        total += m.get_modifier();
                    }
                    total
                } else { 0 }
            };
            let empty: HashSet<PassModifier> = HashSet::new();
            self.minimum_roll = ttm_mechanic.minimum_roll(passing_distance, &empty) + factory_total;
            let modifier_sum = ttm_mechanic.modifier_sum(passing_distance, &empty) + factory_total;

            let roll = rng.d6();

            // Java: playerCanPass = thrower.getPassing() != 0 (raw PA stat)
            let player_can_pass = game.player(&thrower_id)
                .map(|p| p.passing != 0)
                .unwrap_or(false);
            // Java: evaluatePass(..., thrower.getPassingWithModifiers(), ...) — must use the
            // modified passing value (e.g. temporary PA penalties/bonuses), not the raw stat.
            let passing_value = game.player(&thrower_id)
                .map(|p| p.passing_with_modifiers())
                .unwrap_or(0);

            self.pass_result = Some(if bb2020 {
                evaluate_ttm_pass_bb2020(player_can_pass, passing_value, roll, modifier_sum)
            } else {
                evaluate_ttm_pass_bb2025(player_can_pass, passing_value, roll, modifier_sum)
            });
            let pass_result = self.pass_result.unwrap();

            // Java: successful = ACCURATE || INACCURATE
            let successful = pass_result == PassOutcome::Complete || pass_result == PassOutcome::Inaccurate;

            // Java: ThrowTeamMateBehaviour.handleExecuteStepHook → addReport(new ReportThrowTeamMateRoll(...))
            let re_rolled = self.re_rolled_action.is_some() && self.re_roll_source.is_some();
            // Java serialises `PassResult.name()` (the enum constant) and
            // `PassingDistance.getName()` (the display name); Rust used the Rust variant `Debug`
            // for both ("Inaccurate" / "QuickPass" against Java's "INACCURATE" / "Quick Pass").
            let pass_result_name = Some(match pass_result {
                PassOutcome::Complete => "ACCURATE",
                PassOutcome::Inaccurate => "INACCURATE",
                PassOutcome::Fumble => "FUMBLE",
                PassOutcome::WildlyInaccurate => "WILDLY_INACCURATE",
                PassOutcome::Caught => "CAUGHT",
                PassOutcome::MissedCatch => "MISSED_CATCH",
            }.to_string());
            game.report_list.add(ReportThrowTeamMateRoll::new(
                game.thrower_id.clone(),
                successful,
                roll,
                self.minimum_roll,
                re_rolled,
                ttm_modifier_names.clone(),
                Some(passing_distance.name().to_string()),
                self.thrown_player_id.clone(),
                pass_result_name,
                self.kicked,
            ));

            // Coverage: `GameEvent::ThrowTeamMateRoll` had no construction site in the engine, so a
            // roll behind 14,762 ThrowTeamMate activations reported nothing. Report-only.
            let roll_event = GameEvent::ThrowTeamMateRoll {
                thrower_id: game.thrower_id.clone().unwrap_or_default(),
                thrown_id: self.thrown_player_id.clone().unwrap_or_default(),
                roll,
                result: pass_result,
            };

            // Java bb2025 ThrowTeamMateBehaviour: only an ACCURATE throw skips the re-roll
            // offer — an INACCURATE one still scatters and Java offers to re-roll it BEFORE the
            // scatter (chaos_pact bb2025 seeds 50/97: the goblin throw d6=4 → INACCURATE; Java's
            // driver spends two draws on DialogReRollProperties that Rust never raised, splitting
            // the agents' streams). bb2020's behaviour offers only when the throw was NOT
            // successful (ACCURATE and INACCURATE both skip) — the shared step splits on edition.
            let offer_eligible = pass_result != PassOutcome::Complete;
            if offer_eligible && self.re_rolled_action.is_none() && player_can_pass {
                // bb2025 ThrowTeamMateBehaviour passes the thrower PLAYER (no action-keyed skill
                // source -- Morg 'n' Thorg's The Ballista is not offered on a TTM); bb2020 passes
                // the ACTING player (action-keyed lookup). Star tier: undead vs halfling bb2025.
                // Java bb2025 ThrowTeamMateBehaviour.java:110-114: askForReRollIfAvailable(
                //   gameState, thrower, rerolledAction, minimumRoll, false, null, null, null, null,
                //   messages) with superbTarget = thrower.getPassingWithModifiers() + modifierSum
                //   and messages = buildTtmRerollMessage(thrower, superbTarget, passResult)
                //   (:150-161, null unless INACCURATE). `fumble` is always false; one dialog.
                let messages: Vec<Option<String>> = if pass_result == PassOutcome::Inaccurate {
                    let superb_target = passing_value + modifier_sum;
                    let target_text = if superb_target > 6 {
                        "a natural 6".to_string()
                    } else {
                        format!("{}+", superb_target)
                    };
                    let has_bullseye = game.player(&thrower_id)
                        .map(|p| p.has_skill_property(NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
                        .unwrap_or(false);
                    // §U1.5 BULLSEYE_SCATTER_CHOICE (3d4a1f1db; head ThrowTeamMateBehaviour.java:146):
                    // "... for a Superb result and only two scatters with Bullseye."
                    let bullseye_text = if game.server_revision
                        .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
                    {
                        "only two scatters with Bullseye"
                    } else {
                        "to trigger Bullseye"
                    };
                    vec![Some(if has_bullseye {
                        format!("This is a Subpar result. Re-roll needed: {} for a Superb result and {}.", target_text, bullseye_text)
                    } else {
                        format!("This is a Subpar result. Re-roll for a chance at a Superb result ({}, SPP and easier landing).", target_text)
                    })]
                } else {
                    Vec::new()
                };
                let ask = {
                    let thrower = game.acting_player.player_id.clone();
                    // §U1.5 BALLISTA_RE_ROLL_OFFERED (61df45fe6, master 07-25): 0909
                    // `ThrowTeamMateBehaviour.java:113-114` calls the overload that resolves the
                    // acting player's unused re-roll skill for the action (0909
                    // `UtilServerReRoll.java:104-121`, `getReRollSkill` :146-151) -- The Ballista
                    // is offered;
                    // 3.2.0 :113-114 passed `reRollSkill = null` (tape 1965900).
                    let reroll_skill = if game.server_revision
                        .is_on(ffb_model::model::server_revision::sw::BALLISTA_RE_ROLL_OFFERED)
                    {
                        crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(
                            game, rerolled_action_key, &[])
                    } else {
                        None
                    };
                    crate::step::util_server_re_roll::ask_for_reroll_if_available_with_messages(
                        game, thrower.as_deref(), rerolled_action_key, self.minimum_roll, false, reroll_skill, messages)
                };
                if let Some(prompt) = ask {
                    self.re_rolled_action = Some(rerolled_action_key.into());
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
                }
            }
            if successful {
                // Java: if ACCURATE && hasSkillProperty(canSkipTtmScatterOnSuperbThrow) && usingBullseye == null
                //   show dialog → Continue (wait for Bullseye decision)
                // Headless: auto-decide false (don't use Bullseye)
                let has_bullseye = game.player(&thrower_id)
                    .map(|p| p.has_skill_property(NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
                    .unwrap_or(false);
                // §U1.5 BULLSEYE_SCATTER_CHOICE (3d4a1f1db; head ThrowTeamMateBehaviour.java:94-95,
                // :115-118): an ACCURATE throw only publishes PASS_RESULT; Bullseye is asked in
                // StepSwoop / StepInitScatterPlayer, and USING_BULLSEYE is not published here.
                let bullseye_choice = game.server_revision
                    .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE);
                if bullseye_choice {
                    return self.handle_pass_result().with_event(roll_event);
                }
                if pass_result == PassOutcome::Complete && has_bullseye && self.using_bullseye.is_none() {
                    // Java: showDialog(new DialogSkillUseParameter(thrower, Bullseye, 0)) + CONTINUE.
                    // Rust auto-declined with no prompt, so the coach (and the heuristic's two
                    // skill-use draws) never saw it (star tier: underworld bb2025, a Bullseye troll).
                    let sid = game.player(&thrower_id)
                        .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
                        .unwrap_or(SkillId::Bullseye);
                    // Java: showDialog(new DialogSkillUseParameter(thrower.getId(),
                    //   thrower.getSkillWithProperty(canSkipTtmScatterOnSuperbThrow), 0), false)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: Some(thrower_id.clone()),
                                skill: Some(sid),
                                minimum_roll: 0,
                                ..Default::default()
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont()
                        .with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: thrower_id.clone(),
                            skill_id: sid as u16,
                            skill_name: format!("{:?}", sid),
                        })
                        .with_event(roll_event);
                }

                // Java StepThrowTeamMate only rolls the throw here and advances — the scatter itself
                // is pushed by the following StepDispatchScatterPlayer (which reads PASS_RESULT +
                // USING_BULLSEYE). Rust previously ALSO pushed a ScatterPlayer sequence here, so the
                // thrown player scattered TWICE (the first from the correct dice, the second an extra
                // that desynced the whole throw — ogre seed 1 i=2). Just publish the result params.
                return self.handle_pass_result()
                    .with_event(roll_event)
                    .publish(StepParameter::UsingBullseye(self.using_bullseye.unwrap_or(false)));
            } else {
                return self.handle_pass_result().with_event(roll_event);
            }
        }

        StepOutcome::next()
    }

    pub(crate) fn handle_pass_result(&self) -> StepOutcome {
        let result = self.pass_result.unwrap_or(PassOutcome::Fumble);
        StepOutcome::next().publish(StepParameter::PassResultParam(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2025);
        let name = reg.get(SkillId::ThrowTeamMate).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2025::throw_team_mate_behaviour::"), "{name}");
    }
}
