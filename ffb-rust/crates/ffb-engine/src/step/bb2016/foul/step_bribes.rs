use ffb_model::dialog::dialog_argue_the_call_parameter::DialogArgueTheCallParameter;
use ffb_model::dialog::dialog_bribery_and_corruption_parameter::DialogBriberyAndCorruptionParameter;
use ffb_model::dialog::dialog_bribes_parameter::DialogBribesParameter;
use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::enums::Rules;
use ffb_model::events::GameEvent;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::option::game_option_id;
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::mixed::report_argue_the_call_roll::ReportArgueTheCallRoll;
use ffb_model::report::report_bribes_roll::ReportBribesRoll;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::util_server_dialog::UtilServerDialog;

/// 1:1 port of Java `bb2016.foul.StepBribes` -- bribes and argue the call after a foul ejection:
/// bribes first (a failed bribe asks again), then argue; a successful argue still goes on to
/// EjectPlayer, which publishes END_TURN itself. The class extends `AbstractStep`: there is no
/// Bribery-and-Corruption re-roll and no CLIENT_USE_RE_ROLL. The coach answers
/// `DialogBribesParameter` with CLIENT_USE_INDUCEMENT (`Action::UseInducement`) and
/// `DialogArgueTheCallParameter` with CLIENT_ARGUE_THE_CALL (`Action::ArgueTheCall`).
pub struct StepBribes {
    pub goto_label_on_end: String,
    pub argue_the_call_choice: Option<bool>,
    pub argue_the_call_successful: Option<bool>,
    pub bribes_choice: Option<bool>,
    pub bribe_successful: Option<bool>,
    /// Java publishes FOULER_HAS_BALL when the argue is first asked; kept for the step's exit.
    fouler_has_ball: Option<bool>,
    /// The dialog this execution left open (None once the step moved on).
    prompt: Option<AgentPrompt>,
    events: Vec<GameEvent>,
}

impl StepBribes {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            argue_the_call_choice: None,
            argue_the_call_successful: None,
            bribes_choice: None,
            bribe_successful: None,
            fouler_has_ball: None,
            prompt: None,
            events: Vec::new(),
        }
    }
}

impl Step for StepBribes {
    fn id(&self) -> StepId { StepId::Bribes }

    /// Java bb2016 `StepBribes.toJsonValue` (:195-201); `bribesChoice` / `bribeSuccessful` are
    /// Java `Boolean`s (:53-54), absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        if let Some(v) = self.bribes_choice {
            obj.insert("bribesChoice".into(), v.into());
        }
        if let Some(v) = self.bribe_successful {
            obj.insert("bribeSuccessful".into(), v.into());
        }
    }

    /// Java bb2016 `StepBribes.initFrom` (:204-...): GOTO_LABEL_ON_END, BRIBES_CHOICE (Boolean),
    /// BRIBE_SUCCESSFUL (Boolean).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.bribes_choice = j.opt_bool("bribesChoice");
        self.bribe_successful = j.opt_bool("bribeSuccessful");
    }

    // Java: init(StepParameterSet) reads GOTO_LABEL_ON_END (mandatory init param). Without
    // accepting it the label stayed empty and the success path did goto(""), silently
    // draining the whole step stack and ending the game mid-foul.
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }

    /// R5.4e: the open bribe dialog (Rust bridge for Java's game.dialogParameter), the argue
    /// state and FOULER_HAS_BALL Java keeps on the step without writing them (:195-200), the
    /// parked events.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_put;
        unsaved_put(obj, "prompt", &self.prompt);
        unsaved_put(obj, "argueTheCallChoice", &self.argue_the_call_choice);
        unsaved_put(obj, "argueTheCallSuccessful", &self.argue_the_call_successful);
        unsaved_put(obj, "foulerHasBall", &self.fouler_has_ball);
        unsaved_put(obj, "events", &self.events);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_get;
        self.prompt = unsaved_get(obj, "prompt").unwrap_or(None);
        self.argue_the_call_choice = unsaved_get(obj, "argueTheCallChoice").unwrap_or(None);
        self.argue_the_call_successful = unsaved_get(obj, "argueTheCallSuccessful").unwrap_or(None);
        self.fouler_has_ball = unsaved_get(obj, "foulerHasBall").unwrap_or(None);
        self.events = unsaved_get(obj, "events").unwrap_or_default();
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let acting = game.acting_player.player_id.clone().unwrap_or_default();
        match action {
            // CLIENT_ARGUE_THE_CALL: `fArgueTheCallChoice = command.hasPlayerId(actingPlayerId)`.
            Action::ArgueTheCall { player_ids } => {
                self.argue_the_call_choice = Some(player_ids.contains(&acting));
                self.argue_the_call_successful = None;
            }
            // CLIENT_USE_INDUCEMENT: only an AVOID_BAN inducement answers the bribes dialog.
            Action::UseInducement { inducement_type, player_ids, .. } => {
                let avoid_ban = inducement_type.as_deref()
                    .and_then(|t| game.turn_data().inducement_set.get(t))
                    .is_some_and(|i| i.has_usage(Usage::AVOID_BAN));
                if avoid_ban {
                    self.bribes_choice = Some(player_ids.contains(&acting));
                    self.bribe_successful = None;
                }
            }
            // Java: UNHANDLED_COMMAND -- the step keeps waiting with its dialog.
            _ => return self.waiting(),
        }
        self.execute_step(game, rng)
    }
}

