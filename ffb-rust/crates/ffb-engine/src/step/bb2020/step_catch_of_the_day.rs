/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepCatchOfTheDay (BB2020): the bb2025
/// class with a throw-team-mate action spending the PASS and no PUNT arm. Rebuilt from the bb2025
/// port plus that Java diff (FINISH_BACKLOG §R4.2).
///
/// Resolves the Catch of the Day skill: grab a moving ball within 3 squares on a 3+ roll.
///
/// Init params: GOTO_LABEL_ON_FAILURE.
/// Runtime params: END_TURN, END_PLAYER_ACTION.
use ffb_model::enums::{ReRollSource, SkillId, PlayerAction};
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::report::mixed::report_catch_of_the_day_roll::ReportCatchOfTheDayRoll;
use ffb_model::report::mixed::report_skill_wasted::ReportSkillWasted;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

pub struct StepCatchOfTheDay {
    /// Java: endPlayerAction — set by END_PLAYER_ACTION parameter.
    pub end_player_action: bool,
    /// Java: endTurn — set by END_TURN parameter.
    pub end_turn: bool,
    /// Java: goToLabelOnFailure — GOTO_LABEL_ON_FAILURE init parameter.
    pub goto_label_on_failure: String,
    /// Java: AbstractStepWithReRoll.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: AbstractStepWithReRoll.reRollSource
    pub re_roll_source: Option<String>,
}

