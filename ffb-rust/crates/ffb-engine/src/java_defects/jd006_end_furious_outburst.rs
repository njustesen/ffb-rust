// Java-defect test (docs/JAVA_DEFECTS.md), included by the test module of `step/bb2025/step_end_furious_outburst.rs`.
// Not a parity test: it asserts the defect (flag off) and its correction (flag on).

/// JD-006: no target selection (the coach ended the turn at the Furious Outburst prompt).
/// Default (Java NullPointerException): the step stops, touching nothing. With
/// `defect_fixes.furious_outburst_survives_missing_target` the activation ends normally.
/// Mirrors JavaDefectsTest.jd006_endTurnAtFuriousOutburstPromptThrowsNpe.
#[test]
fn jd006_missing_target_selection_stops_by_default_and_ends_the_activation_when_fixed() {
    for fix in [false, true] {
        let mut game = make_game();
        game.field_model.target_selection_state = None;
        game.defect_fixes.furious_outburst_survives_missing_target = fix;
        let mut step = StepEndFuriousOutburst::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        if fix {
            assert_eq!(out.action, StepAction::NextStep);
            assert_eq!(out.pushes.len(), 1, "the EndPlayerAction sequence follows");
        } else {
            assert_eq!(out.action, StepAction::Continue, "Java crashes here: nothing advances");
            assert!(out.pushes.is_empty() && out.published.is_empty());
        }
    }
}
