/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.shared.StallingExtension`.
///
/// Helper logic for stalling detection and penalty, shared across stalling-related steps.
use ffb_model::model::game::Game;
use ffb_model::enums::ApothecaryMode;
use crate::drop_player_context::SteadyFootingContext;
use crate::step::bb2025::command::drop_player_command::DropPlayerCommand;
use crate::step::util_server_injury::handle_injury_by_name;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::pathfinding::path_finder_with_pass_block_support::PathFinderWithPassBlockSupport;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::mixed::report_throw_at_stalling_player::ReportThrowAtStallingPlayer;
use ffb_model::util::util_player::UtilPlayer;

pub struct StallingExtension;

impl StallingExtension {
    pub fn new() -> Self { Self }

    /// Upstream `wouldEndOfTurnTriggerStallingRoll(game, excludedPlayer)` (after 3.2.0, beeff0090,
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS; 1121 StallingExtension.java:64-79): a team-mate of the
    /// excluded player (or of the acting team) holds the ball, is active and is considered
    /// stalling, in a regular turn up to turn 6 with the stalling check enabled.
    pub fn would_end_of_turn_trigger_stalling_roll(&self, game: &Game, excluded_player_id: Option<&str>) -> bool {
        // Java LAST_STALLING_TURN (:41)
        const LAST_STALLING_TURN: i32 = 6;
        let turn_data = if game.home_playing { &game.turn_data_home } else { &game.turn_data_away };
        if game.turn_mode != ffb_model::enums::TurnMode::Regular
            || !ffb_model::option::util_game_option::is_option_enabled(
                game, ffb_model::option::game_option_id::ENABLE_STALLING_CHECK)
            || turn_data.turn_nr > LAST_STALLING_TURN
        {
            return false;
        }
        let team = match excluded_player_id {
            Some(id) if game.team_home.player(id).is_some() => &game.team_home,
            Some(id) if game.team_away.player(id).is_some() => &game.team_away,
            _ => if game.home_playing { &game.team_home } else { &game.team_away },
        };
        team.players.iter()
            .filter(|p| Some(p.id.as_str()) != excluded_player_id && UtilPlayer::has_ball(game, &p.id))
            .any(|p| {
                game.field_model.player_state(&p.id).is_some_and(|s| s.is_active())
                    && self.is_considered_stalling(game, &p.id)
            })
    }

    /// Java `isConsideredStalling(Game, Player<?> player)`.
    ///
    /// A player is considered stalling when ALL of the following hold:
    ///  1. They are carrying the ball.
    ///  2. None of their skills has a "roll-at-activation" property (appliesConfusion,
    ///     needsToRollForActionBlockingIsEasier, needsToRollForActionButKeepsTacklezone,
    ///     becomesImmovable) — those players may be unable to move.
    ///  3. No opponent with a tacklezone is adjacent (clear path).
    ///  4. They have an open path to the enemy end-zone (pathfinder check).
    ///
    /// All four checks are ported (the pathfinder is ffb-model's PathFinderWithPassBlockSupport;
    /// see guard 4). §Q3.7: the "conservative stub" note that stood here was stale.
    pub fn is_considered_stalling(&self, game: &Game, player_id: &str) -> bool {
        // Guard 1: must have the ball.
        if !UtilPlayer::has_ball(game, player_id) {
            return false;
        }
        // Guard 2: skip players whose skill set includes a "roll at activation" property.
        // Java: checks appliesConfusion, needsToRollForActionBlockingIsEasier,
        //       needsToRollForActionButKeepsTacklezone, becomesImmovable.
        let has_activation_roll = game.player(player_id).map(|p| {
            p.has_skill_property(NamedProperties::APPLIES_CONFUSION)
                || p.has_skill_property(NamedProperties::NEEDS_TO_ROLL_FOR_ACTION_BLOCKING_IS_EASIER)
                || p.has_skill_property(NamedProperties::NEEDS_TO_ROLL_FOR_ACTION_BUT_KEEPS_TACKLEZONE)
                || p.has_skill_property(NamedProperties::BECOMES_IMMOVABLE)
        }).unwrap_or(false);
        if has_activation_roll {
            return false;
        }
        // Upstream e3198551a (§U1.5 SQUIG_RAGE) :57 `&& !rollsForSquigRage(game, player)` (:63-66):
        // a Squig Rage player rolls at activation unless a Squig Restraint team-mate is near.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE) {
            let svc = ffb_mechanics::bb2025::squig_rage_service::SquigRageService::new();
            if let Some(p) = game.player(player_id) {
                if svc.squig_rage_skill(game, Some(p)).is_some() && !svc.is_restrained(game, p) {
                    return false;
                }
            }
        }
        // Guard 3: no adjacent opponent with tacklezones.
        let opponent = UtilPlayer::find_other_team(game, player_id);
        if let Some(coord) = game.field_model.player_coordinate(player_id) {
            let tacklers = UtilPlayer::find_adjacent_players_with_tacklezones(
                game, opponent, coord, false,
            );
            if !tacklers.is_empty() {
                return false;
            }
        } else {
            return false;
        }
        // Guard 4: an open path to the enemy end-zone.
        //
        // Java `hasOpenPathToEndzone`: the endzone the player is ATTACKING (away's for a home
        // player), every square of it as the target set, and
        // `PathFinderWithPassBlockSupport.getShortestPath(game, endZoneCoordinates, player, 0)` --
        // `0` because this asks whether the carrier could have scored with a FULL move, not from
        // wherever he has already got to.
        //
        // This was a stub returning `false`, on the note that the pathfinder was not translated.
        // It is: `ffb_model::util::pathfinding::path_finder_with_pass_block_support`, with
        // `get_shortest_path_for_player` taking exactly Java's four arguments. So the whole BB2025
        // stalling rule was dead -- `StepForgoneStalling` ran, found its carrier and asked this,
        // which always said no. Java rolls a d6 for such a carrier and Rust rolled nothing, which
        // shifts every later die by one (bb2025 seed 26 step 25 under uniform sampling: identical
        // boards, rng_calls 46 against 45).
        let player = match game.player(player_id) {
            Some(p) => p,
            None => return false,
        };
        let attacking_away_endzone = game.team_home.has_player(player_id);
        let bounds = if attacking_away_endzone {
            FieldCoordinateBounds::ENDZONE_AWAY
        } else {
            FieldCoordinateBounds::ENDZONE_HOME
        };
        let end_coords: std::collections::HashSet<FieldCoordinate> = (0..=14)
            .map(|y| FieldCoordinate::new(if attacking_away_endzone { 25 } else { 0 }, y))
            .filter(|c| bounds.is_in_bounds(*c))
            .collect();
        PathFinderWithPassBlockSupport::new()
            .get_shortest_path_for_player(game, &end_coords, player, 0)
            // Java `ArrayTool.isProvided`: an empty path (carrier already in the endzone) is not one.
            .is_some_and(|path| !path.is_empty())
    }

    /// Java `handleStaller(IStep, Player<?> player)`.
    ///
    /// Rolls a d6; if the result >= current turn number (and turn <= 6) the
    /// stalling player is hit by a rock (injury applied). Always marks the team
    /// result as stalled (reduces winnings by 1).
    ///
    /// The rock-hit branch is ported (x die, InjuryTypeThrowARockStalling, SteadyFootingContext
    /// with a DropPlayerCommand; the animation is client-only). §Q3.7: the "TODO stub" note that
    /// stood here was stale.
    ///
    /// The second value is the parameter Java publishes for a connecting rock
    /// (`step.publishParameter(...)`): STEADY_FOOTING_CONTEXT up to 1121, DROP_PLAYER_CONTEXT from
    /// STEADY_FOOTING_OWN_ACTIVATION on. The calling step publishes it.
    pub fn handle_staller(
        &self,
        game: &mut Game,
        player_id: &str,
        turn_nr: i32,
        rng: &mut ffb_model::util::rng::GameRng,
    ) -> (ffb_model::events::GameEvent, Option<crate::step::framework::StepParameter>) {
        use crate::step::framework::StepParameter;
        let roll: i32;
        let successful: bool;

        if turn_nr > 6 {
            roll = 0;
            successful = false;
        } else {
            roll = rng.die(6);
            successful = roll >= turn_nr;
        }

        // Java `StallingExtension.handleStaller:78` adds the report here, immediately after the
        // roll and BEFORE setStalled. This is the live BB2025 path (the driver routes
        // StepId::StallingPlayer to the bb2020 rock step, so bb2020/step_stalling_player.rs's
        // own report never ran); without this the mechanic emitted a GameEvent and nothing
        // else, so `throwAtStallingPlayer` was absent from the report stream in 33,000 games.
        game.report_list.add(ReportThrowAtStallingPlayer::new(
            Some(player_id.to_string()),
            roll,
            successful,
        ));

        // Mark team as having stalled (reduces winnings).
        let home_has_player = game.team_home.has_player(player_id);
        if home_has_player {
            game.game_result.home.stalled = true;
        } else {
            game.game_result.away.stalled = true;
        }

        let event = ffb_model::events::GameEvent::ThrowAtStallingPlayer {
            player_id: player_id.to_string(),
            roll,
            success: successful,
        };
        if !successful {
            return (event, None);
        }

        // Java, the `if (successful)` branch: pick the rock's starting square on whichever
        // touchline the player is nearer, then injure him with `InjuryTypeThrowARockStalling` and
        // hand the drop to the SteadyFooting pipeline.
        //
        // This was a stub whose note said the branch was "unreachable in headless (stalling
        // detection disabled)". That was true until ITER65 switched the rule on, and then the roll
        // happened with none of its consequences: Java rolled 12 dice at bb2025 seed 82 step 94 --
        // the staller d6, an x-coordinate, armour, injury, casualty -- where Rust rolled 4.
        let player_coord = match game.field_model.player_coordinate(player_id) {
            Some(c) => c,
            None => return (event, None),
        };
        // Java: `rollXCoordinate()` is `rollDice(26) - 1`, i.e. a d26 giving x in [0, 25] -- NOT
        // a d24. Both editions now go through the one `GameRng::roll_x_coordinate`, which is what
        // stops the two sites drifting apart again (BACKLOG D3: the bb2020 twin had `die(24)`).
        let x = rng.roll_x_coordinate();
        // Java: FieldCoordinateBounds.UPPER_HALF is (0,0)..(25,7).
        let start_coord = if player_coord.y <= 7 {
            FieldCoordinate::new(x, 0)
        } else {
            FieldCoordinate::new(x, 14)
        };
        // Java :96: setAnimation(new Animation(THROW_A_ROCK, startCoordinate, playerCoordinate)).
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::THROW_A_ROCK, Some(start_coord), Some(player_coord)));

        let injury_result = handle_injury_by_name(
            game,
            rng,
            "InjuryTypeThrowARockStalling",
            None,
            player_id,
            player_coord,
            None,
            None,
            ApothecaryMode::HitPlayer,
        );
        // Java wraps this as an INJURY RESULT carrying a deferred DropPlayerCommand:
        //
        //     new SteadyFootingContext(injuryResult,
        //         Collections.singletonList(new DropPlayerCommand(player.getId(), HIT_PLAYER, true)))
        //
        // NOT as a DropPlayerContext, which is what ITER66 built by copying bb2020's stalling step.
        // The distinction decides whether the injury is ever applied: `StepSteadyFooting::fail`
        // publishes `INJURY_RESULT` only for the InjuryResult shape (`injury_result()` returns None
        // for a DropPlayer inner, in both engines), and `INJURY_RESULT` is what the following
        // `Apothecary(HitPlayer)` in the EndTurn sequence consumes. Built the other way it
        // published only `DROP_PLAYER_CONTEXT`, which **nothing** in that sequence consumes -- so
        // the rock was thrown, the armour and injury and casualty were all rolled, and the player
        // stayed standing with the ball (bb2025 seed 82 step 94).
        // §U1.5 DWARFEN_GRIT, n126 (upstream 79a862196, PR #273; 0909 StallingExtension.java:100-103):
        // `new SteadyFootingContext(new DropPlayerContext(injuryResult, false, true, null,
        // player.getId(), HIT_PLAYER, false))`. The EndPlayerAction / EndTurn generators gain a
        // HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING in the same commit, which drops the player
        // and publishes INJURY_RESULT, so the injury is applied (the concern above is for base).
        if game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT) {
            let dpc = crate::drop_player_context::DropPlayerContext::with_injury(
                injury_result, player_id.to_string(), ApothecaryMode::HitPlayer, true);
            // §U1.5 STEADY_FOOTING_OWN_ACTIVATION (upstream d2e1502ec; head
            // StallingExtension.java:138-141): the same DropPlayerContext, but
            // "bypass Steady Footing, getting hit by the rock is not part of the player's
            // activation" -- `step.publishParameter(new StepParameter(DROP_PLAYER_CONTEXT,
            // dropPlayerContext))`. The staller is the acting player in his own activation, so
            // StepSteadyFooting.isDuringActivation would let him roll (soak game 16720).
            if game.server_revision.is_on(ffb_model::model::server_revision::sw::STEADY_FOOTING_OWN_ACTIVATION) {
                return (event, Some(StepParameter::DropPlayerContext(Box::new(dpc))));
            }
            return (event, Some(StepParameter::SteadyFootingContext(Box::new(
                SteadyFootingContext::from_drop_player(dpc)))));
        }
        let commands: Vec<std::sync::Arc<dyn crate::step::framework::DeferredCommand>> =
            vec![std::sync::Arc::new(DropPlayerCommand::new(
                player_id.to_string(),
                ApothecaryMode::HitPlayer,
                true,
            ))];
        (
            event,
            Some(StepParameter::SteadyFootingContext(Box::new(
                SteadyFootingContext::from_injury_result_with_commands(injury_result, commands)))),
        )
    }
}

