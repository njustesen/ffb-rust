/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.bb2025.StepSquigRage` (after 3.2.0;
/// §U1.5 SQUIG_RAGE: d97d0232f, the team-mate choice e38ee4ad1/846e1a8c0, mustCompleteAction
/// order 9946dfdfd; head file :52-235). Rolls for Squig Rage when the player is activated, before
/// an action is declared. A failed roll forces a block against an adjacent opponent, else knocks
/// down a chosen adjacent team-mate, else the player becomes distracted.
use ffb_model::enums::{ApothecaryMode, PlayerAction, ReRollSource, Rules};
#[cfg(test)]
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::player_choice_mode::PlayerChoiceMode;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::bb2025::report_squig_rage::{ReportSquigRage, SquigRageOutcome};
use ffb_model::report::report_confusion_roll::ReportConfusionRoll;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::bb2025::squig_rage_service::SquigRageService;
use crate::action::Action;
use crate::drop_player_context::SteadyFootingContext;
use crate::injury::injuryType::injury_type_block::{BlockMode, InjuryTypeBlock};
use crate::model::drop_player_context_builder::DropPlayerContextBuilder;
use crate::step::framework::{Step, StepId, StepOutcome, StepParameter};
use crate::step::util_server_injury::handle_injury;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};
use crate::util::util_server_dialog::UtilServerDialog;

/// Java `MINIMUM_ROLL`.
const MINIMUM_ROLL: i32 = 3;
/// Java `ReRolledActions.SQUIG_RAGE`, by its re-roll key.
const RE_ROLLED_ACTION: &str = "SQUIG_RAGE";

pub struct StepSquigRage {
    /// Java `goToLabelOnFailure` (init only).
    pub goto_label_on_failure: Option<String>,
    /// Java `teamMateIds`: the team-mates offered in the dialog, null when none is pending.
    pub team_mate_ids: Option<Vec<String>>,
    // AbstractStepWithReRoll
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepSquigRage {
    pub fn new() -> Self {
        Self { goto_label_on_failure: None, team_mate_ids: None, re_rolled_action: None, re_roll_source: None }
    }
}

impl Default for StepSquigRage {
    fn default() -> Self { Self::new() }
}

impl Step for StepSquigRage {
    fn id(&self) -> StepId { StepId::SquigRage }

    /// Java `init` (:76-88) reads GOTO_LABEL_ON_FAILURE only.
    fn init_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(l) => { self.goto_label_on_failure = Some(l.clone()); true }
            _ => false,
        }
    }

    /// Java `start` (:91-94).
    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java `handleCommand` (:97-122). AbstractStepWithReRoll answers CLIENT_USE_RE_ROLL with
    /// EXECUTE_STEP ("no" clears the source). The team-mate choice is Java's
    /// `ClientCommandPlayerChoice(SQUIG_RAGE)`; the engine's generic answer to a player-choice
    /// prompt, `SelectPlayer` ("" = none chosen), is the same command.
    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let chosen: Option<Option<String>> = match action {
            Action::UseReRoll { use_reroll } => {
                if !*use_reroll {
                    self.re_roll_source = None;
                }
                return self.execute_step(game, rng);
            }
            Action::PlayerChoice { player_id, mode, .. } if mode == "SQUIG_RAGE" => Some(player_id.clone()),
            Action::SelectPlayer { player_id } => Some(Some(player_id.clone())),
            _ => None,
        };
        let (Some(chosen), Some(ids)) = (chosen, self.team_mate_ids.as_ref()) else {
            return StepOutcome::cont();
        };
        let chosen = chosen.filter(|id| !id.is_empty());
        if chosen.as_ref().map(|id| ids.contains(id)).unwrap_or(true) {
            self.team_mate_ids = None;
            UtilServerDialog::hide_dialog(game);
            // Java SKIP_STEP: executeStep is not run; the result the helpers set (NEXT_STEP, or
            // GOTO_LABEL for a distracted player) moves the stack on.
            return match chosen {
                Some(id) => self.knock_down_team_mate(game, rng, &id),
                None => self.become_distracted(game),
            };
        }
        StepOutcome::cont()
    }

    /// Java `toJsonValue` (:220-225) after AbstractStepWithReRoll's keys.
    fn json_fields(&self, _rules: Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::opt_label(self.goto_label_on_failure.as_deref()));
        obj.insert("playerIds".into(), crate::step::step_json::strings(self.team_mate_ids.as_deref()));
    }

    /// Java `initFrom` (:228-234).
    fn init_json_fields(&mut self, _rules: Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.opt_label("gotoLabelOnFailure");
        self.team_mate_ids = j.strings("playerIds");
    }
}

impl StepSquigRage {
    /// Java `executeStep` (:124-162).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let service = SquigRageService::new();
        let Some(player_id) = game.acting_player.player_id.clone() else { return StepOutcome::next() };
        let skill = service.squig_rage_skill(game, game.player(&player_id));
        let Some(skill) = skill else { return StepOutcome::next() };
        if game.acting_player.player_action != Some(PlayerAction::SquigRage) {
            return StepOutcome::next();
        }

        let re_rolling = self.re_rolled_action.as_deref() == Some(RE_ROLLED_ACTION);
        if re_rolling {
            let used = match self.re_roll_source.clone() {
                Some(source) => use_reroll(game, &ReRollSource::new(source.as_str()), &player_id, rng),
                None => false,
            };
            if !used {
                return self.rage(game);
            }
        } else if game.acting_player.used_skills.contains(&skill) {
            return StepOutcome::next();
        }

        let roll = rng.d6();
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, MINIMUM_ROLL);
        crate::step::util_server_steps::mark_skill_used(game, &player_id, skill);
        game.report_list.add(ReportConfusionRoll::new(
            Some(player_id.clone()),
            successful,
            roll,
            MINIMUM_ROLL,
            re_rolling,
            Some(skill.category_and_name_for(game.rules).1.to_string()),
        ));

        if successful {
            return StepOutcome::next();
        }

        if !re_rolling {
            if let Some(prompt) = ask_for_reroll_if_available_for(game, Some(&player_id), RE_ROLLED_ACTION, MINIMUM_ROLL, false) {
                self.re_rolled_action = Some(RE_ROLLED_ACTION.into());
                self.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_prompt(prompt);
            }
        }

        self.rage(game)
    }

    /// Java `rage` (:164-188).
    fn rage(&mut self, game: &mut Game) -> StepOutcome {
        let service = SquigRageService::new();
        let player_id = game.acting_player.player_id.clone().unwrap_or_default();
        let Some(player) = game.player(&player_id) else { return StepOutcome::next() };

        if !service.block_targets(game, player).is_empty() {
            game.report_list.add(ReportSquigRage::new(Some(player_id.clone()), SquigRageOutcome::MUST_BLOCK, None));
            // set before changing the action, the dice decorations updated by the change depend on it
            game.acting_player.set_must_complete_action(true);
            crate::step::util_server_steps::change_player_action(game, &player_id, PlayerAction::Block, false);
            return StepOutcome::next();
        }

        let team_mates = service.team_mate_targets(game, player);
        if !team_mates.is_empty() {
            self.team_mate_ids = Some(team_mates.clone());
            let team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
            UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                        team_id: Some(team_id),
                        player_choice_mode: Some(PlayerChoiceMode::SQUIG_RAGE.get_name().to_string()),
                        player_ids: team_mates.clone(),
                        descriptions: vec![],
                        max_selects: 1,
                        min_selects: 0,
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                eligible_players: team_mates,
                reason: "SQUIG_RAGE".into(),
                descriptions: vec![],
            });
        }

        self.become_distracted(game)
    }

    /// Java `knockDownTeamMate` (:190-205).
    fn knock_down_team_mate(&mut self, game: &mut Game, rng: &mut GameRng, team_mate_id: &str) -> StepOutcome {
        let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
        game.report_list.add(ReportSquigRage::new(Some(acting_id.clone()), SquigRageOutcome::KNOCKS_DOWN_TEAM_MATE,
            Some(team_mate_id.to_string())));
        let coordinate = game.field_model.player_coordinate(team_mate_id).unwrap_or(FieldCoordinate::new(0, 0));
        let injury_result = handle_injury(
            game,
            rng,
            &mut InjuryTypeBlock::new(BlockMode::DoNotUseModifiers, false),
            Some(acting_id.as_str()),
            team_mate_id,
            coordinate,
            None,
            None,
            ApothecaryMode::SquigRage,
        );
        let dpc = DropPlayerContextBuilder::builder()
            .injury_result(injury_result)
            .end_turn(UtilPlayer::has_ball(game, team_mate_id))
            .eligible_for_safe_pair_of_hands(true)
            .player_id(team_mate_id.to_string())
            .apothecary_mode(ApothecaryMode::SquigRage)
            .build();
        StepOutcome::next().publish(StepParameter::SteadyFootingContext(Box::new(
            SteadyFootingContext::from_drop_player_with_commands(dpc, vec![]))))
    }

    /// Java `becomeDistracted` (:207-217).
    fn become_distracted(&mut self, game: &mut Game) -> StepOutcome {
        let player_id = game.acting_player.player_id.clone().unwrap_or_default();
        game.report_list.add(ReportSquigRage::new(Some(player_id.clone()), SquigRageOutcome::DISTRACTED, None));
        if let Some(state) = game.field_model.player_state(&player_id) {
            game.field_model.set_player_state(&player_id, state.change_confused(true).change_active(false));
        }
        game.step_sound = Some(ffb_model::model::SoundId::DUH);
        StepOutcome::goto(self.goto_label_on_failure.as_deref().unwrap_or_default())
            .publish(StepParameter::EndPlayerAction(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::report::report_id::ReportId;

    fn add(game: &mut Game, home: bool, id: &str, at: (i32, i32), skills: Vec<SkillId>) {
        let p = Player {
            id: id.into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
            starting_skills: skills.into_iter().map(SkillWithValue::new).collect(),
            ..Default::default()
        };
        if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(at.0, at.1));
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
    }

    fn game() -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        g.home_playing = true;
        add(&mut g, true, "h1", (10, 7), vec![SkillId::SquigRage]);
        g.acting_player.player_id = Some("h1".into());
        g.acting_player.player_action = Some(PlayerAction::SquigRage);
        g
    }

    fn seed_for_d6(target: i32) -> u64 {
        (0u64..10_000).find(|s| GameRng::new(*s).d6() == target).expect("seed")
    }

    fn step() -> StepSquigRage {
        let mut s = StepSquigRage::new();
        s.init_parameter(&StepParameter::GotoLabelOnFailure("END_SELECTING".into()));
        s
    }

    /// StepSquigRage :130-132: no roll without the skill or outside the SQUIG_RAGE action.
    #[test]
    fn no_roll_outside_the_squig_rage_action() {
        let mut g = game();
        g.acting_player.player_action = Some(PlayerAction::Move);
        let out = step().start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!g.report_list.has_report(ReportId::CONFUSION_ROLL));
    }

    /// StepSquigRage :145-153: a 3+ passes; the skill is marked used and the roll reported.
    #[test]
    fn a_successful_roll_marks_the_skill_and_moves_on() {
        let mut g = game();
        let out = step().start(&mut g, &mut GameRng::new(seed_for_d6(4)));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(g.report_list.has_report(ReportId::CONFUSION_ROLL));
        assert!(g.acting_player.used_skills.contains(&SkillId::SquigRage));
        assert!(!g.report_list.has_report(ReportId::SQUIG_RAGE));
    }

    /// StepSquigRage :155-158: a failed roll with a team re-roll waits for the re-roll answer.
    #[test]
    fn a_failed_roll_offers_the_team_re_roll() {
        let mut g = game();
        g.turn_data_home.rerolls = 1;
        let mut s = step();
        let out = s.start(&mut g, &mut GameRng::new(seed_for_d6(1)));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
        assert_eq!(s.re_rolled_action.as_deref(), Some(RE_ROLLED_ACTION));
    }

    /// StepSquigRage :169-176: an adjacent opponent forces a block.
    #[test]
    fn rage_next_to_an_opponent_forces_a_block() {
        let mut g = game();
        add(&mut g, false, "a1", (11, 7), vec![]);
        let out = step().start(&mut g, &mut GameRng::new(seed_for_d6(1)));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(g.acting_player.player_action, Some(PlayerAction::Block));
        assert!(g.acting_player.is_must_complete_action());
        assert!(g.report_list.has_report(ReportId::SQUIG_RAGE));
    }

    /// StepSquigRage :178-185 and handleCommand :103-115: only team-mates adjacent -> a choice
    /// dialog (min 0, max 1); choosing one knocks him down.
    #[test]
    fn rage_next_to_team_mates_asks_and_knocks_the_chosen_one_down() {
        let mut g = game();
        add(&mut g, true, "h2", (11, 7), vec![]);
        let mut s = step();
        let out = s.start(&mut g, &mut GameRng::new(seed_for_d6(1)));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::PlayerChoice { ref reason, .. }) if reason == "SQUIG_RAGE"));
        assert_eq!(s.team_mate_ids.as_deref(), Some(&["h2".to_string()][..]));
        // an id that was not offered is ignored
        let ignored = s.handle_command(&Action::SelectPlayer { player_id: "a9".into() }, &mut g, &mut GameRng::new(0));
        assert_eq!(ignored.action, StepAction::Continue);
        let out = s.handle_command(&Action::PlayerChoice { player_id: Some("h2".into()), player_ids: vec!["h2".into()],
            mode: "SQUIG_RAGE".into() }, &mut g, &mut GameRng::new(3));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(s.team_mate_ids.is_none());
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    /// StepSquigRage handleCommand :106-113 / becomeDistracted :207-217: skipping the choice
    /// distracts the player: confused, inactive, END_PLAYER_ACTION, goto the failure label.
    #[test]
    fn skipping_the_choice_distracts_the_player() {
        let mut g = game();
        add(&mut g, true, "h2", (11, 7), vec![]);
        let mut s = step();
        s.start(&mut g, &mut GameRng::new(seed_for_d6(1)));
        let out = s.handle_command(&Action::SelectPlayer { player_id: String::new() }, &mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel, "becomeDistracted's GOTO_LABEL");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
        let st = g.field_model.player_state("h1").unwrap();
        assert!(st.is_confused() && !st.is_active());
    }

    /// StepSquigRage rage :187: nobody adjacent -> distracted right away.
    #[test]
    fn rage_alone_distracts_the_player() {
        let mut g = game();
        let out = step().start(&mut g, &mut GameRng::new(seed_for_d6(1)));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(g.step_sound, Some(ffb_model::model::SoundId::DUH));
    }

    /// StepSquigRage :220-234: `initFrom` reads back what `toJsonValue` writes.
    #[test]
    fn json_round_trip() {
        let mut s = step();
        s.team_mate_ids = Some(vec!["h2".into(), "h3".into()]);
        let mut obj = serde_json::Map::new();
        s.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnFailure"], "endSelecting");
        let mut back = StepSquigRage::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_failure.as_deref(), Some("END_SELECTING"));
        assert_eq!(back.team_mate_ids, s.team_mate_ids);
    }
}
