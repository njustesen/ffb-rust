/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.mixed.JuggernautBehaviour (BB2016 +
/// BB2020), the StepJuggernaut hook: on a Blitz, the coach may turn the block into a push back.
/// `bb2025.JuggernautBehaviour` is the same class for BB2025 and runs this body.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_juggernaut::{StepJuggernautHookState, StepJuggernautState};
use ffb_model::enums::{PlayerAction, SkillId};
use ffb_model::enums::BlockResult;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_skill_use::ReportSkillUse;
use crate::step::framework::StepOutcome;
use crate::step::framework::{StepId, StepParameter};

pub struct JuggernautBehaviour;

impl JuggernautBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(JuggernautStepModifier));
        registry.register(SkillId::Juggernaut, sb);
    }
}

impl Default for JuggernautBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct JuggernautStepModifier;

impl StepModifierTrait for JuggernautStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Juggernaut }

    /// Java: handleCommandHook -- state.usingJuggernaut = useSkillCommand.isSkillUsed().
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        if let Some(hs) = step_state.downcast_mut::<StepJuggernautHookState>() {
            hs.state.using_juggernaut = Some(skill_used);
        }
        crate::step::framework::StepCommandStatus::ExecuteStep
    }

    /// Java: handleExecuteStepHook(StepJuggernaut step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepJuggernautHookState>().expect("StepJuggernautHookState");
        hs.outcome = Some(hs.state.execute_hook(game));
        false
    }
}

impl StepJuggernautState {
    /// Java: JuggernautBehaviour.handleExecuteStepHook
    pub(crate) fn execute_hook(&mut self, game: &mut Game) -> StepOutcome {
        // Java (bb2025 + mixed JuggernautBehaviour): UtilServerDialog.hideDialog(step.getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let is_blitz = game.acting_player.player_action == Some(PlayerAction::Blitz);
        let has_juggernaut = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::Juggernaut) && !p.used_skills.contains(&SkillId::Juggernaut))
            .unwrap_or(false);

        if !is_blitz || !has_juggernaut {
            return StepOutcome::next();
        }

        let skill_num = SkillId::Juggernaut as u16;

        // Java: if usingJuggernaut == null → showDialog (prompt coach).
        let using = match self.using_juggernaut {
            Some(v) => v,
            None => {
                // Java: UtilServerDialog.showDialog(step.getGameState(),
                //   new DialogSkillUseParameter(actingPlayer.getPlayer().getId(), skill, 0), false)
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                        ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                            player_id: Some(player_id.clone()),
                            skill: Some(SkillId::Juggernaut),
                            minimum_roll: 0,
                            ..Default::default()
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                    player_id,
                    skill_id: skill_num,
                    skill_name: format!("{:?}", SkillId::Juggernaut),
                });
            }
        };

        if using {
            // Java: publish BLOCK_RESULT(Pushback), restore defender, initPushback, goto label.
            // Java: addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, SkillUse.PUSH_BACK_OPPONENT))
            game.report_list.add(ReportSkillUse::new(
                Some(player_id.clone()),
                SkillId::Juggernaut,
                true,
                SkillUse::PUSH_BACK_OPPONENT,
            ));
            let old_state = self.old_defender_state.unwrap_or_default();
            if let Some(defender_id) = game.defender_id.clone() {
                game.field_model.set_player_state(&defender_id, old_state);
            }

            // Java: step.publishParameters(UtilBlockSequence.initPushback(step)) -- the whole
            // helper, Strip Ball included: a Juggernaut with Strip Ball who turns BOTH DOWN into
            // a push knocks the ball loose (lizardman v undead + Ivan Deathshroud bb2025 seed 10;
            // Rust published the starting square only).
            let pushback_params = crate::step::action::block::util_block_sequence::init_pushback(game);

            let mut outcome = StepOutcome::goto(&self.goto_label_on_success)
                .with_event(GameEvent::SkillUse { player_id, skill_id: skill_num, used: true })
                .publish(StepParameter::BlockResult(BlockResult::Pushback));
            for p in pushback_params {
                outcome = outcome.publish(p);
            }
            outcome
        } else {
            // Java: addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, false, null))
            game.report_list.add(ReportSkillUse::new_without_skill_use(
                Some(player_id.clone()),
                SkillId::Juggernaut,
                false,
            ));
            StepOutcome::next()
                .with_event(GameEvent::SkillUse { player_id, skill_id: skill_num, used: false })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_for_its_editions() {
        for rules in [ffb_model::enums::Rules::Bb2016, ffb_model::enums::Rules::Bb2020] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::Juggernaut).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains("::mixed::juggernaut_behaviour::"), "{rules:?}: {name}");
        }
    }
}
