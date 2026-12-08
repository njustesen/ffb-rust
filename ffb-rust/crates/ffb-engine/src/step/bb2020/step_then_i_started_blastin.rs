/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepThenIStartedBlastin (BB2020).
///
/// Resolves the "Then I Started Blastin'!" ability: throw a keg at a target, causing injury.
///
/// Commands: CLIENT_TARGET_SELECTED (target selection), CLIENT_END_TURN, UseReRoll (ThenIStartedBlastin).
///
/// Differs from the BB2025 class: the re-rolled action is THEN_I_STARTED_BLASTIN; entering the
/// turn mode writes a report; the special consumes the once-per-turn action it rode on; and
/// neither CLIENT_END_TURN nor hitPlayer() publishes END_PLAYER_ACTION.
use ffb_model::enums::{ApothecaryMode, SkillId, TurnMode};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::report::mixed::report_then_i_started_blastin::ReportThenIStartedBlastin;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::drop_player_context::DropPlayerContext;
use crate::injury::injuryType::injury_type_then_i_started_blastin::InjuryTypeThenIStartedBlastin;
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// Java bb2020 `ReRolledActions.THEN_I_STARTED_BLASTIN`.
const RE_ROLLED_ACTION_NAME: &str = "ThenIStartedBlastin";

/// Java: `UtilCards.getUnusedSkillWithProperty(actingPlayer, canBlastRemotePlayer)` -- bb2020's
/// "Then I Started Blastin'!" and bb2025's "Blastin' Solves Everything" both register it. This
/// keyed on the bb2025 SkillId, so a bb2020 Zzharg declared the special and nothing happened.
fn unused_blast_skill(game: &Game, player_id: &str) -> Option<SkillId> {
    game.player(player_id).and_then(|p| p.all_skill_ids().find(|s| {
        s.properties().contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_BLAST_REMOTE_PLAYER)
            && !p.used_skills.contains(s)
    }))
}

pub struct StepThenIStartedBlastin {
    /// Java: gotoLabelOnEnd — GOTO_LABEL_ON_END init parameter.
    pub goto_label_on_end: String,
    /// Java: roll — the skill die result.
    pub roll: i32,
    /// Java: oldTurnMode.
    pub old_turn_mode: Option<TurnMode>,
    /// Java: AbstractStepWithReRoll composition.
    pub re_roll_state: ReRollState,
}

impl StepThenIStartedBlastin {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            roll: 0,
            old_turn_mode: None,
            re_roll_state: ReRollState::new(),
        }
    }
}

impl Default for StepThenIStartedBlastin {
    fn default() -> Self { Self::new() }
}

impl Step for StepThenIStartedBlastin {
    fn id(&self) -> StepId { StepId::ThenIStartedBlastin }

