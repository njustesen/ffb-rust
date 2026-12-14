/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.DivingTackleBehaviour: the
/// three-way decision (fails regardless / fails only without Break Tackle / succeeds regardless),
/// no stat-based modifier; the tail is shared (`finish` with Rules::Bb2016).
use crate::dice_interpreter::DiceInterpreter;
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::move_::step_diving_tackle::{StepDivingTackleHookState, StepDivingTackleState};
use crate::step::framework::{StepId, StepOutcome, StepParameter};
#[allow(unused_imports)]
use ffb_model::enums::{Rules, SkillId};
#[allow(unused_imports)]
use ffb_model::model::{ActingPlayer, game::Game};
#[allow(unused_imports)]
use ffb_model::model::skill_use::SkillUse;
#[allow(unused_imports)]
use ffb_model::report::report_skill_use::ReportSkillUse;
#[allow(unused_imports)]
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
#[allow(unused_imports)]
use ffb_model::util::util_player::UtilPlayer;

pub struct DivingTackleBehaviour;

impl DivingTackleBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DivingTackleStepModifier));
        registry.register(SkillId::DivingTackle, sb);
    }
}

impl Default for DivingTackleBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct DivingTackleStepModifier;

impl StepModifierTrait for DivingTackleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::DivingTackle }

    fn priority(&self) -> i32 { 0 }

    /// Java: DivingTackleBehaviour.handleExecuteStepHook(StepDivingTackle step, StepState state):
    /// the decision block, then the shared tail (`if (state.usingDivingTackle != null)`).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDivingTackleHookState>().expect("StepDivingTackleHookState");
        let prompt = hs.state.execute_step_bb2016(game);
        hs.outcome = Some(match prompt {
            Some(out) => out,
            None => hs.state.finish(game, Rules::Bb2016),
        });
        false
    }
}

impl StepDivingTackleState {
    /// Java: `DivingTackleBehaviour(bb2016).handleExecuteStepHook`.
    pub(crate) fn execute_step_bb2016(&mut self, game: &mut Game) -> Option<StepOutcome> {
        let acting = game.acting_player.clone();
        if self.using_diving_tackle.is_none() {
            game.defender_id = None;
            self.using_diving_tackle = Some(false);
            if let Some(from) = self.coordinate_from {
                if game.field_model.player_at(from).is_none() {
                    let to = self.coordinate_to.unwrap_or(from);
                    // Java: findAdjacentOpposingPlayersWithProperty(..., checkAbleToMove = true)
                    let diving_tacklers: Vec<String> =
                        UtilPlayer::find_diving_tacklers(game, from, true).into_iter().cloned().collect();

                    if !diving_tacklers.is_empty() && self.dodge_roll > 0 {
                        let (minimum_roll, _) = Self::dodge_minimum_roll(
                            game, Rules::Bb2016, &acting, from, to, self.using_break_tackle, None, false, true,
                        );
                        let (minimum_roll_without_bt, has_strength) = Self::dodge_minimum_roll(
                            game, Rules::Bb2016, &acting, from, to, self.using_break_tackle, None, true, true,
                        );
                        let minimum_roll_without_bt = if has_strength { minimum_roll_without_bt } else { minimum_roll };

                        let mut descriptions = Vec::new();
                        let should_prompt;
                        if !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll) {
                            should_prompt = true;
                        } else if !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll_without_bt) {
                            descriptions.push(
                                "This will NOT trip the dodger, but will force the use of BREAK TACKLE.".to_string(),
                            );
                            should_prompt = true;
                        } else {
                            game.report_list.add(ReportSkillUse::new(
                                None, SkillId::DivingTackle, false, SkillUse::WOULD_NOT_HELP,
                            ));
                            should_prompt = false;
                        }

                        if should_prompt {
                            // Java bb2016 DivingTackleBehaviour :83-86 / :93-96: the opposing team
                            // chooses: showDialog(new DialogPlayerChoiceParameter(teamId,
                            // DIVING_TACKLE, divingTacklers, descriptions, 1), true).
                            let team_id = if game.home_playing { game.team_away.id.clone() } else { game.team_home.id.clone() };
                            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                                game,
                                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                                        team_id: Some(team_id),
                                        player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::DIVING_TACKLE.get_name().to_string()),
                                        player_ids: diving_tacklers.clone(),
                                        descriptions: descriptions.clone(),
                                        max_selects: 1,
                                        min_selects: 0,
                                    },
                                ),
                                true,
                            );
                            self.using_diving_tackle = None;
                            return Some(StepOutcome::cont().with_prompt(
                                ffb_model::prompts::AgentPrompt::PlayerChoice {
                                    eligible_players: diving_tacklers,
                                    reason: "DIVING_TACKLE".into(),
                                    descriptions,
                                },
                            ));
                        }
                    }
                }
            }
        }
        None
    }

}
