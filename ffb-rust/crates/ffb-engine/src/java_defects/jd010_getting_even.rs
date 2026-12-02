// Java-defect test (docs/JAVA_DEFECTS.md), included by the test module of `step/bb2025/shared/step_getting_even.rs`.
// Not a parity test: it asserts the defect (flag off) and its correction (flag on).

/// JD-010: bb2020, a successful Getting Even roll. Default (Java NullPointerException out of
/// `FieldModel.addHatred`, no ruleset skill to grant): the step stops without going on.
/// `defect_fixes.getting_even_survives_missing_skill`: the game goes on.
#[test]
fn jd010_bb2020_successful_getting_even_roll_stops_unless_fixed() {
    for fix in [false, true] {
        let mut home = test_team("home", 0);
        let away = test_team("away", 0);
        home.players.push(ffb_model::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.defect_fixes.getting_even_survives_missing_skill = fix;
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        step.keyword_name = Some("Dwarf".into());
        let out = step.start(&mut game, &mut GameRng::new(seed_for_d6(6)));
        assert!(game.report_list.has_report(ReportId::GETTING_EVEN_ROLL));
        if fix {
            assert_eq!(out.action, StepAction::NextStep);
        } else {
            assert_eq!(out.action, StepAction::Continue, "Java crashes here: nothing advances");
            assert!(out.prompt.is_none());
        }
    }
}
