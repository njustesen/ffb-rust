/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.TentaclesBehaviour, the bb2016
/// StepTentacles modifier: the choice of a Tentacles player, the 2d6 escape roll against the
/// strength difference, its re-roll, and the hold back on the square the player left.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2016::move_::step_tentacles::{StepTentaclesHookState, StepTentaclesState};
use ffb_model::enums::SkillId;
use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::report::bb2016::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{StepOutcome, StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};

pub struct TentaclesBehaviour;

impl TentaclesBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(TentaclesStepModifier));
        registry.register(SkillId::Tentacles, sb);
    }
}

impl Default for TentaclesBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct TentaclesStepModifier;

impl StepModifierTrait for TentaclesStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Tentacles }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleExecuteStepHook(StepTentacles step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepTentaclesHookState>().expect("StepTentaclesHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepTentaclesState {
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2016 TentaclesBehaviour :46 UtilServerDialog.hideDialog(gameState).
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: if (state.usingTentacles == null) { ... find tentacles players ... }
        if self.using_tentacles.is_none() {
            if game.acting_player.dodging || game.acting_player.jumping {
                if let Some(coord_from) = self.coordinate_from {
                    let actor_id = game.acting_player.player_id.clone().unwrap_or_default();
                    // Java: UtilPlayer.findAdjacentOpposingPlayersWithSkill(game, coordinateFrom, skill, false)
                    let tentaclers: Vec<String> = UtilPlayer::find_adjacent_opposing_players_with_skill(
                        game,
                        &actor_id,
                        coord_from,
                        ffb_model::enums::SkillId::Tentacles,
                        false,
                    ).into_iter().cloned().collect();

                    if !tentaclers.is_empty() {
                        // Java :51-70: the opposing team chooses; each tentacler is described by
                        // its strength against the acting player's; showDialog(new
                        // DialogPlayerChoiceParameter(teamId, TENTACLES, players, descriptions, 1),
                        // !actingTeam.getId().equals(teamId)). The dialog names the choosing coach
                        // (FUMBBL 1964986 tape command 84: the home coach's choice was dropped).
                        let (team_id, acting_team_id) = if game.home_playing {
                            (game.team_away.id.clone(), game.team_home.id.clone())
                        } else {
                            (game.team_home.id.clone(), game.team_away.id.clone())
                        };
                        let acting_strength = game.acting_player.strength;
                        let descriptions: Vec<String> = tentaclers.iter().map(|id| {
                            let diff = game.player(id).map_or(0, |p| p.strength_with_modifiers()) - acting_strength;
                            if diff > 0 {
                                format!("({diff} ST advantage)")
                            } else if diff == 0 {
                                "(equal ST)".to_string()
                            } else {
                                format!("({} ST disadavantage)", diff.abs())
                            }
                        }).collect();
                        let stop_timer = acting_team_id != team_id;
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                                    team_id: Some(team_id),
                                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::TENTACLES.get_name().to_string()),
                                    player_ids: tentaclers.clone(),
                                    descriptions,
                                    max_selects: 1,
                                    min_selects: 0,
                                },
                            ),
                            stop_timer,
                        );
                        let prompt = ffb_model::prompts::AgentPrompt::PlayerChoice {
                            eligible_players: tentaclers,
                            reason: "TENTACLES".into(),
                            descriptions: vec![],
                        };
                        return StepOutcome::cont().with_prompt(prompt);
                    } else {
                        self.using_tentacles = Some(false);
                    }
                } else {
                    self.using_tentacles = Some(false);
                }
            } else {
                self.using_tentacles = Some(false);
            }
        }

        // Java: if (state.usingTentacles != null) { ... roll or next step ... }
        if let Some(using) = self.using_tentacles {
            let mut do_next_step = true;

            if using {
                if let Some(ref defender_id) = game.defender_id.clone() {
                    if game.player(defender_id).is_some() {
                        let re_rolled = self.re_rolled_action.as_deref() == Some("TENTACLES_ESCAPE");
                        let mut roll_tentacles = true;

                        if re_rolled {
                            if let Some(ref source_str) = self.re_roll_source.clone() {
                                let source = ReRollSource::new(source_str.as_str());
                                let actor_id = game.acting_player.player_id.clone().unwrap_or_default();
                                if !use_reroll(game, &source, &actor_id, rng) {
                                    roll_tentacles = false;
                                }
                            } else {
                                roll_tentacles = false;
                            }
                        }

                        if roll_tentacles {
                            let dice = [rng.d6(), rng.d6()];
                            let defender_st = game.player(defender_id)
                                .map(|p| p.strength_with_modifiers())
                                .unwrap_or(0);
                            let actor_st = game.acting_player.strength;
                            let min_roll = DiceInterpreter::minimum_roll_tentacles_escape(defender_st, actor_st);
                            let successful = DiceInterpreter::is_tentacles_escape_successful(&dice, defender_st, actor_st);

                            // Java: getResult().addReport(new ReportTentaclesShadowingRoll(skill,
                            //         game.getDefenderId(), rollEscape, successful, minimumRoll, reRolled))
                            game.report_list.add(ReportTentaclesShadowingRoll::new(
                                "Tentacles".into(),
                                defender_id.clone(),
                                dice.to_vec(),
                                successful,
                                min_roll,
                                // Java: reRolled = (reRolledAction == TENTACLES_ESCAPE) && (reRollSource != null)
                                re_rolled && self.re_roll_source.is_some(),
                            ));

                            if successful {
                                self.using_tentacles = Some(false);
                            } else if !re_rolled {
                                // Java: askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), TENTACLES_ESCAPE, ..)
                                let actor_id = game.acting_player.player_id.clone().unwrap_or_default();
                                if let Some(prompt) = ask_for_reroll_if_available_for(
                                    game, Some(actor_id.as_str()), "TENTACLES_ESCAPE", min_roll, false)
                                {
                                    self.re_rolled_action = Some("TENTACLES_ESCAPE".into());
                                    // The offer carries the real source (skill re-roll or TRR).
                                    if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                                        self.re_roll_source = Some(source.name.clone());
                                    }
                                    do_next_step = false;
                                    return StepOutcome::cont().with_prompt(prompt);
                                }
                                // No re-roll available — tentacles wins, fall through to do_next_step
                            }
                        }
                    }
                }
            }

            if do_next_step {
                if self.using_tentacles == Some(true) {
                    // Tentacles wins: move actor back to coordinateFrom
                    if let (Some(ref actor_id), Some(coord)) = (game.acting_player.player_id.clone(), self.coordinate_from) {
                        let has_ball = UtilPlayer::has_ball(game, actor_id);
                        game.field_model.set_player_coordinate(actor_id, coord);
                        if has_ball {
                            game.field_model.ball_coordinate = Some(coord);
                        }
                    }
                    let label = self.goto_label_on_success.clone();
                    return StepOutcome::goto(&label)
                        .publish(StepParameter::FeedingAllowed(false))
                        .publish(StepParameter::EndPlayerAction(true))
                        .publish(StepParameter::CoordinateFrom(None));
                }
                return StepOutcome::next();
            }
        }

        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bb2016_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let name = reg.get(SkillId::Tentacles).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::tentacles_behaviour::"), "{name}");
    }
}
