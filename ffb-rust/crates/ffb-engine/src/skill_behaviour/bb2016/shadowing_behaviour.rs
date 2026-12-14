/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.ShadowingBehaviour.
///
/// The edition's StepShadowing holds the state and calls the hooks; the Shadowing decision, roll
/// and move are this class (moved out of the step, FINISH_BACKLOG R4.3b).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2016::step_shadowing::{StepShadowingHookState, StepShadowingState};
use ffb_model::enums::{ReRollSource, SkillId, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{StepOutcome, StepId};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};
use ffb_model::report::bb2016::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll;
use crate::util::util_server_player_move::UtilServerPlayerMove;

pub struct ShadowingBehaviour;

impl ShadowingBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(ShadowingStepModifier));
        registry.register(SkillId::Shadowing, sb);
    }
}

impl Default for ShadowingBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct ShadowingStepModifier;

impl StepModifierTrait for ShadowingStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Shadowing }

    fn priority(&self) -> i32 { 0 }

    /// Java: ShadowingBehaviour.handleExecuteStepHook(StepShadowing step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepShadowingHookState>().expect("StepShadowingHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepShadowingState {
    fn restore_defender(&self, game: &mut Game) {
        // Java: if (state.defenderPosition != null) { defender = getPlayer(defenderPosition); setDefenderId(..) }
        if let Some(def_pos) = self.defender_position {
            let defender_at_pos = game.field_model.player_at(def_pos).cloned();
            game.defender_id = defender_at_pos;
        }
    }

    /// Java `bb2016.ShadowingBehaviour.handleExecuteStepHook`, line for line. BB2016 Shadowing is
    /// an ESCAPE roll by the DODGER: 2d6 against `8 + shadowerMA - dodgerMA`, re-rolled (if at
    /// all) by the ACTING player under `SHADOWING_ESCAPE`. `usingShadowing` stays `true` unless
    /// the escape succeeds, so a failed escape that is not (or cannot be) re-rolled means the
    /// shadower follows.
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2016 ShadowingBehaviour :47 UtilServerDialog.hideDialog(gameState).
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let mut do_next_step = true;
        let do_shadowing = !self.using_diving_tackle
            && game.turn_mode != TurnMode::KickoffReturn
            && game.turn_mode != TurnMode::PassBlock;
        let actor_id = game.acting_player.player_id.clone().unwrap_or_default();

        if do_shadowing && self.coordinate_from.is_some() && self.using_shadowing.is_none() {
            let coord_from = self.coordinate_from.unwrap();
            let mut shadowers: Vec<String> = UtilPlayer::find_adjacent_opposing_players_with_skill(
                game, &actor_id, coord_from, SkillId::Shadowing, true,
            ).into_iter().cloned().collect();
            // UtilPlayer.filterThrower
            if let Some(ref tid) = game.thrower_id.clone() {
                shadowers.retain(|id| id != tid);
            }
            // UtilPlayer.filterAttackerAndDefender during DUMP_OFF
            if game.turn_mode == TurnMode::DumpOff {
                if let Some(ref aid) = game.acting_player.player_id.clone() {
                    shadowers.retain(|id| id != aid);
                }
                if let Some(ref did) = game.defender_id.clone() {
                    shadowers.retain(|id| id != did);
                }
            }
            if !shadowers.is_empty() {
                // Java :57-77: the opposing team chooses; each shadower is described by its MA
                // against the acting player's; showDialog(new DialogPlayerChoiceParameter(teamId,
                // SHADOWING, shadowers, descriptions, 1), !actingTeam.getId().equals(teamId)).
                let (team_id, acting_team_id) = if game.home_playing {
                    (game.team_away.id.clone(), game.team_home.id.clone())
                } else {
                    (game.team_home.id.clone(), game.team_away.id.clone())
                };
                let actor_ma = game.player(&actor_id).map_or(0, |p| p.movement_with_modifiers());
                let descriptions: Vec<String> = shadowers.iter().map(|id| {
                    let diff = game.player(id).map_or(0, |p| p.movement_with_modifiers()) - actor_ma;
                    if diff > 0 {
                        format!("({diff} MA advantage)")
                    } else if diff == 0 {
                        "(equal MA)".to_string()
                    } else {
                        format!("({} MA disadavantage)", diff.abs())
                    }
                }).collect();
                let stop_timer = acting_team_id != team_id;
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(team_id),
                            player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::SHADOWING.get_name().to_string()),
                            player_ids: shadowers.clone(),
                            descriptions,
                            max_selects: 1,
                            min_selects: 0,
                        },
                    ),
                    stop_timer,
                );
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::PlayerChoice {
                    eligible_players: shadowers,
                    reason: "SHADOWING".into(),
                    descriptions: vec![],
                });
            }
            self.using_shadowing = Some(false);
        }

        if do_shadowing && self.coordinate_from.is_some() && self.using_shadowing.is_some() {
            do_next_step = true;
            let defender = game.defender_id.clone().filter(|d| game.player(d).is_some());
            if self.using_shadowing == Some(true) {
                if let Some(defender_id) = defender {
                    let mut roll_shadowing = true;
                    let is_escape_reroll = self.re_rolled_action.as_deref() == Some("SHADOWING_ESCAPE");
                    if is_escape_reroll {
                        match self.re_roll_source.clone() {
                            Some(source_str) => {
                                let source = ReRollSource::new(source_str.as_str());
                                if !use_reroll(game, &source, &actor_id, rng) {
                                    roll_shadowing = false;
                                }
                            }
                            None => roll_shadowing = false,
                        }
                    }
                    if roll_shadowing {
                        // DiceRoller.rollShadowingEscape() = rollDice(2, 6)
                        let roll_escape = [rng.d6(), rng.d6()];
                        let defender_ma = game.player(&defender_id).map(|p| p.movement_with_modifiers()).unwrap_or(0);
                        let actor_ma = game.player(&actor_id).map(|p| p.movement_with_modifiers()).unwrap_or(0);
                        let successful = DiceInterpreter::is_shadowing_escape_successful(&roll_escape, defender_ma, actor_ma);
                        let minimum_roll = DiceInterpreter::minimum_roll_shadowing_escape(defender_ma, actor_ma);
                        let re_rolled = is_escape_reroll && self.re_roll_source.is_some();
                        game.report_list.add(ReportTentaclesShadowingRoll::new(
                            "Shadowing".into(),
                            defender_id.clone(),
                            roll_escape.to_vec(),
                            successful,
                            minimum_roll,
                            re_rolled,
                        ));
                        if successful {
                            self.using_shadowing = Some(false);
                        } else if !is_escape_reroll {
                            // askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), SHADOWING_ESCAPE, ..)
                            if let Some(prompt) = ask_for_reroll_if_available_for(
                                game, Some(actor_id.as_str()), "SHADOWING_ESCAPE", minimum_roll, false)
                            {
                                self.re_rolled_action = Some("SHADOWING_ESCAPE".into());
                                if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                                    self.re_roll_source = Some(source.name.clone());
                                }
                                return StepOutcome::cont().with_prompt(prompt);
                            }
                        }
                    }
                }
            }
            if do_next_step && self.using_shadowing == Some(true) {
                // updatePlayerAndBallPosition(defender, coordinateFrom) + updateMoveSquares
                if let (Some(defender_id), Some(coord)) = (game.defender_id.clone(), self.coordinate_from) {
                    let has_ball = UtilPlayer::has_ball(game, &defender_id);
                    game.field_model.set_player_coordinate(&defender_id, coord);
                    if has_ball {
                        game.field_model.ball_coordinate = Some(coord);
                    }
                    UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
                    // Java bb2016 ShadowingBehaviour: updateDiceDecorations after the move.
                    crate::util::server_util_block::ServerUtilBlock::update_dice_decorations(game);
                }
            }
        }

        if do_next_step {
            self.restore_defender(game);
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
        let name = reg.get(SkillId::Shadowing).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::shadowing_behaviour::"), "{name}");
    }
}
