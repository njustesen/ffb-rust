/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.PassBehaviour, its
/// StepHailMaryPass modifier: the Hail Mary roll, the Pass skill and team re-rolls, the result.
///
/// The edition's StepHailMaryPass holds the state and calls the hooks (moved out of the step,
/// FINISH_BACKLOG R4.3b). The command hooks (the Pass skill re-roll answer on StepPass /
/// StepHailMaryPass, the THROW_TEAM_MATE one on StepThrowTeamMate) are still handled in the steps.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2016::pass::step_hail_mary_pass::*;
use ffb_model::enums::{PassOutcome, PlayerAction, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::enums::PassingDistance;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::prompts::AgentPrompt;
use crate::action::Action;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepOutcome, StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

pub struct PassBehaviour;

impl PassBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(PassStepModifier));
        sb.register_step_modifier(Box::new(PassStepPassModifier));
        sb.register_step_modifier(Box::new(PassThrowTeamMateModifier));
        registry.register(SkillId::Pass, sb);
    }
}

impl Default for PassBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: StepModifier<StepHailMaryPass, StepHailMaryPass.StepState>.
pub struct PassStepModifier;

impl crate::model::step_modifier::StepModifierTrait for PassStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::HailMaryPass }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleCommandHook -- setReRolledAction(PASS); setReRollSource(isSkillUsed ? PASS : null).
    /// (The modifying-skill and Safe Pass answers never reach it: the step routes them first.)
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: ffb_model::enums::SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        set_re_roll(step_state, "PASS", skill_used)
    }

    /// Java: PassBehaviour.handleExecuteStepHook(StepHailMaryPass step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepHailMaryPassHookState>().expect("StepHailMaryPassHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepHailMaryPassState {
    /// Java: `PassBehaviour.handleExecuteStepHook` for `StepHailMaryPass`.
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let (thrower_id, thrower_action) = match (game.thrower_id.clone(), game.thrower_action) {
            (Some(id), Some(a)) => (id, a),
            _ => return StepOutcome::next(),
        };

        let is_bomb = thrower_action == PlayerAction::HailMaryBomb;
        if is_bomb {
            game.field_model.bomb_moving = true;
        } else {
            game.field_model.ball_moving = true;
        }

        let re_rolled = self.re_rolled_action.as_deref() == Some("PASS");
        let do_roll;
        let mut do_next_step = false;

        if re_rolled {
            // Java: if (source == null || !useReRoll(...)) → doRoll=false, doNextStep=true
            if let Some(ref source_str) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_str.as_str());
                if use_reroll(game, &source, &thrower_id, rng) {
                    do_roll = true;
                } else {
                    do_roll = false;
                    do_next_step = true;
                }
            } else {
                do_roll = false;
                do_next_step = true;
            }
        } else {
            do_roll = true;
        }

        if do_roll {
            let roll = rng.d6();
            let result = if roll == 1 { PassOutcome::Fumble } else { PassOutcome::Inaccurate };
            self.result = Some(result);
            let rerolled = re_rolled && self.re_roll_source.is_some();
            // Java: addReport(new ReportPassRoll(throwerId, roll, reRolled, bomb, result)) — the
            // 5-arg constructor: minimumRoll 2, no distance, hailMaryPass true, so `successful` is
            // INACCURATE (HMP never lands ACCURATE). Missing, every bb2016 Hail Mary lost its
            // passRoll report (Longstride, wood_elf vs elf bb2016 seed 1).
            game.report_list.add(ffb_model::report::mixed::report_pass_roll::ReportPassRoll::new(
                Some(thrower_id.clone()),
                result == PassOutcome::Inaccurate,
                roll,
                2,
                rerolled,
                vec![],
                None,
                is_bomb,
                Some(if result == PassOutcome::Fumble { "FUMBLE" } else { "INACCURATE" }.to_string()),
                true,
                None,
            ));

            let event = GameEvent::PassRoll {
                player_id: thrower_id.clone(),
                target: 2,
                distance: PassingDistance::LongBomb,
                roll,
                result,
                rerolled,
            };

            do_next_step = true;

            if result == PassOutcome::Fumble && !re_rolled {
                // Java: if (reRolledAction != PASS) → offer re-roll
                self.re_rolled_action = Some("PASS".into());

                // Try Pass skill dialog first.
                // Java: `UtilCards.hasSkill(game.getThrower(), skill) && !state.passSkillUsed` —
                // gated only by the per-step `passSkillUsed` flag, not by the player's
                // turn-level `used_skills` set (that would block a legitimate re-offer here).
                let has_pass = game.player(&thrower_id)
                    .map(|p| p.has_skill(SkillId::Pass))
                    .unwrap_or(false);

                if has_pass && !self.pass_skill_used {
                    self.pass_skill_used = true;
                    self.re_roll_source = Some("Pass".into()); // pre-set, cleared on decline
                    // Java bb2016 PassBehaviour.java:112-115: showDialog(new
                    // DialogSkillUseParameter(throwerId, skill, 2), actingTeam.hasPlayer(thrower)).
                    // Rust raised the prompt without the dialog (cert25 star dwarf_vs_vampire bb2016
                    // seed 1203890, U6.2 ACTIONS).
                    let acting_team_has = if game.home_playing {
                        game.team_home.has_player(&thrower_id)
                    } else {
                        game.team_away.has_player(&thrower_id)
                    };
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: Some(thrower_id.clone()),
                                skill: Some(SkillId::Pass),
                                minimum_roll: 2,
                                ..Default::default()
                            },
                        ),
                        acting_team_has,
                    );
                    let prompt = AgentPrompt::SkillUse {
                        player_id: thrower_id.clone(),
                        skill_id: SkillId::Pass as u16,
                        skill_name: "Pass".into(),
                    };
                    return StepOutcome::cont().with_event(event).with_prompt(prompt);
                }

                // Try TRR if no Pass skill
                if let Some(prompt) = ask_for_reroll_if_available(game, "PASS", 2, false) {
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_event(event).with_prompt(prompt);
                }
            }

            if do_next_step {
                return self.proceed(game, &thrower_id, is_bomb).with_event(event);
            }
        }

        if do_next_step {
            self.proceed(game, &thrower_id, is_bomb)
        } else {
            StepOutcome::next()
        }
    }

    /// Publish final outcome after roll is settled (FUMBLE or INACCURATE).
    pub(crate) fn proceed(&self, game: &mut Game, thrower_id: &str, is_bomb: bool) -> StepOutcome {
        let result = self.result.unwrap_or(PassOutcome::Inaccurate);
        let thrower_coord = game.field_model.player_coordinate(thrower_id);

        if result == PassOutcome::Fumble {
            if is_bomb {
                game.field_model.bomb_coordinate = thrower_coord;
            } else {
                game.field_model.ball_coordinate = thrower_coord;
            }
            let mut out = StepOutcome::goto(&self.goto_label_on_failure)
                .publish(StepParameter::PassFumble(true));
            if !is_bomb {
                out = out.publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall));
            }
            out
        } else {
            // INACCURATE
            if is_bomb {
                game.field_model.bomb_coordinate = thrower_coord;
                game.field_model.bomb_moving = false;
            } else {
                game.field_model.ball_coordinate = game.pass_coordinate;
            }
            StepOutcome::next().publish(StepParameter::PassFumble(false))
        }
    }
}