    /// Java bb2020 `StepThenIStartedBlastin.toJsonValue` (:213-219) after AbstractStepWithReRoll's
    /// keys: ROLL, GOTO_LABEL_ON_END, OLD_TURN_MODE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.json_fields(obj);
        obj.insert("roll".into(), self.roll.into());
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        obj.insert("oldTurnMode".into(), self.old_turn_mode.map(|m| m.name()).into());
    }

    /// Java bb2020 `StepThenIStartedBlastin.initFrom` (:222-229): AbstractStepWithReRoll's keys,
    /// ROLL, GOTO_LABEL_ON_END, OLD_TURN_MODE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.init_json(obj);
        let j = crate::step::step_json::JsonIn(obj);
        self.roll = j.i32("roll");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.old_turn_mode = j.opt_str("oldTurnMode").and_then(|m| TurnMode::from_name(&m));
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_TARGET_SELECTED
            Action::SelectPlayer { player_id } => {
                game.defender_id = Some(player_id.clone());
                let acting_id = match game.acting_player.player_id.clone() {
                    Some(id) => id,
                    None => return StepOutcome::next(),
                };

                // Java: game.playingTeamHasActingPLayer() — is the ACTING player on the
                // currently-"playing" team (per home_playing)? Not about the selected target.
                let playing_team_has_acting_player = if game.home_playing {
                    game.team_home.player(&acting_id).is_some()
                } else {
                    game.team_away.player(&acting_id).is_some()
                };

                if playing_team_has_acting_player {
                    return self.execute_step(game, rng);
                }

                // Java: else branch — flip home_playing, animate, hitPlayer(defender) directly.
                game.home_playing = !game.home_playing;
                let hit_id = player_id.clone();
                let outcome = self.hit_player(game, rng, &hit_id);
                game.report_list.add(ReportThenIStartedBlastin::new(
                    Some(acting_id.clone()),
                    Some(hit_id.clone()),
                    0,
                    true,
                    false,
                ));
                return outcome.with_event(GameEvent::ThenIStartedBlastin {
                    attacker_id: acting_id,
                    defender_id: Some(hit_id),
                    roll: 0,
                    success: true,
                    fumble: false,
                });
            }
            // Java: CLIENT_END_TURN → restoreTurnModes(game); SKIP_STEP + NEXT_STEP (nothing published).
            Action::EndTurn => {
                self.restore_turn_modes(game);
                return StepOutcome::next();
            }
            // Java: AbstractStepWithReRoll's inherited handleCommand consumes the re-roll
            // response and re-invokes executeStep(); modeled here explicitly.
            Action::UseReRoll { use_reroll: wants_reroll } => {
                if *wants_reroll {
                    if let (Some(source), Some(acting_id)) =
                        (self.re_roll_state.re_roll_source.clone(), game.acting_player.player_id.clone())
                    {
                        if use_reroll(game, &source, &acting_id, rng) {
                            return self.execute_step(game, rng);
                        }
                    }
                }
                return self.fail(game, rng);
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }
}

impl StepThenIStartedBlastin {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: getResult().setNextAction(NEXT_STEP) — default action.
        let acting_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let rr_name = RE_ROLLED_ACTION_NAME;
        let is_rerolling = self.re_roll_state.re_rolled_action.as_ref()
            .map(|a| a.name == rr_name)
            .unwrap_or(false);

        // Java: skill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canBlastRemotePlayer)
        let blast_skill = unused_blast_skill(game, &acting_id);
        let has_skill = blast_skill.is_some();

        if !has_skill && !is_rerolling {
            return StepOutcome::next();
        }

        if is_rerolling {
            // Java: if (getReRollSource() == null || !UtilServerReRoll.useReRoll(...)) { fail(); return; }
            let has_source = self.re_roll_state.re_roll_source.is_some();
            if !has_source {
                return self.fail(game, rng);
            }
            // Consumption already handled by the caller (handle_command's UseReRoll branch)
            // before re-invoking execute_step; if we got here directly (e.g. start()), the
            // re-roll can't be consumed — mirror Java's fail() in that case defensively.
        }

        // Java: if (game.getTurnMode() != TurnMode.THEN_I_STARTED_BLASTIN) → enter mode, CONTINUE
        if game.turn_mode != TurnMode::ThenIStartedBlastin {
            self.old_turn_mode = game.last_turn_mode;
            game.set_turn_mode(TurnMode::ThenIStartedBlastin);
            // Java: addReport(new ReportThenIStartedBlastin(actingPlayer, null, 0, false, false)).
            game.report_list.add(ReportThenIStartedBlastin::new(
                Some(acting_id.clone()), None, 0, false, false));
            // Java shows no dialog here — the client answers the turn-mode wait with
            // CLIENT_TARGET_SELECTED. The agents need an explicit ask.
            return StepOutcome::cont().with_prompt(
                ffb_model::prompts::AgentPrompt::BlastinTarget {
                    player_id: acting_id.clone(),
                    candidates: Self::find_target_candidates(game),
                });
        }