impl StepBribes {
    fn waiting(&self) -> StepOutcome {
        match &self.prompt {
            Some(p) => StepOutcome::cont().with_prompt(p.clone()),
            None => StepOutcome::cont(),
        }
    }

    fn acting_team_id(game: &Game) -> String {
        if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        UtilServerDialog::hide_dialog(game);
        self.prompt = None;
        let outcome = self.execute_step_bb2016(game, rng);
        let mut outcome = match outcome {
            Some(o) => o,
            None => self.waiting(),
        };
        for ev in self.events.drain(..) {
            outcome = outcome.with_event(ev);
        }
        outcome
    }

    /// A successful bribe: GOTO the end label (FOULER_HAS_BALL is already published in Java).
    fn goto_end(&self) -> StepOutcome {
        let label = self.goto_label_on_end.clone();
        let out = StepOutcome::goto(&label);
        match self.fouler_has_ball {
            Some(b) => out.publish(StepParameter::FoulerHasBall(b)),
            None => out,
        }
    }

    /// The exit both editions share once argue and bribes are decided.
    fn finish(&self, successful: bool, end_turn: bool, goto_on_success: bool) -> StepOutcome {
        let mut out = if successful && goto_on_success {
            let label = self.goto_label_on_end.clone();
            StepOutcome::goto(&label)
        } else {
            StepOutcome::next()
        };
        if let Some(has_ball) = self.fouler_has_ball {
            out = out.publish(StepParameter::FoulerHasBall(has_ball));
        }
        out = out.publish(StepParameter::ArgueTheCallSuccessful(successful));
        if end_turn {
            out = out.publish(StepParameter::EndTurn(true));
        }
        out
    }

    fn fouler_has_ball(game: &Game) -> bool {
        let fouler = game.acting_player.player_id.as_deref();
        let coord = fouler.and_then(|id| game.field_model.player_coordinate(id));
        coord.is_some() && coord == game.field_model.ball_coordinate
    }

    /// Java bb2016 `StepBribes.executeStep`: bribes first, then argue; a successful argue still
    /// ejects the fouler (EjectPlayer boxes him as RESERVE) and no END_TURN is published here.
    fn execute_step_bb2016(&mut self, game: &mut Game, rng: &mut GameRng) -> Option<StepOutcome> {
        let Some(fouler_id) = game.acting_player.player_id.clone() else { return Some(StepOutcome::next()) };
        if self.bribes_choice.is_none() {
            self.ask_for_bribes(game, &fouler_id);
        }
        if self.bribes_choice == Some(true) && self.bribe_successful.is_none() {
            self.roll_bribes(game, rng, &fouler_id, false);
        }
        if self.bribe_successful == Some(true) {
            return Some(self.goto_end());
        }
        if self.bribes_choice.is_some() && self.argue_the_call_choice.is_none() {
            self.fouler_has_ball = Some(Self::fouler_has_ball(game));
            self.argue_the_call_choice = Some(false);
            if is_option_enabled(game, game_option_id::ARGUE_THE_CALL) && !game.turn_data().coach_banned {
                let team_id = Self::acting_team_id(game);
                self.show_argue_dialog(game, &team_id, &fouler_id, false, false, 0);
            }
        }
        if self.bribes_choice.is_some() && self.argue_the_call_choice == Some(true) {
            let roll = rng.d6();
            let successful = DiceInterpreter::is_argue_the_call_successful(roll);
            let coach_banned = DiceInterpreter::is_coach_banned(roll);
            self.argue_the_call_successful = Some(successful);
            game.report_list.add(
                ffb_model::report::bb2016::report_argue_the_call_roll::ReportArgueTheCallRoll::new(
                    fouler_id.clone(), successful, coach_banned, roll));
            // The ArgueTheCall event is bridged from the report (driver drain_report_events, R2.2b).
            if coach_banned {
                game.turn_data_mut().coach_banned = true;
            }
        }
        if self.bribes_choice.is_some() && self.argue_the_call_choice.is_some() {
            let successful = self.argue_the_call_successful == Some(true);
            // Java: publishParameter(ARGUE_THE_CALL_SUCCESSFUL, ..); NEXT_STEP -- no END_TURN here
            // (bb2016 StepEjectPlayer, the next step, publishes it), and the success path
            // proceeds to EjectPlayer too (which boxes the fouler as RESERVE).
            return Some(self.finish(successful, false, false));
        }
        None
    }

