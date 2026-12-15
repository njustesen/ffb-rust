// Java-defect test (docs/JAVA_DEFECTS.md), included by the test module of
// `step/bb2025/shared/step_catch_scatter_throw_in.rs`.
// Not a parity test: it asserts the defect (flag off) and its correction (flag on).

/// JD-013: a throw-in lands in an empty square next to an opposing Diving Catch player (head,
/// DIVING_CATCH_CHOICE). The CATCH_THROW_IN run is a re-run after pushCurrentStepOnStack() +
/// NEXT_STEP (u14head StepCatchScatterThrowIn.java:482-484, :513), and askForDivingCatch
/// (:517-579) returns with the dialog shown and no next action set (:414-416), so the StepResult
/// still says NEXT_STEP (StepResult.reset :33-37 keeps it) and StepExecutor (:115-121,
/// :146-148) moves on. Default (Java): the step ends, the dialog stays unanswered on the game,
/// no die, the ball stays where it landed (cert33h skill slann_sk bb2025 seed 1312930 i=32,
/// confirmed by a probe in a copy of the head jar). `defect_fixes.diving_catch_dialog_keeps_step`:
/// the step waits for the answer.
#[test]
fn jd013_a_throw_in_diving_catch_dialog_drops_the_step_unless_fixed() {
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::model::server_revision::ServerRevision;
    let land = FieldCoordinate::new(11, 7);
    let diver_at = FieldCoordinate::new(11, 8);
    for fix in [false, true] {
        let mut game = make_game();
        game.server_revision = ServerRevision::newest();
        game.home_playing = false;
        game.field_model.ball_coordinate = Some(land);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let mut diver = make_player("h6", 6);
        diver.starting_skills = vec![SkillWithValue::new(SkillId::DivingCatch)];
        game.team_home.players.push(diver);
        game.field_model.set_player_coordinate("h6", diver_at);
        game.field_model.set_player_state("h6", PlayerState::new(PS_STANDING));
        game.defect_fixes.diving_catch_dialog_keeps_step = fix;
        let mut step = StepCatchScatterThrowIn::new();
        step.catch_scatter_throw_in_mode = Some(CatchScatterThrowInMode::CatchThrowIn);
        step.java_next_step = true; // the THROW_IN run pushed the step back with NEXT_STEP
        let mut rng = GameRng::new(5);
        let out = step.start(&mut game, &mut rng);
        assert!(matches!(&game.dialog_parameter,
            Some(DialogParameter::PlayerChoice(p)) if p.player_choice_mode.as_deref() == Some("catch")
                && p.team_id.as_deref() == Some("home")),
            "the passive team's catch choice is shown: {:?}", game.dialog_parameter);
        assert_eq!(rng.call_count, 0, "no die either way");
        assert_eq!(game.field_model.ball_coordinate, Some(land));
        if fix {
            assert_eq!(out.action, StepAction::Continue, "fixed: the step waits for the answer");
            assert!(out.prompt.is_some());
        } else {
            assert_eq!(out.action, StepAction::NextStep, "Java: the stale NEXT_STEP moves on");
            assert!(!out.push_self);
            assert!(out.prompt.is_none(), "Java: nobody is asked");
        }
    }
}
