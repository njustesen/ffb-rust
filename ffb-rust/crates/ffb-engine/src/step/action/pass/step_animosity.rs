/// 1:1 translation of com.fumbbl.ffb.server.step.action.pass.StepAnimosity (COMMON).
///
/// Mandatory init param: GOTO_LABEL_ON_FAILURE. Expected preceding param: CATCHER_ID.
/// `executeStep()`: a bomb turn goes on; otherwise the skill hooks run, the edition's
/// AnimosityBehaviour (`skill_behaviour::bb2016::animosity_behaviour`,
/// `skill_behaviour::bb2025::animosity_behaviour` for bb2020 and bb2025).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java `StepAnimosity.StepState` and the re-roll fields, as the hooks read and write them.
#[derive(Debug, Default)]
pub struct StepAnimosityHookState {
    pub goto_label_on_failure: String,
    pub catcher_id: Option<String>,
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    pub outcome: Option<StepOutcome>,
}

pub struct StepAnimosity {
    /// Java: state.gotoLabelOnFailure — mandatory.
    pub goto_label_on_failure: String,
    /// Java: state.catcherId — set by preceding step parameter.
    pub catcher_id: Option<String>,
    /// Java: AbstractStepWithReRoll.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: AbstractStepWithReRoll.reRollSource
    pub re_roll_source: Option<String>,
}

impl StepAnimosity {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self {
            goto_label_on_failure: goto_label_on_failure.into(),
            catcher_id: None,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Step for StepAnimosity {
    fn id(&self) -> StepId { StepId::Animosity }

    /// Java `StepAnimosity.toJsonValue` (:114-119): AbstractStepWithReRoll's keys, then
    /// GOTO_LABEL_ON_FAILURE and CATCHER_ID (`state`).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
    }

    /// Java `StepAnimosity.initFrom` (:122-128), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.catcher_id = j.opt_str("catcherId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::CatcherId(v) => { self.catcher_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepAnimosity {
    /// Java: `StepAnimosity.executeStep()`: a bomb turn goes on (NEXT_STEP); otherwise
    /// `executeStepHooks(this, state)`, the edition's AnimosityBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode.is_bomb_turn() {
            return StepOutcome::next();
        }
        let mut hs = StepAnimosityHookState {
            goto_label_on_failure: self.goto_label_on_failure.clone(),
            catcher_id: self.catcher_id.clone(),
            re_rolled_action: self.re_rolled_action.clone(),
            re_roll_source: self.re_roll_source.clone(),
            outcome: None,
        };
        dispatch::execute_step_hooks(game, rng, StepId::Animosity, &mut hs);
        self.re_rolled_action = hs.re_rolled_action;
        self.re_roll_source = hs.re_roll_source;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{PlayerAction, Rules, TurnMode};

