/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.move.StepTentacles` +
/// inline of `com.fumbbl.ffb.server.skillbehaviour.bb2020.TentaclesBehaviour` /
/// `com.fumbbl.ffb.server.skillbehaviour.bb2025.TentaclesBehaviour` (byte-identical to each
/// other except for the extra `hasBlocked` trigger condition, BB2020-only).
///
/// Handles the TENTACLES skill check during movement.  When the acting player moves out of
/// the tackle zone of an opponent with Tentacles, that opponent may attempt to grab the mover
/// with a strength contest (rolled by the *Tentacles player*, unlike BB2016 where the
/// *escaping player* rolls).
///
/// Init parameters (mandatory): GOTO_LABEL_ON_SUCCESS (unused by BB2020/2025 behaviour --
/// carried over 1:1 from Java, which never reads `state.goToLabelOnSuccess` in
/// `handleExecuteStepHook`; the step always resolves via NEXT_STEP).
/// Incoming parameters: COORDINATE_FROM.
/// Incoming command: CLIENT_PLAYER_CHOICE (PlayerChoiceMode.TENTACLES).
///
/// BB2020 vs BB2025:
/// - BB2020 also triggers Tentacles when `actingPlayer.hasBlocked() && coordinateFrom != null`
///   (blitz-into-tentacles-zone case); BB2025 only checks dodging/jumping.
/// - Otherwise the roll logic (1d6, min_roll = max(6 - stDifference, 2), re-roll offered to
///   the *defender*/Tentacles player) is identical between the two editions.
use ffb_model::enums::{ReRollSource, Rules, SkillId};
use ffb_model::model::game::Game;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use crate::util::util_server_player_move::UtilServerPlayerMove;

/// Java: `StepTentacles.StepState` — all step-local state collected in one place.
#[derive(Debug, Default)]
pub struct StepTentaclesState {
    /// Java: `state.goToLabelOnSuccess`
    pub go_to_label_on_success: String,
    /// Java: `state.coordinateFrom`
    pub coordinate_from: Option<ffb_model::types::FieldCoordinate>,
    /// Java: `state.usingTentacles` — `None` = not yet decided.
    pub using_tentacles: Option<bool>,
}

/// Java: `StepTentacles` (mixed/move, BB2020 + BB2025).
/// Extends AbstractStepWithReRoll.
#[derive(Debug, Default)]
pub struct StepTentacles {
    pub state: StepTentaclesState,
    /// Re-roll tracking (AbstractStepWithReRoll).
    pub re_roll_state: ReRollState,
}

impl StepTentacles {
    pub fn new() -> Self { Self::default() }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java TentaclesBehaviour.handleExecuteStepHook: UtilServerDialog.hideDialog(step.getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: if (state.usingTentacles == null) { ... find tentacles players ... }
        if self.state.using_tentacles.is_none() {
            // Java bb2020: actingPlayer.isDodging() || actingPlayer.isJumping()
            //   || (actingPlayer.hasBlocked() && state.coordinateFrom != null)
            // Java bb2025: actingPlayer.isDodging() || actingPlayer.isJumping()
            let blocked_trigger = game.rules == Rules::Bb2020
                && game.acting_player.has_blocked
                && self.state.coordinate_from.is_some();
            if game.acting_player.dodging || game.acting_player.jumping || blocked_trigger {
                if let Some(coord_from) = self.state.coordinate_from {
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
                        self.state.using_tentacles = Some(false);
                    }
                } else {
                    self.state.using_tentacles = Some(false);
                }
            } else {
                self.state.using_tentacles = Some(false);
            }
        }

        // Java: if (state.usingTentacles != null) { ... roll or next step ... }
        if let Some(using) = self.state.using_tentacles {
            let mut do_next_step = true;

            if using {
                if let Some(ref defender_id) = game.defender_id.clone() {
                    if game.player(defender_id).is_some() {
                        let re_rolled = self.re_roll_state.re_rolled_action.as_ref()
                            .map(|a| a.name.as_str()) == Some("TENTACLES");
                        let mut roll_tentacles = true;

                        if re_rolled {
                            if let Some(ref source) = self.re_roll_state.re_roll_source.clone() {
                                // BB2020/2025: re-roll is offered to and consumed by the
                                // *defender* (the Tentacles player), not the acting player.
                                if !use_reroll(game, source, defender_id, rng) {
                                    roll_tentacles = false;
                                    self.state.using_tentacles = Some(false);
                                }
                            } else {
                                roll_tentacles = false;
                                self.state.using_tentacles = Some(false);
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
                            let re_rolled_for_report = self.re_roll_state.re_rolled_action.as_ref()
                                .map(|a| a.name.as_str()) == Some("TENTACLES")
                                && self.re_roll_state.re_roll_source.is_some();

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
                                if self.re_roll_state.re_rolled_action.as_ref().map(|a| a.name.as_str()) != Some("TENTACLES") {
                                    // Java bb2020/bb2025 `TentaclesBehaviour:104` asks for
                                    // `game.getDefender()` — the TENTACLES player, on the non-acting
                                    // team, whom `isTeamReRollAvailable` refuses. Same fix and same
                                    // reason as Shadowing above; bb2016's twin asks for the acting
                                    // player (its roll is the dodger's escape) and keeps that.
                                    let tentacle_offer = if game.rules == ffb_model::enums::Rules::Bb2016 {
                                        ask_for_reroll_if_available(game, "TENTACLES", min_roll, false)
                                    } else {
                                        crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                                            game, game.defender_id.clone().as_deref(), "TENTACLES", min_roll, false)
                                    };
                                    if let Some(prompt) = tentacle_offer {
                                        self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("TENTACLES"));
                                        // The offer carries the real source (a skill re-roll or TRR);
                                        // Java takes it from the client's reply to that dialog.
                                        if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                                            self.re_roll_state.re_roll_source = Some(source.clone());
                                        }
                                        do_next_step = false;
                                        return StepOutcome::cont().with_prompt(prompt);
                                    } else {
                                        self.state.using_tentacles = Some(false);
                                    }
                                } else {
                                    self.state.using_tentacles = Some(false);
                                }
                            }
                        }
                    }
                }
            }

            if do_next_step {
                let held = self.state.using_tentacles == Some(true);
                if held {
                    // Tentacles wins: hold the mover in place, cancel dodging/jumping,
                    // move actor back to coordinateFrom.
                    game.acting_player.dodging = false;
                    game.acting_player.set_jumping(false);
                    game.acting_player.held_in_place = true;
                    UtilServerPlayerMove::update_move_squares(game, false);
                    if let Some(coord) = self.state.coordinate_from {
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
                    return StepOutcome::next().publish(StepParameter::CoordinateFrom(None));
                }
                return StepOutcome::next();
            }
        }

        StepOutcome::next()
    }
}

impl Step for StepTentacles {
    fn id(&self) -> StepId { StepId::Tentacles }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_PLAYER_CHOICE / PlayerChoiceMode.TENTACLES
            Action::PlayerChoice { player_id, mode, .. } if mode == "TENTACLES" => {
                // Java: state.usingTentacles = StringTool.isProvided(playerChoiceCommand.getPlayerId())
                self.state.using_tentacles = Some(player_id.is_some());
                if let Some(pid) = player_id {
                    // Java: game.setLastDefenderId(game.getDefenderId()); game.setDefenderId(playerId)
                    game.last_defender_id = game.defender_id.clone();
                    game.defender_id = Some(pid.clone());
                }
            }
            // Compatibility with the BB2016 SelectPlayer command shape used elsewhere.
            Action::SelectPlayer { player_id } => {
                self.state.using_tentacles = Some(!player_id.is_empty());
                if !player_id.is_empty() {
                    game.last_defender_id = game.defender_id.clone();
                    game.defender_id = Some(player_id.clone());
                }
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CoordinateFrom(v)     => { self.state.coordinate_from = *v; true }
            StepParameter::GotoLabelOnSuccess(v) => { self.state.go_to_label_on_success = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn make_game_bb2020() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    #[test]
    fn start_without_dodging_or_jumping_returns_next() {
        let mut step = StepTentacles::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.state.using_tentacles, Some(false));
    }

    #[test]
    fn dodging_with_no_tentacles_players_sets_false() {
        let mut step = StepTentacles::new();
        let mut game = make_game();
        game.acting_player.dodging = true;
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.state.using_tentacles, Some(false));
    }

    #[test]
    fn bb2020_has_blocked_with_coordinate_from_triggers_lookup() {
        // BB2020-only trigger: hasBlocked() && coordinateFrom != null (no dodge/jump needed).
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game_bb2020();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.has_blocked = true;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Tentacles, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "hasBlocked trigger must offer PlayerChoice on BB2020");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PlayerChoice { .. })));
    }

    #[test]
    fn bb2025_has_blocked_without_dodge_or_jump_does_not_trigger() {
        // BB2025 has no hasBlocked trigger: same setup as above but under BB2025 rules.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.has_blocked = true;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Tentacles, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "BB2025 must not trigger Tentacles on hasBlocked alone");
        assert_eq!(step.state.using_tentacles, Some(false));
    }

    #[test]
    fn tentacles_player_with_skill_triggers_player_choice_prompt() {
        // Regression: the eligible-holder lookup must key off squares adjacent to the
        // *mover's* coordinateFrom, and check the Tentacles skill specifically.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.dodging = true;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Tentacles, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "eligible Tentacles holder must offer the PlayerChoice dialog");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PlayerChoice { .. })));
    }

    #[test]
    fn player_choice_false_returns_next() {
        let mut step = StepTentacles::new();
        step.state.go_to_label_on_success = "success".into();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: None, player_ids: vec![], mode: "TENTACLES".into() },
            &mut game,
            &mut rng,
        );
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn player_choice_true_with_no_defender_returns_next() {
        // usingTentacles=true but game.getDefender() is None (no defender_id was actually
        // set to a real player in the roster) -> roll is skipped, falls to doNextStep with
        // usingTentacles staying true -> mover held in place.
        let mut step = StepTentacles::new();
        step.state.go_to_label_on_success = "success".into();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: Some("def1".into()), player_ids: vec![], mode: "TENTACLES".into() },
            &mut game,
            &mut rng,
        );
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.state.using_tentacles, Some(true));
    }

    #[test]
    fn successful_roll_holds_mover_in_place() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.dodging = true;
        game.acting_player.strength = 3;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 6, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.state.using_tentacles = Some(true);
        game.defender_id = Some("tentacler".into());
        // defender ST 6, actor ST 3 -> stDifference = 3 -> minRoll = max(6-3,2) = 3
        // a roll of 6 always succeeds regardless of seed; use a seed that yields a high d6.
        let mut rng = GameRng::new(1);
        let out = step.start(&mut game, &mut rng);
        // Whatever the die roll, the step must resolve deterministically: either it
        // finishes the strength contest (NEXT_STEP, holding the mover in place on a
        // Tentacles win) or it offers a re-roll (CONTINUE) -- it must never silently
        // drop the roll outcome.
        match out.action {
            StepAction::NextStep => {
                // usingTentacles is only ever left true (mover held) when the roll
                // succeeded or no re-roll was available; both leave a consistent state.
                if step.state.using_tentacles == Some(true) {
                    assert!(game.acting_player.held_in_place);
                }
            }
            StepAction::Continue => {
                assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. })));
            }
            other => panic!("unexpected step action: {other:?}"),
        }
    }

    /// Regression test: Java's `TentaclesBehaviour.handleExecuteStepHook` unconditionally
    /// calls `step.getResult().addReport(new ReportTentaclesShadowingRoll(...))` right after
    /// the strength-contest roll (win or lose). A prior translation computed
    /// `roll`/`min_roll`/`successful` but never added the report at all, so the client was
    /// never told a Tentacles roll happened.
    #[test]
    fn tentacles_roll_adds_shadowing_report() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.dodging = true;
        game.acting_player.strength = 3;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 6, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.state.using_tentacles = Some(true);
        game.defender_id = Some("tentacler".into());
        let mut rng = GameRng::new(1);
        step.start(&mut game, &mut rng);

        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::TENTACLES_SHADOWING_ROLL),
            "a Tentacles roll must add a ReportTentaclesShadowingRoll"
        );
    }

    /// Java TentaclesBehaviour (all editions): a mover held in place publishes
    /// `COORDINATE_FROM = null`, so StepShadowing behind it has no square to follow from
    /// (dark_elf_league + Maple Highgrove v slann bb2020 seed 8: Rust rolled Shadowing for a
    /// player the Tentacles had just held).
    #[test]
    fn a_held_mover_publishes_no_coordinate_from() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerState, PS_STANDING};
        let mut held_seen = false;
        for seed in 1..40 {
            let mut game = make_game();
            game.acting_player.player_id = Some("actor".into());
            game.acting_player.dodging = true;
            game.team_home.players.push(Player { id: "actor".into(), strength: 3, ..Default::default() });
            game.field_model.set_player_coordinate("actor", FieldCoordinate::new(6, 5));
            game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
            game.team_away.players.push(Player { id: "tentacler".into(), strength: 6, ..Default::default() });
            game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(4, 5));
            game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));
            let mut step = StepTentacles::new();
            step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
            step.state.using_tentacles = Some(true);
            game.defender_id = Some("tentacler".into());
            let mut rng = GameRng::new(seed);
            let out = step.start(&mut game, &mut rng);
            let published_none = out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(None)));
            let held = game.acting_player.held_in_place;
            assert_eq!(published_none, held, "seed {seed}: COORDINATE_FROM null goes with a held mover only");
            held_seen |= held;
        }
        assert!(held_seen, "no seed held the mover");
    }

    #[test]
    fn set_parameter_goto_label_on_success() {
        let mut step = StepTentacles::new();
        step.set_parameter(&StepParameter::GotoLabelOnSuccess("lbl".into()));
        assert_eq!(step.state.go_to_label_on_success, "lbl");
    }

    #[test]
    fn coordinate_from_parameter_accepted() {
        let mut step = StepTentacles::new();
        let coord = FieldCoordinate::new(3, 4);
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(coord))));
        assert_eq!(step.state.coordinate_from, Some(coord));
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepTentacles::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn select_player_sets_defender_id() {
        let mut game = make_game();
        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.handle_command(
            &Action::SelectPlayer { player_id: "p1".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.defender_id.as_deref(), Some("p1"));
    }

    #[test]
    fn select_empty_player_declines_tentacles() {
        let mut game = make_game();
        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.handle_command(
            &Action::SelectPlayer { player_id: "".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.state.using_tentacles, Some(false));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn decline_reroll_clears_source() {
        let mut game = make_game();
        let mut step = StepTentacles::new();
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("TENTACLES"));
        step.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert!(step.re_roll_state.re_roll_source.is_none());
    }
}
