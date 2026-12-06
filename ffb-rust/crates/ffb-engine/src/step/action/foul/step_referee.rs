/// 1:1 translation of com.fumbbl.ffb.server.step.action.foul.StepReferee (COMMON rules).
///
/// Checks whether the referee spots the foul. Needs GOTO_LABEL_ON_END; expects INJURY_RESULT
/// (ApothecaryMode::Defender) from a preceding step. The check is SneakyGitBehaviour's
/// StepReferee hook, one class per edition: spotted -> NEXT_STEP (eject downstream), missed ->
/// GOTO_LABEL_ON_END.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::InjuryResult;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java `StepReferee.StepState` as the hooks see it, and the outcome they decide.
#[derive(Debug, Default)]
pub struct StepRefereeHookState {
    pub goto_label_on_end: String,
    pub injury_result_defender: Option<Box<InjuryResult>>,
    pub outcome: Option<StepOutcome>,
}

pub struct StepReferee {
    /// Java: state.gotoLabelOnEnd — GOTO_LABEL_ON_END init parameter.
    pub goto_label_on_end: String,
    /// Java: state.injuryResultDefender — set by INJURY_RESULT parameter (ApothecaryMode::Defender).
    pub injury_result_defender: Option<Box<InjuryResult>>,
}

impl StepReferee {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            injury_result_defender: None,
        }
    }
}

impl Default for StepReferee {
    fn default() -> Self { Self::new() }
}

impl Step for StepReferee {
    fn id(&self) -> StepId { StepId::Referee }

    /// Java `action/foul/StepReferee.toJsonValue` (:105-112): GOTO_LABEL_ON_END,
    /// INJURY_RESULT_DEFENDER when set.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        if let Some(result) = &self.injury_result_defender {
            obj.insert("injuryResultDefender".into(), result.to_json_value(rules));
        }
    }

    /// Java `action/foul/StepReferee.initFrom` (:114-123): GOTO_LABEL_ON_END,
    /// INJURY_RESULT_DEFENDER.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.injury_result_defender = obj.get("injuryResultDefender")
            .and_then(|v| crate::injury::InjuryResult::from_json(rules, v)).map(Into::into);
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v) => {
                self.goto_label_on_end = v.clone();
                true
            }
            StepParameter::InjuryResult(r) => {
                // Java: if INJURY_RESULT && apothecaryMode == DEFENDER → store
                if r.injury_context().get_apothecary_mode() == ffb_model::enums::ApothecaryMode::Defender {
                    self.injury_result_defender = Some(r.clone());
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }
}

