/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepBalefulHex (BB2020): the bb2025 class
/// with the target HYPNOTISED (bb2025: confused), a throw-team-mate spending the PASS and no PUNT
/// arm. Rebuilt from the bb2025 port plus that Java diff (FINISH_BACKLOG §R4.2); the description
/// below is the bb2025 file's.
///
/// Resolves the Baleful Hex skill: distract an opponent within 5 squares (confuse + deactivate) on 2+.
///
/// Init params: GOTO_LABEL_ON_FAILURE.
/// Runtime params: END_TURN, END_PLAYER_ACTION.
/// Commands: CLIENT_PLAYER_CHOICE (target selection or decline).
use ffb_model::enums::{ReRollSource, SkillId, PlayerAction};
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::mixed::report_baleful_hex_roll::ReportBalefulHexRoll;
use ffb_model::report::mixed::report_skill_wasted::ReportSkillWasted;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

pub struct StepBalefulHex {
    /// Java: endPlayerAction — set by END_PLAYER_ACTION parameter.
    pub end_player_action: bool,
    /// Java: endTurn — set by END_TURN parameter.
    pub end_turn: bool,
    /// Java: goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
    /// Java: playerId — set from CLIENT_PLAYER_CHOICE command.
    pub player_id: Option<String>,
    /// Java: roll — the skill die result.
    pub roll: i32,
    /// Java: AbstractStepWithReRoll.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: AbstractStepWithReRoll.reRollSource
    pub re_roll_source: Option<String>,
}