    fn show_argue_dialog(&mut self, game: &mut Game, team_id: &str, fouler_id: &str, stay_on_pitch: bool, friends: bool, biased_refs: i32) {
        UtilServerDialog::show_dialog(game, DialogParameter::ArgueTheCall(DialogArgueTheCallParameter {
            team_id: Some(team_id.to_string()),
            player_ids: vec![fouler_id.to_string()],
            stay_on_pitch,
            friends_with_the_ref: friends,
            biased_refs,
        }), false);
        self.argue_the_call_choice = None;
        self.prompt = Some(AgentPrompt::ArgueTheCall { team_id: team_id.to_string(), player_ids: vec![fouler_id.to_string()] });
    }

    /// Java `askForBribes`: the dialog only when the acting team holds an AVOID_BAN inducement
    /// with a use left; otherwise the choice is `false`.
    fn ask_for_bribes(&mut self, game: &mut Game, fouler_id: &str) {
        self.bribes_choice = Some(false);
        let set = &game.turn_data().inducement_set;
        let bribe_type = set.get_inducements().into_iter()
            .find(|i| i.has_usage(Usage::AVOID_BAN) && set.has_uses_left(&i.type_id))
            .map(|i| i.type_id);
        if let Some(inducement_type) = bribe_type {
            let team_id = Self::acting_team_id(game);
            let mut dialog = DialogBribesParameter::new_with(team_id.clone(), 1);
            dialog.player_ids.push(fouler_id.to_string());
            UtilServerDialog::show_dialog(game, DialogParameter::Bribes(dialog), false);
            self.bribes_choice = None;
            self.prompt = Some(AgentPrompt::Bribes {
                team_id,
                inducement_type,
                player_ids: vec![fouler_id.to_string()],
                max_nr_of_bribes: 1,
            });
        }
    }

