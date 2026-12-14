/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.ShadowingBehaviour.
///
/// The edition's StepShadowing holds the state and calls the hooks; the Shadowing decision, roll
/// and move are this class (moved out of the step, FINISH_BACKLOG R4.3b).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2020::move_::step_shadowing::{StepShadowingHookState, StepShadowingState};
use ffb_model::enums::{ReRollSource, SkillId, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::step::framework::{StepOutcome, StepId, StepParameter};
use crate::step::util_server_re_roll::use_reroll;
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
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // bb2020 StepShadowing ignores JUMPED (lizardman vs slann bb2020 seed 2: a Leap out of a
        // shadower's tackle zone rolls Shadowing in Java).
        // Java bb2020 `setParameter` has no JUMPED case (bb2025's clears `usingShadowing` on it),
        // so whatever a JUMPED delivery cleared is put back.
        if let Some(before) = self.using_shadowing_before_jump.take() {
            self.using_shadowing = before;
        }
        // Java ShadowingBehaviour.handleExecuteStepHook: UtilServerDialog.hideDialog(step.getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // BB2025: also exclude players with movesRandomly
        let actor_moves_randomly = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::MOVES_RANDOMLY))
            .unwrap_or(false);

        // The `movesRandomly` term is BB2025-ONLY: `bb2025/ShadowingBehaviour:55` has
        // `&& !actingPlayer.getPlayer().hasSkillProperty(NamedProperties.movesRandomly)`, and the
        // BB2020 twin's `doShadowing` is just the first two terms. The shared step applied it to
        // BB2020 as well, so a Ball & Chain player leaving a shadower's tackle zone raised no
        // Shadowing roll in Rust where Java raises one (chaos_dwarf bb2020 seed 10 i=45: Java
        // rolls 5 against a minimum of 6, Rust rolls nothing and the dice stream slides by one).
        // Java bb2020 ShadowingBehaviour: the first two terms only (no `movesRandomly`).
        let _ = actor_moves_randomly;
        let do_shadowing = !self.using_diving_tackle
            && game.turn_mode != TurnMode::KickoffReturn;

        if do_shadowing {
            if let Some(coord_from) = self.coordinate_from {
                if self.using_shadowing.is_none() {
                    let actor_id = game.acting_player.player_id.clone().unwrap_or_default();
                    let mut shadowers: Vec<String> = UtilPlayer::find_adjacent_opposing_players_with_skill(
                        game,
                        &actor_id,
                        coord_from,
                        SkillId::Shadowing,
                        true,
                    ).into_iter().cloned().collect();

                    // filterThrower
                    if let Some(ref tid) = game.thrower_id.clone() {
                        shadowers.retain(|id| id != tid);
                    }

                    // filterAttackerAndDefender during DUMP_OFF
                    if game.turn_mode == TurnMode::DumpOff {
                        if let Some(ref aid) = game.acting_player.player_id.clone() {
                            shadowers.retain(|id| id != aid);
                        }
                        if let Some(ref did) = game.defender_id.clone() {
                            shadowers.retain(|id| id != did);
                        }
                    }

                    // BB2025 ONLY. The once-per-MA cap comes from `gameState.addShadower` /
                    // `getShadowerCount`, which the BB2025 `ShadowingBehaviour` is alone in using;
                    // the BB2020 twin has no such filter at all. This step is dispatched for every
                    // edition, so an ungated filter dropped BB2020 shadowers Java offers.
                    // (bb2020: no once-per-MA filter; `getShadowerCount` is bb2025's.)

                    if !shadowers.is_empty() {
                        // Java: String teamId = isHomePlaying ? teamAway : teamHome;
                        // UtilServerDialog.showDialog(step.getGameState(), new DialogPlayerChoiceParameter(
                        //   teamId, PlayerChoiceMode.SHADOWING, shadowers, descriptionArray, 1), !actingTeam.getId().equals(teamId))
                        let (team_id, acting_team_id) = if game.home_playing {
                            (game.team_away.id.clone(), game.team_home.id.clone())
                        } else {
                            (game.team_home.id.clone(), game.team_away.id.clone())
                        };
                        let stop_timer = acting_team_id != team_id;
                        // Java bb2020 ShadowingBehaviour :60-74: one description per shadower, its
                        // MA with modifiers against the acting player's (Java's "disadavantage").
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
                        let prompt = ffb_model::prompts::AgentPrompt::PlayerChoice {
                            eligible_players: shadowers,
                            reason: "SHADOWING".into(),
                            descriptions: vec![],
                        };
                        return StepOutcome::cont().with_prompt(prompt);
                    } else {
                        self.using_shadowing = Some(false);
                    }
                }

                if let Some(using) = self.using_shadowing {
                    let mut do_next_step = true;

                    if using {
                        if let Some(ref defender_id) = game.defender_id.clone() {
                            if game.player(defender_id).is_some() {
                                let re_rolled = self.re_rolled_action.as_deref() == Some("SHADOWING");
                                let mut roll_shadowing = true;

                                if re_rolled {
                                    if let Some(ref source_str) = self.re_roll_source.clone() {
                                        let source = ReRollSource::new(source_str.as_str());
                                        if !use_reroll(game, &source, defender_id, rng) {
                                            roll_shadowing = false;
                                            self.using_shadowing = Some(false);
                                        }
                                    } else {
                                        roll_shadowing = false;
                                        self.using_shadowing = Some(false);
                                    }
                                }

                                if roll_shadowing {
                                    // `gameState.addShadower(defenderId)` is BB2025-only; the
                                    // BB2020 behaviour never records a shadower.
                                    let roll = rng.d6();
                                    // BB2025 `ShadowingBehaviour:93`: `int minimumRoll = 4;` — flat.
                                    // BB2020 `ShadowingBehaviour:97` is NOT flat:
                                    //   `moveDifference = defender.MA - actingPlayer.MA;`
                                    //   `minimumRoll = max(6 - moveDifference, 2);`
                                    // The shared step used the BB2025 constant for BB2020 too, so a
                                    // slow shadower chasing a fast runner needed 4 where Java needs 6
                                    // (dark_elf bb2020 seed 9 i=20: the same die of 4 FAILED in Java
                                    // and SUCCEEDED in Rust). Invisible until both agents began
                                    // accepting the Shadowing prompt.
                                    let min_roll = {
                                        let actor_ma = game.acting_player.player_id.as_deref()
                                            .and_then(|id| game.player(id))
                                            .map(|p| p.movement_with_modifiers())
                                            .unwrap_or(0);
                                        let defender_ma = game.player(defender_id)
                                            .map(|p| p.movement_with_modifiers())
                                            .unwrap_or(0);
                                        (6 - (defender_ma - actor_ma)).max(2)
                                    };
                                    // Java `ShadowingBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);

                                    // Java: boolean reRolled = ((step.getReRolledAction() == ReRolledActions.SHADOWING)
                                    //   && (step.getReRollSource() != null));
                                    // step.getResult().addReport(new ReportTentaclesShadowingRoll(skill, defenderId,
                                    //   roll, successful, minimumRoll, reRolled));
                                    let reported_re_rolled = re_rolled && self.re_roll_source.is_some();
                                    {
                                        use ffb_model::report::mixed::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll;
                                        game.report_list.add(ReportTentaclesShadowingRoll::new(
                                            Some(SkillId::Shadowing),
                                            Some(defender_id.clone()),
                                            roll,
                                            successful,
                                            min_roll,
                                            reported_re_rolled,
                                        ));
                                    }

                                    if !successful {
                                        if !re_rolled {
                                            // Java bb2020/bb2025 `ShadowingBehaviour:101` asks
                                            // `askForReRollIfAvailable(gameState, game.getDefender(), ...)`
                                            // — the PLAYER overload, and the defender is the SHADOWER, who
                                            // is on the NON-acting team. `RollMechanic.isTeamReRollAvailable`
                                            // gates on `actingTeam.hasPlayer(pPlayer)`, so Java offers
                                            // nothing there. Rust called the ACTING-PLAYER overload, which
                                            // skips that membership gate, so a failed Shadowing roll was
                                            // re-rolled on a team re-roll Java never spends. Exactly the bug
                                            // `step_steady_footing.rs` documents, and it was invisible until
                                            // both agents started ACCEPTING the Shadowing prompt: lizardman
                                            // bb2025 seed 15, the very first activation — Java rolls 1 and
                                            // stops, Rust rolls 1, takes a TRR and rolls 4.
                                            // bb2016 is left alone: its `ShadowingBehaviour:109` really does
                                            // ask for the ACTING player (its roll is the dodger's escape).
                                            let shadow_offer =
                                                crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                                                    game, game.defender_id.clone().as_deref(), "SHADOWING", min_roll, false);
                                            if let Some(prompt) = shadow_offer {
                                                self.re_rolled_action = Some("SHADOWING".into());
                                                // Java sets reRollSource from the client's reply to the offered
                                                // dialog; the offer itself already carries the actual source
                                                // (skill re-roll or TRR) — don't assume TRR unconditionally.
                                                if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                                                    self.re_roll_source = Some(source.name.clone());
                                                }
                                                do_next_step = false;
                                                return StepOutcome::cont().with_prompt(prompt);
                                            } else {
                                                self.using_shadowing = Some(false);
                                            }
                                        } else {
                                            self.using_shadowing = Some(false);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if do_next_step {
                        if self.using_shadowing == Some(true) {
                            if let (Some(ref defender_id), Some(coord)) = (game.defender_id.clone(), self.coordinate_from) {
                                if self.shadower_was_previous_defender {
                                    self.defender_position = Some(coord);
                                }
                                let has_ball = UtilPlayer::has_ball(game, defender_id);
                                game.field_model.set_player_coordinate(defender_id, coord);
                                if has_ball {
                                    game.field_model.ball_coordinate = Some(coord);
                                }
                                let outcome = StepOutcome::next()
                                    .publish(StepParameter::PlayerEnteringSquare(defender_id.clone()));
                                UtilServerPlayerMove::update_move_squares(game, game.acting_player.jumping);
                                // Java bb2020 ShadowingBehaviour :124 (bb2025 twin: FUMBBL 1965676).
                                crate::util::server_util_block::ServerUtilBlock::update_dice_decorations(game);
                                if let Some(def_pos) = self.defender_position {
                                    let defender_at_pos = game.field_model.player_at(def_pos).cloned();
                                    game.defender_id = defender_at_pos;
                                }
                                return outcome;
                            }
                        }

                        if let Some(def_pos) = self.defender_position {
                            let defender_at_pos = game.field_model.player_at(def_pos).cloned();
                            game.defender_id = defender_at_pos;
                        }
                        return StepOutcome::next();
                    }
                }
            }
        }

        if let Some(def_pos) = self.defender_position {
            let defender_at_pos = game.field_model.player_at(def_pos).cloned();
            game.defender_id = defender_at_pos;
        }
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let name = reg.get(SkillId::Shadowing).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2020::shadowing_behaviour::"), "{name}");
    }
}