        // Java: actingPlayer.markSkillUsed(skill)
        if let Some(skill) = blast_skill {
            Self::mark_skill_used(game, &acting_id, skill);
        }
        {
            // Java: switch (actingPlayer.getPlayerAction()) — the special consumes the team's
            // once-per-turn action it rode on.
            use ffb_model::enums::PlayerAction as PA;
            match game.acting_player.player_action {
                Some(PA::BlitzMove) | Some(PA::KickEmBlitz) => game.turn_data_mut().blitz_used = true,
                Some(PA::FoulMove) => {
                    let additional_foul = game.player(&acting_id).map(|p| p.has_skill_property(
                        ffb_model::model::property::named_properties::NamedProperties::ALLOWS_ADDITIONAL_FOUL)).unwrap_or(false);
                    if !additional_foul { game.turn_data_mut().foul_used = true; }
                }
                Some(PA::HandOverMove) => game.turn_data_mut().hand_over_used = true,
                Some(PA::PassMove) | Some(PA::ThrowTeamMateMove) => game.turn_data_mut().pass_used = true,
                Some(PA::KickTeamMateMove) => game.turn_data_mut().ktm_used = true,
                _ => {}
            }
        }

        // Java: roll = getGameState().getDiceRoller().rollSkill();
        //       success = DiceInterpreter.getInstance().isSkillRollSuccessful(roll, 3)
        self.roll = rng.d6();
        let success = self.roll >= 3;
        let def_id = game.defender_id.clone();
        game.report_list.add(ReportThenIStartedBlastin::new(
            Some(acting_id.clone()),
            def_id.clone(),
            self.roll,
            success,
            self.roll == 1,
        ));
        let tisb_event = GameEvent::ThenIStartedBlastin {
            attacker_id: acting_id.clone(),
            defender_id: def_id.clone(),
            roll: self.roll,
            success,
            fumble: self.roll == 1,
        };

        if success {
            if let Some(did) = def_id {
                return self.hit_player(game, rng, &did).with_event(tisb_event);
            }
            return StepOutcome::next().with_event(tisb_event);
        }