    /// Java: use one AVOID_BAN inducement, `rollBribes`, report; after a failed bribe ask again
    /// (bb2016 always, bb2020/bb2025 unless ONLY_ONE_BRIBE_PER_SEND_OFF).
    fn roll_bribes(&mut self, game: &mut Game, rng: &mut GameRng, fouler_id: &str, check_one_bribe_option: bool) {
        let bribe_type = game.turn_data().inducement_set.for_usage(Usage::AVOID_BAN).map(str::to_owned);
        if let Some(t) = bribe_type {
            if game.turn_data_mut().inducement_set.use_one_of(&t) {
                let roll = rng.d6();
                let successful = DiceInterpreter::is_bribes_successful(roll);
                self.bribe_successful = Some(successful);
                game.report_list.add(ReportBribesRoll::new(fouler_id.to_string(), successful, roll));
                let only_one = check_one_bribe_option
                    && is_option_enabled(game, game_option_id::ONLY_ONE_BRIBE_PER_SEND_OFF);
                if !only_one && !successful {
                    self.ask_for_bribes(game, fouler_id);
                }
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::inducement::inducement::Inducement as InducementModel;
    use ffb_model::types::FieldCoordinate;

    fn make_game_with(rules: Rules) -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, rules);
        game.home_playing = true;
        game.acting_player.player_id = Some("p1".into());
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 5));
        game
    }

    fn make_game() -> Game { make_game_with(Rules::Bb2016) }

    fn argue(step: &mut StepBribes, game: &mut Game, rng: &mut GameRng, yes: bool) -> StepOutcome {
        let player_ids = if yes { vec!["p1".to_string()] } else { vec![] };
        step.handle_command(&Action::ArgueTheCall { player_ids }, game, rng)
    }

    fn seed_with_d6s(want: &[i32]) -> u64 {
        let mut seed = 0u64;
        loop {
            let mut r = GameRng::new(seed);
            if want.iter().all(|w| r.d6() == *w) { return seed; }
            seed += 1;
            assert!(seed < 200_000, "no seed with d6 sequence {want:?}");
        }
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut game = make_game();
        game.acting_player.player_id = None;
        let mut step = StepBribes::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java askForArgueTheCall: the coach is asked (DialogArgueTheCallParameter) and the step waits.
    #[test]
    fn start_asks_the_coach_to_argue_and_waits() {
        let mut game = make_game();
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::ArgueTheCall { ref player_ids, .. }) if player_ids == &vec!["p1".to_string()]));
        assert!(matches!(game.dialog_parameter, Some(DialogParameter::ArgueTheCall(_))));
        assert_eq!(rng.call_count, 0, "no die before the coach answers");
        assert!(!game.report_list.has_report(ReportId::ARGUE_THE_CALL));
    }

    #[test]
    fn arguing_rolls_and_ends_the_step() {
        let mut game = make_game();
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let out = argue(&mut step, &mut game, &mut rng, true);
        assert!(out.action == StepAction::GotoLabel || out.action == StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::ARGUE_THE_CALL));
        assert!(game.dialog_parameter.is_none(), "hideDialog on the answer");
    }

    #[test]
    fn declining_to_argue_ejects_without_a_roll() {
        let mut game = make_game();
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let out = argue(&mut step, &mut game, &mut rng, false);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count, 0);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ArgueTheCallSuccessful(false))));
        // Java bb2016 publishes ARGUE_THE_CALL_SUCCESSFUL only; END_TURN comes from EjectPlayer.
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(_))));
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.foul.StepBribes`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::Bribes, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::foul::step_bribes::"));
    }

    /// Java bb2016 has no CLIENT_USE_RE_ROLL (no Bribery and Corruption): the command leaves the
    /// dialog waiting.
    #[test]
    fn a_re_roll_command_is_not_taken() {
        let mut game = make_game();
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(rng.call_count, 0);
    }

    #[test]
    fn coach_banned_skips_the_argue_and_ejects() {
        let mut game = make_game();
        game.turn_data_mut().coach_banned = true;
        let mut step = StepBribes::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ArgueTheCallSuccessful(false))));
        assert!(!game.report_list.has_report(ReportId::ARGUE_THE_CALL));
    }

    /// Java bb2016: the bribe is asked FIRST (`if (fBribesChoice == null) askForBribes()`);
    /// declining it leads to the argue dialog, no bribe used and no die rolled.
    #[test]
    fn the_bribe_is_offered_before_the_argue() {
        let mut game = make_game();
        game.turn_data_home.inducement_set.add_inducement(InducementModel::new("bribes", 1, vec![Usage::AVOID_BAN]));
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::Bribes { .. })));
        assert!(matches!(game.dialog_parameter, Some(DialogParameter::Bribes(_))));
        let out = step.handle_command(&Action::UseInducement {
            inducement_type: Some("bribes".into()), card_id: None, player_ids: vec![] }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::ArgueTheCall { .. })));
        assert!(game.turn_data_home.inducement_set.has_uses_left("bribes"), "declined: no bribe used");
        assert_eq!(rng.call_count, 0);
    }

    #[test]
    fn a_successful_bribe_keeps_the_fouler() {
        let seed = seed_with_d6s(&[6]);
        let mut game = make_game();
        game.turn_data_home.inducement_set.add_inducement(InducementModel::new("bribes", 1, vec![Usage::AVOID_BAN]));
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);
        let out = step.handle_command(&Action::UseInducement {
            inducement_type: Some("bribes".into()), card_id: None, player_ids: vec!["p1".into()] }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.report_list.has_report(ReportId::BRIBES_ROLL));
        assert!(!game.turn_data_home.inducement_set.has_uses_left("bribes"));
    }

    /// BB2016: a SUCCESSFUL argue still ejects the fouler (to RESERVE via EjectPlayer), so the
    /// step proceeds with NEXT_STEP. amazon bb2016 seed22 i=225.
    #[test]
    fn bb2016_successful_argue_still_ejects_via_next_step() {
        let seed = seed_with_d6s(&[6]);
        let mut game = make_game_with(Rules::Bb2016);
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(seed);
        let out = step.start(&mut game, &mut rng);
        assert!(matches!(out.prompt, Some(AgentPrompt::ArgueTheCall { .. })));
        let out = argue(&mut step, &mut game, &mut rng, true);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ArgueTheCallSuccessful(true))));
    }

    #[test]
    fn an_unrelated_command_keeps_the_dialog_waiting() {
        let mut game = make_game();
        let mut step = StepBribes::new("end".into());
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::ArgueTheCall { .. })));
        assert_eq!(rng.call_count, 0);
    }
}
