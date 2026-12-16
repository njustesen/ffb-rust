use ffb_model::types::{FieldCoordinate, MoveSquare};
use ffb_model::enums::{PlayerState, TurnMode};
use ffb_model::util::util_player::UtilPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use super::trickster_trigger::TricksterTrigger;

/// Internal state machine phase for StepTrickster.
/// Java: ActionStatus (WAITING_FOR_SKILL_USE / SKILL_CHOICE_YES).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TricksterPhase {
    WaitingForSkillUse,
    SkillChoiceYes,
}

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepTrickster.
/// Before a block, defender with Trickster (canMoveBeforeBeingBlocked) may move to an adjacent
/// empty non-blocked square. Switches acting team to show eligible squares to the defender's coach.
pub struct StepTrickster {
    pub using_stab: bool,
    pub using_chainsaw: bool,
    pub using_vomit: bool,
    pub using_breathe_fire: bool,
    pub using_chomp: bool,
    /// Head `oldDefenderState` (§U1.5 TRICKSTER_RELEASES_CHOMPS, n413 3e260320d).
    pub old_defender_state: Option<PlayerState>,
    pub last_turn_mode: Option<TurnMode>,
    pub eligible_squares: Vec<FieldCoordinate>,
    /// Java: usingTrickster (Boolean — tristate)
    pub using_trickster: Option<bool>,
    pub to_coordinate: Option<FieldCoordinate>,
    pub with_ball: bool,
    /// Java: attemptPickUp (Boolean — tristate)
    pub attempt_pick_up: Option<bool>,
    action_status: TricksterPhase,
    /// Head `trigger` (§U1.5 TRICKSTER_GAZE, n410 3251a6f1f; StepTrickster.java:77), the
    /// TRICKSTER_TRIGGER init parameter; BLOCK without it.
    pub trigger: TricksterTrigger,
    /// Head `targetPlayerId` (StepTrickster.java:78), the TARGET_PLAYER_ID init parameter; when
    /// provided it is the targeted player instead of the game's defender (:203).
    pub target_player_id: Option<String>,
}

impl StepTrickster {
    pub fn new() -> Self {
        Self {
            using_stab: false,
            using_chainsaw: false,
            using_vomit: false,
            using_breathe_fire: false,
            using_chomp: false,
            old_defender_state: None,
            last_turn_mode: None,
            eligible_squares: Vec::new(),
            using_trickster: None,
            to_coordinate: None,
            with_ball: false,
            attempt_pick_up: None,
            action_status: TricksterPhase::WaitingForSkillUse,
            trigger: TricksterTrigger::BLOCK,
            target_player_id: None,
        }
    }
}

impl Default for StepTrickster {
    fn default() -> Self { Self::new() }
}

impl Step for StepTrickster {
    fn id(&self) -> StepId { StepId::Trickster }

