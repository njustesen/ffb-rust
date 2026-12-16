/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepTreacherous (BB2020): the bb2025
/// class with a throw-team-mate action spending the PASS (not `ttmUsed`) and no PUNT arm. Rebuilt
/// from the bb2025 port plus that Java diff (FINISH_BACKLOG §R4.2).
///
/// Resolves the Treacherous skill: allows secretly stabbing a teammate who has the ball.
///
/// Init params: GOTO_LABEL_ON_FAILURE.
/// Runtime params: END_TURN, END_PLAYER_ACTION.
///
/// Stab injury: Java `UtilServerInjury.handleInjury(this, new InjuryTypeStab(true, true), ...)`,
/// published as a `DropPlayerContext` (not a raw `InjuryResult`).
use ffb_model::enums::{ApothecaryMode, SkillId, PlayerAction};
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::mixed::report_skill_wasted::ReportSkillWasted;
use ffb_model::report::report_id::ReportId;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::drop_player_context::DropPlayerContext;
use crate::injury::injuryType::injury_type_stab::InjuryTypeStab;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury;

pub struct StepTreacherous {
    /// Java: endPlayerAction — set by END_PLAYER_ACTION parameter.
    pub end_player_action: bool,
    /// Java: endTurn — set by END_TURN parameter.
    pub end_turn: bool,
    /// Java: goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
}

impl StepTreacherous {
    pub fn new() -> Self {
        Self {
            end_player_action: false,
            end_turn: false,
            goto_label_on_failure: String::new(),
        }
    }
}

impl Default for StepTreacherous {
    fn default() -> Self { Self::new() }
}

impl Step for StepTreacherous {
    fn id(&self) -> StepId { StepId::Treacherous }

    /// Java bb2020 `StepTreacherous.toJsonValue` (:166-172): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_FAILURE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
    }

    /// Java bb2020 `StepTreacherous.initFrom` (:175-182): END_PLAYER_ACTION, END_TURN,
    /// GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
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