impl StepBalefulHex {
    pub fn new() -> Self {
        Self {
            end_player_action: false,
            end_turn: false,
            goto_label_on_failure: String::new(),
            player_id: None,
            roll: 0,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepBalefulHex {
    fn default() -> Self { Self::new() }
}

impl Step for StepBalefulHex {
    fn id(&self) -> StepId { StepId::BalefulHex }

    /// Java bb2020 `StepBalefulHex.toJsonValue` (:239-247) after AbstractStepWithReRoll's keys
    /// (Rust keeps no single-use re-roll player: written null): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_FAILURE, PLAYER_ID, ROLL.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("roll".into(), self.roll.into());
    }

    /// Java bb2020 `StepBalefulHex.initFrom` (:250-259): AbstractStepWithReRoll's keys,
    /// END_PLAYER_ACTION, END_TURN, GOTO_LABEL_ON_FAILURE, PLAYER_ID, ROLL.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.player_id = j.opt_str("playerId");
        self.roll = j.i32("roll");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_PLAYER_CHOICE → playerId set or declined (empty id → SKIP_STEP / NEXT_STEP)
        match action {
            Action::SelectPlayer { player_id } => {
                if player_id.is_empty() {
                    // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, false, MAKE_OPPONENT_MISS_TURN))
                    let acting_id = game.acting_player.player_id.clone();
                    game.report_list.add(ReportSkillUse::new(
                        acting_id,
                        SkillId::BalefulHex,
                        false,
                        SkillUse::MAKE_OPPONENT_MISS_TURN,
                    ));
                    return StepOutcome::next();
                }
                self.player_id = Some(player_id.clone());
            }
            // Java: AbstractStepWithReRoll.handleCommand — CLIENT_USE_RE_ROLL(false) clears
            // the re-roll source (player declined).
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v)               => { self.end_turn = *v; true }
            StepParameter::EndPlayerAction(v)       => { self.end_player_action = *v; true }
            StepParameter::GotoLabelOnFailure(v)    => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }
}

impl StepBalefulHex {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: skill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canMakeOpponentMissTurn)
        let has_skill = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::BalefulHex) && !p.used_skills.contains(&SkillId::BalefulHex))
            .unwrap_or(false);

        if !has_skill {
            return StepOutcome::next();
        }

        // Java: markActionUsed(game, actingPlayer)
        Self::mark_action_used(game, &player_id);

        // Java: if (endTurn || endPlayerAction) → ReportSkillWasted + GOTO_LABEL + markSkillUsed
        if self.end_turn || self.end_player_action {
            // Java: getResult().addReport(new ReportSkillWasted(actingPlayer.getPlayerId(), skill))
            game.report_list.add(ReportSkillWasted::new(
                Some(player_id.clone()),
                Some(SkillId::BalefulHex),
            ));
            Self::mark_skill_used(game, &player_id);
            return StepOutcome::goto(&self.goto_label_on_failure);
        }

        // Java: if (!StringTool.isProvided(playerId)) → find eligible opponents (within 5 squares)
        if self.player_id.is_none() {
            let eligibles = Self::find_eligible_targets(game, &player_id);
            if eligibles.is_empty() {
                return StepOutcome::next();
            }
            // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, MAKE_OPPONENT_MISS_TURN))
            game.report_list.add(ReportSkillUse::new(
                Some(player_id.clone()),
                SkillId::BalefulHex,
                true,
                SkillUse::MAKE_OPPONENT_MISS_TURN,
            ));
            if eligibles.len() == 1 {
                self.player_id = Some(eligibles[0].clone());
            } else {
                // Java: DialogPlayerChoiceParameter(actingTeam, BALEFUL_HEX, eligible, null, 1)
                // Java: UtilServerDialog.showDialog(getGameState(), new DialogPlayerChoiceParameter(
                //   game.getActingTeam().getId(), PlayerChoiceMode.BALEFUL_HEX, eligiblePlayers, null, 1), false)
                let dialog_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(dialog_team_id),
                            player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::BALEFUL_HEX.get_name().to_string()),
                            player_ids: eligibles.clone(),
                            descriptions: vec![],
                            max_selects: 1,
                            min_selects: 0,
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(
                    ffb_model::prompts::AgentPrompt::PlayerChoice {
                        eligible_players: eligibles,
                        reason: "BALEFUL_HEX".into(),
                        descriptions: Vec::new(),
                    });
            }
        }

        // Java: if (StringTool.isProvided(playerId)) { ... }
        if self.player_id.is_some() {
            // Java: if (getReRolledAction() == RE_ROLLED_ACTION) {
            //         if (getReRollSource() == null || !UtilServerReRoll.useReRoll(...)) {
            //           actingPlayer.markSkillUsed(skill); return; } }
            if self.re_rolled_action.as_deref() == Some("BALEFUL_HEX") {
                let declined_or_failed = match self.re_roll_source.clone() {
                    Some(ref source_name) => {
                        let source = ReRollSource::new(source_name.as_str());
                        !use_reroll(game, &source, &player_id, rng)
                    }
                    None => true,
                };
                if declined_or_failed {
                    Self::mark_skill_used(game, &player_id);
                    return StepOutcome::next();
                }
            }

            // Java bb2020 StepBalefulHex.java:169: commitTargetSelection() -- the AbstractStep
            // helper, `targetSelectionState.commit(game)` when there is one.
            if let Some(ts) = game.field_model.target_selection_state.as_mut() {
                ts.commit();
            }
            // Java: roll = rollSkill(); successful = roll > 1
            self.roll = rng.d6();
            let successful = self.roll > 1;
            let re_rolled = self.re_rolled_action.as_deref() == Some("BALEFUL_HEX");

            // Java: getResult().addReport(new ReportBalefulHexRoll(actingPlayer.getPlayerId(), playerId, successful, roll, reRolled))
            game.report_list.add(ReportBalefulHexRoll::new(
                Some(player_id.clone()),
                successful,
                self.roll,
                2, // minimum roll: roll > 1 means 2+
                re_rolled,
                self.player_id.clone(),
            ));

            if successful {
                if let Some(ref target_id) = self.player_id.clone() {
                    if let Some(state) = game.field_model.player_state(target_id) {
                        // Java bb2020: changeHypnotized(true).changeActive(false)
                        // (bb2025: changeConfused(true)).
                        let hexed = state.change_hypnotized(true);
                        game.field_model.set_player_state(target_id, hexed.change_active(false));
                    }
                    // Java: fieldModel.addSkillEnhancements(targetPlayer, skill) — Baleful Hex's
                    // TemporaryEnhancements grant the bare hasToMissTurn PROPERTY, which
                    // refreshPlayersForTurnStart reads to keep the target inactive through their
                    // team's next turn (and removes when not setting active).
                    if let Some(target) = game.player_mut(target_id).filter(|p| !p.has_active_enhancement("Baleful Hex")) {
                        target.begin_enhancement("Baleful Hex");
                        target.add_temporary_properties(
                            "Baleful Hex",
                            &[ffb_model::model::property::NamedProperties::HAS_TO_MISS_TURN],
                        );
                    }
                    // Java: UtilServerPlayerMove.updateMoveSquares(getGameState(), isJumping)
                    let jumping = game.acting_player.jumping;
                    crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, jumping);
                }
                Self::mark_skill_used(game, &player_id);
            } else if self.re_rolled_action.is_none() {
                // Java: else if (getReRolledAction() == null && UtilServerReRoll.askForReRollIfAvailable(
                //         getGameState(), actingPlayer, RE_ROLLED_ACTION, 2, false)) {
                //         getResult().setNextAction(StepAction.CONTINUE); }
                //       else { actingPlayer.markSkillUsed(skill); }
                if let Some(prompt) = ask_for_reroll_if_available(game, "BALEFUL_HEX", 2, false) {
                    self.re_rolled_action = Some("BALEFUL_HEX".into());
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_prompt(prompt);
                }
                Self::mark_skill_used(game, &player_id);
            } else {
                Self::mark_skill_used(game, &player_id);
            }
        }

        StepOutcome::next()
    }

    /// Java: findPlayers — opponents within 5 Chebyshev steps.
    fn find_eligible_targets(game: &Game, actor_id: &str) -> Vec<String> {
        let actor_coord = match game.field_model.player_coordinate(actor_id) {
            Some(c) => c,
            None => return vec![],
        };
        game.inactive_team().players.iter()
            .filter(|p| {
                game.field_model.player_coordinate(&p.id)
                    .map(|c| c.distance_in_steps(actor_coord) <= 5)
                    .unwrap_or(false)
            })
            .map(|p| p.id.clone())
            .collect()
    }

    /// Java bb2020 StepBalefulHex.markActionUsed: a Throw Team-Mate is the turn's PASS and there
    /// is no Punt case (bb2025 has its own ttmUsed and marks puntUsed).
    fn mark_action_used(game: &mut Game, player_id: &str) {
        use ffb_model::model::property::named_properties::NamedProperties;
        let action = game.acting_player.player_action;
        let additional_foul = game.player(player_id)
            .map(|p| p.has_skill_property(NamedProperties::ALLOWS_ADDITIONAL_FOUL))
            .unwrap_or(false);
        let acting = game.acting_player.player_id.clone();
        let turn = game.turn_data_mut();
        match action {
            Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => turn.set_blitz_used(true, acting.as_deref()),
            Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => turn.ktm_used = true,
            Some(PlayerAction::Pass | PlayerAction::PassMove
                | PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => turn.pass_used = true,
            Some(PlayerAction::HandOver | PlayerAction::HandOverMove) => turn.hand_over_used = true,
            Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
                if !additional_foul {
                    turn.foul_used = true;
                }
            }
            _ => {}
        }
    }

    fn mark_skill_used(game: &mut Game, player_id: &str) {
        // Java: actingPlayer.markSkillUsed(skill) -- see util_server_steps::mark_skill_used for
        // why this must reach the ACTING PLAYER's set and not only the Player's (bb2025 amazon
        // seeds 70/97: Estelle stayed ACTIVE after her Hex in Rust, inactive in Java).
        crate::step::util_server_steps::mark_skill_used(game, player_id, SkillId::BalefulHex);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PlayerState, PS_STANDING, PlayerAction, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2020 `StepBalefulHex.toJsonValue` (:239-247) and `initFrom` (:250-259), after
    /// AbstractStepWithReRoll's keys (:135-141 / :144-152).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepBalefulHex::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.goto_label_on_failure = "END_BALEFUL_HEX".into();
        step.player_id = Some("v1".into());
        step.roll = 4;
        step.re_roll_source = Some("TRR".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["reRollSource"], "Team ReRoll");
        assert_eq!(obj["reRolledAction"], serde_json::Value::Null);
        assert_eq!(obj["playerIdSingleUseReRoll"], serde_json::Value::Null);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnFailure"], "endBalefulHex");
        assert_eq!(obj["playerId"], "v1");
        assert_eq!(obj["roll"], 4);
        let mut back = StepBalefulHex::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_failure, "END_BALEFUL_HEX");
        assert_eq!(back.player_id.as_deref(), Some("v1"));
        assert_eq!(back.roll, 4);
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
        assert_eq!(back.re_rolled_action, None);
    }

    fn make_player(id: &str, skill: Option<SkillId>) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skill.map(|s| vec![SkillWithValue { skill_id: s, value: None }])
                .unwrap_or_default(),
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_game_bh() -> (Game, String) {
        let pid = "actor".to_string();
        let mut home = test_team("home", 0);
        home.players.push(make_player(&pid, Some(SkillId::BalefulHex)));
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(10, 7));
        (game, pid)
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn no_skill_returns_next_step() {
        let (mut game, _) = make_game_bh();
        game.team_home.players[0].starting_skills.clear();
        let mut step = StepBalefulHex::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_goes_to_label() {
        let (mut game, _) = make_game_bh();
        let mut step = StepBalefulHex::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    /// Java bb2020 StepBalefulHex:179 hypnotises the target (bb2025 confuses it), and its
    /// markActionUsed counts a Throw Team-Mate as the turn's pass (bb2025: ttmUsed) -- the
    /// shared Rust step served bb2020 the bb2025 lines (bb2020 star view check, Estelle).
    #[test]
    fn bb2020_hex_hypnotises_and_a_ttm_uses_the_pass() {
        let (mut game, _) = make_game_bh();
        game.acting_player.player_action = Some(PlayerAction::ThrowTeamMate);
        let tid = "victim".to_string();
        game.team_away.players.push(make_player(&tid, None));
        game.field_model.set_player_state(&tid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&tid, FieldCoordinate::new(12, 7));
        let mut step = StepBalefulHex::new();
        let out = step.start(&mut game, &mut GameRng::new(seed_for_d6(6)));
        assert_eq!(out.action, StepAction::NextStep);
        let ps = game.field_model.player_state(&tid).unwrap();
        assert!(ps.is_hypnotized() && !ps.is_confused() && !ps.is_active(), "bb2020: hypnotised+inactive");
        assert!(game.turn_data().pass_used && !game.turn_data().ttm_used, "bb2020: TTM uses the pass");
    }

    /// Java StepBalefulHex success: changeConfused(true).changeActive(false) AND
    /// fieldModel.addSkillEnhancements(target, skill) — the hasToMissTurn property grant is
    /// what keeps the target inactive through refreshPlayersForTurnStart (amazon seed 1 i=11).
    #[test]
    fn successful_hex_grants_has_to_miss_turn_property() {
        use ffb_model::model::property::NamedProperties;
        let (mut game, _) = make_game_bh();
        let tid = "victim".to_string();
        game.team_away.players.push(make_player(&tid, None));
        game.field_model.set_player_state(&tid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&tid, FieldCoordinate::new(12, 7));
        let mut step = StepBalefulHex::new();
        let mut rng = GameRng::new(seed_for_d6(6));
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        let ps = game.field_model.player_state(&tid).unwrap();
        assert!(ps.is_hypnotized() && !ps.is_active(), "bb2020: target must be hypnotised+inactive");
        let victim = game.player(&tid).unwrap();
        assert!(victim.has_skill_property(NamedProperties::HAS_TO_MISS_TURN),
            "target must carry the Baleful Hex hasToMissTurn enhancement");
        // The enhancement is removed at the target team's turn start (when not set active),
        // and only then — refresh with the TARGET team active keeps them inactive.
        game.home_playing = false;
        let mut wna = std::collections::HashSet::new();
        wna.insert("Baleful Hex".to_string());
        ffb_model::util::util_player::UtilPlayer::refresh_players_for_turn_start(
            &mut game, &Default::default(), &wna);
        let ps2 = game.field_model.player_state(&tid).unwrap();
        assert!(!ps2.is_active(), "hexed player misses their team's next turn");
        assert!(!game.player(&tid).unwrap().has_skill_property(NamedProperties::HAS_TO_MISS_TURN),
            "enhancement removed once the missed turn starts");
        // The turn after, they refresh back to active.
        ffb_model::util::util_player::UtilPlayer::refresh_players_for_turn_start(
            &mut game, &Default::default(), &wna);
        assert!(game.field_model.player_state(&tid).unwrap().is_active());
    }

    /// Half-boundary regression (amazon bb2025 seed 70 i=158): a HOME player hexed on the
    /// AWAY team's final turn of the half. Java's playerOnTeamFromLastTurn is the asymmetric
    /// `team != home && isHomePlaying` — false for every HOME player — so the boundary refresh
    /// (away still playing) already strips the enhancement; setup re-activates the player and
    /// they start half 2 ACTIVE.
    #[test]
    fn home_victim_hexed_on_away_final_turn_starts_next_half_active() {
        use ffb_model::model::property::NamedProperties;
        let (mut game, _) = make_game_bh();
        // flip the acting side: AWAY Estelle hexes a HOME victim
        game.home_playing = false;
        let victim = "hvictim".to_string();
        game.team_home.players.push(make_player(&victim, None));
        game.field_model.set_player_state(&victim, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&victim, FieldCoordinate::new(15, 7));
        if let Some(p) = game.player_mut(&victim) {
            p.add_temporary_properties("Baleful Hex", &[NamedProperties::HAS_TO_MISS_TURN]);
        }
        game.field_model.set_player_state(&victim,
            game.field_model.player_state(&victim).unwrap().change_confused(true).change_active(false));
        // Half-boundary refresh: AWAY is still the playing team (no flip on fNewHalf).
        let mut wna = std::collections::HashSet::new();
        wna.insert("Baleful Hex".to_string());
        ffb_model::util::util_player::UtilPlayer::refresh_players_for_turn_start(
            &mut game, &Default::default(), &wna);
        assert!(!game.player(&victim).unwrap().has_skill_property(NamedProperties::HAS_TO_MISS_TURN),
            "boundary refresh strips the enhancement from the HOME victim");
        // Setup re-places players STANDING+active; the half-2 turn-1 refresh must keep them so.
        game.field_model.set_player_state(&victim, PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = true;
        ffb_model::util::util_player::UtilPlayer::refresh_players_for_turn_start(
            &mut game, &Default::default(), &wna);
        assert!(game.field_model.player_state(&victim).unwrap().is_active(),
            "hexed-then-half-boundary player starts half 2 active");
    }

    #[test]
    fn no_eligible_targets_returns_next_step() {
        let (mut game, _) = make_game_bh();
        let mut step = StepBalefulHex::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn success_confuses_and_deactivates_target() {
        let seed = seed_for_d6(4); // > 1
        let (mut game, actor_id) = make_game_bh();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        let near = FieldCoordinate::new(12, 7); // 2 steps away
        game.field_model.set_player_coordinate(&target_id, near);
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepBalefulHex::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);

        let state = game.field_model.player_state(&target_id).unwrap();
        assert!(state.is_hypnotized() && !state.is_confused(), "bb2020: target is hypnotised, not confused");
        assert!(!state.is_active(), "target should be inactive");
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::BalefulHex));
    }

    #[test]
    fn failure_does_not_confuse() {
        let seed = seed_for_d6(1); // == 1, not > 1
        let (mut game, _) = make_game_bh();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        let near = FieldCoordinate::new(12, 7);
        game.field_model.set_player_coordinate(&target_id, near);
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepBalefulHex::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        let state = game.field_model.player_state(&target_id).unwrap();
        assert!(!state.is_confused(), "target should NOT be confused on failure");
    }

    /// Java bb2020 StepBalefulHex.java:169: `commitTargetSelection()` runs before the roll, so
    /// a selection state left by the activation is committed whether the hex succeeds or not.
    #[test]
    fn the_roll_commits_the_target_selection() {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        for d6 in [1, 4] {
            let (mut game, _) = make_game_bh();
            let target_id = "opp1".to_string();
            game.team_away.players.push(make_player(&target_id, None));
            game.field_model.set_player_coordinate(&target_id, FieldCoordinate::new(12, 7));
            game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));
            game.field_model.target_selection_state = Some(TargetSelectionState::new(&target_id));
            let mut step = StepBalefulHex::new();
            step.start(&mut game, &mut GameRng::new(seed_for_d6(d6)));
            assert!(game.field_model.target_selection_state.as_ref().unwrap().is_committed(), "d6 {d6}");
        }
        // No roll (no eligible target): nothing is committed.
        let (mut game, _) = make_game_bh();
        game.field_model.target_selection_state = Some(TargetSelectionState::new("x"));
        StepBalefulHex::new().start(&mut game, &mut GameRng::new(0));
        assert!(!game.field_model.target_selection_state.as_ref().unwrap().is_committed());
    }

    #[test]
    fn set_parameter_wiring() {
        let mut step = StepBalefulHex::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("X".into())));
        assert_eq!(step.goto_label_on_failure, "X");
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
    }

    #[test]
    fn skill_wasted_report_on_end_player_action() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game_bh();
        let mut step = StepBalefulHex::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_player_action = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_WASTED),
            "expected SKILL_WASTED when end_player_action is set");
    }

    #[test]
    fn baleful_hex_roll_and_skill_use_reports_added_on_success() {
        use ffb_model::report::report_id::ReportId;
        let seed = seed_for_d6(4); // > 1 → success
        let (mut game, _) = make_game_bh();
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        game.field_model.set_player_coordinate(&target_id, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));
        let mut step = StepBalefulHex::new();
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.report_list.has_report(ReportId::SKILL_USE),
            "expected SKILL_USE report when eligible target found");
        assert!(game.report_list.has_report(ReportId::BALEFUL_HEX),
            "expected BALEFUL_HEX roll report");
    }

    // ── Bug fix regression tests ──────────────────────────────────────────
    // Previously a failed roll always immediately marked the skill used and returned
    // NEXT_STEP, never offering a team re-roll even when one was available (Java:
    // `askForReRollIfAvailable(..., RE_ROLLED_ACTION, 2, false)` → StepAction.CONTINUE).
    // The skill was also always marked used on failure, when Java only marks it used
    // once no re-roll is offered/accepted.

    #[test]
    fn failed_roll_with_team_reroll_available_offers_reroll_and_does_not_mark_skill_used() {
        let seed = seed_for_d6(1); // == 1, not > 1: failure
        let (mut game, actor_id) = make_game_bh();
        game.turn_data_home.rerolls = 1;
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        game.field_model.set_player_coordinate(&target_id, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepBalefulHex::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));

        assert_eq!(out.action, StepAction::Continue, "expected CONTINUE to offer a re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("BALEFUL_HEX"));
        assert!(
            !game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::BalefulHex),
            "skill should not be marked used while a re-roll is pending"
        );
    }

    #[test]
    fn declining_reroll_marks_skill_used_and_returns_next_step() {
        let seed = seed_for_d6(1); // failure
        let (mut game, actor_id) = make_game_bh();
        game.turn_data_home.rerolls = 1;
        let target_id = "opp1".to_string();
        game.team_away.players.push(make_player(&target_id, None));
        game.field_model.set_player_coordinate(&target_id, FieldCoordinate::new(12, 7));
        game.field_model.set_player_state(&target_id, PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepBalefulHex::new();
        step.start(&mut game, &mut GameRng::new(seed));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::BalefulHex));
    }
}
