// Java-defect test (docs/JAVA_DEFECTS.md), included by the test module of `step/bb2025/kickoff/step_apply_kickoff_result.rs`.
// Not a parity test: it asserts the defect (flag off) and its correction (flag on).

/// JD-008: bb2025, a Pitch Invasion picks the Ball & Chain player. Default (Java): the chain
/// injury is rolled and dropped, the Fanatic stays STANDING. `defect_fixes.
/// pitch_invasion_applies_chain_injury`: the INJURY_RESULT is handed on, as in bb2020, for the
/// sequence's apothecary step to apply. Same dice either way.
/// Mirrors JavaDefectsTest.jd008_pitchInvasionRollsTheChainInjuryButLeavesTheFanaticStanding.
#[test]
fn jd008_bb2025_pitch_invasion_hands_on_the_chain_injury_only_when_fixed() {
    use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    for fix in [false, true] {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.defect_fixes.pitch_invasion_applies_chain_injury = fix;
        // 3.2.0 behaviour; from BALL_AND_CHAIN_PITCH_INVASION on (n177) the step pushes the
        // apothecary itself and the defect is gone.
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let mut fanatic = ffb_model::model::player::Player {
            id: "h1".into(), name: "Fanatic".into(), nr: 1, position_id: "pos".into(),
            movement: 3, strength: 7, agility: 3, passing: 6, armour: 8,
            ..Default::default()
        };
        fanatic.starting_skills = vec![SkillWithValue { skill_id: SkillId::BallAndChain, value: None }];
        game.team_home.players.push(fanatic);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(13, 7));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));

        let step = make_step();
        let mut rng = GameRng::new(7);
        let before = rng.call_count;
        let (_, params, _) = step.stun_random_standing_players(&mut game, &mut rng, true, 1);
        assert_eq!(rng.call_count - before, 3, "fix={fix}: same dice (d1 pick + chain injury 2d6)");
        let handed_on = params.iter().any(|p| matches!(p, StepParameter::InjuryResult(_)));
        assert_eq!(handed_on, fix, "fix={fix}: Java drops the chain injury in bb2025");
    }
}