impl StepCatchOfTheDay {
    pub fn new() -> Self {
        Self {
            end_player_action: false,
            end_turn: false,
            goto_label_on_failure: String::new(),
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepCatchOfTheDay {
    fn default() -> Self { Self::new() }
}

impl Step for StepCatchOfTheDay {
    fn id(&self) -> StepId { StepId::CatchOfTheDay }

    /// Java bb2020 `StepCatchOfTheDay.toJsonValue` (:194-200) after AbstractStepWithReRoll's keys
    /// (Rust keeps no single-use re-roll player: written null): END_TURN, END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_FAILURE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
    }

    /// Java bb2020 `StepCatchOfTheDay.initFrom` (:203-210): AbstractStepWithReRoll's keys,
    /// END_PLAYER_ACTION, END_TURN, GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: super.handleCommand → AbstractStepWithReRoll: CLIENT_USE_RE_ROLL(false) clears
        // the re-roll source (player declined).
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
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

impl StepCatchOfTheDay {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let is_rerolled = self.re_rolled_action.as_deref() == Some("CATCH_OF_THE_DAY");

        // Java: skill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canGetBallOnGround)
        //       if (skill != null || getReRolledAction() == CATCH_OF_THE_DAY)
        let has_skill = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::CatchOfTheDay) && !p.used_skills.contains(&SkillId::CatchOfTheDay))
            .unwrap_or(false);

        if !has_skill && !is_rerolled {
            return StepOutcome::next();
        }

        // Java: if (endTurn || endPlayerAction) → ReportSkillWasted + GOTO_LABEL + markUsages
        if self.end_turn || self.end_player_action {
            game.report_list.add(ReportSkillWasted::new(Some(player_id.clone()),
                if has_skill { Some(SkillId::CatchOfTheDay) } else { None }));
            Self::mark_action_used(game, &player_id);
            Self::mark_skill_used(game, &player_id);
            return StepOutcome::goto(&self.goto_label_on_failure);
        }

        if is_rerolled {
            // Java: if (getReRollSource() == null || !UtilServerReRoll.useReRoll(...)) {
            //         getResult().setSound(SoundId.BOUNCE); return; }
            let declined_or_failed = match self.re_roll_source.clone() {
                Some(ref source_name) => {
                    let source = ReRollSource::new(source_name.as_str());
                    !use_reroll(game, &source, &player_id, rng)
                }
                None => true,
            };
            if declined_or_failed {
                // client-only: SoundId.BOUNCE — sound playback is client-side only (dropped).
                return StepOutcome::next();
            }
        } else {
            // Java: markUsages(game, actingPlayer, skill) — only on the non-re-rolled pass.
            Self::mark_action_used(game, &player_id);
            Self::mark_skill_used(game, &player_id);
        }

        // Java: addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skill, true, GET_BALL_ON_GROUND))
        // `skill` is getUnusedSkillWithProperty's result: null on the re-roll pass, the skill having
        // been marked used on the first (Rodney Roachbait, gnome vs slann_fumbbl bb2025 seed 1).
        let report = ReportSkillUse::new(Some(player_id.clone()), SkillId::CatchOfTheDay, true, SkillUse::GET_BALL_ON_GROUND);
        game.report_list.add(if has_skill { report } else { report.with_null_skill() });

        let player_coord = match game.field_model.player_coordinate(&player_id) {
            Some(c) => c,
            None => return StepOutcome::next(),
        };
        let ball_coord = match game.field_model.ball_coordinate {
            Some(c) => c,
            None => return StepOutcome::next(),
        };

        // Java: if (game.getFieldModel().isBallMoving() && distance <= 3)
        let ball_moving = game.field_model.ball_moving;
        let in_range = player_coord.distance_in_steps(ball_coord) <= 3;

        if ball_moving && in_range {
            // Java: roll = getDiceRoller().rollDice(6); success = roll >= 3
            let roll = rng.d6();
            let success = roll >= 3;

            if success {
                game.field_model.ball_coordinate = Some(player_coord);
                game.field_model.ball_moving = false;
            }

            // Java writes `ReportCatchOfTheDayRoll(.., getReRolledAction() == CATCH_OF_THE_DAY)`
            // AFTER the re-roll offer, so a failed first roll that raises the offer already
            // reports reRolled=true (Rodney Roachbait, gnome vs chaos bb2020 seed 1).
            let mut offer = None;
            if !success {
                // Java: else if (getReRolledAction() != CATCH_OF_THE_DAY &&
                //         UtilServerReRoll.askForReRollIfAvailable(..., CATCH_OF_THE_DAY, 3, false)) {
                //         setReRolledAction(CATCH_OF_THE_DAY); getResult().setNextAction(CONTINUE); }
                //       else { getResult().setSound(SoundId.BOUNCE); }
                if !is_rerolled {
                    if let Some(prompt) = ask_for_reroll_if_available(game, "CATCH_OF_THE_DAY", 3, false) {
                        self.re_rolled_action = Some("CATCH_OF_THE_DAY".into());
                        self.re_roll_source = Some("TRR".into());
                        offer = Some(prompt);
                    }
                }
                // client-only: SoundId.BOUNCE — sound playback is client-side only (dropped).
            }
            let reported_rerolled = self.re_rolled_action.as_deref() == Some("CATCH_OF_THE_DAY");
            game.report_list.add(ReportCatchOfTheDayRoll::new(Some(player_id.clone()), success, roll, 3, reported_rerolled));
            if let Some(prompt) = offer {
                return StepOutcome::cont().with_prompt(prompt);
            }
        } else {
            // Java: not in range → addReport(new ReportSkillWasted(actingPlayer.getPlayerId(), skill))
            game.report_list.add(ReportSkillWasted::new(Some(player_id.clone()), Some(SkillId::CatchOfTheDay)));
        }

        StepOutcome::next()
    }

    /// Java bb2025: `markActionUsed(Game, ActingPlayer)`, arm for arm. Until 2026-12-02 the
    /// KICK_EM_BLITZ, KICK_TEAM_MATE and PUNT arms and the `allowsAdditionalFoul` guard were
    /// missing (found by the bb2020 / bb2025 Java diff, FINISH_BACKLOG §R4.2).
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
            // Java bb2020: PASS, PASS_MOVE, THROW_TEAM_MATE, THROW_TEAM_MATE_MOVE share one arm,
            // `setPassUsed(true)`; there is no PUNT arm.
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
        crate::step::util_server_steps::mark_skill_used(game, player_id, SkillId::CatchOfTheDay);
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