        // Java: failure branch — ask for re-roll (unless already re-rolling) or fail().
        if !is_rerolling {
            if let Some(prompt) = ask_for_reroll_if_available(game, rr_name, 3, false) {
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new(rr_name));
                // Java: `AbstractStepWithReRoll` stores the offered source (`fReRollSource`) so
                // that a later `UtilServerReRoll.useReRoll(this, getReRollSource(), ...)` call
                // can consume it.
                if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                    self.re_roll_state.re_roll_source = Some(source.clone());
                }
                return StepOutcome::cont().with_event(tisb_event).with_prompt(prompt);
            }
        }
        self.fail(game, rng).with_event(tisb_event)
    }

    /// Client ThenIStartedBlastinLogicModule.isValidTarget: source = the acting star while
    /// the playing team has the acting player, else the ORIGINAL target; candidates are
    /// STANDING players within 3 steps; opponents only in the first phase, either team in the
    /// replacement phase; the acting player himself is never selectable (clicking him opens
    /// his action menu instead).
    fn find_target_candidates(game: &Game) -> Vec<String> {
        let Some(acting_id) = game.acting_player.player_id.clone() else { return vec![] };
        let playing_team_has_acting_player = if game.home_playing {
            game.team_home.player(&acting_id).is_some()
        } else {
            game.team_away.player(&acting_id).is_some()
        };
        let source_id = if playing_team_has_acting_player {
            acting_id.clone()
        } else {
            match game.defender_id.clone() { Some(d) => d, None => acting_id.clone() }
        };
        let Some(source_coord) = game.field_model.player_coordinate(&source_id) else { return vec![] };
        let acting_team_home = game.team_home.player(&acting_id).is_some();
        game.team_home.players.iter().map(|p| (&p.id, true))
            .chain(game.team_away.players.iter().map(|p| (&p.id, false)))
            .filter(|(pid, is_home)| {
                if **pid == acting_id { return false; }
                let Some(c) = game.field_model.player_coordinate(pid) else { return false };
                if c.distance_in_steps(source_coord) > 3 { return false; }
                let standing = game.field_model.player_state(pid)
                    .map(|st| st.base() == ffb_model::enums::PS_STANDING)
                    .unwrap_or(false);
                if !standing { return false; }
                // (player.getTeam() != actingTeam) || !playingTeamHasActingPLayer
                *is_home != acting_team_home || !playing_team_has_acting_player
            })
            .map(|(pid, _)| pid.clone())
            .collect()
    }

    /// Java: `fail()` — if roll == 1: hit self (fumble); else: flip home_playing + Continue.
    fn fail(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.roll == 1 {
            if let Some(actor_id) = game.acting_player.player_id.clone() {
                return self.hit_player(game, rng, &actor_id);
            }
            StepOutcome::next()
        } else {
            game.home_playing = !game.home_playing;
            // Java: the OPPOSING coach now picks the replacement victim (within 3 of the
            // original target, either team, not the star) via CLIENT_TARGET_SELECTED.
            let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
            StepOutcome::cont().with_prompt(
                ffb_model::prompts::AgentPrompt::BlastinTarget {
                    player_id: acting_id,
                    candidates: Self::find_target_candidates(game),
                })
        }
    }

    /// Java: `hitPlayer(Player hitPlayer)`.
    fn hit_player(&mut self, game: &mut Game, rng: &mut GameRng, hit_player_id: &str) -> StepOutcome {
        let target_coord = match game.field_model.player_coordinate(hit_player_id) {
            Some(c) => c,
            None => {
                self.restore_turn_modes(game);
                return StepOutcome::next();
            }
        };
        // Java bb2020 :207-209: setAnimation(new Animation(THEN_I_STARTED_BLASTIN, startCoordinate,
        // targetCoordinate)), the last setAnimation of every path (it replaces THROW_KEG :74 and
        // FUMBLED_KEG :184).
        let start_coordinate = game.acting_player.player_id.clone()
            .and_then(|id| game.field_model.player_coordinate(&id));
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::THEN_I_STARTED_BLASTIN,
            start_coordinate, Some(target_coord)));

        let mut injury_type = InjuryTypeThenIStartedBlastin::new();
        let injury_result = handle_injury(
            game, rng, &mut injury_type,
            None, hit_player_id,
            target_coord, None, None,
            ApothecaryMode::Defender,
        );

        // Java: boolean endTurn = UtilPlayer.hasBall(game, hitPlayer) && game.getActingTeam().hasPlayer(hitPlayer)
        let hit_player_has_ball = game.field_model.ball_coordinate == Some(target_coord);
        let acting_team_has_hit_player = if game.home_playing {
            game.team_home.player(hit_player_id).is_some()
        } else {
            game.team_away.player(hit_player_id).is_some()
        };
        let end_turn = hit_player_has_ball && acting_team_has_hit_player;

        let dpc = DropPlayerContext {
            injury_result: Some(Box::new(injury_result)),
            end_turn,
            eligible_for_safe_pair_of_hands: true,
            player_id: Some(hit_player_id.to_owned()),
            apothecary_mode: Some(ApothecaryMode::Defender),
            requires_armour_break: true,
            ..DropPlayerContext::new()
        };

        self.restore_turn_modes(game);

        // Java bb2020 hitPlayer() ends here: no END_PLAYER_ACTION.
        StepOutcome::next().publish(StepParameter::DropPlayerContext(Box::new(dpc)))
    }

    /// Java: `restoreTurnModes(Game game)`.
    fn restore_turn_modes(&mut self, game: &mut Game) {
        game.set_turn_mode(game.last_turn_mode.unwrap_or(TurnMode::Regular));
        game.last_turn_mode = self.old_turn_mode;
    }

    fn mark_skill_used(game: &mut Game, player_id: &str, skill_id: SkillId) {
        // Java ActingPlayer.markSkillUsed: the skill lands in the ACTING PLAYER's fUsedSkills --
        // that set is what makes hasActed() true, and hasActed() is what deactivates the star when
        // the activation ends (chaos_dwarf bb2025 seed 6 i=90: Zzharg stayed ACTIVE after his shot
        // without it). This file fixed that first; the shared port now carries it for every step.
        crate::step::util_server_steps::mark_skill_used(game, player_id, skill_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, PlayerState, PS_STANDING, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2020 `StepThenIStartedBlastin.toJsonValue` (:213-219) and `initFrom` (:222-229),
    /// after AbstractStepWithReRoll's keys (:135-141 / :144-152).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepThenIStartedBlastin::new();
        step.roll = 5;
        step.goto_label_on_end = "END_SELECTING".into();
        step.old_turn_mode = Some(TurnMode::Blitz);
        step.re_roll_state.set_re_roll_source(ffb_model::enums::ReRollSource::new("TRR"));
        step.re_roll_state.player_id_single_use_re_roll = Some("p3".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["reRollSource"], "Team ReRoll");
        assert_eq!(obj["playerIdSingleUseReRoll"], "p3");
        assert_eq!(obj["roll"], 5);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["oldTurnMode"], "blitz");
        let mut back = StepThenIStartedBlastin::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.roll, 5);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.old_turn_mode, Some(TurnMode::Blitz));
        assert_eq!(back.re_roll_state.re_roll_source.as_ref().map(|s| s.name.as_str()), Some("TRR"));
        assert_eq!(back.re_roll_state.player_id_single_use_re_roll.as_deref(), Some("p3"));
    }

    fn make_player_with_skill(id: &str, skill: SkillId) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: skill, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_plain_player(id: &str) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 2, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 7,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_game() -> (Game, String) {
        let actor_id = "actor".to_string();
        let mut home = test_team("home", 0);
        home.players.push(make_player_with_skill(&actor_id, SkillId::ThenIStartedBlastin));
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.home_playing = true;
        game.acting_player.player_id = Some(actor_id.clone());
        game.field_model.set_player_state(&actor_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&actor_id, FieldCoordinate::new(10, 7));
        (game, actor_id)
    }

    #[test]
    fn no_skill_returns_next_step() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.acting_player.player_id = Some("ghost".into());
        let mut step = StepThenIStartedBlastin::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_skill_does_not_add_report() {
        // Regression: previously this step unconditionally added a
        // ReportThenIStartedBlastin(roll=0, success=false) on every start(), even when the
        // acting player has no BlastinSolvesEverything skill (contradicts Java, which only
        // executes the report-adding branch when `skill != null`).
        use ffb_model::report::report_id::ReportId;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.acting_player.player_id = Some("ghost".into());
        let mut step = StepThenIStartedBlastin::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            !game.report_list.has_report(ReportId::THEN_I_STARTED_BLASTIN),
            "no report should be added when the acting player lacks the skill"
        );
    }

    #[test]
    fn first_call_with_skill_enters_mode_and_returns_continue() {
        let (mut game, _) = make_game();
        let mut step = StepThenIStartedBlastin::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::ThenIStartedBlastin);
    }

    #[test]
    fn entering_mode_adds_the_declaration_report() {
        // Java bb2020: entering THEN_I_STARTED_BLASTIN mode adds
        // ReportThenIStartedBlastin(actingPlayer, null, 0, false, false) before CONTINUE.
        use ffb_model::report::report_id::ReportId;
        let (mut game, _) = make_game();
        let mut step = StepThenIStartedBlastin::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::THEN_I_STARTED_BLASTIN));
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.StepThenIStartedBlastin`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::ThenIStartedBlastin, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::step_then_i_started_blastin::"));
    }

    /// Java bb2020: CLIENT_END_TURN publishes nothing (bb2025 publishes END_PLAYER_ACTION).
    #[test]
    fn end_turn_restores_turn_mode_and_publishes_nothing() {
        let (mut game, _) = make_game();
        game.set_turn_mode(TurnMode::ThenIStartedBlastin);
        game.last_turn_mode = Some(TurnMode::Regular);
        let mut step = StepThenIStartedBlastin::new();
        step.old_turn_mode = Some(TurnMode::Regular);
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.is_empty());
    }

    /// Java bb2020: `case BLITZ_MOVE: game.getTurnData().setBlitzUsed(true)` after markSkillUsed.
    #[test]
    fn the_shot_consumes_the_blitz_it_rode_on() {
        let (mut game, _) = make_game();
        let def_id = "d".to_string();
        game.team_away.players.push(make_plain_player(&def_id));
        game.field_model.set_player_state(&def_id, PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate(&def_id, FieldCoordinate::new(12, 7));
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::BlitzMove);
        game.set_turn_mode(TurnMode::ThenIStartedBlastin);
        game.last_turn_mode = Some(TurnMode::Regular);
        let mut step = StepThenIStartedBlastin::new();
        step.handle_command(&Action::SelectPlayer { player_id: def_id }, &mut game, &mut GameRng::new(42));
        assert!(game.turn_data().blitz_used);
    }

    #[test]
    fn select_teammate_target_rolls_and_adds_report() {
        // Acting player is on the home team and home_playing is true → playingTeamHasActingPLayer
        // is true → executeStep() rolls (since already in TISB mode).
        use ffb_model::report::report_id::ReportId;
        let (mut game, _actor_id) = make_game();
        let def_id = "defender2".to_string();
        game.team_away.players.push(make_plain_player(&def_id));
        game.field_model.set_player_state(&def_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&def_id, FieldCoordinate::new(12, 7));
        game.set_turn_mode(TurnMode::ThenIStartedBlastin);
        game.last_turn_mode = Some(TurnMode::Regular);

        let mut step = StepThenIStartedBlastin::new();
        step.old_turn_mode = Some(TurnMode::Regular);
        step.handle_command(
            &Action::SelectPlayer { player_id: def_id.clone() },
            &mut game,
            &mut GameRng::new(42),
        );
        assert!(game.report_list.has_report(ReportId::THEN_I_STARTED_BLASTIN));
        assert_eq!(game.defender_id.as_deref(), Some(def_id.as_str()));
    }

    #[test]
    fn select_target_when_not_playing_team_hits_directly() {
        // Flip home_playing before selection so playingTeamHasActingPLayer() is false →
        // else branch: flips home_playing back, hits the target directly with roll=0.
        let (mut game, _actor_id) = make_game();
        game.home_playing = false; // acting player is on home team, so this makes the check false
        let def_id = "defender3".to_string();
        game.team_away.players.push(make_plain_player(&def_id));
        game.field_model.set_player_state(&def_id, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&def_id, FieldCoordinate::new(12, 7));

        let mut step = StepThenIStartedBlastin::new();
        let out = step.handle_command(
            &Action::SelectPlayer { player_id: def_id.clone() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))),
            "should hit the target directly, publishing DropPlayerContext");
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(_))),
            "bb2020 hitPlayer() publishes no END_PLAYER_ACTION");
        // home_playing flipped back to true (was false, now flipped once)
        assert!(game.home_playing);
    }

    #[test]
    fn set_parameter_goto_label_on_end() {
        let mut step = StepThenIStartedBlastin::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("END".into())));
        assert_eq!(step.goto_label_on_end, "END");
    }

    #[test]
    fn restore_turn_modes_works_correctly() {
        let (mut game, _) = make_game();
        game.set_turn_mode(TurnMode::ThenIStartedBlastin);
        game.last_turn_mode = Some(TurnMode::Regular);
        let mut step = StepThenIStartedBlastin::new();
        step.old_turn_mode = Some(TurnMode::Kickoff);
        step.restore_turn_modes(&mut game);
        assert_eq!(game.turn_mode, TurnMode::Regular);
        assert_eq!(game.last_turn_mode, Some(TurnMode::Kickoff));
    }
}