    /// Java StepAnimosity.toJsonValue :114-119 (after AbstractStepWithReRoll's keys),
    /// initFrom :122-128.
    #[test]
    fn json_round_trip() {
        let mut step = StepAnimosity::new("END_PASSING");
        step.catcher_id = Some("c1".into());
        step.re_rolled_action = Some("ANIMOSITY".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj.contains_key("reRolledAction"));
        assert_eq!(obj["gotoLabelOnFailure"], serde_json::json!("endPassing"));
        assert_eq!(obj["catcherId"], serde_json::json!("c1"));
        let mut back = StepAnimosity::new("");
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.re_rolled_action.as_deref(), Some("ANIMOSITY"));
        assert_eq!(back.goto_label_on_failure, "END_PASSING");
        assert_eq!(back.catcher_id.as_deref(), Some("c1"));
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game
    }

    #[test]
    fn already_suffering_animosity_goes_to_failure_label_bb2020_2025() {
        // Java bb2020/2025's AnimosityBehaviour has NO upfront "already suffering" short-circuit
        // (unlike bb2016) — it always recomputes `doRoll` for the current catcher, and only at the
        // very end does `if (actingPlayer.isSufferingAnimosity()) GOTO_LABEL`. With no thrower/
        // catcher configured, doRoll is false, so the pre-set suffering flag (untouched) drives the
        // outcome straight to the failure label rather than short-circuiting to NEXT_STEP.
        let mut game = make_game();
        game.acting_player.suffering_animosity = true;
        let out = StepAnimosity::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn bomb_turn_skips_animosity_check() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let out = StepAnimosity::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn hand_over_action_without_catcher_returns_next() {
        // No catcher/thrower configured → do_roll is false regardless of player_action.
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::HandOver);
        let out = StepAnimosity::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn hand_over_action_does_not_bypass_animosity_roll() {
        // Bug fix regression: Java's AnimosityBehaviour hooks never skip the animosity check just
        // because the acting player's action is HAND_OVER — that action only matters inside the
        // bb2016 "already suffering" branch's retargeting search. A HAND_OVER with a genuine
        // animosity-triggering catcher must still roll.
        let mut game = make_game();
        add_thrower_and_catcher(&mut game, "Goblin", vec!["Goblin"]);
        game.acting_player.player_action = Some(PlayerAction::HandOver);
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("catcher".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.events.is_empty(), "a roll should occur even for a HAND_OVER action");
    }

    #[test]
    fn no_animosity_skill_returns_next() {
        let mut game = make_game();
        // No thrower set, no catcher → animosity_exists = false
        let out = StepAnimosity::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn catcher_id_parameter_accepted() {
        let mut step = StepAnimosity::new("fail");
        step.set_parameter(&StepParameter::CatcherId(Some("c1".into())));
        assert_eq!(step.catcher_id.as_deref(), Some("c1"));
    }

    #[test]
    fn goto_label_on_failure_param_accepted() {
        let mut step = StepAnimosity::new("fail");
        step.set_parameter(&StepParameter::GotoLabelOnFailure("other".into()));
        assert_eq!(step.goto_label_on_failure, "other");
    }

    #[test]
    fn regular_turn_no_animosity_returns_next() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("c2".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        // animosity_exists returns false without matching race → always NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn decline_reroll_sets_suffering_animosity() {
        let mut step = StepAnimosity::new("fail");
        step.re_rolled_action = Some("ANIMOSITY".into());
        step.re_roll_source = None; // declined → source is None
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.acting_player.suffering_animosity);
    }

    fn add_thrower_and_catcher(game: &mut Game, animosity_value: &str, catcher_keywords: Vec<&str>) {
        use ffb_model::model::skill_def::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        game.team_home.players.push(ffb_model::model::Player {
            id: "thrower".into(),
            starting_skills: vec![SkillWithValue::with_value(SkillId::Animosity, animosity_value)],
            ..Default::default()
        });
        game.team_home.players.push(ffb_model::model::Player {
            id: "catcher".into(),
            keywords: catcher_keywords.into_iter().map(String::from).collect(),
            ..Default::default()
        });
        game.thrower_id = Some("thrower".into());
        game.acting_player.player_id = Some("thrower".into());
    }

    /// bc RED s1292054 (cert30): a Dump-Off. The blocked defender throws during the blocker's
    /// activation, so the thrower is not the acting player. Java AnimosityBehaviour (bb2025 /
    /// bb2020 :58, bb2016 :96) marks the skill used on the ACTING player (`actingPlayer.
    /// markSkillUsed(skill)`) and reports the roll for `actingPlayer.getPlayerId()` (:71 / :109).
    #[test]
    fn the_animosity_roll_marks_the_acting_player_not_the_thrower() {
        use ffb_model::model::skill_def::SkillId;
        // bb2020 runs the same Rust hook (`skill_behaviour::bb2025::animosity_behaviour`).
        for rules in [Rules::Bb2025] {
            let mut game = make_game();
            add_thrower_and_catcher(&mut game, "Goblin", vec!["Goblin"]);
            game.team_away.players.push(ffb_model::model::Player { id: "blocker".into(), ..Default::default() });
            game.acting_player.player_id = Some("blocker".into());
            let mut step = StepAnimosity::new("fail");
            step.catcher_id = Some("catcher".into());
            step.start(&mut game, &mut GameRng::new(0));
            assert!(game.acting_player.used_skills.contains(&SkillId::Animosity), "{rules:?}: the acting blocker holds it used");
            let reports = game.report_list.to_json_value();
            let report = reports["reports"].as_array().unwrap().iter()
                .find(|r| r["reportId"] == "animosityRoll").expect("a roll report").clone();
            assert_eq!(report["playerId"], "blocker", "{rules:?}: {report}");
        }
    }

    #[test]
    fn different_race_catcher_skips_roll_entirely() {
        // Thrower is only configured against "Goblin" catchers; a Troll catcher never matches,
        // so animosity_exists is false and no roll (no AnimosityRoll event) ever happens.
        let mut game = make_game();
        add_thrower_and_catcher(&mut game, "Goblin", vec!["Troll"]);
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("catcher".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.events.is_empty(), "no roll should occur when animosity_exists is false");
        assert!(!game.acting_player.suffering_animosity);
    }

    #[test]
    fn same_race_catcher_triggers_roll() {
        // Thrower is configured against "Goblin" catchers; a Goblin catcher matches, so
        // animosity_exists is true and a real d6 roll happens (an AnimosityRoll event fires).
        let mut game = make_game();
        add_thrower_and_catcher(&mut game, "Goblin", vec!["Goblin"]);
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("catcher".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.events.is_empty(), "a roll should occur when animosity_exists is true");
    }

    #[test]
    fn bb2016_uses_direct_skill_check_not_bb2025_stat_mechanic() {
        // Bug fix regression: the file previously hardcoded bb2025's `SkillMechanic` for every
        // rules edition. bb2025/bb2020's mechanic requires `Animosity` configured with a matching
        // keyword/race value; bb2016 instead just needs `hasSkill(Animosity)` plus a plain race
        // mismatch and same-team membership — no configured value at all. A bb2016 game must still
        // trigger a roll even though the skill has no value configured (which would make bb2025's
        // mechanic report `animosity_exists == false`).
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2016);
        game.home_playing = true;
        game.team_home.players.push(ffb_model::model::Player {
            id: "thrower".into(),
            race: Some("Goblin".into()),
            starting_skills: vec![SkillWithValue::new(SkillId::Animosity)],
            ..Default::default()
        });
        game.team_home.players.push(ffb_model::model::Player {
            id: "catcher".into(),
            race: Some("Troll".into()),
            ..Default::default()
        });
        game.thrower_id = Some("thrower".into());
        game.acting_player.player_id = Some("thrower".into());
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("catcher".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.events.is_empty(), "bb2016 should roll on hasSkill + race mismatch + same team");
    }

    #[test]
    fn animosity_roll_adds_report() {
        // Bug fix regression: Java's AnimosityBehaviour hook always calls
        // `step.getResult().addReport(new ReportAnimosityRoll(...))` whenever a roll actually
        // happens, both in the stat-edition and bb2016 hooks. The report was previously never
        // added at all (only the internal GameEvent was emitted).
        let mut game = make_game();
        add_thrower_and_catcher(&mut game, "Goblin", vec!["Goblin"]);
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("catcher".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::ANIMOSITY_ROLL),
            "a ReportAnimosityRoll must be added whenever an animosity roll occurs"
        );
    }

    #[test]
    fn full_roll_cycle_with_real_trigger_can_fail_and_offer_reroll() {
        let mut game = make_game();
        add_thrower_and_catcher(&mut game, "Goblin", vec!["Goblin"]);
        let mut step = StepAnimosity::new("fail");
        step.catcher_id = Some("catcher".into());
        // Find a seed producing a failed roll (roll == 1) to exercise the re-roll-offer path.
        let mut seed = 0u64;
        loop {
            let mut rng = GameRng::new(seed);
            if rng.d6() == 1 { break; }
            seed += 1;
            assert!(seed < 100, "expected to find a failing roll seed quickly");
        }
        let out = step.start(&mut game, &mut GameRng::new(seed));
        // On failure with no re-roll source available, the step goes straight to the failure label.
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.acting_player.suffering_animosity);
    }
}