/// The re-roll a Pass command hook sets: Java `step.setReRolledAction(action)` and
/// `step.setReRollSource(isSkillUsed ? ReRollSources.PASS : null)`.
fn set_re_roll(step_state: &mut dyn std::any::Any, action: &str, skill_used: bool) -> crate::step::framework::StepCommandStatus {
    if let Some(hs) = step_state.downcast_mut::<crate::model::step_modifier::RerollHookState>() {
        hs.re_rolled_action = Some(action.to_string());
        hs.re_roll_source = skill_used.then(|| format!("{:?}", ffb_model::enums::SkillId::Pass));
    }
    crate::step::framework::StepCommandStatus::ExecuteStep
}

/// Java: the StepPass modifier -- its execute hook does nothing, its command hook takes the
/// Pass skill's re-roll answer.
pub struct PassStepPassModifier;

impl crate::model::step_modifier::StepModifierTrait for PassStepPassModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Pass }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: ffb_model::enums::SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        set_re_roll(step_state, "PASS", skill_used)
    }
}

/// Java (bb2016): the StepThrowTeamMate modifier -- the Pass skill re-rolls a Throw Team-Mate
/// (THROW_TEAM_MATE, source PASS); its execute hook does nothing.
pub struct PassThrowTeamMateModifier;

impl crate::model::step_modifier::StepModifierTrait for PassThrowTeamMateModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::ThrowTeamMate }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: ffb_model::enums::SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        set_re_roll(step_state, "THROW_TEAM_MATE", skill_used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let name = reg.get(SkillId::Pass).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::pass_behaviour::"), "{name}");
    }
}