impl Default for StallingExtension {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState};
        let p = Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 9, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: std::collections::HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home { game.team_home.players.push(p); } else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn is_considered_stalling_false_without_ball() {
        let mut game = make_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5));
        let ext = StallingExtension::new();
        assert!(!ext.is_considered_stalling(&game, "h1"));
    }

    #[test]
    fn is_considered_stalling_false_when_adjacent_opponent_with_tz() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, true, "h1", coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(coord);
        // Place adjacent opponent with tacklezone (standing)
        add_player(&mut game, false, "a1", FieldCoordinate::new(6, 5));
        let ext = StallingExtension::new();
        assert!(!ext.is_considered_stalling(&game, "h1"));
    }

    /// Java `ArrayTool.isProvided(getShortestPath(...))`: a carrier already standing in the
    /// endzone gets an EMPTY path, which is not "provided", so he is not stalling; the same
    /// carrier a few squares out is.
    #[test]
    fn carrier_already_in_the_endzone_is_not_stalling() {
        let mut game = make_game();
        game.field_model.ball_in_play = true;
        let in_endzone = FieldCoordinate::new(25, 7);
        add_player(&mut game, true, "h1", in_endzone);
        game.field_model.ball_coordinate = Some(in_endzone);
        let ext = StallingExtension::new();
        assert!(!ext.is_considered_stalling(&game, "h1"));

        let near = FieldCoordinate::new(21, 7);
        game.field_model.set_player_coordinate("h1", near);
        game.field_model.ball_coordinate = Some(near);
        assert!(ext.is_considered_stalling(&game, "h1"));
    }

    /// Upstream e3198551a StallingExtension.isConsideredStalling :57 / rollsForSquigRage :63-66
    /// (StallingExtensionSquigRageTest): an unrestrained Squig Rage carrier is not stalling at the
    /// switch; at the base revision (3.2.0, no such check) he is.
    #[test]
    fn squig_rage_carrier_is_not_stalling_from_the_switch_on() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.field_model.ball_in_play = true;
        let near = FieldCoordinate::new(21, 7);
        add_player(&mut game, true, "h1", near);
        game.field_model.ball_coordinate = Some(near);
        game.team_home.players[0].starting_skills.push(SkillWithValue::new(SkillId::SquigRage));
        let ext = StallingExtension::new();
        game.server_revision = ServerRevision::base();
        assert!(ext.is_considered_stalling(&game, "h1"));
        game.server_revision = ServerRevision::newest();
        assert!(!ext.is_considered_stalling(&game, "h1"));
        // a Standing Squig Restraint team-mate within 3 squares: he has to roll no more
        add_player(&mut game, true, "h2", FieldCoordinate::new(18, 7));
        game.team_home.players[1].starting_skills.push(SkillWithValue::new(SkillId::SquigRestraint));
        assert!(ext.is_considered_stalling(&game, "h1"));
    }

    #[test]
    fn handle_staller_marks_home_team_stalled() {
        let mut game = make_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5));
        let ext = StallingExtension::new();
        let mut rng = GameRng::new(42);
        let _ = ext.handle_staller(&mut game, "h1", 3, &mut rng);
        assert!(game.game_result.home.stalled);
        assert!(!game.game_result.away.stalled);
    }

    #[test]
    fn handle_staller_marks_away_team_stalled() {
        let mut game = make_game();
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 5));
        let ext = StallingExtension::new();
        let mut rng = GameRng::new(42);
        let _ = ext.handle_staller(&mut game, "a1", 3, &mut rng);
        assert!(game.game_result.away.stalled);
        assert!(!game.game_result.home.stalled);
    }

    #[test]
    fn handle_staller_after_turn_6_no_roll_needed() {
        // Turn 7+ always unsuccessful — just ensures no panic
        let mut game = make_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5));
        let ext = StallingExtension::new();
        let mut rng = GameRng::new(0);
        ext.handle_staller(&mut game, "h1", 7, &mut rng);
        assert!(game.game_result.home.stalled);
    }

    /// A connecting rock must produce a context that carries an INJURY RESULT.
    ///
    /// Java builds `new SteadyFootingContext(injuryResult, [DropPlayerCommand(...)])`. Wrapping the
    /// injury in a `DropPlayerContext` instead — which is what bb2020's stalling step does, and
    /// what ITER66 copied — silently loses it: `StepSteadyFooting::fail` publishes `INJURY_RESULT`
    /// only for the InjuryResult shape (`injury_result()` returns None for a DropPlayer inner, in
    /// both engines), and `INJURY_RESULT` is what the following `Apothecary(HitPlayer)` consumes.
    /// Built the other way the rock was thrown and every die rolled, and the player stayed standing
    /// with the ball.
    #[test]
    fn a_connecting_rock_carries_an_injury_result() {
        use ffb_model::enums::{PlayerState, PS_STANDING, Rules};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        use ffb_model::util::rng::GameRng;

        let mut home = test_team("home", 0);
        let away = test_team("away", 0);
        home.players.push(Player {
            id: "home_01".into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
            ..Default::default()
        });
        let mut g = Game::new(home, away, Rules::Bb2025);
        // 3.2.0 base: from DWARFEN_GRIT the rock is a DropPlayerContext (next test).
        g.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        g.home_playing = true;
        g.field_model.set_player_coordinate("home_01", FieldCoordinate::new(20, 7));
        g.field_model
            .set_player_state("home_01", PlayerState::new(PS_STANDING).change_active(true));
        g.field_model.ball_coordinate = Some(FieldCoordinate::new(20, 7));
        g.field_model.ball_in_play = true;

        // turn_nr 1: `roll >= turn_nr` succeeds on anything, so the rock always connects.
        let (event, ctx) =
            StallingExtension::new().handle_staller(&mut g, "home_01", 1, &mut GameRng::new(4));

        match event {
            ffb_model::events::GameEvent::ThrowAtStallingPlayer { success, .. } => {
                assert!(success, "turn 1 makes every roll a hit");
            }
            other => panic!("expected ThrowAtStallingPlayer, got {other:?}"),
        }
        let ctx = match ctx {
            Some(crate::step::framework::StepParameter::SteadyFootingContext(c)) => c,
            other => panic!("a connecting rock must produce a SteadyFooting context, got {other:?}"),
        };
        assert!(
            ctx.injury_result().is_some(),
            "the context must carry the INJURY RESULT -- a DropPlayerContext wrapper hides it from              StepSteadyFooting::fail, and nothing downstream applies the injury"
        );
        assert_eq!(ctx.get_apothecary_mode(), ApothecaryMode::HitPlayer);
    }

    /// §U1.5 DWARFEN_GRIT, n126 (upstream 79a862196): 0909 StallingExtension.java:100-103 wraps the
    /// rock in `new DropPlayerContext(injuryResult, false, true, null, playerId, HIT_PLAYER, false)`
    /// with no deferred command; the generators' new HANDLE_DROP_PLAYER_CONTEXT drops the player.
    #[test]
    fn a_connecting_rock_is_a_drop_player_context_from_the_switch_on() {
        use ffb_model::enums::{PlayerState, PS_STANDING, Rules};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        use ffb_model::util::rng::GameRng;

        let mut home = test_team("home", 0);
        home.players.push(Player {
            id: "home_01".into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
            ..Default::default()
        });
        let mut g = Game::new(home, test_team("away", 0), Rules::Bb2025);
        g.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
        g.home_playing = true;
        g.field_model.set_player_coordinate("home_01", FieldCoordinate::new(20, 7));
        g.field_model.set_player_state("home_01", PlayerState::new(PS_STANDING).change_active(true));
        let (_, ctx) = StallingExtension::new().handle_staller(&mut g, "home_01", 1, &mut GameRng::new(4));
        let ctx = match ctx {
            Some(crate::step::framework::StepParameter::SteadyFootingContext(c)) => c,
            other => panic!("a connecting rock at 0909 is a STEADY_FOOTING_CONTEXT, got {other:?}"),
        };
        assert!(ctx.deferred_commands.is_empty());
        let dpc = ctx.drop_player_context().expect("a DropPlayerContext");
        assert!(!dpc.end_turn && dpc.eligible_for_safe_pair_of_hands && !dpc.already_dropped);
        assert_eq!(dpc.player_id.as_deref(), Some("home_01"));
        assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::HitPlayer));
        assert!(dpc.injury_result.is_some());
    }

    /// §U1.5 STEADY_FOOTING_OWN_ACTIVATION (upstream d2e1502ec,
    /// `RockBypassesSteadyFootingTest.stallingPlayerIsDroppedDirectly`): head
    /// StallingExtension.java:138-141 publishes the DropPlayerContext itself as
    /// DROP_PLAYER_CONTEXT ("bypass Steady Footing, getting hit by the rock is not part of the
    /// player's activation"), no STEADY_FOOTING_CONTEXT. The context's fields are those of 0909.
    #[test]
    fn a_connecting_rock_is_published_as_drop_player_context_from_own_activation_on() {
        use crate::step::framework::StepParameter;
        use ffb_model::enums::{PlayerState, PS_STANDING, Rules};
        use ffb_model::model::player::Player;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::types::FieldCoordinate;
        use ffb_model::util::rng::GameRng;

        for rev in ["d2e1502ec", "u14head"] {
            let mut home = test_team("home", 0);
            home.players.push(Player {
                id: "home_01".into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
                ..Default::default()
            });
            let mut g = Game::new(home, test_team("away", 0), Rules::Bb2025);
            g.server_revision = ServerRevision::at(rev).unwrap();
            g.home_playing = true;
            g.field_model.set_player_coordinate("home_01", FieldCoordinate::new(20, 7));
            g.field_model.set_player_state("home_01", PlayerState::new(PS_STANDING).change_active(true));
            let (_, param) = StallingExtension::new().handle_staller(&mut g, "home_01", 1, &mut GameRng::new(4));
            let dpc = match param {
                Some(StepParameter::DropPlayerContext(d)) => d,
                other => panic!("{rev}: DROP_PLAYER_CONTEXT expected, got {other:?}"),
            };
            assert!(!dpc.end_turn && dpc.eligible_for_safe_pair_of_hands && !dpc.already_dropped);
            assert_eq!(dpc.player_id.as_deref(), Some("home_01"));
            assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::HitPlayer));
            assert!(dpc.injury_result.is_some());
        }
    }
}