    /// Java `toJsonValue` (:242-260). USING_TRICKSTER and ATTEMPT_PICK_UP are Booleans, absent
    /// while null; STATUS is `actionStatus.name()`.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("usingStab".into(), self.using_stab.into());
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
        obj.insert("usingVomit".into(), self.using_vomit.into());
        obj.insert("usingBreatheFire".into(), self.using_breathe_fire.into());
        obj.insert("usingChomp".into(), self.using_chomp.into());
        // Head OLD_DEFENDER_STATE (n413), in data of a revision that has it only.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::TRICKSTER_RELEASES_CHOMPS)
        {
            obj.insert("oldDefenderState".into(), crate::step::step_json::player_state(self.old_defender_state));
        }
        obj.insert("lastTurnMode".into(), self.last_turn_mode.map(|m| m.name()).into());
        obj.insert("fieldCoordinates".into(), step_json::coordinates(&self.eligible_squares));
        if let Some(v) = self.using_trickster {
            obj.insert("usingTrickster".into(), v.into());
        }
        obj.insert("coordinateTo".into(), step_json::coordinate(self.to_coordinate));
        obj.insert("status".into(), match self.action_status {
            TricksterPhase::WaitingForSkillUse => "WAITING_FOR_SKILL_USE",
            TricksterPhase::SkillChoiceYes => "SKILL_CHOICE_YES",
        }.into());
        obj.insert("withBall".into(), self.with_ball.into());
        if let Some(v) = self.attempt_pick_up {
            obj.insert("attemptPickup".into(), v.into());
        }
        // Head TRICKSTER_TRIGGER (`trigger.name()`) and TARGET_PLAYER_ID (StepTrickster.java:341-342,
        // n410), in data of a revision that has them only.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::TRICKSTER_GAZE)
        {
            obj.insert("tricksterTrigger".into(), self.trigger.name().into());
            obj.insert("targetPlayerId".into(), self.target_player_id.as_deref().into());
        }
    }

    /// Java `initFrom` (:263-287): USING_STAB, USING_CHAINSAW, USING_VOMIT; LAST_TURN_MODE only
    /// when `isDefinedIn` (:269); FIELD_COORDINATES replaces the squares only when non-null
    /// (:273-277); USING_TRICKSTER, COORDINATE_TO, STATUS (`ActionStatus.valueOf`), WITH_BALL,
    /// USING_BREATHE_FIRE, ATTEMPT_PICK_UP, USING_CHOMP.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.using_stab = j.bool("usingStab");
        self.using_chainsaw = j.bool("usingChainsaw");
        self.using_vomit = j.bool("usingVomit");
        if j.has("lastTurnMode") {
            self.last_turn_mode = j.opt_str("lastTurnMode").and_then(|m| TurnMode::for_name_loaded(&m));
        }
        if obj.get("fieldCoordinates").map(|v| v.is_array()).unwrap_or(false) {
            self.eligible_squares = j.coordinates("fieldCoordinates");
        }
        self.using_trickster = j.opt_bool("usingTrickster");
        self.to_coordinate = j.coordinate("coordinateTo");
        self.action_status = match j.opt_str("status").as_deref() {
            Some("SKILL_CHOICE_YES") => TricksterPhase::SkillChoiceYes,
            _ => TricksterPhase::WaitingForSkillUse,
        };
        self.with_ball = j.bool("withBall");
        self.using_breathe_fire = j.bool("usingBreatheFire");
        self.attempt_pick_up = j.opt_bool("attemptPickup");
        self.using_chomp = j.bool("usingChomp");
        self.old_defender_state = j.player_state("oldDefenderState");
        // Head :371-373: a missing trigger name is BLOCK.
        self.trigger = j.opt_str("tricksterTrigger").as_deref()
            .and_then(TricksterTrigger::value_of).unwrap_or(TricksterTrigger::BLOCK);
        self.target_player_id = j.opt_str("targetPlayerId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.action_status == TricksterPhase::SkillChoiceYes {
            // Java: CLIENT_PICK_UP_CHOICE → attemptPickUp + hideDialog; any command → EXECUTE_STEP.
            if let Action::PickUpChoice { pick_up } = action {
                self.attempt_pick_up = Some(*pick_up);
                crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
            }
        } else {
            match action {
                Action::UseSkill { skill_id: _, use_skill } => {
                    // Java: CLIENT_USE_SKILL from passive player with canMoveBeforeBeingBlocked
                    self.using_trickster = Some(*use_skill);
                    // Java: UtilServerDialog.hideDialog(getGameState())
                    crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
                }
                Action::TricksterMove { coord } => {
                    if self.eligible_squares.contains(coord) {
                        self.to_coordinate = Some(*coord);
                    }
                }
                Action::EndTurn => {
                    // Java: CLIENT_END_TURN → leave()
                    return self.leave(game);
                }
                _ => {}
            }
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::UsingStab(v) => { self.using_stab = *v; false } // Java: returns false!
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; false }
            StepParameter::UsingVomit(v) => { self.using_vomit = *v; false }
            StepParameter::UsingBreatheFire(v) => { self.using_breathe_fire = *v; false }
            StepParameter::UsingChomp(v) => { self.using_chomp = *v; false }
            // Head (TRICKSTER_RELEASES_CHOMPS, n413) :90-92; Java still returns false.
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); false }
            _ => false,
        }
    }

    /// Head `init(StepParameterSet)` (StepTrickster.java:84-100, n410): TRICKSTER_TRIGGER and
    /// TARGET_PLAYER_ID are read at init only; `setParameter` does not take them, so a later
    /// published TARGET_PLAYER_ID cannot overwrite the target. (3.2.0 has no `init`; its
    /// generators attach no parameter to TRICKSTER, and `AbstractStep.init` ignores the set.)
    fn init_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::TricksterTrigger(t) => { self.trigger = *t; true }
            StepParameter::TargetPlayerId(v) => { self.target_player_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepTrickster {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Head :203 (n410): `StringTool.isProvided(targetPlayerId) ? getPlayerById(targetPlayerId)
        // : game.getDefender()`. Only TRICKSTER_GAZE paths attach TARGET_PLAYER_ID.
        let defender_id = match self.target_player_id.as_deref().filter(|t| !t.is_empty()) {
            Some(t) => game.player(t).map(|p| p.id.clone()),
            None => game.defender_id.clone(),
        };
        let defender_state = defender_id.as_deref()
            .and_then(|id| game.field_model.player_state(id))
            .unwrap_or_default();

        // If no defender or defender has no tackle zones, skip Trickster
        if defender_id.is_none() || !defender_state.has_tacklezones() {
            self.using_trickster = Some(false);
        }

        if self.using_trickster.is_none() {
            // Check if defender has Trickster skill and eligible squares exist
            let defender_has_trickster = defender_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::CAN_MOVE_BEFORE_BEING_BLOCKED))
                .unwrap_or(false);

            let attacker_cancels = game.acting_player.player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| UtilCards::has_skill_to_cancel_property_in(p, game.rules, NamedProperties::CAN_MOVE_BEFORE_BEING_BLOCKED))
                .unwrap_or(false);

            let replaces_block = self.using_chainsaw || self.using_vomit || self.using_stab
                || self.using_breathe_fire || self.using_chomp;
            // Head :211-213 (n393/n410): HYPNOTIC_GAZE only when the gaze is attempted; the
            // attacker's cancelling skill counts only for a BLOCK. With the BLOCK default this is
            // the 3.2.0 condition.
            if defender_has_trickster
                && (self.trigger != TricksterTrigger::HYPNOTIC_GAZE || Self::is_gaze_attempted(game))
                && (self.trigger != TricksterTrigger::BLOCK || replaces_block || !attacker_cancels)
            {
                // Calculate eligible squares: adjacent to attacker, no player, not blocked for trickster
                let attacker_coord = game.acting_player.player_id.as_deref()
                    .and_then(|id| game.field_model.player_coordinate(id));
                if let Some(att_coord) = attacker_coord {
                    self.eligible_squares = game.field_model
                        .adjacent_on_pitch(att_coord)
                        .into_iter()
                        .filter(|&c| game.field_model.player_at(c).is_none())
                        .filter(|&c| !game.field_model.is_blocked_for_trickster(c))
                        .collect();
                }

                if self.eligible_squares.is_empty() {
                    return StepOutcome::next();
                }

                // Java: UtilServerDialog.showDialog(gameState, new DialogSkillUseParameter(
                //   defender.getId(), defender.getSkillWithProperty(canMoveBeforeBeingBlocked), 0), true)
                let skill_id = defender_id.as_deref()
                    .and_then(|id| game.player(id))
                    .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_MOVE_BEFORE_BEING_BLOCKED));
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                        ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                            player_id: defender_id.clone(),
                            skill: skill_id,
                            minimum_roll: 0,
                            ..Default::default()
                        },
                    ),
                    true,
                );
                return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                    player_id: defender_id.clone().unwrap_or_default(),
                    skill_id: skill_id.map(|s| s as u16).unwrap_or_default(),
                    skill_name: skill_id.map(|s| format!("{:?}", s)).unwrap_or_default(),
                });
            } else {
                return StepOutcome::next();
            }
        }

        if self.using_trickster == Some(true) {
            if self.to_coordinate.is_none() {
                // Show eligible squares to defender's coach
                self.last_turn_mode = Some(game.turn_mode);
                game.set_turn_mode(TurnMode::Trickster);
                // Java: game.setHomePlaying(!game.isHomePlaying()) — switch acting team
                game.home_playing = !game.home_playing;
                game.field_model.clear_move_squares();
                for &c in &self.eligible_squares {
                    game.field_model.add_move_square(MoveSquare::new(c, 0, 0));
                }
                // Java: client shows eligibleSquares as move squares and waits for
                // CLIENT_FIELD_COORDINATE from the defender's (now-active) coach.
                return StepOutcome::cont().with_prompt(AgentPrompt::TricksterMove {
                    player_id: defender_id.clone().unwrap_or_default(),
                    squares: self.eligible_squares.clone(),
                });
            } else {
                let def_id = defender_id.clone().unwrap_or_default();
                let to = self.to_coordinate.unwrap();
                if self.action_status == TricksterPhase::WaitingForSkillUse {
                    // Java: withBall = UtilPlayer.hasBall(game, defender);
                    //   fieldModel.replaceMultiBlockTargetCoordinate(defCoordinate, toCoordinate);
                    //   animation; NEXT_STEP_AND_REPEAT + pushCurrentStepOnStack() with
                    //   actionStatus = SKILL_CHOICE_YES — i.e. this same step runs again at once
                    //   (the re-delivered command maps straight to EXECUTE_STEP) and takes the
                    //   branch below. Rust used to return NEXT_STEP here, so the step was gone and
                    //   the defender was NEVER moved (BACKLOG §K item 6).
                    self.with_ball = UtilPlayer::has_ball(game, &def_id);
                    if let Some(old_coord) = game.field_model.player_coordinate(&def_id) {
                        game.field_model.replace_multi_block_target_coordinate(old_coord, to);
                    }
                    // Java :197: new Animation(TRICKSTER, defCoordinate, toCoordinate, defender.getId()).
                    game.step_animation = Some(ffb_model::model::animation::Animation::moving(
                        ffb_model::model::animation_type::AnimationType::TRICKSTER,
                        game.field_model.player_coordinate(&def_id), Some(to), Some(def_id.clone())));
                    self.action_status = TricksterPhase::SkillChoiceYes;
                }
                // §U1.5 TRICKSTER_RELEASES_CHOMPS (n406 268a985bb, n413 3e260320d; head
                // StepTrickster.java:208-214): every chomp the defender is involved in ends
                // (ReportChompRemoved each), and a stored OLD_DEFENDER_STATE must not bring a
                // released chomp back.
                let mut released_old_state = None;
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::TRICKSTER_RELEASES_CHOMPS) {
                    for (pid, released) in game.field_model.release_all_chomps(&def_id) {
                        game.report_list.add(ffb_model::report::bb2025::report_chomp_removed::ReportChompRemoved::new(pid, released));
                    }
                    let now_chomped = game.field_model.player_state(&def_id).is_some_and(|st| st.is_chomped());
                    if let Some(old) = self.old_defender_state.filter(|o| o.is_chomped() && !now_chomped) {
                        let changed = old.change_chomped(false);
                        self.old_defender_state = Some(changed);
                        released_old_state = Some(changed);
                    }
                }
                // Java SKILL_CHOICE_YES branch: move the defender.
                game.field_model.set_player_coordinate(&def_id, to);
                let mut outcome = StepOutcome::next();
                if let Some(old) = released_old_state {
                    outcome = outcome.publish(StepParameter::OldDefenderState(old));
                }
                // Head :253-255 (n410): DEFENDER_POSITION only for a BLOCK trigger.
                if self.trigger == TricksterTrigger::BLOCK {
                    outcome = outcome.publish(StepParameter::DefenderPosition(to));
                }
                // Java :204 `ServerUtilBlock.updateDiceDecorations(getGameState())` (FUMBBL 1963825).
                crate::util::server_util_block::ServerUtilBlock::update_dice_decorations(game);
                if self.with_ball {
                    game.field_model.ball_coordinate = Some(to);
                }
                if !self.with_ball
                    && game.field_model.ball_coordinate == Some(to)
                    && game.field_model.ball_moving
                {
                    // Java: showDialog(new DialogPickUpChoiceParameter(), true); CONTINUE --
                    // before leave(), so the defender's coach answers. Both harnesses DECLINE
                    // with no draw (ParityRunner's PICK_UP_CHOICE arm). (The bb2020 class, built
                    // by the driver for a BB2020 game, has no dialog: the ball scatters.)
                    if self.attempt_pick_up.is_none() {
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PickUpChoice(Default::default()),
                            true);
                        return StepOutcome::cont().with_prompt(AgentPrompt::PickUpChoice { player_id: def_id });
                    }
                    let mut pick_up_params = Vec::new();
                    if self.attempt_pick_up == Some(true) {
                        pick_up_params.push(StepParameter::AttemptPickUp(true));
                    } else {
                        pick_up_params.push(StepParameter::AttemptPickUp(false));
                        pick_up_params.push(StepParameter::CatchScatterThrowInMode(
                            crate::step::framework::CatchScatterThrowInMode::ScatterBall,
                        ));
                    }
                    // Java: PLAYER_ON_BALL_ID = the DEFENDER, PICK_UP_OPTIONAL = true.
                    pick_up_params.push(StepParameter::PlayerOnBallId(def_id.clone()));
                    pick_up_params.push(StepParameter::PickUpOptional(true));
                    if self.trigger != TricksterTrigger::BLOCK {
                        // Head :267-269 (n393/n410): outside a block sequence the pick-up steps
                        // are pushed here, after the publishes above and before the ones below
                        // (StepOutcome::ordered keeps that order).
                        outcome = outcome.then_push(Self::pick_up_sequence());
                        for p in pick_up_params {
                            outcome = outcome.then_publish(p);
                        }
                    } else {
                        for p in pick_up_params {
                            outcome = outcome.publish(p);
                        }
                    }
                }
                return self.leave_outcome(game, outcome);
            }
        }

        // using_trickster == Some(false)
        StepOutcome::next()
    }

    fn leave(&mut self, game: &mut Game) -> StepOutcome {
        self.leave_outcome(game, StepOutcome::next())
    }

    fn leave_outcome(&mut self, game: &mut Game, base: StepOutcome) -> StepOutcome {
        game.field_model.clear_move_squares();
        // Java: game.setHomePlaying(!game.isHomePlaying()) — switch back
        game.home_playing = !game.home_playing;
        if let Some(mode) = self.last_turn_mode {
            game.set_turn_mode(mode);
        }
        // Head :313-316 (n410): after a star player rule the acting player may continue the
        // action, so the cleared move squares are restored.
        if self.trigger == TricksterTrigger::STAR_PLAYER_RULE {
            let jumping = game.acting_player.jumping;
            crate::util::UtilServerPlayerMove::update_move_squares(game, jumping);
        }
        base
    }

    /// Head `isGazeAttempted(game)` (StepTrickster.java:286-294, n393): the acting player is
    /// on a GAZE action, the game's defender is an opponent, and the acting player has an
    /// inflictsConfusion skill not cancelled.
    fn is_gaze_attempted(game: &Game) -> bool {
        if game.acting_player.player_action != Some(ffb_model::enums::PlayerAction::Gaze) {
            return false;
        }
        let (Some(acting_id), Some(defender_id)) = (game.acting_player.player_id.as_deref(), game.defender_id.as_deref()) else {
            return false;
        };
        let (Some(acting), Some(_)) = (game.player(acting_id), game.player(defender_id)) else {
            return false;
        };
        let same_team = game.team_home.has_player(acting_id) == game.team_home.has_player(defender_id);
        !same_team
            && acting.skill_id_with_property(NamedProperties::INFLICTS_CONFUSION).is_some()
            && !UtilCards::has_skill_to_cancel_property_in(acting, game.rules, NamedProperties::INFLICTS_CONFUSION)
    }

    /// Head `pushPickUpSequence()` (StepTrickster.java:300-305, n410; n393 had END_MOVING as the
    /// failure label): PICK_UP (GOTO_LABEL_ON_FAILURE SCATTER_BALL), CATCH_SCATTER_THROW_IN
    /// [SCATTER_BALL].
    fn pick_up_sequence() -> Vec<crate::step::generator::sequence::SequenceStep> {
        use crate::step::generator::sequence::{labels, Sequence};
        let mut seq = Sequence::new();
        seq.add(StepId::PickUp, vec![StepParameter::GotoLabelOnFailure(labels::SCATTER_BALL.into())]);
        seq.add_labelled(StepId::CatchScatterThrowIn, labels::SCATTER_BALL, vec![]);
        seq.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PS_STANDING, SkillId};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java `initFrom` (:263-287) is the inverse of `toJsonValue` (:242-260).
    #[test]
    fn json_round_trip() {
        let mut step = StepTrickster::new();
        step.using_stab = true;
        step.using_chainsaw = true;
        step.using_vomit = true;
        step.using_breathe_fire = true;
        step.using_chomp = true;
        step.last_turn_mode = Some(TurnMode::Regular);
        step.eligible_squares = vec![FieldCoordinate::new(4, 5), FieldCoordinate::new(6, 7)];
        step.using_trickster = Some(true);
        step.to_coordinate = Some(FieldCoordinate::new(6, 7));
        step.action_status = TricksterPhase::SkillChoiceYes;
        step.with_ball = true;
        step.attempt_pick_up = Some(false);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepTrickster::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert!(back.using_stab && back.using_chainsaw && back.using_vomit);
        assert!(back.using_breathe_fire && back.using_chomp && back.with_ball);
        assert_eq!(back.last_turn_mode, Some(TurnMode::Regular));
        assert_eq!(back.eligible_squares.len(), 2);
        assert_eq!(back.using_trickster, Some(true));
        assert_eq!(back.to_coordinate, Some(FieldCoordinate::new(6, 7)));
        assert_eq!(back.action_status, TricksterPhase::SkillChoiceYes);
        assert_eq!(back.attempt_pick_up, Some(false));
    }

    #[test]
    fn no_defender_skips_trickster() {
        let mut step = StepTrickster::new();
        let mut game = make_game();
        // No defender set → using_trickster forced to false → NEXT_STEP
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.using_trickster, Some(false));
    }

    #[test]
    fn using_trickster_false_returns_next_step() {
        let mut step = StepTrickster::new();
        step.using_trickster = Some(false);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_using_flags_not_consumed() {
        // Java: these params return false (not consumed) — they peek but don't own the param
        let mut step = StepTrickster::new();
        let result = step.set_parameter(&StepParameter::UsingStab(true));
        assert!(!result); // Java returns false for all skill flags
        assert!(step.using_stab); // but the value is still stored
    }

    #[test]
    fn end_turn_command_calls_leave_and_returns_next_step() {
        let mut step = StepTrickster::new();
        step.using_trickster = Some(true);
        step.last_turn_mode = Some(TurnMode::Regular);
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Trickster);
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        // leave() restores TurnMode and returns NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn trickster_move_to_ineligible_square_ignored() {
        let mut step = StepTrickster::new();
        step.using_trickster = Some(true);
        // eligible_squares is empty → any move is not in the list
        let mut game = make_game();
        step.handle_command(
            &Action::TricksterMove { coord: FieldCoordinate::new(3, 3) },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(step.to_coordinate.is_none()); // not added since not in eligible_squares
    }

    #[test]
    fn trickster_move_to_eligible_square_accepted() {
        let mut step = StepTrickster::new();
        let coord = FieldCoordinate::new(4, 4);
        step.eligible_squares = vec![coord];
        step.using_trickster = Some(true);
        let mut game = make_game();
        step.handle_command(
            &Action::TricksterMove { coord },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.to_coordinate, Some(coord));
    }

    /// blocked_for_trickster squares are filtered out of eligible squares.
    #[test]
    fn blocked_for_trickster_squares_excluded_from_eligibles() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PS_STANDING, PlayerState, PlayerAction, SkillId};

        let mut game = make_game();

        // Attacker at (5,5)
        let attacker = Player {
            id: "att".into(), name: "a".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        let defender = Player {
            id: "def".into(), name: "d".into(), nr: 2, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            // Trickster skill = canMoveBeforeBeingBlocked
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Trickster, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(attacker);
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.acting_player.set_player("att".into(), PlayerAction::Block);

        game.team_away.players.push(defender);
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());

        // Block (6,6) for trickster
        game.field_model.blocked_for_trickster_coordinates.insert(FieldCoordinate::new(6, 6));

        let mut step = StepTrickster::new();
        let _out = step.start(&mut game, &mut GameRng::new(0));

        // No eligible square should be (6,6)
        assert!(!step.eligible_squares.contains(&FieldCoordinate::new(6, 6)));
    }

    /// Sets up an attacker at (5,5) and a defender at (6,5) with the Trickster skill
    /// (canMoveBeforeBeingBlocked), mirroring `blocked_for_trickster_squares_excluded_from_eligibles`.
    fn make_game_with_trickster_defender() -> Game {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PS_STANDING, PlayerState, PlayerAction, SkillId};

        let mut game = make_game();

        let attacker = Player {
            id: "att".into(), name: "a".into(), nr: 1, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        let defender = Player {
            id: "def".into(), name: "d".into(), nr: 2, position_id: "p".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Trickster, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(attacker);
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.acting_player.set_player("att".into(), PlayerAction::Block);

        game.team_away.players.push(defender);
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());

        game
    }

    /// Regression test: Java's `UtilServerDialog.showDialog(gameState, new
    /// DialogSkillUseParameter(defender.getId(), ...), true)` must translate to
    /// `StepOutcome::cont().with_prompt(AgentPrompt::SkillUse{..})` per CLAUDE.md's dialog
    /// convention. The old Rust code returned a bare `StepOutcome::cont()`, so a headless
    /// agent driving the engine would never be asked whether to use Trickster.
    #[test]
    fn skill_use_dialog_emits_skill_use_prompt() {
        let mut game = make_game_with_trickster_defender();
        let mut step = StepTrickster::new();
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(AgentPrompt::SkillUse { player_id, .. }) => assert_eq!(player_id, "def"),
            other => panic!("expected AgentPrompt::SkillUse, got {:?}", other),
        }
    }

    /// Regression test: after usingTrickster=true and no toCoordinate chosen yet, Java sets up
    /// eligibleSquares as MoveSquares for the (now-active) defender's coach to pick from —
    /// the headless equivalent is `AgentPrompt::TricksterMove`. The old Rust code returned a
    /// bare `StepOutcome::cont()` here too, so no agent decision point ever fired.
    #[test]
    fn trickster_move_choice_emits_trickster_move_prompt() {
        let mut game = make_game_with_trickster_defender();
        let mut step = StepTrickster::new();
        step.using_trickster = Some(true);
        step.eligible_squares = vec![FieldCoordinate::new(4, 4), FieldCoordinate::new(4, 5)];

        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(AgentPrompt::TricksterMove { player_id, squares }) => {
                assert_eq!(player_id, "def");
                assert_eq!(squares, step.eligible_squares);
            }
            other => panic!("expected AgentPrompt::TricksterMove, got {:?}", other),
        }
    }

    /// Java: the chosen square runs `NEXT_STEP_AND_REPEAT` + `pushCurrentStepOnStack()`, so the
    /// same step immediately takes its SKILL_CHOICE_YES branch and MOVES the defender. Rust used to
    /// stop after the first half, leaving the defender where it stood (BACKLOG §K item 6).
    #[test]
    fn chosen_trickster_square_moves_the_defender_and_hands_the_turn_back() {
        let mut game = make_game_with_trickster_defender();
        let mut step = StepTrickster::new();
        assert!(matches!(step.start(&mut game, &mut GameRng::new(0)).prompt, Some(AgentPrompt::SkillUse { .. })));
        let home_playing = game.home_playing;
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Trickster, use_skill: true },
            &mut game, &mut GameRng::new(0));
        let to = match out.prompt {
            Some(AgentPrompt::TricksterMove { squares, .. }) => squares[0],
            other => panic!("expected TricksterMove, got {other:?}"),
        };
        assert_eq!(game.turn_mode, TurnMode::Trickster);
        let out = step.handle_command(&Action::TricksterMove { coord: to }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("def"), Some(to), "the defender moved");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DefenderPosition(c) if *c == to)));
        assert_eq!(game.home_playing, home_playing, "turn handed back");
        assert_ne!(game.turn_mode, TurnMode::Trickster);
    }

    /// Java bb2025 StepTrickster :202-204: after moving the defender,
    /// `ServerUtilBlock.updateDiceDecorations` -- the block dice decoration leaves the defender's old
    /// square (FUMBBL 1963825: Rust kept a 2-dice decoration where the defender had stood).
    #[test]
    fn the_trickster_move_redraws_the_dice_decorations() {
        let mut game = make_game_with_trickster_defender();
        crate::util::server_util_block::ServerUtilBlock::update_dice_decorations(&mut game);
        let old = FieldCoordinate::new(6, 5);
        assert!(game.field_model.dice_decorations.iter().any(|d| d.coordinate == Some(old)),
            "precondition: the defender's square is decorated");
        let mut step = StepTrickster::new();
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Trickster, use_skill: true },
            &mut game, &mut GameRng::new(0));
        let to = match out.prompt {
            Some(AgentPrompt::TricksterMove { squares, .. }) => squares[0],
            other => panic!("expected TricksterMove, got {other:?}"),
        };
        step.handle_command(&Action::TricksterMove { coord: to }, &mut game, &mut GameRng::new(0));
        assert!(!game.field_model.dice_decorations.iter().any(|d| d.coordinate == Some(old)),
            "{:?}", game.field_model.dice_decorations);
    }

    /// After leave(), move_squares are cleared.
    #[test]
    fn leave_clears_move_squares() {
        let mut step = StepTrickster::new();
        step.using_trickster = Some(true);
        step.last_turn_mode = Some(TurnMode::Regular);
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Trickster);
        // Populate a stale move square
        game.field_model.add_move_square(MoveSquare::new(FieldCoordinate::new(3, 3), 0, 0));
        step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert!(game.field_model.move_squares.is_empty());
    }

    /// replace_multi_block_target_coordinate replaces old coord with new.
    #[test]
    fn replace_multi_block_target_coord_works() {
        let mut game = make_game();
        let old = FieldCoordinate::new(3, 3);
        let new = FieldCoordinate::new(4, 4);
        game.field_model.multi_block_target_coordinates.insert(old);
        game.field_model.replace_multi_block_target_coordinate(old, new);
        assert!(!game.field_model.multi_block_target_coordinates.contains(&old));
        assert!(game.field_model.multi_block_target_coordinates.contains(&new));
    }

    /// Java bb2025: a defender that lands on the loose (moving) ball is asked
    /// (DialogPickUpChoiceParameter) BEFORE leave(); the answer becomes ATTEMPT_PICK_UP.
    #[test]
    fn landing_on_the_loose_ball_asks_the_defender_to_pick_up() {
        for pick_up in [false, true] {
            let mut game = make_game_with_trickster_defender();
            let mut step = StepTrickster::new();
            step.start(&mut game, &mut GameRng::new(0));
            let home_playing = game.home_playing;
            let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Trickster, use_skill: true },
                &mut game, &mut GameRng::new(0));
            let to = match out.prompt {
                Some(AgentPrompt::TricksterMove { squares, .. }) => squares[0],
                other => panic!("expected TricksterMove, got {other:?}"),
            };
            game.field_model.ball_coordinate = Some(to);
            game.field_model.ball_moving = true;
            let out = step.handle_command(&Action::TricksterMove { coord: to }, &mut game, &mut GameRng::new(0));
            assert!(matches!(out.prompt, Some(AgentPrompt::PickUpChoice { .. })), "{:?}", out.prompt);
            assert_ne!(game.home_playing, home_playing, "the defender's coach answers");
            let out = step.handle_command(&Action::PickUpChoice { pick_up }, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert!(out.published.iter().any(|p| matches!(p, StepParameter::AttemptPickUp(b) if *b == pick_up)));
            assert_eq!(game.home_playing, home_playing, "turn handed back");
        }
    }

    // ── §U1.5 TRICKSTER_GAZE (n393 15a4fc06e, n410 3251a6f1f) ─────────────────────────────

    fn init(step: &mut StepTrickster, params: &[StepParameter]) {
        for p in params {
            step.init_parameter(p);
        }
    }

    /// Head StepTrickster.java:84-100: TRICKSTER_TRIGGER and TARGET_PLAYER_ID are read at init
    /// only; a published TARGET_PLAYER_ID (setParameter :107-133) does not change the target.
    #[test]
    fn trigger_and_target_are_init_parameters() {
        let mut step = StepTrickster::new();
        assert_eq!(step.trigger, TricksterTrigger::BLOCK, ":77 default");
        init(&mut step, &[StepParameter::TricksterTrigger(TricksterTrigger::STAR_PLAYER_RULE),
                          StepParameter::TargetPlayerId(Some("def".into()))]);
        assert_eq!(step.trigger, TricksterTrigger::STAR_PLAYER_RULE);
        assert_eq!(step.target_player_id.as_deref(), Some("def"));
        step.set_parameter(&StepParameter::TargetPlayerId(Some("other".into())));
        assert_eq!(step.target_player_id.as_deref(), Some("def"));
    }

    /// Head StepTrickster.java:211-212 + isGazeAttempted :286-294: with the HYPNOTIC_GAZE trigger
    /// Trickster is offered only when the acting player is on a GAZE action with an
    /// inflictsConfusion skill against an opposing defender.
    #[test]
    fn hypnotic_gaze_trigger_needs_an_attempted_gaze() {
        use ffb_model::enums::{PlayerAction, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        // Not a gaze action: no offer.
        let mut game = make_game_with_trickster_defender();
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepTrickster::new();
        init(&mut step, &[StepParameter::TricksterTrigger(TricksterTrigger::HYPNOTIC_GAZE)]);
        assert_eq!(step.start(&mut game, &mut GameRng::new(0)).action, StepAction::NextStep);
        // A gaze action without a gaze skill: no offer.
        game.acting_player.player_action = Some(PlayerAction::Gaze);
        let mut step = StepTrickster::new();
        init(&mut step, &[StepParameter::TricksterTrigger(TricksterTrigger::HYPNOTIC_GAZE)]);
        assert_eq!(step.start(&mut game, &mut GameRng::new(0)).action, StepAction::NextStep);
        // With Hypnotic Gaze: the skill-use dialog to the gazed player.
        game.team_home.players[0].starting_skills.push(SkillWithValue { skill_id: SkillId::HypnoticGaze, value: None });
        let mut step = StepTrickster::new();
        init(&mut step, &[StepParameter::TricksterTrigger(TricksterTrigger::HYPNOTIC_GAZE)]);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::SkillUse { ref player_id, .. }) if player_id == "def"), "{:?}", out.prompt);
    }

    /// Plays the use-Trickster dialog and the square choice of a step that has offered Trickster.
    fn use_trickster(step: &mut StepTrickster, game: &mut Game) -> (FieldCoordinate, StepOutcome) {
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Trickster, use_skill: true },
            game, &mut GameRng::new(0));
        let to = match out.prompt {
            Some(AgentPrompt::TricksterMove { squares, .. }) => squares[0],
            other => panic!("expected TricksterMove, got {other:?}"),
        };
        (to, step.handle_command(&Action::TricksterMove { coord: to }, game, &mut GameRng::new(0)))
    }

    /// Head StepTrickster.java:203, :253-255, :313-316: with TARGET_PLAYER_ID the named player
    /// (not the game's defender) is offered Trickster and moved; outside BLOCK no
    /// DEFENDER_POSITION is published; STAR_PLAYER_RULE recomputes the acting player's move
    /// squares on leaving.
    #[test]
    fn star_player_rule_moves_the_target_and_restores_move_squares() {
        let mut game = make_game_with_trickster_defender();
        game.defender_id = None;
        game.home_playing = true;
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        game.field_model.set_player_state("att", ffb_model::enums::PlayerState::new(PS_STANDING).change_active(true));
        let mut step = StepTrickster::new();
        init(&mut step, &[StepParameter::TricksterTrigger(TricksterTrigger::STAR_PLAYER_RULE),
                          StepParameter::TargetPlayerId(Some("def".into()))]);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::SkillUse { ref player_id, .. }) if player_id == "def"));
        let home_playing = game.home_playing;
        let (to, out) = use_trickster(&mut step, &mut game);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("def"), Some(to));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DefenderPosition(_))));
        assert_eq!(game.home_playing, home_playing);
        assert!(!game.field_model.move_squares.is_empty(), "updateMoveSquares for the acting player");

        // The BLOCK default keeps 3.2.0: DEFENDER_POSITION published, move squares left cleared.
        let mut game = make_game_with_trickster_defender();
        let mut step = StepTrickster::new();
        step.start(&mut game, &mut GameRng::new(0));
        let (to, out) = use_trickster(&mut step, &mut game);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DefenderPosition(c) if *c == to)));
        assert!(game.field_model.move_squares.is_empty());
    }

    /// Head StepTrickster.java:261-278 + pushPickUpSequence :300-305: outside BLOCK, a player
    /// placed on the moving ball gets PICK_UP (failure -> SCATTER_BALL) and
    /// CATCH_SCATTER_THROW_IN [SCATTER_BALL] pushed, before ATTEMPT_PICK_UP / PLAYER_ON_BALL_ID /
    /// PICK_UP_OPTIONAL are published. A BLOCK trigger pushes nothing (its sequence has the steps).
    #[test]
    fn outside_a_block_the_pick_up_steps_are_pushed() {
        use crate::step::framework::OrderedEffect;
        use crate::step::generator::sequence::labels;
        for trigger in [TricksterTrigger::BLOCK, TricksterTrigger::STAR_PLAYER_RULE] {
            let mut game = make_game_with_trickster_defender();
            let mut step = StepTrickster::new();
            init(&mut step, &[StepParameter::TricksterTrigger(trigger)]);
            step.start(&mut game, &mut GameRng::new(0));
            let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Trickster, use_skill: true },
                &mut game, &mut GameRng::new(0));
            let to = match out.prompt { Some(AgentPrompt::TricksterMove { squares, .. }) => squares[0], o => panic!("{o:?}") };
            game.field_model.ball_coordinate = Some(to);
            game.field_model.ball_moving = true;
            step.handle_command(&Action::TricksterMove { coord: to }, &mut game, &mut GameRng::new(0));
            let out = step.handle_command(&Action::PickUpChoice { pick_up: true }, &mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            if trigger == TricksterTrigger::BLOCK {
                assert!(out.ordered.is_empty() && out.pushes.is_empty());
                assert!(out.published.iter().any(|p| matches!(p, StepParameter::AttemptPickUp(true))));
                continue;
            }
            match out.ordered.as_slice() {
                [OrderedEffect::Push(seq), OrderedEffect::Publish(StepParameter::AttemptPickUp(true)),
                 OrderedEffect::Publish(StepParameter::PlayerOnBallId(p)), OrderedEffect::Publish(StepParameter::PickUpOptional(true))] => {
                    assert_eq!(p, "def");
                    assert_eq!(seq.len(), 2);
                    assert_eq!(seq[0].step_id, StepId::PickUp);
                    assert!(matches!(seq[0].params.as_slice(), [StepParameter::GotoLabelOnFailure(l)] if l == labels::SCATTER_BALL));
                    assert_eq!(seq[1].step_id, StepId::CatchScatterThrowIn);
                    assert_eq!(seq[1].label.as_deref(), Some(labels::SCATTER_BALL));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    /// Head toJsonValue :341-342 / initFrom :371-373: TRICKSTER_TRIGGER (by name, BLOCK when
    /// absent) and TARGET_PLAYER_ID, written for a revision with the switch only.
    #[test]
    fn trigger_and_target_in_the_json_from_the_switch_on() {
        use ffb_model::model::server_revision::{LoadingRevision, ServerRevision};
        let mut step = StepTrickster::new();
        step.trigger = TricksterTrigger::HYPNOTIC_GAZE;
        step.target_player_id = Some("def".into());
        {
            let _at = LoadingRevision::set(ServerRevision::base());
            let mut obj = serde_json::Map::new();
            step.json_fields(Rules::Bb2025, &mut obj);
            assert!(!obj.contains_key("tricksterTrigger") && !obj.contains_key("targetPlayerId"));
            let mut back = StepTrickster::new();
            back.init_json_fields(Rules::Bb2025, &obj);
            assert_eq!(back.trigger, TricksterTrigger::BLOCK);
        }
        let _at = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["tricksterTrigger"], "HYPNOTIC_GAZE");
        assert_eq!(obj["targetPlayerId"], "def");
        let mut back = StepTrickster::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.trigger, TricksterTrigger::HYPNOTIC_GAZE);
        assert_eq!(back.target_player_id.as_deref(), Some("def"));
    }

    /// §U1.5 TRICKSTER_RELEASES_CHOMPS (n406 268a985bb, n413 3e260320d; head
    /// StepTrickster.java:208-214): the Trickster defender's chomps end (both directions) with
    /// a ReportChompRemoved each, and a stored chomped OLD_DEFENDER_STATE is republished
    /// unchomped. Base: the chomp stays and nothing is republished.
    #[test]
    fn trickster_releases_all_chomps_from_the_switch_on() {
        use ffb_model::report::report_id::ReportId;
        for (rev, on) in [("base", false), ("3e260320d", true)] {
            let mut game = make_game_with_trickster_defender();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            game.field_model.add_chomp("att", "def");
            let old = game.field_model.player_state("def").unwrap();
            assert!(old.is_chomped());
            let mut step = StepTrickster::new();
            step.set_parameter(&StepParameter::OldDefenderState(old));
            step.start(&mut game, &mut GameRng::new(0));
            let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Trickster, use_skill: true },
                &mut game, &mut GameRng::new(0));
            let to = match out.prompt {
                Some(AgentPrompt::TricksterMove { squares, .. }) => squares[0],
                other => panic!("{other:?}"),
            };
            let out = step.handle_command(&Action::TricksterMove { coord: to }, &mut game, &mut GameRng::new(0));
            assert_eq!(game.field_model.player_state("def").unwrap().is_chomped(), !on, "{rev}");
            assert_eq!(game.report_list.has_report(ReportId::CHOMP_REMOVED), on, "{rev}");
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::OldDefenderState(s) if !s.is_chomped())), on, "{rev}");
        }
    }
}
