/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.foul.StepPileDriver`.
///
/// Asks the player whether to use their Chainsaw skill before fouling.
/// Sets `game.defender_id` and publishes `UsingChainsaw` on exit.
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepPileDriver` (mixed/foul, BB2020 + BB2025).
///
/// Phase SELECT_CHAINSAW: if the acting player has an unused Chainsaw skill, prompt
/// for dialog (CONTINUE); otherwise go straight to DONE.
/// Phase DONE: commit defender_id and publish UsingChainsaw, then NextStep.
pub struct StepPileDriver {
    /// Java: `targetPlayerId`
    target_player_id: Option<String>,
    /// Java: `gotoLabelEnd`
    goto_label_end: String,
    /// Java: `usingChainsaw`
    using_chainsaw: bool,
    /// Java: `phase`
    phase: Phase,
}

#[derive(PartialEq)]
enum Phase {
    SelectChainsaw,
    Done,
}

impl StepPileDriver {
    pub fn new() -> Self {
        Self {
            target_player_id: None,
            goto_label_end: String::new(),
            using_chainsaw: false,
            phase: Phase::SelectChainsaw,
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        match self.phase {
            Phase::SelectChainsaw => {
                if self.target_player_id.is_none() {
                    return StepOutcome::goto(&self.goto_label_end);
                }
                // Java: UtilCards.hasUnusedSkillWithProperty(actingPlayer, blocksLikeChainsaw)
                let acting_id = game.acting_player.player_id.clone();
                let has_unused_chainsaw = acting_id
                    .as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_unused_skill_with_property(NamedProperties::BLOCKS_LIKE_CHAINSAW))
                    .unwrap_or(false);
                if has_unused_chainsaw {
                    // Java: UtilServerDialog.showDialog → CONTINUE waiting for CLIENT_USE_CHAINSAW
                    // Java: UtilServerDialog.showDialog(getGameState(),
                    //   new DialogUseChainsawParameter(game.getActingTeam().getId()), false)
                    let team_id = game.active_team().id.clone();
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseChainsaw(
                            ffb_model::dialog::dialog_use_chainsaw_parameter::DialogUseChainsawParameter {
                                team_id: Some(team_id),
                            },
                        ),
                        false,
                    );
                    // The dialog is the agent's question: a bare cont() parks the step with
                    // nothing asked (the driver's stall shape).
                    StepOutcome::cont().with_prompt(Self::use_chainsaw_prompt(game))
                } else {
                    self.leave_step(game)
                }
            }
            Phase::Done => self.leave_step(game),
        }
    }

    /// The agent's side of `DialogUseChainsawParameter` (:106): a yes/no on the acting player's
    /// Chainsaw, answered with `Action::UseSkill { skill_id: Chainsaw, use_skill }` (what the
    /// server decodes CLIENT_USE_CHAINSAW to, :79-83).
    fn use_chainsaw_prompt(game: &Game) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: game.acting_player.player_id.clone().unwrap_or_default(),
            skill_id: SkillId::Chainsaw as u16,
            skill_name: SkillId::Chainsaw.class_name().to_string(),
        }
    }

    fn leave_step(&self, game: &mut Game) -> StepOutcome {
        game.defender_id = self.target_player_id.clone();
        StepOutcome::next()
            .publish(StepParameter::UsingChainsaw(self.using_chainsaw))
    }
}

impl Default for StepPileDriver {
    fn default() -> Self { Self::new() }
}

impl Step for StepPileDriver {
    fn id(&self) -> StepId { StepId::PileDriver }