    /// Java bb2020 `StepCatchOfTheDay.toJsonValue` (:194-200) and `initFrom` (:203-210), after
    /// AbstractStepWithReRoll's keys (:135-141 / :144-152).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepCatchOfTheDay::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.goto_label_on_failure = "END_CATCH_OF_THE_DAY".into();
        step.re_roll_source = Some("TRR".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["reRollSource"], "Team ReRoll");
        assert!(obj.contains_key("reRolledAction") && obj.contains_key("playerIdSingleUseReRoll"));
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["gotoLabelOnFailure"], "endCatchOfTheDay");
        let mut back = StepCatchOfTheDay::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.goto_label_on_failure, "END_CATCH_OF_THE_DAY");
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
    }
    use ffb_model::types::FieldCoordinate;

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

    fn make_game_cotd() -> (Game, String) {
        let pid = "actor".to_string();
        let mut home = test_team("home", 0);
        home.players.push(make_player(&pid, Some(SkillId::CatchOfTheDay)));
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(10, 7));
        (game, pid)
    }

    fn seed_for_d6_gte3(at_least: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() >= at_least { return s; }
        }
        panic!("no seed found");
    }

    fn seed_for_d6_lt3() -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() < 3 { return s; }
        }
        panic!("no seed found");
    }

    #[test]
    fn no_skill_returns_next_step() {
        let (mut game, _) = make_game_cotd();
        game.team_home.players[0].starting_skills.clear();
        let mut step = StepCatchOfTheDay::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn end_turn_goes_to_label() {
        let (mut game, _) = make_game_cotd();
        let mut step = StepCatchOfTheDay::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn ball_not_moving_does_not_move_ball() {
        let (mut game, pid) = make_game_cotd();
        let ball_coord = FieldCoordinate::new(11, 7);
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = false;
        let mut step = StepCatchOfTheDay::new();
        let _ = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, Some(ball_coord));
        let _ = &pid;
    }

    #[test]
    fn success_moves_ball_to_player() {
        let seed = seed_for_d6_gte3(3);
        let (mut game, pid) = make_game_cotd();
        let ball_coord = FieldCoordinate::new(11, 7);
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;

        let mut step = StepCatchOfTheDay::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        let player_coord = FieldCoordinate::new(10, 7);
        assert_eq!(game.field_model.ball_coordinate, Some(player_coord));
        assert!(!game.field_model.ball_moving);
        assert!(game.team_home.player(&pid).unwrap().used_skills.contains(&SkillId::CatchOfTheDay));
    }

    #[test]
    fn failure_does_not_move_ball() {
        let seed = seed_for_d6_lt3();
        let (mut game, _) = make_game_cotd();
        let ball_coord = FieldCoordinate::new(11, 7);
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;

        let mut step = StepCatchOfTheDay::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.ball_coordinate, Some(ball_coord));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn out_of_range_does_not_move_ball() {
        let (mut game, _) = make_game_cotd();
        let ball_coord = FieldCoordinate::new(15, 7); // 5 steps away
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;

        let mut step = StepCatchOfTheDay::new();
        let _ = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.field_model.ball_coordinate, Some(ball_coord));
    }

    /// Java bb2025 `markActionUsed`: one arm per action family.
    #[test]
    fn mark_action_used_follows_the_java_switch() {
        use PlayerAction::*;
        let cases: [(PlayerAction, fn(&ffb_model::model::turn_data::TurnData) -> bool); 9] = [
            (Blitz, |t| t.blitz_used), (KickEmBlitz, |t| t.blitz_used),
            (KickTeamMate, |t| t.ktm_used), (KickTeamMateMove, |t| t.ktm_used),
            (Pass, |t| t.pass_used), (ThrowTeamMate, |t| t.pass_used),
            (HandOverMove, |t| t.hand_over_used), (Foul, |t| t.foul_used),
            (ThrowTeamMateMove, |t| t.pass_used),
        ];
        for (action, flag) in cases {
            let (mut game, pid) = make_game_cotd();
            game.acting_player.player_action = Some(action);
            StepCatchOfTheDay::mark_action_used(&mut game, &pid);
            assert!(flag(game.turn_data()), "{action:?}");
        }
        // bb2020: a throw-team-mate never sets ttm_used, and there is no punt.
        let (mut game, pid) = make_game_cotd();
        game.acting_player.player_action = Some(ThrowTeamMateMove);
        StepCatchOfTheDay::mark_action_used(&mut game, &pid);
        assert!(!game.turn_data().ttm_used);
        let (mut game, pid) = make_game_cotd();
        game.acting_player.player_action = Some(PuntMove);
        StepCatchOfTheDay::mark_action_used(&mut game, &pid);
        assert!(!game.turn_data().punt_used);
    }

    #[test]
    fn end_turn_adds_skill_wasted_report() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game_cotd();
        let mut step = StepCatchOfTheDay::new();
        step.goto_label_on_failure = "FAIL".into();
        step.end_turn = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_WASTED));
    }

    #[test]
    fn out_of_range_adds_skill_wasted_report() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game_cotd();
        let ball_coord = FieldCoordinate::new(15, 7); // 5 steps away — out of range
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;
        let mut step = StepCatchOfTheDay::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_WASTED));
    }

    // ── Bug fix regression tests ──────────────────────────────────────────
    // Previously a failed roll never offered a team re-roll (Java:
    // `askForReRollIfAvailable(..., CATCH_OF_THE_DAY, 3, false)` → StepAction.CONTINUE),
    // and the skill/action-used bookkeeping was unconditional on every call instead of
    // being gated on `reRolledAction` as in Java's `markUsages` branch.

    #[test]
    fn failed_roll_with_team_reroll_available_offers_reroll() {
        let seed = seed_for_d6_lt3();
        let (mut game, pid) = make_game_cotd();
        game.turn_data_home.rerolls = 1;
        let ball_coord = FieldCoordinate::new(11, 7);
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;

        let mut step = StepCatchOfTheDay::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));

        assert_eq!(out.action, StepAction::Continue, "expected CONTINUE to offer a re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("CATCH_OF_THE_DAY"));
        // Ball must not have moved yet — the roll is being re-attempted.
        assert_eq!(game.field_model.ball_coordinate, Some(ball_coord));
        assert!(game.field_model.ball_moving);
        // Java adds the roll report AFTER setReRolledAction: the offered first roll says reRolled.
        use ffb_model::report::report_id::ReportId;
        let json = game.report_list.get_reports().iter()
            .find(|r| r.get_id() == ReportId::CATCH_OF_THE_DAY)
            .and_then(|r| r.to_json()).expect("catchOfTheDay report");
        assert_eq!(json["reRolled"], true);
        let _ = &pid;
    }

    #[test]
    fn declining_reroll_leaves_ball_unmoved_and_returns_next_step() {
        let seed = seed_for_d6_lt3();
        let (mut game, _) = make_game_cotd();
        game.turn_data_home.rerolls = 1;
        let ball_coord = FieldCoordinate::new(11, 7);
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;

        let mut step = StepCatchOfTheDay::new();
        step.start(&mut game, &mut GameRng::new(seed));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.ball_coordinate, Some(ball_coord));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn skill_used_is_marked_exactly_once_across_reroll_round_trip() {
        let seed_fail = seed_for_d6_lt3();
        let (mut game, pid) = make_game_cotd();
        game.turn_data_home.rerolls = 1;
        let ball_coord = FieldCoordinate::new(11, 7);
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_moving = true;

        let mut step = StepCatchOfTheDay::new();
        step.start(&mut game, &mut GameRng::new(seed_fail));
        assert!(
            game.team_home.player(&pid).unwrap().used_skills.contains(&SkillId::CatchOfTheDay),
            "skill must be marked used on the first (non-re-rolled) pass"
        );

        // Re-roll accepted (re_roll_source stays Some("TRR")); second roll may succeed or fail,
        // but the skill must not be double-marked or cause a panic.
        let seed_second = seed_for_d6_gte3(3);
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(seed_second));
        assert_eq!(out.action, StepAction::NextStep);
    }
}
