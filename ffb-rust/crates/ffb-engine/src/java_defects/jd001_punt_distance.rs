// Java-defect test (docs/JAVA_DEFECTS.md), included by the test module of `step/bb2025/punt/step_punt_distance.rs`.
// Not a parity test: it asserts the defect (flag off) and its correction (flag on).

/// JD-001 (docs/JAVA_DEFECTS.md). The comment this test used to carry — "Java:
/// `fieldModel.setOutOfBounds(false)` runs unconditionally on the in-bounds path" — was FALSE.
/// Java's `StepPuntDistance` never calls `setOutOfBounds(false)` at all, so a stale `true` from
/// an out-of-bounds first roll survives a re-roll that lands on the pitch. The test encoded the
/// deviation as if it were the port.
///
/// The defect is now the DEFAULT and the correction is opt-in, so this asserts BOTH states.
#[test]
fn jd001_a_stale_out_of_bounds_survives_an_on_pitch_landing_unless_fixed() {
    fn run(fix_on: bool) -> (bool, bool) {
        let mut game = make_game();
        // 3.2.0: upstream fixed the defect from 0909 on (§U1.5 PUNT_CLEARS_OUT_OF_BOUNDS).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.defect_fixes.punt_distance_clears_out_of_bounds = fix_on;
        game.field_model.out_of_bounds = true; // stale, as after an out-of-bounds first roll
        let mut step = StepPuntDistance::new();
        step.direction = Some(Direction::East);
        step.coordinate_from = Some(FieldCoordinate::new(5, 7)); // East: any d6 stays on pitch
        let out = step.start(&mut game, &mut GameRng::new(0));
        let throw_in = out.published.iter().any(|p| matches!(
            p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn)));
        (game.field_model.out_of_bounds, throw_in)
    }

    // Default = Java: the flag survives, and `leave()` therefore publishes a THROW_IN even
    // though the ball is sitting on an ordinary interior square. That is the defect, and it is
    // what makes the two engines comparable.
    assert_eq!(run(false), (true, true),
        "stock Java keeps the stale out_of_bounds and publishes a throw-in from mid-pitch");

    // Fix on: the flag is cleared and the punt resolves as the rules describe.
    assert_eq!(run(true), (false, false),
        "with the JD-001 fix the landing is on the pitch, so no throw-in is published");
}