impl StepTreacherous {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: skill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canStabTeamMateForBall)
        let has_skill = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::Treacherous) && !p.used_skills.contains(&SkillId::Treacherous))
            .unwrap_or(false);

        if !has_skill {
            return StepOutcome::next();
        }

        // Java: markActionUsed(game, actingPlayer)
        Self::mark_action_used(game, &player_id);

        // Java: if (endTurn || endPlayerAction) → ReportSkillWasted + GOTO_LABEL + markSkillUsed
        if self.end_turn || self.end_player_action {
            // Java: getResult().addReport(new ReportSkillWasted(actingPlayer.getPlayerId(), skill))
            game.report_list.add(ReportSkillWasted::new(Some(player_id.clone()), Some(SkillId::Treacherous)));
            Self::mark_skill_used(game, &player_id);
            return StepOutcome::goto(&self.goto_label_on_failure);
        }

        // Java: treacherousTarget — find adjacent active-team player with ball
        // Condition: !hasActedIgnoringNegativeTraits() || justStoodUp()
        let can_try = Self::can_try(game, &player_id);

        let outcome = if can_try {
            let actor_coord = game.field_model.player_coordinate(&player_id);
            let target = actor_coord.and_then(|ac| {
                Self::find_treacherous_target(game, ac)
            });

            if let Some(target_id) = target {
                let actor_coord = game.field_model.player_coordinate(&player_id);
                // Java: fieldModel.setBallCoordinate(playerCoordinate) — move ball to attacker
                if let Some(ac) = actor_coord {
                    game.field_model.ball_coordinate = Some(ac);
                }
                // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, SkillUse.TREACHEROUS))
                game.report_list.add(ReportSkillUse::new(Some(player_id.clone()), SkillId::Treacherous, true, SkillUse::TREACHEROUS));

                // Java: UtilServerInjury.handleInjury(this, new InjuryTypeStab(true, true), ...)
                let defender_coord = game.field_model.player_coordinate(&target_id)
                    .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));
                let mut injury_type = InjuryTypeStab::new_with_chainsaw(true, true);
                let injury_result = handle_injury(
                    game, rng, &mut injury_type,
                    Some(player_id.as_str()), &target_id,
                    defender_coord, None, None,
                    ApothecaryMode::Defender,
                );

                // Java: publishParameter(DROP_PLAYER_CONTEXT, new DropPlayerContext(injuryResultDefender, false, false, null, player.getId(), DEFENDER, false))
                let dpc = DropPlayerContext::with_injury(injury_result, target_id, ApothecaryMode::Defender, false);
                StepOutcome::next().publish(StepParameter::DropPlayerContext(Box::new(dpc)))
            } else {
                StepOutcome::next()
            }
        } else {
            StepOutcome::next()
        };

        // Java: actingPlayer.markSkillUsed(skill)
        Self::mark_skill_used(game, &player_id);

        outcome
    }

    /// Java: treacherousTarget — find adjacent active-team player with ball who hasn't been stung.
    /// Java treacherousTarget: `!actingPlayer.hasActedIgnoringNegativeTraits() || actingPlayer.justStoodUp()`.
    fn can_try(game: &Game, player_id: &str) -> bool {
        let ap = &game.acting_player;
        let player = game.player(player_id);
        let jump_up = player.and_then(|p| p.skill_id_with_property(ffb_model::model::property::named_properties::NamedProperties::CAN_STAND_UP_FOR_FREE));
        let jump_up_used = jump_up.map(|s| ap.used_skills.contains(&s) || player.map(|p| p.used_skills.contains(&s)).unwrap_or(false)).unwrap_or(false);
        let movement = player.map(|p| p.movement_with_modifiers()).unwrap_or(0);
        !ap.has_acted_ignoring_negative_traits(game.rules, game.server_revision) || ap.just_stood_up(jump_up, jump_up_used, movement)
    }

    fn find_treacherous_target(
        game: &Game,
        actor_coord: ffb_model::types::FieldCoordinate,
    ) -> Option<String> {
        // Java: Arrays.stream(UtilPlayer.findAdjacentBlockablePlayers(game, game.getActingTeam(), coord))
        //   .filter(adjacentPlayer -> UtilPlayer.hasBall(game, adjacentPlayer)).findFirst()
        ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(game, game.active_team(), actor_coord)
            .into_iter()
            .find(|id| ffb_model::util::util_player::UtilPlayer::has_ball(game, id))
            .cloned()
    }

    fn mark_action_used(game: &mut Game, player_id: &str) {
        let action = game.acting_player.player_action;
        // Java: FOUL/FOUL_MOVE only sets foulUsed when the acting player's skill does NOT
        // grant `allowsAdditionalFoul`. Bug fix: this guard was previously missing entirely
        // (foul_used was set unconditionally), and the KICK_EM_BLITZ, KICK_TEAM_MATE(_MOVE),
        // and PUNT(_MOVE) cases were missing outright (fell through to the default no-op).
        let skips_foul_used = matches!(action, Some(PlayerAction::Foul | PlayerAction::FoulMove))
            && game.player(player_id)
                .map(|p| p.has_skill_property(ffb_model::model::property::NamedProperties::ALLOWS_ADDITIONAL_FOUL))
                .unwrap_or(false);
        let acting = game.acting_player.player_id.clone();
        let turn = game.turn_data_mut();
        match action {
            Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => turn.set_blitz_used(true, acting.as_deref()),
            Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => turn.ktm_used = true,
            // Java bb2020 StepTreacherous: PASS, PASS_MOVE, THROW_TEAM_MATE and THROW_TEAM_MATE_MOVE
            // share one arm, `setPassUsed(true)` (bb2025 sets `ttmUsed` for a throw-team-mate),
            // and there is no PUNT arm (bb2025 only).
            Some(PlayerAction::Pass | PlayerAction::PassMove
                | PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => turn.pass_used = true,
            Some(PlayerAction::HandOver | PlayerAction::HandOverMove) => turn.hand_over_used = true,
            Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
                if !skips_foul_used {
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
        crate::step::util_server_steps::mark_skill_used(game, player_id, SkillId::Treacherous);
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

    /// Java bb2020 `StepTreacherous.toJsonValue` (:166-172) and `initFrom` (:175-182).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepTreacherous::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.goto_label_on_failure = "END_TREACHEROUS".into();
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnFailure"], "endTreacherous");
        let mut back = StepTreacherous::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_failure, "END_TREACHEROUS");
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

    fn make_game_with_treacherous() -> (Game, String) {
        let pid = "actor".to_string();
        let mut home = test_team("home", 0);
        home.players.push(make_player(&pid, Some(SkillId::Treacherous)));
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(10, 7));
        (game, pid)
    }

    #[test]
    fn no_skill_returns_next_step() {
        let (mut game, _) = make_game_with_treacherous();
        game.team_home.players[0].starting_skills.clear();
        let mut step = StepTreacherous::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_goes_to_label_and_marks_used() {
        let (mut game, actor_id) = make_game_with_treacherous();
        let mut step = StepTreacherous::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::Treacherous));
    }

    #[test]
    fn no_adjacent_target_returns_next_step_and_marks_used() {
        // No teammates near actor with ball
        let (mut game, actor_id) = make_game_with_treacherous();
        let mut step = StepTreacherous::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::Treacherous));
    }

    #[test]
    fn has_acted_skips_target_search() {
        let (mut game, actor_id) = make_game_with_treacherous();
        game.acting_player.has_moved = true;
        // Place adjacent teammate with ball
        let mate_id = "mate".to_string();
        game.team_home.players.push(make_player(&mate_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&mate_id, adj);
        game.field_model.set_player_state(&mate_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(adj);
        game.field_model.ball_in_play = true;

        let mut step = StepTreacherous::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Skill still marked used
        assert!(game.team_home.player(&actor_id).unwrap().used_skills.contains(&SkillId::Treacherous));
    }

    #[test]
    fn target_with_ball_publishes_drop_player_context() {
        let (mut game, _) = make_game_with_treacherous();
        let mate_id = "mate".to_string();
        game.team_home.players.push(make_player(&mate_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&mate_id, adj);
        game.field_model.set_player_state(&mate_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(adj);
        game.field_model.ball_in_play = true;

        let mut step = StepTreacherous::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Java publishes DropPlayerContext (not a raw InjuryResult) — matches bb2020's StepTreacherous.
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))),
            "should publish DropPlayerContext, matching the real ported InjuryTypeStab dispatch");
        // Ball should have moved to actor
        assert_eq!(game.field_model.ball_coordinate, Some(FieldCoordinate::new(10, 7)));
    }

    #[test]
    fn kick_em_blitz_marks_blitz_used() {
        // Regression: PlayerAction::KickEmBlitz previously fell through to the `_ => {}` no-op
        // arm instead of setting blitz_used, unlike Java's markActionUsed which groups
        // KICK_EM_BLITZ with BLITZ/BLITZ_MOVE.
        let (mut game, _actor_id) = make_game_with_treacherous();
        game.acting_player.player_action = Some(PlayerAction::KickEmBlitz);
        let mut step = StepTreacherous::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().blitz_used, "KickEmBlitz should mark blitz_used");
    }

    #[test]
    fn kick_team_mate_marks_ktm_used() {
        // Regression: PlayerAction::KickTeamMate / KickTeamMateMove were entirely missing
        // from the match, so ktm_used was never set (Java: KICK_TEAM_MATE, KICK_TEAM_MATE_MOVE
        // -> turnData.setKtmUsed(true)).
        let (mut game, _actor_id) = make_game_with_treacherous();
        game.acting_player.player_action = Some(PlayerAction::KickTeamMate);
        let mut step = StepTreacherous::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().ktm_used, "KickTeamMate should mark ktm_used");
    }

    #[test]
    fn throw_team_mate_spends_the_pass_and_there_is_no_punt_arm() {
        // Java bb2020 StepTreacherous: `case PASS: case PASS_MOVE: case THROW_TEAM_MATE:
        // case THROW_TEAM_MATE_MOVE: setPassUsed(true)`; no PUNT case.
        for action in [PlayerAction::ThrowTeamMate, PlayerAction::ThrowTeamMateMove] {
            let (mut game, _actor_id) = make_game_with_treacherous();
            game.acting_player.player_action = Some(action);
            let mut step = StepTreacherous::new();
            step.start(&mut game, &mut GameRng::new(0));
            assert!(game.turn_data().pass_used, "{action:?} spends the pass in bb2020");
            assert!(!game.turn_data().ttm_used, "{action:?}: ttm_used is bb2025's flag");
        }
        let (mut game, _actor_id) = make_game_with_treacherous();
        game.acting_player.player_action = Some(PlayerAction::Punt);
        let mut step = StepTreacherous::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.turn_data().punt_used, "bb2020 has no punt");
    }

    #[test]
    fn set_parameter_wiring() {
        let mut step = StepTreacherous::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("X".into())));
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(!step.set_parameter(&StepParameter::NrOfDice(2)));
    }

    #[test]
    fn end_turn_adds_skill_wasted_report() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game_with_treacherous();
        let mut step = StepTreacherous::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_WASTED));
    }

    #[test]
    fn target_with_ball_adds_skill_use_treacherous_report() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game_with_treacherous();
        let mate_id = "mate".to_string();
        game.team_home.players.push(make_player(&mate_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&mate_id, adj);
        game.field_model.set_player_state(&mate_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(adj);
        game.field_model.ball_in_play = true;
        let mut step = StepTreacherous::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_USE));
    }

    fn add_mate_with_ball(game: &mut Game) {
        let mate_id = "mate".to_string();
        game.team_home.players.push(make_player(&mate_id, None));
        let adj = FieldCoordinate::new(11, 7);
        game.field_model.set_player_coordinate(&mate_id, adj);
        game.field_model.set_player_state(&mate_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(adj);
        game.field_model.ball_in_play = true;
    }

    fn stabbed(out: &StepOutcome) -> bool {
        out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_)))
    }

    /// Java treacherousTarget: `UtilPlayer.hasBall` is `ballInPlay && !ballMoving && on the square`.
    #[test]
    fn a_moving_ball_is_not_held() {
        let (mut game, _) = make_game_with_treacherous();
        add_mate_with_ball(&mut game);
        game.field_model.ball_moving = true;
        let out = StepTreacherous::new().start(&mut game, &mut GameRng::new(0));
        assert!(!stabbed(&out));
    }

    /// Java hasActedIgnoringNegativeTraits: a used negative trait (Bone Head) is not acting.
    #[test]
    fn a_used_negative_trait_does_not_count_as_acting() {
        let (mut game, _) = make_game_with_treacherous();
        add_mate_with_ball(&mut game);
        game.acting_player.used_skills.insert(SkillId::BoneHead);
        let out = StepTreacherous::new().start(&mut game, &mut GameRng::new(0));
        assert!(stabbed(&out));
    }

    /// Java hasActedIgnoringNegativeTraits: any other used skill is acting.
    #[test]
    fn a_used_skill_counts_as_acting() {
        let (mut game, _) = make_game_with_treacherous();
        add_mate_with_ball(&mut game);
        game.acting_player.used_skills.insert(SkillId::Dodge);
        let out = StepTreacherous::new().start(&mut game, &mut GameRng::new(0));
        assert!(!stabbed(&out));
    }

    /// Java justStoodUp: a prone player who spent the 3 stand-up squares has just stood up, so it
    /// may still stab although it has moved.
    #[test]
    fn a_player_who_just_stood_up_may_stab() {
        let (mut game, _) = make_game_with_treacherous();
        add_mate_with_ball(&mut game);
        game.acting_player.set_standing_up(true);
        game.acting_player.set_standing_up(false);
        game.acting_player.has_moved = true;
        game.acting_player.current_move = 3;
        let out = StepTreacherous::new().start(&mut game, &mut GameRng::new(0));
        assert!(stabbed(&out));
    }
}
