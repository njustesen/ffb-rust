/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.TentaclesBehaviour.
///
/// Java's StepTentacles (mixed/move, BB2020 + BB2025) only holds the state and calls
/// `executeStepHooks`; this hook is the whole check: the Tentacles players next to the mover's
/// `coordinateFrom` are offered, the chosen one rolls (1d6, minimum `max(6 - stDifference, 2)`,
/// re-roll offered to the Tentacles player), and a success holds the mover in place.
/// `bb2020.TentaclesBehaviour` is the same class plus one trigger, `hasBlocked() &&
/// coordinateFrom != null` (Java bb2020 :50); it calls `execute` with that trigger on.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::mixed::move_::step_tentacles::{StepTentaclesHookState, StepTentaclesState};
use crate::step::util_server_re_roll::use_reroll;
use crate::util::util_server_player_move::UtilServerPlayerMove;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;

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

    /// Java: TentaclesBehaviour.handleExecuteStepHook(StepTentacles step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state
            .downcast_mut::<StepTentaclesHookState>()
            .expect("TentaclesStepModifier: step_state must be StepTentaclesHookState");
        hs.outcome = Some(execute(game, rng, &mut hs.state, &mut hs.re_roll_state, false));
        false
    }
}

/// The hook body. `has_blocked_trigger`: Java bb2020's extra condition (:50), off for bb2025.
pub fn execute(
    game: &mut Game,
    rng: &mut GameRng,
    state: &mut StepTentaclesState,
    rrs: &mut ReRollState,
    has_blocked_trigger: bool,
) -> StepOutcome {
    // Java TentaclesBehaviour.handleExecuteStepHook: UtilServerDialog.hideDialog(step.getGameState())
    crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
    // Java: if (state.usingTentacles == null) { ... find tentacles players ... }
    if state.using_tentacles.is_none() {
        // Java bb2020: actingPlayer.isDodging() || actingPlayer.isJumping()
        //   || (actingPlayer.hasBlocked() && state.coordinateFrom != null)
        // Java bb2025: actingPlayer.isDodging() || actingPlayer.isJumping()
        let blocked_trigger = has_blocked_trigger
            && game.acting_player.has_blocked
            && state.coordinate_from.is_some();
        if game.acting_player.dodging || game.acting_player.jumping || blocked_trigger {
            if let Some(coord_from) = state.coordinate_from {
                let actor_id = game.acting_player.player_id.clone().unwrap_or_default();
                // Java: UtilPlayer.findAdjacentOpposingPlayersWithSkill(game, state.coordinateFrom, skill, false)
                // The lookup is centred on the mover's `coordinateFrom`, not the acting
                // player's current/destination square.
                let tentaclers: Vec<String> = UtilPlayer::find_adjacent_opposing_players_with_skill(
                    game,
                    &actor_id,
                    coord_from,
                    SkillId::Tentacles,
                    false,
                ).into_iter().cloned().collect();

                if !tentaclers.is_empty() {
                    // Java: teamId = isHomePlaying ? teamAway : teamHome; descriptionArray[i] =
                    // "(n ST advantage)" / "(equal ST)" / "(n ST disadvantage)" from
                    // playerArray[i].getStrengthWithModifiers() - actingPlayer.getStrength();
                    // UtilServerDialog.showDialog(step.getGameState(), new DialogPlayerChoiceParameter(
                    //   teamId, TENTACLES, playerArray, descriptionArray, 1), !actingTeam.getId().equals(teamId))
                    let (team_id, acting_team_id) = if game.home_playing {
                        (game.team_away.id.clone(), game.team_home.id.clone())
                    } else {
                        (game.team_home.id.clone(), game.team_away.id.clone())
                    };
                    let acting_strength = game.acting_player.strength;
                    let descriptions: Vec<String> = tentaclers.iter().map(|id| {
                        let st = game.player(id).map(|p| p.strength_with_modifiers()).unwrap_or(0);
                        let attribute_diff = st - acting_strength;
                        if attribute_diff > 0 {
                            format!("({} ST advantage)", attribute_diff)
                        } else if attribute_diff == 0 {
                            "(equal ST)".to_string()
                        } else {
                            format!("({} ST disadvantage)", attribute_diff.abs())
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
                    state.using_tentacles = Some(false);
                }
            } else {
                state.using_tentacles = Some(false);
            }
        } else {
            state.using_tentacles = Some(false);
        }
    }

    // Java: if (state.usingTentacles != null) { ... roll or next step ... }
    if let Some(using) = state.using_tentacles {
        let mut do_next_step = true;

        if using {
            if let Some(ref defender_id) = game.defender_id.clone() {
                if game.player(defender_id).is_some() {
                    let re_rolled = rrs.re_rolled_action.as_ref()
                        .map(|a| a.name.as_str()) == Some("TENTACLES");
                    let mut roll_tentacles = true;

                    if re_rolled {
                        if let Some(ref source) = rrs.re_roll_source.clone() {
                            // BB2020/2025: re-roll is offered to and consumed by the
                            // *defender* (the Tentacles player), not the acting player.
                            if !use_reroll(game, source, defender_id, rng) {
                                roll_tentacles = false;
                                state.using_tentacles = Some(false);
                            }
                        } else {
                            roll_tentacles = false;
                            state.using_tentacles = Some(false);
                        }
                    }

                    if roll_tentacles {
                        let roll = rng.d6();
                        let defender_st = game.player(defender_id)
                            .map(|p| p.strength_with_modifiers())
                            .unwrap_or(0);
                        let actor_id = game.acting_player.player_id.clone().unwrap_or_default();
                        let actor_st = game.player(&actor_id)
                            .map(|p| p.strength_with_modifiers())
                            .unwrap_or(0);
                        let st_difference = defender_st - actor_st;
                        let min_roll = (6 - st_difference).max(2);
                        // Java `TentaclesBehaviour` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
    // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
    // leaves 2..6, which is exactly when it matters.
    let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);

                        // Java: `boolean reRolled = ((getReRolledAction() == TENTACLES) &&
                        //   (getReRollSource() != null))` — recomputed here (distinct from
                        //   the `re_rolled` gate above, which only checked the action name
                        //   before the reroll was consumed).
                        let re_rolled_for_report = rrs.re_rolled_action.as_ref()
                            .map(|a| a.name.as_str()) == Some("TENTACLES")
                            && rrs.re_roll_source.is_some();

                        // Java: `step.getResult().addReport(new ReportTentaclesShadowingRoll(
                        //   skill, game.getDefenderId(), roll, successful, minimumRoll, reRolled))`
                        // — unconditional, right after the roll (previously missing entirely).
                        game.report_list.add(ffb_model::report::mixed::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll::new(
                            Some(SkillId::Tentacles),
                            Some(defender_id.clone()),
                            roll,
                            successful,
                            min_roll,
                            re_rolled_for_report,
                        ));

                        if !successful {
                            if rrs.re_rolled_action.as_ref().map(|a| a.name.as_str()) != Some("TENTACLES") {
                                // Java bb2020/bb2025 `TentaclesBehaviour:104` asks for
                                // `game.getDefender()` — the TENTACLES player, on the non-acting
                                // team, whom `isTeamReRollAvailable` refuses. Same fix and same
                                // reason as Shadowing above; bb2016's twin asks for the acting
                                // player (its roll is the dodger's escape) and keeps that.
                                let tentacle_offer = crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                                    game, game.defender_id.clone().as_deref(), "TENTACLES", min_roll, false);
                                if let Some(prompt) = tentacle_offer {
                                    rrs.re_rolled_action = Some(ReRolledAction::new("TENTACLES"));
                                    // The offer carries the real source (a skill re-roll or TRR);
                                    // Java takes it from the client's reply to that dialog.
                                    if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                                        rrs.re_roll_source = Some(source.clone());
                                    }
                                    do_next_step = false;
                                    return StepOutcome::cont().with_prompt(prompt);
                                } else {
                                    state.using_tentacles = Some(false);
                                }
                            } else {
                                state.using_tentacles = Some(false);
                            }
                        }
                    }
                }
            }
        }

        if do_next_step {
            let held = state.using_tentacles == Some(true);
            if held {
                // Tentacles wins: hold the mover in place, cancel dodging/jumping,
                // move actor back to coordinateFrom.
                game.acting_player.dodging = false;
                game.acting_player.set_jumping(false);
                game.acting_player.held_in_place = true;
                UtilServerPlayerMove::update_move_squares(game, false);
                if let Some(coord) = state.coordinate_from {
                    if let Some(actor_id) = game.acting_player.player_id.clone() {
                        let has_ball = UtilPlayer::has_ball(game, &actor_id);
                        game.field_model.set_player_coordinate(&actor_id, coord);
                        if has_ball {
                            game.field_model.ball_coordinate = Some(coord);
                        }
                    }
                }
            }
            if let Some(last_defender_id) = game.last_defender_id.clone() {
                game.defender_id = Some(last_defender_id);
                game.last_defender_id = None;
            }
            // Java: step.publishParameter(StepParameter.from(COORDINATE_FROM, null)) -- the
            // held mover left no square, so the steps behind (Shadowing) see none.
            if held {
                use ffb_model::model::server_revision::sw;
                let mut out = StepOutcome::next().publish(StepParameter::CoordinateFrom(None));
                // Both publishes below are in the bb2025 TentaclesBehaviour only; head bb2020
                // TentaclesBehaviour.java:116-130 publishes COORDINATE_FROM null alone (§U1.8).
                let bb2025 = game.rules == ffb_model::enums::Rules::Bb2025;
                // TENTACLES_HOLD_SKIPS_PICK_UP (n18 0b530bc1d, 04-02): SKIP true, so the bb2025
                // StepPickUp behind does not pick up the ball (TentaclesBehaviour.java:124 at 0909).
                if bb2025 && game.server_revision.is_on(sw::TENTACLES_HOLD_SKIPS_PICK_UP) {
                    out = out.publish(StepParameter::Skip(true));
                }
                // TENTACLES_HOLD_ENDS_ACTION (n199 4206851c2, 08-08): END_PLAYER_ACTION true
                // (TentaclesBehaviour.java:125 at 0909): the held player's activation ends.
                if bb2025 && game.server_revision.is_on(sw::TENTACLES_HOLD_ENDS_ACTION) {
                    out = out.publish(StepParameter::EndPlayerAction(true));
                }
                return out;
            }
            return StepOutcome::next();
        }
    }

    StepOutcome::next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        TentaclesBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::Tentacles).expect("registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
        assert!(TentaclesStepModifier.applies_to(StepId::Tentacles));
    }

    /// n18 / n199: a mover held by Tentacles gets SKIP true (no pick-up, 0b530bc1d) from
    /// TENTACLES_HOLD_SKIPS_PICK_UP and END_PLAYER_ACTION true (4206851c2) from
    /// TENTACLES_HOLD_ENDS_ACTION (bb2025 TentaclesBehaviour.java:124-125 at 0909); 3.2.0
    /// publishes only COORDINATE_FROM null.
    #[test]
    fn a_held_mover_skips_the_pick_up_and_ends_the_action_from_the_switches_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let make = |rev: &str| {
            let mut game = Game::new(crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0), ffb_model::enums::Rules::Bb2025);
            game.server_revision = ServerRevision::at(rev).unwrap();
            game.team_home.players.push(Player { id: "mover".into(), strength: 1, ..Default::default() });
            game.team_away.players.push(Player { id: "octo".into(), strength: 6, ..Default::default() });
            game.field_model.set_player_coordinate("mover", FieldCoordinate::new(6, 5));
            game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
            game.defender_id = Some("octo".into());
            game
        };
        // ST 6 v 1: minimum 2, any roll but a natural 1 holds
        let seed = (0..100u64).find(|&s| GameRng::new(s).d6() >= 2).unwrap();
        for (rev, skip, end) in [("base", false, false), ("0b530bc1d", true, false), ("0909", true, true)] {
            let mut game = make(rev);
            let mut state = StepTentaclesState { coordinate_from: Some(FieldCoordinate::new(5, 5)),
                using_tentacles: Some(true), ..Default::default() };
            let out = execute(&mut game, &mut GameRng::new(seed), &mut state, &mut ReRollState::default(), false);
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(None))), "{rev} held");
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::Skip(true))), skip, "{rev}");
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))), end, "{rev}");
        }
    }

    /// §U1.8: the two publishes are bb2025 only. Head bb2020 TentaclesBehaviour.java:116-130
    /// (u14head) holds the mover and publishes COORDINATE_FROM null alone, so the rest of the
    /// path is walked (imperial_nobility v renegades bb2020 seed 1293844 i=6: Java's held mover
    /// rolled two GFIs and reached (10,10); Rust ended the activation).
    #[test]
    fn a_held_bb2020_mover_keeps_its_action_at_head() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = Game::new(crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0), ffb_model::enums::Rules::Bb2020);
        game.server_revision = ServerRevision::at("u14head").unwrap();
        game.team_home.players.push(Player { id: "mover".into(), strength: 1, ..Default::default() });
        game.team_away.players.push(Player { id: "octo".into(), strength: 6, ..Default::default() });
        game.field_model.set_player_coordinate("mover", FieldCoordinate::new(6, 5));
        game.acting_player.set_player("mover".into(), ffb_model::enums::PlayerAction::Move);
        game.defender_id = Some("octo".into());
        let seed = (0..100u64).find(|&s| GameRng::new(s).d6() >= 2).unwrap();
        let mut state = StepTentaclesState { coordinate_from: Some(FieldCoordinate::new(5, 5)),
            using_tentacles: Some(true), ..Default::default() };
        let out = execute(&mut game, &mut GameRng::new(seed), &mut state, &mut ReRollState::default(), false);
        assert!(game.acting_player.held_in_place);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(None))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::Skip(true))), "bb2020 publishes no SKIP");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))),
            "bb2020 publishes no END_PLAYER_ACTION");
    }
}