impl StepReferee {
    /// Java: `if (state.injuryResultDefender != null) executeStepHooks(this, state)`; the
    /// referee is the edition's SneakyGitBehaviour (`skill_behaviour::*::sneaky_git_behaviour`).
    /// No injury result: NEXT_STEP.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.injury_result_defender.is_none() {
            return StepOutcome::next();
        }
        let mut hs = StepRefereeHookState {
            goto_label_on_end: self.goto_label_on_end.clone(),
            injury_result_defender: self.injury_result_defender.clone(),
            outcome: None,
        };
        dispatch::execute_step_hooks(game, rng, StepId::Referee, &mut hs);
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::InjuryContext;
    use crate::step::framework::StepAction;
    use crate::step::framework::test_team;
    use ffb_model::enums::{ApothecaryMode, Rules, SkillId, TurnMode, PS_STANDING};
    use ffb_model::events::GameEvent;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::enums::PlayerState;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn make_injury_result(
        armor_roll: Option<[i32; 2]>,
        armor_broken: bool,
        injury_roll: Option<[i32; 2]>,
    ) -> Box<InjuryResult> {
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.armor_roll = armor_roll;
        ctx.armor_broken = armor_broken;
        ctx.injury_roll = injury_roll;
        Box::new(InjuryResult { injury_context: ctx, knocked_out: false, rip: false, already_reported: false, pre_regeneration: true, uid: InjuryResult::next_uid() })
    }

    fn make_game_with_player(skills: Vec<SkillId>) -> (Game, String) {
        let pid = "p1".to_string();
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: pid.clone(),
            name: "fouler".into(),
            nr: 1,
            position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter()
                .map(|s| SkillWithValue { skill_id: s, value: None })
                .collect(),
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
                    ..Default::default()
});
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(5, 7));
        (game, pid)
    }

    /// Java `SneakyGitBehaviour` StepReferee hook: `refereeSpotsFoul |= underScrutiny`.
    /// The Under Scrutiny prayer means the ref is watching that team, so a foul is spotted even
    /// when neither roll is a double. `under_scrutiny` used to be hardcoded `false`, so a spotted
    /// fouler played on in Rust while Java banned him (renegades bb2020 seed 25).
    #[test]
    fn under_scrutiny_spots_a_foul_with_no_doubles() {
        let (mut game, _pid) = make_game_with_player(vec![]);
        game.rules = Rules::Bb2020;
        let team_id = game.team_home.id.clone();
        game.prayer_state.add_under_scrutiny(&team_id);

        let mut step = StepReferee::new();
        // No doubles anywhere, and the armour did not even break.
        step.injury_result_defender = Some(make_injury_result(Some([6, 4]), false, None));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "a spotted foul continues to the ban steps");
    }

    /// bb2025 `SneakyGitBehaviour`:104 `refereeSpotsFoul |= (underScrutiny && isArmorBroken())`:
    /// Under Scrutiny spots a foul only when the armour broke; the report still says the team is
    /// under scrutiny. Rust spotted every such foul (human v human bb2025 seed 5, §Q2.8 part 7).
    #[test]
    fn bb2025_under_scrutiny_spots_a_foul_only_when_the_armour_broke() {
        let (mut game, _pid) = make_game_with_player(vec![]);
        let team_id = game.team_home.id.clone();
        game.prayer_state.add_under_scrutiny(&team_id);

        let mut step = StepReferee::new();
        step.injury_result_defender = Some(make_injury_result(Some([5, 2]), false, None));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel, "armour held: not spotted");
        assert!(out.events.iter().any(|e| matches!(
            e, GameEvent::RefereeSpotsFoul { referee_spots_foul: false, under_scrutiny: true })));

        let mut step = StepReferee::new();
        step.injury_result_defender = Some(make_injury_result(Some([6, 4]), true, Some([3, 4])));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "armour broken: spotted without any double");
    }

    /// Java SneakyGitBehaviour:107-119: an unspotted foul is rolled for once per Biased Referee
    /// (Usage.SPOT_FOUL) of the OPPONENT, spotted on 5+, one ReportBiasedRef per roll, stopping at
    /// the first that spots it. No Biased Referee: no roll, no report.
    #[test]
    fn opponent_biased_referee_rolls_for_an_unspotted_foul() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        let run = |seed: u64, own: bool| {
            let (mut game, _pid) = make_game_with_player(vec![]);
            let ind = Inducement::new("biasedRef", 1, vec![Usage::ADD_TO_ARGUE_ROLL, Usage::SPOT_FOUL]);
            // Home is playing: the opponent's set is the away turn data.
            if own { game.turn_data_home.inducement_set.add_inducement(ind); }
            else { game.turn_data_away.inducement_set.add_inducement(ind); }
            let mut step = StepReferee::new();
            step.injury_result_defender = Some(make_injury_result(Some([6, 4]), false, None));
            let before = game.report_list.size();
            let out = step.start(&mut game, &mut GameRng::new(seed));
            let roll = out.events.iter().find_map(|e| match e {
                GameEvent::BiasedRefRoll { roll, referee_spots_foul } => Some((*roll, *referee_spots_foul)),
                _ => None,
            });
            (out.action, roll, game.report_list.size() - before)
        };
        // The fouling team's own Biased Referee does not roll: only the referee report.
        assert_eq!(run(0, true), (StepAction::GotoLabel, None, 1));
        let (mut spotted, mut missed) = (false, false);
        for seed in 0..40 {
            let (action, roll, reports) = run(seed, false);
            let (roll, spots) = roll.expect("the opponent's Biased Referee rolls");
            assert_eq!(spots, roll > 4);
            assert_eq!(action, if spots { StepAction::NextStep } else { StepAction::GotoLabel });
            assert_eq!(reports, 2, "referee + biasedRef");
            if spots { spotted = true } else { missed = true }
        }
        assert!(spotted && missed);
    }

    /// Java ORs `underScrutiny` in unconditionally — it is NOT gated on `isArmorBroken()`, which is
    /// what the stubbed line used to do. Same setup as above minus the prayer: not spotted.
    #[test]
    fn without_under_scrutiny_a_no_doubles_foul_is_not_spotted() {
        let (mut game, _pid) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.injury_result_defender = Some(make_injury_result(Some([6, 4]), false, None));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel, "an unspotted foul skips the ban steps");
    }

    /// The Java-defect test of this step lives in `src/java_defects/` (docs/JAVA_DEFECTS.md).
    mod java_defect {
        use super::*;
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/java_defects/jd002_referee.rs"));
    }

    #[test]
    fn no_injury_result_skips_logic() {
        let (mut game, _) = make_game_with_player(vec![]);
        let outcome = StepReferee::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn non_defender_injury_result_not_stored() {
        let mut step = StepReferee::new();
        let non_defender = Box::new(InjuryResult::new(ApothecaryMode::Attacker));
        assert!(!step.set_parameter(&StepParameter::InjuryResult(non_defender)));
        assert!(step.injury_result_defender.is_none());
    }

    #[test]
    fn defender_injury_result_is_stored() {
        let mut step = StepReferee::new();
        let defender = Box::new(InjuryResult::new(ApothecaryMode::Defender));
        assert!(step.set_parameter(&StepParameter::InjuryResult(defender)));
        assert!(step.injury_result_defender.is_some());
    }

    #[test]
    fn goto_label_on_end_stored() {
        let mut step = StepReferee::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("END".into())));
        assert_eq!(step.goto_label_on_end, "END");
    }

    #[test]
    fn armor_doubles_referee_spots_foul() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        step.injury_result_defender = Some(make_injury_result(Some([4, 4]), false, None));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep, "armor doubles → referee spots foul");
        assert!(outcome.events.iter().any(|e| matches!(
            e, GameEvent::RefereeSpotsFoul { referee_spots_foul: true, .. }
        )));
    }

    #[test]
    fn no_armor_doubles_referee_misses() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        step.injury_result_defender = Some(make_injury_result(Some([3, 4]), false, None));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::GotoLabel);
        assert_eq!(outcome.goto_label.as_deref(), Some("NO_FOUL"));
        assert!(outcome.events.iter().any(|e| matches!(
            e, GameEvent::RefereeSpotsFoul { referee_spots_foul: false, .. }
        )));
    }

    #[test]
    fn injury_doubles_spots_foul_when_armor_broken() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        // armor_roll: no doubles → no spot yet; armor_broken=true; injury_roll: doubles → spot
        step.injury_result_defender = Some(make_injury_result(Some([3, 4]), true, Some([2, 2])));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn injury_doubles_not_checked_when_armor_not_broken() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        // armor_roll: no doubles; armor_broken=false; injury_roll: doubles (should NOT trigger)
        step.injury_result_defender = Some(make_injury_result(Some([3, 4]), false, Some([2, 2])));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::GotoLabel, "injury doubles ignored when armor not broken");
    }

    #[test]
    fn sneaky_git_prevents_armor_roll_check_when_armor_intact() {
        let (mut game, _) = make_game_with_player(vec![SkillId::SneakyGit]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        // SneakyGit + armor NOT broken + ban_to_ko=false → skip armor roll check
        step.injury_result_defender = Some(make_injury_result(Some([4, 4]), false, None));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::GotoLabel,
            "SneakyGit with intact armor should prevent doubles check");
    }

    #[test]
    fn sneaky_git_does_not_prevent_check_when_armor_broken() {
        let (mut game, _) = make_game_with_player(vec![SkillId::SneakyGit]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        // SneakyGit but armor WAS broken → check armor roll doubles anyway
        step.injury_result_defender = Some(make_injury_result(Some([3, 3]), true, None));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep, "armor doubles when armor broken overrides SneakyGit protection");
    }

    #[test]
    fn bb2020_sneaky_git_armour_double_is_never_spotted() {
        // bb2020 SneakyGitBehaviour: refereeSpotsFoul = doubles && !hasSkill(SneakyGit).
        let (mut game, _) = make_game_with_player(vec![SkillId::SneakyGit]);
        game.rules = ffb_model::enums::Rules::Bb2020;
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        step.injury_result_defender = Some(make_injury_result(Some([6, 6]), true, Some([6, 1])));
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::GotoLabel);
    }

    #[test]
    fn referee_report_event_always_emitted() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "END".into();
        step.injury_result_defender = Some(make_injury_result(Some([2, 5]), false, None));

        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            outcome.events.iter().any(|e| matches!(e, GameEvent::RefereeSpotsFoul { .. })),
            "RefereeSpotsFoul event must always be emitted when injury result is set"
        );
    }

    #[test]
    fn referee_spots_foul_adds_referee_report() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        // Armor doubles → referee spots foul
        step.injury_result_defender = Some(make_injury_result(Some([3, 3]), false, None));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::REFEREE),
            "REFEREE report must be added when referee spots the foul"
        );
    }

    #[test]
    fn referee_misses_foul_also_adds_referee_report() {
        let (mut game, _) = make_game_with_player(vec![]);
        let mut step = StepReferee::new();
        step.goto_label_on_end = "NO_FOUL".into();
        // No doubles → referee misses
        step.injury_result_defender = Some(make_injury_result(Some([2, 5]), false, None));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::REFEREE),
            "REFEREE report must be added even when referee misses the foul"
        );
    }
}