    /// Java `toJsonValue` (StepPileDriver.java:128-134): PLAYER_ID (targetPlayerId),
    /// STEP_PHASE (`phase.name()`: SELECT_CHAINSAW / DONE), USING_CHAINSAW. `gotoLabelEnd` is
    /// not saved.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("playerId".into(), self.target_player_id.as_deref().into());
        let phase = match self.phase { Phase::SelectChainsaw => "SELECT_CHAINSAW", Phase::Done => "DONE" };
        obj.insert("stepPhase".into(), phase.into());
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
    }

    /// Java `initFrom` (StepPileDriver.java:137-144): PLAYER_ID, STEP_PHASE (`Phase.valueOf`),
    /// USING_CHAINSAW.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.target_player_id = j.opt_str("playerId");
        self.phase = if j.opt_str("stepPhase").as_deref() == Some("DONE") { Phase::Done } else { Phase::SelectChainsaw };
        self.using_chainsaw = j.bool("usingChainsaw");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_CHAINSAW command → set usingChainsaw, phase=DONE
        // Rust maps this to Action::UseSkill { skill_id: Chainsaw, use_skill }
        if let Action::UseSkill { skill_id, use_skill } = action {
            if *skill_id == SkillId::Chainsaw {
                self.using_chainsaw = *use_skill;
                self.phase = Phase::Done;
                return self.execute_step(game);
            }
        }
        // Java :78-89: any other command stays UNHANDLED_COMMAND -- `executeStep()` runs only on
        // EXECUTE_STEP, so the dialog is not shown again and the step keeps waiting on the same
        // question (the driver keeps only the prompt of the last outcome).
        StepOutcome::cont().with_prompt(Self::use_chainsaw_prompt(game))
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java init(): PLAYER_ID → targetPlayerId, GOTO_LABEL_ON_END (both mandatory)
            StepParameter::PlayerId(v) => { self.target_player_id = Some(v.clone()); true }
            StepParameter::TargetPlayerId(v) => { self.target_player_id = v.clone(); true }
            StepParameter::GotoLabelOnEnd(v)  => { self.goto_label_end = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PlayerAction, PS_STANDING, SkillId as MSkillId};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player_with_chainsaw(game: &mut Game, id: &str) {
        let pos = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(MSkillId::Chainsaw)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(PS_STANDING));
        game.acting_player.set_player(id.into(), PlayerAction::Foul);
    }

    #[test]
    fn no_target_player_gotos_label() {
        let mut step = StepPileDriver::new();
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::GotoLabel));
    }

    #[test]
    fn no_chainsaw_skill_leaves_step_immediately() {
        let mut step = StepPileDriver::new();
        step.set_parameter(&StepParameter::TargetPlayerId(Some("def".into())));
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        // Add player without chainsaw
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.acting_player.set_player("att".into(), PlayerAction::Foul);
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        // Should go to leave_step → NextStep
        assert!(matches!(outcome.action, StepAction::NextStep));
        assert_eq!(game.defender_id, Some("def".into()));
        let has_using = outcome.published.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(false)));
        assert!(has_using);
    }

    #[test]
    fn chainsaw_player_prompts() {
        let mut step = StepPileDriver::new();
        step.set_parameter(&StepParameter::TargetPlayerId(Some("def".into())));
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        add_player_with_chainsaw(&mut game, "att");
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, crate::step::framework::StepAction::Continue), "should wait for dialog");
    }

    /// Regression test: Java gates on `hasUnusedSkillWithProperty`, so an already-used
    /// Chainsaw must not trigger the dialog prompt — it should leave the step immediately
    /// (as if the player had no chainsaw at all). Before this fix, the Rust check only
    /// tested `has_skill(Chainsaw)` and ignored `used_skills`.
    #[test]
    fn already_used_chainsaw_skips_dialog() {
        let mut step = StepPileDriver::new();
        step.set_parameter(&StepParameter::TargetPlayerId(Some("def".into())));
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        add_player_with_chainsaw(&mut game, "att");
        if let Some(p) = game.team_home.player_mut("att") {
            p.used_skills.insert(MSkillId::Chainsaw);
        }
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep), "an already-used chainsaw must not prompt a dialog");
        assert_eq!(game.defender_id, Some("def".into()));
        let has_using = outcome.published.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(false)));
        assert!(has_using);
    }

    #[test]
    fn use_chainsaw_command_sets_defender_and_publishes() {
        let mut step = StepPileDriver::new();
        step.set_parameter(&StepParameter::TargetPlayerId(Some("def".into())));
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        add_player_with_chainsaw(&mut game, "att");
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        // Simulate CLIENT_USE_CHAINSAW with using=true
        let outcome = step.handle_command(&Action::UseSkill { skill_id: MSkillId::Chainsaw, use_skill: true }, &mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
        assert_eq!(game.defender_id, Some("def".into()));
        let has_chainsaw = outcome.published.iter().any(|p| matches!(p, StepParameter::UsingChainsaw(true)));
        assert!(has_chainsaw);
    }

    /// NEVER_REACHED bb2020 / bb2025 dialog useChainsaw. Java mixed/foul/StepPileDriver.java
    /// (`@RulesCollection` BB2020 + BB2025, :29-30): with a target and an acting player holding
    /// an unused blocksLikeChainsaw skill (:105) the step shows
    /// `DialogUseChainsawParameter(actingTeam)` (:106) and sets no next action: no defender yet,
    /// nothing published. CLIENT_USE_CHAINSAW (:79-83) stores the answer, phase DONE, and
    /// `leaveStep` (:121-125) sets the defender, publishes USING_CHAINSAW with the answer and
    /// goes to NEXT_STEP. Another command is UNHANDLED_COMMAND (:78-85): the step is not
    /// executed, so the dialog is not shown a second time.
    #[test]
    fn a_chainsaw_player_is_asked_and_both_answers_leave_the_step() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            for answer in [true, false] {
                let mut step = crate::step::driver::make_step_for(StepId::PileDriver, rules);
                assert!(step.type_name().contains("::mixed::foul::step_pile_driver::"), "{}", step.type_name());
                step.set_parameter(&StepParameter::TargetPlayerId(Some("def".into())));
                step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
                let mut game = make_game();
                game.rules = rules;
                game.home_playing = true;
                add_player_with_chainsaw(&mut game, "att");
                let mut rng = GameRng::new(0);

                let out = step.start(&mut game, &mut rng);
                assert_eq!(out.action, StepAction::Continue);
                match &game.dialog_parameter {
                    Some(DialogParameter::UseChainsaw(p)) => assert_eq!(p.team_id.as_deref(), Some("home")),
                    other => panic!("no useChainsaw dialog: {other:?}"),
                }
                assert_eq!(game.dialog_id, Some(DialogId::USE_CHAINSAW));
                assert!(game.defender_id.is_none(), "the defender is set on leaving only (:122)");
                assert!(out.published.is_empty());
                let shown = game.dialog_set_count;

                // :78-85 an unrelated command is not handled: no executeStep, no second showDialog.
                let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
                assert_eq!(out.action, StepAction::Continue);
                assert_eq!(game.dialog_set_count, shown, "{rules:?}: the dialog is not shown again");
                assert!(game.defender_id.is_none());
                assert!(out.published.is_empty());

                let out = step.handle_command(
                    &Action::UseSkill { skill_id: MSkillId::Chainsaw, use_skill: answer }, &mut game, &mut rng);
                assert_eq!(out.action, StepAction::NextStep);
                assert_eq!(game.defender_id.as_deref(), Some("def"));
                assert_eq!(out.published.len(), 1);
                assert!(matches!(out.published[0], StepParameter::UsingChainsaw(a) if a == answer));
                assert_eq!(rng.call_count, 0);
            }
        }
    }

    /// Java mixed/foul/StepPileDriver.java:105-106: the wait is a question to the acting coach,
    /// `showDialog(DialogUseChainsawParameter(actingTeam))`, answered by CLIENT_USE_CHAINSAW
    /// (:79-83) and by nothing else (:78-85). In Rust the dialog is the agent's prompt
    /// (CLAUDE.md "Engine output channels"): a SkillUse for the acting player's Chainsaw, whose
    /// answer `Action::UseSkill { Chainsaw, .. }` is what the server decodes CLIENT_USE_CHAINSAW
    /// to. A wait without a prompt is the driver's stall shape. The answer leaves the step
    /// (:121-125).
    #[test]
    fn the_use_chainsaw_wait_hands_the_agent_a_prompt() {
        use ffb_model::prompts::AgentPrompt;
        let mut step = StepPileDriver::new();
        step.set_parameter(&StepParameter::TargetPlayerId(Some("def".into())));
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));
        let mut game = make_game();
        game.home_playing = true;
        add_player_with_chainsaw(&mut game, "att");
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        let prompt = AgentPrompt::SkillUse {
            player_id: "att".into(),
            skill_id: MSkillId::Chainsaw as u16,
            skill_name: "Chainsaw".into(),
        };
        assert_eq!(out.prompt, Some(prompt.clone()));

        // :78-85 an unhandled command keeps the same question open, without a second showDialog
        let shown = game.dialog_set_count;
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(prompt.clone()));
        assert_eq!(game.dialog_set_count, shown);

        // the parity agent's answer to this prompt (agent/random_agent.rs
        // ::the_use_chainsaw_question_is_answered_with_the_chainsaw_skill) leaves the step
        let answer = Action::UseSkill { skill_id: MSkillId::Chainsaw, use_skill: true };
        let out = step.handle_command(&answer, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.prompt.is_none());
        assert!(matches!(out.published[0], StepParameter::UsingChainsaw(true)));
    }

    #[test]
    fn json_round_trip_player_phase_chainsaw() {
        // Java StepPileDriver.toJsonValue :130-132.
        let mut step = StepPileDriver::new();
        step.target_player_id = Some("def".into());
        step.phase = Phase::Done;
        step.using_chainsaw = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["playerId"], serde_json::Value::from("def"));
        assert_eq!(obj["stepPhase"], serde_json::Value::from("DONE"));
        assert_eq!(obj["usingChainsaw"], serde_json::Value::from(true));
        // Java initFrom :140-142.
        let mut back = StepPileDriver::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.target_player_id.as_deref(), Some("def"));
        assert!(back.phase == Phase::Done);
        assert!(back.using_chainsaw);
        let mut fresh = serde_json::Map::new();
        StepPileDriver::new().json_fields(Rules::Bb2025, &mut fresh);
        assert_eq!(fresh["stepPhase"], serde_json::Value::from("SELECT_CHAINSAW"));
        assert!(fresh["playerId"].is_null());
    }
}
