// Java-defect test (docs/JAVA_DEFECTS.md), included by the test module of `step/action/foul/step_referee.rs`.
// Not a parity test: it asserts the defect (flag off) and its correction (flag on).

/// JD-002 (docs/JAVA_DEFECTS.md): a foul on a Ball & Chain player marks the armour broken
/// WITHOUT dice. Java's hook then reads `armorRoll[0]` from null and the game dies there. With
/// the defect flag off (default) Rust returns `Continue` having touched nothing, so the
/// driver's no-progress guard ends the game where Java's crash does; with the flag on the
/// referee reads the injury dice instead (here [2, 2] — spotted).
#[test]
fn jd002_missing_armour_roll_stalls_by_default_and_reads_injury_dice_when_fixed() {
    let (mut game, _) = make_game_with_player(vec![]);
    let mut step = StepReferee::new();
    step.goto_label_on_end = "NO_FOUL".into();
    step.injury_result_defender = Some(make_injury_result(None, true, Some([2, 2])));

    let reports_before = game.report_list.size();
    let outcome = step.start(&mut game, &mut GameRng::new(0));
    assert_eq!(outcome.action, StepAction::Continue, "default = Java's crash: no next action");
    assert!(outcome.events.is_empty(), "the crashed step publishes nothing");
    assert_eq!(game.report_list.size(), reports_before, "and adds no report");

    game.defect_fixes.referee_survives_missing_armour_roll = true;
    let outcome = step.start(&mut game, &mut GameRng::new(0));
    assert_eq!(outcome.action, StepAction::NextStep, "fixed: injury doubles → spotted");
    assert!(outcome.events.iter().any(|e| matches!(
        e, GameEvent::RefereeSpotsFoul { referee_spots_foul: true, .. }
    )));
}

/// Stock Java crashes on a missing armour roll (JD-002, tested above); this is the corrected
/// reading behind `defect_fixes.referee_survives_missing_armour_roll`.
#[test]
fn jd002_no_armor_roll_returns_goto_label_when_fixed() {
    let (mut game, _) = make_game_with_player(vec![]);
    game.defect_fixes.referee_survives_missing_armour_roll = true;
    let mut step = StepReferee::new();
    step.goto_label_on_end = "END".into();
    // No armor roll at all: no doubles possible
    step.injury_result_defender = Some(make_injury_result(None, false, None));

    let outcome = step.start(&mut game, &mut GameRng::new(0));
    assert_eq!(outcome.action, StepAction::GotoLabel);
}
